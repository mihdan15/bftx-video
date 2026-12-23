//! Unggahan baru dari kanal yang diikuti.
//!
//! [`Memory`] mengingat apa yang sudah diketahui dari tiap kanal, supaya setiap
//! video hanya dikabarkan sekali. Kanal yang baru pertama kali dibaca hanya
//! dicatat: videonya yang lama bukan kabar.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::model::{Broadcast, Channel, Video};
use crate::time;

const DAY: u64 = 86_400;
/// Video yang ditemukan setelah lebih lama dari ini tidak dikabarkan lagi,
/// misalnya karena komputernya lama tidak dinyalakan.
const NEWS: u64 = 7 * DAY;
/// Video yang belum mulai ditunggu paling lama sekian.
const PATIENCE: u64 = 14 * DAY;
/// Video yang diingat dari tiap kanal. Umpannya memuat 15.
const SEEN_KEPT: usize = 30;

/// Unggahan terakhir sebuah kanal.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Uploads {
    /// ID kanalnya.
    pub channel: String,
    pub videos: Vec<Video>,
}

/// Hasil memeriksa beberapa kanal.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Checked {
    /// Kanal yang menjawab. Yang lain tidak disebut.
    pub uploads: Vec<Uploads>,
    /// Video yang belum pernah dikabarkan, dari kanal yang ada di `memory`.
    pub fresh: Vec<Video>,
    pub memory: Memory,
}

/// Yang diketahui dari sebuah kanal.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
struct Known {
    /// Kapan kanalnya terakhir ditanya.
    asked: u64,
    /// Kapan unggahan terbarunya. Kosong berarti belum pernah terbaca.
    until: Option<u64>,
    /// Video yang sudah diketahui, dari yang paling baru.
    seen: Vec<String>,
    /// Video yang sudah terdaftar tetapi belum mulai, dan sejak kapan ditunggu.
    waiting: BTreeMap<String, u64>,
}

/// Ingatan tentang kanal-kanal yang kabarnya diminta, menurut ID-nya.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Memory(BTreeMap<String, Known>);

impl Memory {
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn follows(&self, channel: &str) -> bool {
        self.0.contains_key(channel)
    }

    /// Kanalnya belum pernah ditanya.
    pub fn is_unasked(&self, channel: &str) -> bool {
        self.0.get(channel).is_some_and(|known| known.asked == 0)
    }

    pub fn has_unasked(&self) -> bool {
        self.0.values().any(|known| known.asked == 0)
    }

    /// Menyamakan daftar kanalnya dengan `channels`. Yang tidak disebut lagi
    /// dilupakan, jadi kalau nanti kembali dicatat dari awal.
    pub fn follow<'a>(&mut self, channels: impl IntoIterator<Item = &'a str>) {
        let mut before = std::mem::take(&mut self.0);
        for id in channels {
            let known = before.remove(id).unwrap_or_default();
            self.0.insert(id.to_owned(), known);
        }
    }

    /// Kanal yang ditanya sekarang, paling banyak `most`. Yang paling lama
    /// tidak ditanya didahulukan.
    pub(crate) fn due(&self, channels: &[Channel], most: usize) -> Vec<Channel> {
        let mut due = channels.to_vec();
        if due.len() > most {
            due.sort_by_key(|channel| self.0.get(&channel.id).map_or(0, |known| known.asked));
            due.truncate(most);
        }
        due
    }

    pub(crate) fn asked(&mut self, channels: &[Channel], now: u64) {
        for channel in channels {
            if let Some(known) = self.0.get_mut(&channel.id) {
                known.asked = now;
            }
        }
    }

    /// Mencatat unggahan sebuah kanal dan mengembalikan yang baru.
    ///
    /// Umpan kanal tidak menandai siaran yang belum mulai. Yang belum punya
    /// penonton ditanyakan ke `starts_later`, dan dikabarkan setelah mulai.
    pub(crate) fn note(
        &mut self,
        uploads: &Uploads,
        now: u64,
        mut starts_later: impl FnMut(&Video) -> bool,
    ) -> Vec<Video> {
        let Some(known) = self.0.get_mut(&uploads.channel) else { return Vec::new() };
        known.waiting.retain(|_, since| now.saturating_sub(*since) < PATIENCE);
        let first = known.until.is_none();
        let before = known.until.unwrap_or(0);
        let mut until = before;
        let mut seen = Vec::new();
        let mut fresh = Vec::new();
        // Shorts tidak dikabarkan, karena kanal yang membuatnya bisa mengunggah
        // belasan sehari.
        for video in uploads.videos.iter().filter(|video| !video.short) {
            let Some((earliest, latest)) = uploaded(video, now) else { continue };
            let waited = known.waiting.contains_key(&video.id);
            let new = !first && earliest >= before && !known.seen.contains(&video.id);
            let unsure = waited || (first || new) && recent(latest, now);
            let later = video.broadcast == Broadcast::Upcoming
                || earliest > now
                || unsure && video.views.is_none() && starts_later(video);
            if later {
                known.waiting.entry(video.id.clone()).or_insert(now);
                continue;
            }
            known.waiting.remove(&video.id);
            until = until.max(latest);
            seen.push(video.id.clone());
            if waited || new && recent(latest, now) {
                fresh.push(video.clone());
            }
        }
        // Kanal yang masih kosong dianggap terbaca sejam yang lalu, karena
        // umpannya bisa terlambat sekitar seperempat jam.
        known.until = Some(if until == 0 { now.saturating_sub(3_600) } else { until });
        let older: Vec<String> = known.seen.drain(..).filter(|id| !seen.contains(id)).collect();
        seen.extend(older);
        seen.truncate(SEEN_KEPT);
        known.seen = seen;
        fresh
    }
}

fn recent(uploaded: u64, now: u64) -> bool {
    now.saturating_sub(uploaded) < NEWS
}

/// Kapan video diunggah, dalam detik sejak 1970: paling awal dan paling akhir.
/// Keduanya sama kalau waktunya diketahui persis.
fn uploaded(video: &Video, now: u64) -> Option<(u64, u64)> {
    let published = video.published.as_deref()?;
    if let Some(exact) = published.strip_prefix('@') {
        return exact.parse().ok().map(|exact| (exact, exact));
    }
    let (least, most) = time::span(published)?;
    Some((now.saturating_sub(most), now.saturating_sub(least)))
}

/// Mengganti umur seperti "2 jam lalu" dengan waktunya, supaya tetap benar
/// setelah disimpan dan bisa diurutkan dengan yang lain.
pub(crate) fn settle(videos: &mut [Video], now: u64) {
    for video in videos {
        if let Some((_, latest)) = uploaded(video, now) {
            video.published = Some(format!("@{latest}"));
        }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use super::*;

    const NOW: u64 = 1_798_000_000;
    const HOUR: u64 = 3_600;

    fn video(id: &str, published: &str) -> Video {
        Video {
            id: id.to_owned(),
            title: id.to_owned(),
            views: Some("12 x ditonton".to_owned()),
            published: Some(published.to_owned()),
            ..Video::default()
        }
    }

    fn at(id: &str, seconds: u64) -> Video {
        video(id, &format!("@{seconds}"))
    }

    fn unwatched(video: Video) -> Video {
        Video { views: None, ..video }
    }

    fn uploads(videos: &[Video]) -> Uploads {
        Uploads { channel: "UCa".to_owned(), videos: videos.to_vec() }
    }

    fn following(channels: &[&str]) -> Memory {
        let mut memory = Memory::default();
        memory.follow(channels.iter().copied());
        memory
    }

    fn note(memory: &mut Memory, now: u64, videos: &[Video]) -> Vec<String> {
        let nothing_waits = |video: &Video| -> bool { panic!("{} tidak perlu ditanyakan", video.id) };
        memory.note(&uploads(videos), now, nothing_waits).into_iter().map(|video| video.id).collect()
    }

    #[test]
    fn only_what_comes_after_the_first_reading_is_new() {
        let mut memory = following(&["UCa"]);
        let old = [at("b", NOW - HOUR), at("a", NOW - 30 * HOUR)];
        assert!(note(&mut memory, NOW, &old).is_empty(), "pertama kali hanya dicatat");
        assert!(note(&mut memory, NOW + HOUR, &old).is_empty());

        let mut short = at("pendek", NOW + 2);
        short.short = true;
        let more = [at("c", NOW + 1), short, old[0].clone(), old[1].clone()];
        assert_eq!(note(&mut memory, NOW + HOUR, &more), ["c"]);
        assert!(note(&mut memory, NOW + 2 * HOUR, &more).is_empty(), "dikabarkan sekali saja");

        // Setelah yang terbaru dihapus, video lama naik ke umpannya. Itu bukan
        // unggahan baru.
        assert!(note(&mut memory, NOW + 3 * HOUR, &[at("lama", NOW - 90 * DAY), at("a", NOW - 30 * HOUR)]).is_empty());
        // Tanggal video yang sudah diketahui bisa berubah.
        assert!(note(&mut memory, NOW + 4 * HOUR, &[at("c", NOW + 3 * HOUR)]).is_empty());
    }

    /// Kanal bisa menjadwalkan beberapa video pada jam yang sama, dan umpannya
    /// tidak selalu memuat semuanya sekaligus.
    #[test]
    fn videos_from_the_same_second_are_all_told() {
        let mut memory = following(&["UCa"]);
        let (first, second) = (at("satu", NOW), at("dua", NOW));
        note(&mut memory, NOW - HOUR, &[at("a", NOW - DAY)]);
        assert_eq!(note(&mut memory, NOW + 60, std::slice::from_ref(&first)), ["satu"]);
        assert_eq!(note(&mut memory, NOW + 120, &[second.clone(), first.clone()]), ["dua"]);
        assert!(note(&mut memory, NOW + 180, &[first, second]).is_empty());
    }

    #[test]
    fn a_channel_that_was_empty_gets_its_first_video() {
        let mut memory = following(&["UCa"]);
        assert!(note(&mut memory, NOW, &[]).is_empty());
        assert_eq!(note(&mut memory, NOW + HOUR, &[at("a", NOW - 600)]), ["a"], "umpannya terlambat sepuluh menit");
    }

    #[test]
    fn old_news_is_not_told() {
        let mut memory = following(&["UCa"]);
        note(&mut memory, NOW, &[at("a", NOW - HOUR)]);
        let later = NOW + 30 * DAY;
        let videos = [at("c", later - 2 * DAY), at("b", later - 20 * DAY), at("a", NOW - HOUR)];
        assert_eq!(note(&mut memory, later, &videos), ["c"]);
        assert!(note(&mut memory, later + HOUR, &videos).is_empty());
    }

    #[test]
    fn rounded_ages_do_not_repeat_the_news() {
        let mut memory = following(&["UCa"]);
        note(&mut memory, NOW, &[at("a", NOW - 8_640)]);
        // Halaman kanal membulatkan umurnya: "a" berumur 2,4 jam.
        assert!(note(&mut memory, NOW, &[video("a", "2 jam lalu"), video("lama", "2 jam lalu")]).is_empty());
        assert_eq!(note(&mut memory, NOW + HOUR, &[video("b", "20 menit lalu"), video("a", "3 jam lalu")]), ["b"]);
        assert!(note(&mut memory, NOW + HOUR, &[at("b", NOW + HOUR - 1_230)]).is_empty());

        let mut videos = [video("x", "2 jam lalu"), at("y", 5), video("z", "entah kapan")];
        settle(&mut videos, NOW);
        let published = videos.map(|video| video.published.unwrap());
        assert_eq!(published, [format!("@{}", NOW - 2 * HOUR), "@5".to_owned(), "entah kapan".to_owned()]);
    }

    #[test]
    fn a_premiere_is_told_when_it_starts() {
        let mut memory = following(&["UCa"]);
        let old = at("a", NOW - DAY);
        let premiere = unwatched(at("perdana", NOW - HOUR));
        note(&mut memory, NOW, std::slice::from_ref(&old));

        let asked = RefCell::new(Vec::new());
        let check = |memory: &mut Memory, now: u64, videos: &[Video], later: bool| {
            let fresh = memory.note(&uploads(videos), now, |video| {
                asked.borrow_mut().push(video.id.clone());
                later
            });
            fresh.into_iter().map(|video| video.id).collect::<Vec<_>>()
        };
        let list = [premiere.clone(), old.clone()];
        assert!(check(&mut memory, NOW + 60, &list, true).is_empty(), "belum mulai");
        assert!(check(&mut memory, NOW + HOUR, &list, true).is_empty());
        // Umpannya sedang rusak dan halaman kanalnya tidak menyebutnya.
        assert!(check(&mut memory, NOW + 2 * HOUR, std::slice::from_ref(&old), true).is_empty());
        assert_eq!(check(&mut memory, NOW + 3 * HOUR, &list, false), ["perdana"]);
        assert!(check(&mut memory, NOW + 4 * HOUR, &list, false).is_empty());
        assert_eq!(asked.borrow().as_slice(), ["perdana"; 3], "yang sudah dikabarkan tidak ditanyakan lagi");

        // Yang tidak punya penonton karena kanalnya kecil dikabarkan saat itu
        // juga.
        let small = [unwatched(at("kecil", NOW + 5 * HOUR)), old];
        assert_eq!(check(&mut memory, NOW + 5 * HOUR, &small, false), ["kecil"]);
    }

    #[test]
    fn a_premiere_known_at_the_first_reading_is_told_too() {
        let mut memory = following(&["UCa"]);
        let announced = Video { broadcast: Broadcast::Upcoming, ..unwatched(at("perdana", NOW + DAY)) };
        assert!(note(&mut memory, NOW, &[announced, at("a", NOW - DAY)]).is_empty());
        assert_eq!(note(&mut memory, NOW + DAY + 60, &[at("perdana", NOW + DAY), at("a", NOW - DAY)]), ["perdana"]);
    }

    #[test]
    fn nothing_is_waited_for_forever() {
        let mut memory = following(&["UCa"]);
        note(&mut memory, NOW, &[at("a", NOW - DAY)]);
        let placeholder = [unwatched(at("obrolan", NOW + 60))];
        let mut asked = 0;
        for day in 0..40 {
            let fresh = memory.note(&uploads(&placeholder), NOW + 120 + day * DAY, |_| {
                asked += 1;
                true
            });
            assert!(fresh.is_empty());
        }
        assert!(asked <= 14, "ditanyakan {asked} kali");
    }

    #[test]
    fn channels_come_and_go() {
        let mut memory = following(&["UCa", "UCb"]);
        note(&mut memory, NOW, &[at("a", NOW - HOUR)]);
        memory.follow(["UCb"]);
        assert!(note(&mut memory, NOW, &[at("b", NOW)]).is_empty(), "kanal yang tidak diminta tidak dicatat");
        memory.follow(["UCb", "UCa"]);
        assert!(note(&mut memory, NOW + HOUR, &[at("b", NOW)]).is_empty(), "yang kembali dicatat dari awal");
        memory.follow([]);
        assert!(memory.is_empty() && !memory.follows("UCa") && !memory.has_unasked());
    }

    #[test]
    fn channels_take_turns() {
        let channels = ["UCa", "UCb", "UCc"].map(|id| Channel { id: id.to_owned(), ..Channel::default() });
        let ids = |channels: Vec<Channel>| channels.into_iter().map(|channel| channel.id).collect::<Vec<_>>();
        let mut memory = following(&["UCa", "UCb", "UCc"]);
        assert_eq!(ids(memory.due(&channels, 9)), ["UCa", "UCb", "UCc"]);
        for (hour, turn) in (1..).zip([["UCa", "UCb"], ["UCc", "UCa"], ["UCb", "UCa"]]) {
            let due = memory.due(&channels, 2);
            memory.asked(&due, NOW + hour * HOUR);
            assert_eq!(ids(due), turn);
        }
    }

    #[test]
    fn the_memory_survives_a_restart() {
        let mut memory = following(&["UCa", "UCb"]);
        note(&mut memory, NOW, &[at("a", NOW - HOUR)]);
        let written = serde_json::to_string(&memory).unwrap();
        let mut read: Memory = serde_json::from_str(&written).unwrap();
        assert_eq!(read, memory);
        assert_eq!(note(&mut read, NOW + HOUR, &[at("b", NOW), at("a", NOW - HOUR)]), ["b"]);
        assert_eq!(serde_json::from_str::<Memory>(r#"{"UCa": {}}"#).unwrap(), following(&["UCa"]));
    }
}
