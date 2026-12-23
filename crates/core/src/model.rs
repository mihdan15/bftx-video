//! Bentuk data yang dipakai antarmuka: video, kanal, playlist, dan rak.

use serde::{Deserialize, Serialize};

use crate::time;

/// Keadaan siaran sebuah video.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Broadcast {
    /// Video biasa, termasuk rekaman siaran langsung.
    #[default]
    No,
    /// Sedang disiarkan langsung.
    Live,
    /// Belum mulai.
    Upcoming,
}

/// Kanal pemilik sebuah video.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Owner {
    pub name: String,
    /// ID kanal, `UC...`. Tidak semua daftar menyebutkannya.
    pub id: Option<String>,
    pub avatar: Option<String>,
}

/// Satu video di daftar mana pun.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Video {
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub owner: Owner,
    pub seconds: Option<u32>,
    /// Jumlah penonton seperti ditulis YouTube, misalnya "24 jt x ditonton".
    pub views: Option<String>,
    /// Kapan diunggah: "9 tahun lalu" dari YouTube, atau `@` diikuti
    /// detik sejak 1970 kalau waktunya diketahui persis. Dibaca lewat
    /// [`Video::age`].
    pub published: Option<String>,
    #[serde(default)]
    pub broadcast: Broadcast,
    /// Video tegak pendek (Shorts).
    #[serde(default)]
    pub short: bool,
    /// Potongan deskripsi yang cocok dengan kata pencarian. Hanya ada di hasil
    /// pencarian, dan tidak ikut disimpan.
    #[serde(skip)]
    pub snippet: Option<String>,
}

/// Jumlah penonton yang diringkas seperti di daftar video:
/// "23.715.040 x ditonton" menjadi "23 jt x ditonton".
pub fn short_views(views: &str) -> String {
    let short = views.split_once(' ').and_then(|(number, rest)| {
        let count = number.replace('.', "").parse::<u64>().ok().filter(|count| *count >= 1_000)?;
        Some(format!("{} {rest}", time::short_count(count)))
    });
    short.unwrap_or_else(|| views.to_owned())
}

impl Video {
    /// Alamat gambar video ini, cukup besar untuk kartu selebar `pixels`.
    pub fn thumbnail(&self, pixels: f32) -> String {
        thumbnail(&self.id, pixels)
    }

    /// Alamat gambar tegak sebuah Shorts.
    pub fn upright(&self) -> String {
        format!("https://i.ytimg.com/vi/{}/oar2.jpg", self.id)
    }

    /// Alamat gambar pertama sebuah Shorts, sama dengan yang tampil saat
    /// videonya mulai.
    pub fn first_frame(&self) -> String {
        format!("https://i.ytimg.com/vi/{}/frame0.jpg", self.id)
    }

    pub fn is_live(&self) -> bool {
        self.broadcast == Broadcast::Live
    }

    /// Alamat video ini di situs YouTube.
    pub fn address(&self) -> String {
        let page = if self.short { "shorts/" } else { "watch?v=" };
        format!("https://www.youtube.com/{page}{}", self.id)
    }

    /// Kapan diunggah atau mulai disiarkan, dalam detik sejak 1970, kalau
    /// waktunya diketahui.
    pub fn time(&self) -> Option<u64> {
        self.published.as_deref()?.strip_prefix('@')?.parse().ok()
    }

    /// Umur video, atau kapan siarannya mulai.
    pub fn age(&self) -> Option<String> {
        let published = self.published.as_ref()?;
        if published.starts_with('@') {
            self.time().map(|seconds| time::relative(seconds, time::now()))
        } else {
            Some(published.clone())
        }
    }

    /// Keterangan kecil di bawah judul: jumlah penonton dan umur video.
    pub fn facts(&self) -> String {
        let parts: Vec<String> = [self.views.clone(), self.age()].into_iter().flatten().collect();
        parts.join(" · ")
    }
}

/// Alamat gambar video `id` untuk kartu selebar `pixels`: yang terkecil yang
/// masih tajam. `hqdefault` dan `sddefault` berbentuk 4:3 dengan pita hitam
/// di atas dan bawah, yang dipotong saat gambarnya dibuka.
pub fn thumbnail(id: &str, pixels: f32) -> String {
    let file = match pixels {
        pixels if pixels <= 330.0 => "mqdefault",
        pixels if pixels <= 500.0 => "hqdefault",
        pixels if pixels <= 670.0 => "sddefault",
        _ => "hq720",
    };
    format!("https://i.ytimg.com/vi/{id}/{file}.jpg")
}

/// ID playlist Tonton nanti milik akun.
pub const LATER: &str = "WL";
/// ID playlist video yang disukai akun.
pub const LIKED: &str = "LL";

/// Satu playlist di daftar mana pun.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Playlist {
    /// ID playlist tanpa awalan `VL`.
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub owner: Owner,
    /// Isinya, misalnya "100 lagu" atau "38 video".
    pub size: Option<String>,
    pub thumbnail: Option<String>,
}

/// Satu kanal di daftar mana pun.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Channel {
    pub id: String,
    pub name: String,
    pub avatar: Option<String>,
    /// Jumlah pelanggan, misalnya "1,26 jt subscriber".
    pub subscribers: Option<String>,
    /// Nama pengenalnya, misalnya "@BlenderOfficial".
    pub handle: Option<String>,
    #[serde(default)]
    pub about: Option<String>,
}

/// Akun Google yang dipakai.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Account {
    pub name: String,
    /// Nama pengenalnya, misalnya "@contoh". Akun tanpa kanal YouTube tidak
    /// punya.
    pub handle: Option<String>,
    pub photo: Option<String>,
}

/// Isi rak dan hasil pencarian.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Item {
    Video(Video),
    Playlist(Playlist),
    Channel(Channel),
}

impl Channel {
    pub fn as_owner(&self) -> Owner {
        Owner { name: self.name.clone(), id: Some(self.id.clone()), avatar: self.avatar.clone() }
    }
}

impl Item {
    pub fn as_video(&self) -> Option<&Video> {
        match self {
            Item::Video(video) => Some(video),
            _ => None,
        }
    }
}

/// Satu rak berjudul.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Shelf {
    pub title: String,
    pub items: Vec<Item>,
}

/// Sepotong daftar yang bisa dilanjutkan.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Feed {
    pub items: Vec<Item>,
    /// Kunci untuk meminta potongan berikutnya.
    pub more: Option<String>,
}

impl Feed {
    pub fn videos(&self) -> impl Iterator<Item = &Video> {
        self.items.iter().filter_map(Item::as_video)
    }
}

/// Mengisi pemilik yang kosong. Halaman kanal tidak mengulang nama kanalnya di
/// tiap video.
pub fn credit(items: &mut [Item], owner: &Owner) {
    for item in items {
        let named = match item {
            Item::Video(video) => &mut video.owner,
            Item::Playlist(playlist) => &mut playlist.owner,
            Item::Channel(_) => continue,
        };
        if named.name.is_empty() {
            named.clone_from(owner);
        }
    }
}

/// Penyaring hasil pencarian.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum Filter {
    #[default]
    All,
    Videos,
    Channels,
    Playlists,
    Live,
    /// Diunggah dalam seminggu terakhir.
    ThisWeek,
    /// Lebih panjang dari 20 menit.
    Long,
}

impl Filter {
    pub const ALL: [Filter; 7] = [
        Filter::All,
        Filter::Videos,
        Filter::Channels,
        Filter::Playlists,
        Filter::Live,
        Filter::ThisWeek,
        Filter::Long,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Filter::All => "Semua",
            Filter::Videos => "Video",
            Filter::Channels => "Kanal",
            Filter::Playlists => "Playlist",
            Filter::Live => "Live",
            Filter::ThisWeek => "Minggu ini",
            Filter::Long => "Di atas 20 menit",
        }
    }
}

/// Hasil pencarian.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SearchPage {
    pub feed: Feed,
    pub shorts: Vec<Video>,
    /// Kata yang dipakai YouTube, kalau ejaannya dibetulkan.
    pub corrected: Option<String>,
}

/// Asal sebuah kunci lanjutan, karena tiap daftar dilanjutkan di tempat lain.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum More {
    /// Tab kanal.
    Channel,
    Search,
    /// Video terkait.
    Related,
    Playlist,
    /// Deretan Shorts.
    Shorts,
    /// Halaman akun: rekomendasi, langganan, dan riwayat.
    Account,
}

/// Topik beranda.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Topic {
    Music,
    Gaming,
    News,
    Sports,
    Live,
}

impl Topic {
    pub const ALL: [Topic; 5] = [Topic::Music, Topic::Gaming, Topic::News, Topic::Sports, Topic::Live];

    pub fn name(self) -> &'static str {
        match self {
            Topic::Music => "Musik",
            Topic::Gaming => "Game",
            Topic::News => "Berita",
            Topic::Sports => "Olahraga",
            Topic::Live => "Live",
        }
    }
}

/// Keterangan video yang sedang ditonton.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Details {
    pub title: String,
    pub channel: Channel,
    pub views: Option<String>,
    /// Tanggal unggah lengkap, misalnya "10 Nov 2014".
    pub date: Option<String>,
    /// Umurnya, misalnya "12 tahun yang lalu".
    pub age: Option<String>,
    pub likes: Option<String>,
    /// Sudah disukai akun yang masuk. Kosong kalau keterangannya dibaca tanpa
    /// akun.
    pub liked: Option<bool>,
    /// Kanalnya dilanggani akun yang masuk. Kosong kalau dibaca tanpa akun.
    pub subscribed: Option<bool>,
    pub description: String,
    pub related: Vec<Video>,
    /// Kunci untuk meminta video terkait berikutnya.
    pub more_related: Option<String>,
    /// Kunci untuk meminta komentar. `None` kalau komentarnya dimatikan.
    pub comments: Option<String>,
    /// Jumlah komentarnya, misalnya "1,2 rb".
    pub comment_count: Option<String>,
    pub chapters: Vec<Chapter>,
    /// Ditandai dibuat untuk anak.
    pub for_kids: bool,
}

/// Satu bab di dalam video.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Chapter {
    pub title: String,
    pub start: u32,
}

/// Satu komentar.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Comment {
    pub author: String,
    pub author_id: Option<String>,
    pub avatar: Option<String>,
    pub text: String,
    pub published: String,
    pub likes: Option<String>,
    /// Jumlah balasan.
    pub reply_count: Option<String>,
    /// Kunci untuk meminta balasannya.
    pub replies: Option<String>,
    pub pinned: bool,
    /// Ditulis pemilik kanalnya.
    pub by_owner: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Comments {
    pub total: Option<String>,
    pub list: Vec<Comment>,
    pub more: Option<String>,
    /// Pilihan urutan, dengan kunci untuk memintanya.
    pub sorts: Vec<(String, String)>,
}

/// Tab di halaman kanal.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ChannelTab {
    Home,
    Videos,
    Shorts,
    Live,
    Playlists,
}

impl ChannelTab {
    pub fn name(self) -> &'static str {
        match self {
            ChannelTab::Home => "Beranda",
            ChannelTab::Videos => "Video",
            ChannelTab::Shorts => "Shorts",
            ChannelTab::Live => "Live",
            ChannelTab::Playlists => "Playlist",
        }
    }
}

/// Bagian atas halaman kanal, dengan tab yang tersedia dan rak berandanya.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ChannelPage {
    pub channel: Channel,
    pub banner: Option<String>,
    pub videos: Option<String>,
    pub tabs: Vec<(ChannelTab, String)>,
    pub shelves: Vec<Shelf>,
}

/// Isi satu tab kanal.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ChannelFeed {
    pub feed: Feed,
    /// Pilihan urutan, misalnya "Terbaru" dan "Populer", dengan kuncinya.
    pub sorts: Vec<(String, String)>,
}

/// Halaman playlist.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PlaylistPage {
    pub playlist: Playlist,
    pub description: Option<String>,
    pub feed: Feed,
}

/// Benar kalau `id` berbentuk ID video YouTube.
pub fn is_video_id(id: &str) -> bool {
    id.len() == 11 && id.bytes().all(|byte| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_')
}

/// Menulis detik sebagai `m:dd` atau `j:mm:dd`.
pub fn clock(seconds: u64) -> String {
    let (hours, minutes, seconds) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
    if hours > 0 { format!("{hours}:{minutes:02}:{seconds:02}") } else { format!("{minutes}:{seconds:02}") }
}

/// Membaca panjang video seperti ditulis YouTube: `23.57`, `3:06:18`.
pub fn parse_clock(text: &str) -> Option<u32> {
    let parts: Vec<&str> = text.trim().split(['.', ':']).collect();
    if parts.len() < 2 || parts.len() > 3 {
        return None;
    }
    parts.iter().try_fold(0u32, |total, part| {
        let number: u32 = part.parse().ok()?;
        total.checked_mul(60)?.checked_add(number)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clocks() {
        assert_eq!(clock(0), "0:00");
        assert_eq!(clock(1437), "23:57");
        assert_eq!(clock(11_178), "3:06:18");
        assert_eq!(parse_clock("23.57"), Some(1437), "bahasa Indonesia memakai titik");
        assert_eq!(parse_clock("3:06:18"), Some(11_178));
        assert_eq!(parse_clock("LIVE"), None);
        assert_eq!(parse_clock("100 lagu"), None);
        assert_eq!(parse_clock("12"), None);
    }

    #[test]
    fn video_ids() {
        assert!(is_video_id("aqz-KE-bpKQ"));
        assert!(!is_video_id("bukan id"));
        assert!(!is_video_id("aqz-KE-bpKQx"));
    }

    #[test]
    fn thumbnails_are_as_small_as_they_can_be() {
        let file = |pixels: f32| thumbnail("aqz-KE-bpKQ", pixels).rsplit('/').next().map(str::to_owned).unwrap();
        assert_eq!(
            [file(168.0), file(350.0), file(600.0), file(1280.0)],
            ["mqdefault.jpg", "hqdefault.jpg", "sddefault.jpg", "hq720.jpg"]
        );
    }

    #[test]
    fn facts_skip_what_is_missing() {
        let mut video = Video { views: Some("24 jt x ditonton".to_owned()), ..Video::default() };
        assert_eq!(video.facts(), "24 jt x ditonton");
        video.published = Some("9 tahun lalu".to_owned());
        assert_eq!(video.facts(), "24 jt x ditonton · 9 tahun lalu");
        video.published = Some(format!("@{}", time::now() - 2 * 86_400 - 60));
        assert_eq!(video.facts(), "24 jt x ditonton · 2 hari lalu");
    }

    #[test]
    fn long_view_counts_are_shortened() {
        for (views, short) in [
            ("23.715.040 x ditonton", "23 jt x ditonton"),
            ("1.234 x ditonton", "1,2 rb x ditonton"),
            ("812 x ditonton", "812 x ditonton"),
            ("24 jt x ditonton", "24 jt x ditonton"),
            ("1,5 rb sedang menonton", "1,5 rb sedang menonton"),
            ("Tidak ada penonton", "Tidak ada penonton"),
        ] {
            assert_eq!(short_views(views), short);
        }
    }
}
