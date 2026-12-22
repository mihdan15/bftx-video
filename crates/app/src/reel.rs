//! Deretan Shorts, yang ditonton satu per satu dengan digeser.
//!
//! Deretan yang dibuka dari sebuah daftar, misalnya Shorts sebuah kanal,
//! menghabiskan daftar itu dulu. Sesudahnya YouTube yang memilih, tanpa akhir.

use std::collections::HashSet;

use bftx_video_core::model::{Feed, More, Video};
use bftx_video_core::youtube::Client;
use bftx_video_core::{Error, Result};

use crate::view::Load;

/// Deretannya disambung kalau yang menunggu sesudah yang ditonton tinggal
/// sebanyak ini.
const WAITING: usize = 4;
/// Potongan yang tidak membawa Shorts baru dilewati paling banyak sebanyak
/// ini.
const TRIES: usize = 3;

/// Asal dan kunci lanjutan sebuah daftar.
pub type Onward = (More, String);

/// `videos[index]` adalah Shorts yang sedang ditonton.
#[derive(Debug, Clone, PartialEq)]
pub struct Reel {
    /// Kosong selama yang pertama belum ditemukan.
    pub videos: Vec<Video>,
    pub index: usize,
    /// Lanjutan yang terakhir diminta.
    pub search: Load<()>,
    /// Lanjutan daftarnya. Kosong kalau daftarnya sudah habis.
    more: Option<Onward>,
}

impl Default for Reel {
    /// Deretan pilihan YouTube, yang pertamanya belum dicari.
    fn default() -> Reel {
        Reel { videos: Vec::new(), index: 0, search: Load::Ready(()), more: None }
    }
}

impl Reel {
    /// Isi sebuah daftar, mulai dari yang ke-`index`. `more` lanjutan
    /// daftarnya.
    pub fn of(videos: Vec<Video>, index: usize, more: Option<Onward>) -> Reel {
        let first = videos.get(index).map(|video| video.id.clone());
        // Daftar yang dimuat bertahap kadang memuat Shorts yang sama dua kali.
        let mut seen = HashSet::new();
        let videos: Vec<Video> = videos.into_iter().filter(|video| seen.insert(video.id.clone())).collect();
        let index = videos.iter().position(|video| Some(&video.id) == first.as_ref()).unwrap_or(0);
        Reel { videos, index, more, ..Reel::default() }
    }

    pub fn current(&self) -> Option<&Video> {
        self.videos.get(self.index)
    }

    pub fn next(&self) -> Option<&Video> {
        self.videos.get(self.index + 1)
    }

    /// Pindah ke Shorts sesudahnya, atau sebelumnya. Kosong kalau sudah di
    /// ujung.
    pub fn step(&mut self, forward: bool) -> Option<&Video> {
        let index = if forward { self.index + 1 } else { self.index.checked_sub(1)? };
        let video = self.videos.get(index)?;
        self.index = index;
        Some(video)
    }

    /// Melengkapi keterangan yang sedang ditonton. Dari deretan pilihan YouTube
    /// yang diketahui hanya ID-nya.
    pub fn learn(&mut self, video: &Video) {
        if let Some(current) = self.videos.get_mut(self.index).filter(|current| current.id == video.id) {
            current.clone_from(video);
        }
    }

    /// Yang perlu ditanyakan ke YouTube, kalau deretannya hampir habis dan
    /// belum ditanyakan. `watched` ID Shorts yang pernah ditonton.
    pub fn question(&mut self, watched: impl FnOnce() -> HashSet<String>) -> Option<Question> {
        if self.search.is_loading() || self.videos.len() > self.index + 1 + WAITING {
            return None;
        }
        self.search = Load::Loading;
        Some(Question {
            last: self.videos.last().map(|video| video.id.clone()),
            listed: self.videos.iter().map(|video| video.id.clone()).collect(),
            watched: watched(),
            more: self.more.clone(),
        })
    }

    /// Menyambung deretannya. Benar kalau ada yang bertambah.
    pub fn extend(&mut self, answer: Answer) -> bool {
        self.more = answer.more;
        let (found, search) = match answer.found {
            Load::Ready(videos) => (videos, Load::Ready(())),
            Load::Failed { offline, detail } => (Vec::new(), Load::Failed { offline, detail }),
            Load::Loading => (Vec::new(), Load::Loading),
        };
        self.search = search;
        let grown = !found.is_empty();
        self.videos.extend(found);
        grown
    }
}

/// Yang ditanyakan ke YouTube untuk menyambung sebuah deretan.
#[derive(Debug, Clone)]
pub struct Question {
    /// Shorts terakhir di deretannya. Kosong kalau yang pertama dicari.
    last: Option<String>,
    listed: HashSet<String>,
    watched: HashSet<String>,
    more: Option<Onward>,
}

pub struct Answer {
    pub found: Load<Vec<Video>>,
    more: Option<Onward>,
}

impl Question {
    /// Menunggu jaringan, jadi dijalankan di utas sendiri.
    pub fn ask(self, youtube: &Client) -> Answer {
        self.gather(|more, last| match (more, last) {
            (Some((from, token)), _) => youtube.more(*from, token),
            (None, Some(last)) => youtube.shorts_after(last),
            (None, None) => youtube.shorts(),
        })
    }

    /// Jawaban kalau pertanyaannya tidak sempat diajukan.
    pub fn failed(self, detail: &str) -> Answer {
        Answer { found: Load::Failed { offline: false, detail: detail.to_owned() }, more: self.more }
    }

    /// Mengumpulkan Shorts yang belum ada di deretannya. Pilihan YouTube yang
    /// sudah pernah ditonton dilewati selama masih ada yang lain.
    fn gather(self, ask: impl Fn(Option<&Onward>, Option<&str>) -> Result<Feed>) -> Answer {
        let Question { last, listed, watched, mut more } = self;
        let mut spare = Vec::new();
        for _ in 0..TRIES {
            let from = more.as_ref().map_or(More::Shorts, |(from, _)| *from);
            let feed = match ask(more.as_ref(), last.as_deref()) {
                Ok(feed) => feed,
                Err(err) => {
                    let offline = matches!(err, Error::Network(_));
                    // Kunci yang ditolak YouTube dibuang. Yang gagal karena
                    // jaringan masih bisa dipakai lagi.
                    let more = more.filter(|_| offline);
                    return Answer { found: Load::Failed { offline, detail: err.to_string() }, more };
                }
            };
            let mut seen = HashSet::new();
            let fresh = feed.videos().filter(|video| video.short && !listed.contains(&video.id));
            let fresh: Vec<Video> = fresh.filter(|video| seen.insert(video.id.as_str())).cloned().collect();
            more = feed.more.map(|token| (from, token));
            let chosen = from == More::Shorts;
            let unseen: Vec<Video> =
                fresh.iter().filter(|video| !(chosen && watched.contains(&video.id))).cloned().collect();
            if !unseen.is_empty() {
                return Answer { found: Load::Ready(unseen), more };
            }
            if spare.is_empty() {
                spare = fresh;
            }
        }
        Answer { found: Load::Ready(spare), more }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use bftx_video_core::model::Item;

    use super::*;

    fn short(id: &str) -> Video {
        Video { id: id.to_owned(), short: true, ..Video::default() }
    }

    fn feed(ids: &str, more: Option<&str>) -> Feed {
        let items = ids.split_whitespace().map(|id| Item::Video(short(id))).collect();
        Feed { items, more: more.map(str::to_owned) }
    }

    fn ids(videos: &[Video]) -> String {
        videos.iter().map(|video| video.id.as_str()).collect::<Vec<_>>().join(" ")
    }

    fn onward(from: More, token: &str) -> Option<Onward> {
        Some((from, token.to_owned()))
    }

    fn seen(ids: &str) -> HashSet<String> {
        ids.split_whitespace().map(str::to_owned).collect()
    }

    /// Mengajukan pertanyaan yang dijawab `answers` berurutan. Mengembalikan
    /// yang ditanyakan, yang didapat, dan lanjutannya.
    fn ask(question: Question, answers: Vec<Result<Feed>>) -> (Vec<String>, Answer) {
        let asked = RefCell::new(Vec::new());
        let answers = RefCell::new(answers.into_iter());
        let answer = question.gather(|more, last| {
            asked.borrow_mut().push(match (more, last) {
                (Some((from, token)), _) => format!("{from:?} {token}"),
                (None, Some(last)) => format!("sesudah {last}"),
                (None, None) => "awal".to_owned(),
            });
            answers.borrow_mut().next().expect("pertanyaannya lebih banyak dari jawabannya")
        });
        (asked.into_inner(), answer)
    }

    #[test]
    fn a_list_starts_where_it_was_clicked() {
        let list = ["a", "b", "a", "c"].map(short).to_vec();
        let mut reel = Reel::of(list, 3, None);
        assert_eq!((ids(&reel.videos), reel.index), ("a b c".to_owned(), 2), "yang kembar hanya sekali");
        assert_eq!(reel.current().unwrap().id, "c");
        assert!(reel.next().is_none() && reel.step(true).is_none());
        assert_eq!(reel.step(false).unwrap().id, "b");
        assert_eq!(reel.step(false).unwrap().id, "a");
        assert!(reel.step(false).is_none());
        assert_eq!((reel.index, reel.next().unwrap().id.as_str()), (0, "b"));
    }

    #[test]
    fn it_is_extended_before_it_runs_out() {
        let list: Vec<Video> = ["a", "b", "c", "d", "e", "f"].map(short).to_vec();
        let mut reel = Reel::of(list, 0, None);
        assert!(reel.question(HashSet::new).is_none(), "lima masih menunggu");
        reel.step(true);
        let question = reel.question(HashSet::new).unwrap();
        assert!(reel.question(HashSet::new).is_none(), "cukup ditanyakan sekali");
        let (asked, answer) = ask(question, vec![Ok(feed("g h", Some("2")))]);
        assert_eq!(asked, ["sesudah f"]);
        assert!(reel.extend(answer));
        assert_eq!((ids(&reel.videos), reel.index), ("a b c d e f g h".to_owned(), 1));
        assert_eq!(reel.more, onward(More::Shorts, "2"));
    }

    #[test]
    fn a_channel_is_finished_before_youtube_chooses() {
        let mut reel = Reel::of(vec![short("a")], 0, onward(More::Channel, "k1"));
        let watched = || seen("b x");
        let (asked, answer) = ask(reel.question(watched).unwrap(), vec![Ok(feed("a b", None))]);
        assert_eq!(asked, ["Channel k1"]);
        assert!(reel.extend(answer));
        assert_eq!(ids(&reel.videos), "a b", "Shorts kanal yang pernah ditonton tetap ada");
        // Daftarnya habis, jadi YouTube yang memilih, tanpa yang sudah pernah
        // ditonton.
        let (asked, answer) = ask(reel.question(watched).unwrap(), vec![Ok(feed("b x y", Some("p1")))]);
        assert_eq!(asked, ["sesudah b"]);
        reel.extend(answer);
        assert_eq!((ids(&reel.videos), reel.more.clone()), ("a b y".to_owned(), onward(More::Shorts, "p1")));
        let (asked, _) = ask(reel.question(watched).unwrap(), vec![Ok(feed("z", None))]);
        assert_eq!(asked, ["Shorts p1"]);
    }

    #[test]
    fn watched_ones_come_back_only_when_nothing_else_does() {
        let mut reel = Reel::default();
        let answers = vec![Ok(feed("a", Some("1"))), Ok(feed("b", Some("2"))), Ok(feed("a b", Some("3")))];
        let (asked, answer) = ask(reel.question(|| seen("a b")).unwrap(), answers);
        assert_eq!(asked, ["awal", "Shorts 1", "Shorts 2"]);
        assert!(reel.extend(answer));
        assert_eq!((ids(&reel.videos), reel.more.clone()), ("a".to_owned(), onward(More::Shorts, "3")));

        // Yang bukan Shorts dan yang sudah ada tidak ikut.
        let mut mixed = feed("a a c", None);
        mixed.items.push(Item::Video(Video { id: "panjang".to_owned(), ..Video::default() }));
        let (_, answer) = ask(reel.question(HashSet::new).unwrap(), vec![Ok(mixed)]);
        reel.extend(answer);
        assert_eq!(ids(&reel.videos), "a c");
    }

    #[test]
    fn a_refused_key_is_dropped_and_a_broken_connection_is_not() {
        let mut reel = Reel::of(vec![short("a")], 0, onward(More::Channel, "k1"));
        let offline = Err(Error::Network("putus".to_owned()));
        let (_, answer) = ask(reel.question(HashSet::new).unwrap(), vec![offline]);
        assert!(!reel.extend(answer));
        assert!(matches!(reel.search, Load::Failed { offline: true, .. }));
        let (asked, answer) = ask(reel.question(HashSet::new).unwrap(), vec![Err(Error::Parse("aneh".to_owned()))]);
        assert_eq!(asked, ["Channel k1"], "kuncinya dicoba lagi");
        reel.extend(answer);
        assert!(matches!(reel.search, Load::Failed { offline: false, .. }));
        let (asked, answer) = ask(reel.question(HashSet::new).unwrap(), vec![Ok(feed("b", None))]);
        assert_eq!(asked, ["sesudah a"]);
        assert!(reel.extend(answer));
        assert_eq!(reel.search, Load::Ready(()));
    }

    #[test]
    fn details_are_kept_for_the_one_being_watched() {
        let mut reel = Reel::of(vec![short("a"), short("b")], 1, None);
        let known = Video { title: "Judul".to_owned(), ..short("b") };
        reel.learn(&known);
        reel.learn(&Video { title: "Lain".to_owned(), ..short("a") });
        assert_eq!((reel.videos[0].title.as_str(), reel.videos[1].title.as_str()), ("", "Judul"));
    }
}
