//! Potongan video yang disimpan di RAM, untuk Shorts.
//!
//! Windows baru mengunduh setelah videonya dipasang, dan mengunduh lagi tiap
//! kali videonya berulang. Shorts berganti tiap beberapa detik, jadi
//! potongannya diambil sendiri lewat mesin: bagian awal video berikutnya sudah
//! ada sebelum videonya dipasang, dan putaran kedua tidak mengunduh apa-apa.

use std::collections::HashMap;
use std::sync::{Arc, Condvar, Mutex, MutexGuard};

/// Isi paling banyak. Yang paling lama tidak dipakai dibuang lebih dulu.
const LIMIT: usize = 48 * 1024 * 1024;

pub struct Stash {
    held: Mutex<Held>,
    arrived: Condvar,
    limit: usize,
}

#[derive(Default)]
struct Held {
    entries: HashMap<String, Entry>,
    bytes: usize,
    /// Bertambah tiap ada yang dipakai.
    turn: u64,
}

enum Entry {
    /// Sedang diambil utas lain.
    Loading,
    Ready {
        bytes: Arc<Vec<u8>>,
        used: u64,
    },
}

impl Default for Stash {
    fn default() -> Stash {
        Stash::new(LIMIT)
    }
}

impl Stash {
    fn new(limit: usize) -> Stash {
        Stash { held: Mutex::default(), arrived: Condvar::new(), limit }
    }

    fn held(&self) -> MutexGuard<'_, Held> {
        self.held.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Banyaknya potongan yang tersimpan dan jumlah byte-nya.
    pub fn size(&self) -> (usize, usize) {
        let held = self.held();
        (held.entries.values().filter(|entry| matches!(entry, Entry::Ready { .. })).count(), held.bytes)
    }

    /// Isi `url` kalau sudah tersimpan.
    pub fn get(&self, url: &str) -> Option<Arc<Vec<u8>>> {
        self.held().touch(url)
    }

    /// Isi `url`, diambil dengan `load` kalau belum tersimpan. Kalau utas lain
    /// sedang mengambilnya, ditunggu.
    pub fn fetch<E>(&self, url: &str, load: impl FnOnce() -> Result<Vec<u8>, E>) -> Result<Arc<Vec<u8>>, E> {
        let mut held = self.held();
        loop {
            if let Some(bytes) = held.touch(url) {
                return Ok(bytes);
            }
            if !held.entries.contains_key(url) {
                break;
            }
            held = self.arrived.wait(held).unwrap_or_else(|poisoned| poisoned.into_inner());
        }
        held.entries.insert(url.to_owned(), Entry::Loading);
        drop(held);

        // Yang menunggu tidak boleh tertinggal, juga kalau `load` panik.
        let waiting = Waiting { stash: self, url };
        let loaded = load().map(Arc::new);
        if let Ok(bytes) = &loaded {
            self.held().keep(url, Arc::clone(bytes), self.limit);
        }
        drop(waiting);
        loaded
    }
}

struct Waiting<'a> {
    stash: &'a Stash,
    url: &'a str,
}

impl Drop for Waiting<'_> {
    fn drop(&mut self) {
        let mut held = self.stash.held();
        if matches!(held.entries.get(self.url), Some(Entry::Loading)) {
            held.entries.remove(self.url);
        }
        self.stash.arrived.notify_all();
    }
}

impl Held {
    fn touch(&mut self, url: &str) -> Option<Arc<Vec<u8>>> {
        self.turn += 1;
        let turn = self.turn;
        match self.entries.get_mut(url)? {
            Entry::Loading => None,
            Entry::Ready { bytes, used } => {
                *used = turn;
                Some(Arc::clone(bytes))
            }
        }
    }

    fn keep(&mut self, url: &str, bytes: Arc<Vec<u8>>, limit: usize) {
        self.turn += 1;
        self.bytes += bytes.len();
        self.entries.insert(url.to_owned(), Entry::Ready { bytes, used: self.turn });
        while self.bytes > limit {
            let oldest = self
                .entries
                .iter()
                .filter_map(|(url, entry)| match entry {
                    Entry::Ready { used, bytes } => Some((*used, url.clone(), bytes.len())),
                    Entry::Loading => None,
                })
                .min();
            let Some((_, url, size)) = oldest else { break };
            self.entries.remove(&url);
            self.bytes -= size;
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::thread;
    use std::time::Duration;

    use super::*;

    fn load(size: usize) -> Result<Vec<u8>, ()> {
        Ok(vec![7; size])
    }

    #[test]
    fn a_piece_is_downloaded_once() {
        let stash = Stash::new(100);
        assert!(stash.get("a").is_none());
        assert_eq!(stash.fetch("a", || load(10)).unwrap().len(), 10);
        let again = stash.fetch("a", || -> Result<Vec<u8>, ()> { panic!("diunduh lagi") });
        assert_eq!(again.unwrap().len(), 10);
        assert_eq!(stash.get("a").unwrap().len(), 10);
    }

    #[test]
    fn the_longest_unused_goes_first() {
        let stash = Stash::new(100);
        for url in ["a", "b"] {
            stash.fetch(url, || load(40)).unwrap();
        }
        stash.get("a");
        stash.fetch("c", || load(40)).unwrap();
        assert!(stash.get("b").is_none());
        assert!(stash.get("a").is_some() && stash.get("c").is_some());
        assert_eq!(stash.held().bytes, 80);

        assert_eq!(stash.fetch("besar", || load(500)).unwrap().len(), 500, "tetap diserahkan");
        assert!(stash.get("besar").is_none(), "tetapi tidak disimpan");
        assert_eq!(stash.held().bytes, 0);
    }

    #[test]
    fn a_failure_can_be_tried_again() {
        let stash = Stash::new(100);
        assert_eq!(stash.fetch("a", || Err("putus")).unwrap_err(), "putus");
        assert_eq!(stash.fetch("a", || Ok::<_, ()>(vec![1])).unwrap().len(), 1);
    }

    #[test]
    fn two_threads_share_one_download() {
        let stash = Stash::new(100);
        let downloads = AtomicUsize::new(0);
        thread::scope(|scope| {
            for _ in 0..4 {
                scope.spawn(|| {
                    let bytes = stash.fetch("a", || {
                        downloads.fetch_add(1, Ordering::Relaxed);
                        thread::sleep(Duration::from_millis(30));
                        load(10)
                    });
                    assert_eq!(bytes.unwrap().len(), 10);
                });
            }
        });
        assert_eq!(downloads.load(Ordering::Relaxed), 1);
    }
}
