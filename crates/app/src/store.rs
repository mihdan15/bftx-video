//! Simpanan di komputer pengguna: pengaturan, koleksi, dan akun Google.
//!
//! Pengaturan dan koleksi berupa berkas JSON di folder data. Akunnya di berkas
//! ketiga yang dienkripsi untuk pengguna Windows ini, dan hanya ada selama
//! masuk. Semuanya ditulis lewat berkas sementara lalu diganti namanya, supaya
//! berkas lama tidak rusak kalau penulisan terputus. Folder datanya:
//!
//! - isi variabel lingkungan `BFTX_VIDEO_DATA`, kalau diisi;
//! - folder `data` di sebelah program, kalau di sana ada berkas `portabel.txt`;
//! - selain itu `%APPDATA%\BFTX Video`.
//!
//! Berkas yang tidak terbaca tidak ditimpa diam-diam: namanya diganti dengan
//! akhiran `.rusak`, lalu aplikasi mulai dari kosong.

use std::fs;
use std::path::{Path, PathBuf};

use bftx_video_core::model::{Account, Channel, Playlist, Video};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use crate::captions::CaptionLook;
use crate::vault;

/// Nama folder data di `%APPDATA%`.
const FOLDER: &str = "BFTX Video";
const SETTINGS: &str = "pengaturan.json";
const LIBRARY: &str = "koleksi.json";
const ACCOUNT: &str = "akun.bin";
/// Penanda mode portabel di sebelah program.
const PORTABLE_MARK: &str = "portabel.txt";
/// Video yang diingat di riwayat tontonan.
const HISTORY_KEPT: usize = 400;
/// Pencarian yang diingat.
const SEARCHES_KEPT: usize = 12;
/// Video terakhir yang video terkaitnya diingat untuk beranda, dan jumlah
/// video terkait yang diingat dari tiap video.
const PICKS_KEPT: usize = 4;
const PICKS_EACH: usize = 12;
/// Unggahan terbaru dari kanal langganan yang diingat antar sesi.
const LATEST_KEPT: usize = 60;
/// Sisa video yang lebih pendek dari ini dianggap sudah selesai ditonton,
/// dalam detik.
const CREDITS: u32 = 15;

/// Pengaturan yang diingat antar sesi.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// Volume, 0 sampai 1.
    pub volume: f32,
    pub muted: bool,
    /// Ukuran jendela terakhir saat tidak dibesarkan, dalam titik.
    pub window: Option<[f32; 2]>,
    /// Jendela terakhir ditutup dalam keadaan dibesarkan.
    pub maximized: bool,
    /// Kualitas yang dikunci, misalnya 720. Kosong berarti otomatis.
    pub quality: Option<u32>,
    /// Setelah video selesai, video berikutnya diputar.
    pub autoplay: bool,
    /// Subtitle ditampilkan kalau videonya punya.
    pub captions: bool,
    /// Bahasa subtitle yang terakhir dipilih, misalnya `id`.
    pub caption_language: Option<String>,
    pub caption_look: CaptionLook,
    /// Suara yang terakhir dipilih, berupa tandanya di YouTube (`id.10`) atau
    /// kode bahasa saja. Kosong berarti suara asli tiap video.
    pub sound: Option<String>,
    /// Kecepatan putar, 1 berarti biasa.
    pub rate: f64,
    /// Video selebar jendela di halaman tonton.
    pub wide: bool,
    /// Letak video kecil di lembar isi: dari kiri ke kanan dan dari atas ke
    /// bawah, masing-masing 0 sampai 1.
    pub mini: [f32; 2],
    /// Video yang ditonton dicatat di riwayat.
    pub keep_history: bool,
    /// Kecepatan unduh yang terakhir terukur, dalam bit per detik. Dipakai
    /// untuk memilih kualitas pertama.
    pub speed: u64,
    /// Pintasan di menu Start, yang membuat Windows mengenali nama aplikasi
    /// ini. Kosong berarti pilihan bawaan: ada, kecuali dalam mode portabel.
    pub start_menu: Option<bool>,
    /// Versi baru aplikasi dicari sekali sehari.
    pub check_updates: bool,
    /// Kapan versi baru terakhir dicari, dalam detik sejak 1970, dan nomor
    /// versi yang ditemukan.
    pub update_checked: u64,
    pub update_found: Option<String>,
}

impl Default for Settings {
    fn default() -> Settings {
        Settings {
            volume: 0.8,
            muted: false,
            window: None,
            maximized: false,
            quality: None,
            autoplay: true,
            captions: false,
            caption_language: None,
            caption_look: CaptionLook::default(),
            sound: None,
            rate: 1.0,
            wide: false,
            mini: [1.0, 1.0],
            keep_history: true,
            speed: 0,
            start_menu: None,
            check_updates: true,
            update_checked: 0,
            update_found: None,
        }
    }
}

/// Satu video di riwayat tontonan.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Watched {
    pub video: Video,
    /// Kapan terakhir ditonton, dalam detik sejak 1970.
    pub at: u64,
    /// Sampai detik berapa, dan panjang videonya. Nol untuk siaran langsung.
    pub position: u32,
    pub length: u32,
}

impl Watched {
    /// Bagian yang sudah ditonton, 0 sampai 1.
    pub fn share(&self) -> f32 {
        if self.length == 0 { 0.0 } else { (self.position as f32 / self.length as f32).clamp(0.0, 1.0) }
    }

    /// Ditinggalkan di tengah jalan, jadi masih bisa dilanjutkan.
    pub fn is_unfinished(&self) -> bool {
        self.position >= 10 && self.position + CREDITS < self.length && self.share() < 0.97
    }
}

/// Video terkait dari satu video yang pernah ditonton.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Picks {
    pub from: String,
    pub videos: Vec<Video>,
}

/// Daftar yang disusun pengguna dengan tombol-tombol di aplikasi. Ada dua:
/// yang disimpan di komputer ini, dan milik akun Google selama masuk. Semuanya
/// urut dari yang terbaru.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Lists {
    pub later: Vec<Video>,
    pub liked: Vec<Video>,
    /// Kanal langganan.
    pub channels: Vec<Channel>,
    /// Playlist yang disimpan.
    pub playlists: Vec<Playlist>,
    /// Unggahan terbaru kanal langganan, supaya langsung tampil saat aplikasi
    /// dibuka, dan kapan terakhir diperiksa.
    pub latest: Vec<Video>,
    pub latest_at: u64,
}

/// Koleksi yang disimpan di komputer ini.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Library {
    /// Video yang pernah ditonton, tanpa kembar, urut dari yang terbaru.
    pub history: Vec<Watched>,
    /// Isinya ditulis sejajar dengan riwayat, tanpa kelompok sendiri.
    #[serde(flatten)]
    pub lists: Lists,
    /// Bahan untuk rak anjuran di beranda.
    pub picks: Vec<Picks>,
    /// Kata yang terakhir dicari.
    pub searches: Vec<String>,
}

/// Memasukkan `item` di urutan teratas, atau mengeluarkannya. Yang sudah ada
/// di daftar tetap di tempatnya.
fn put<T: Clone>(list: &mut Vec<T>, item: &T, on: bool, same: impl Fn(&T) -> bool) {
    if !on {
        list.retain(|kept| !same(kept));
    } else if !list.iter().any(same) {
        list.insert(0, item.clone());
    }
}

impl Lists {
    pub fn is_later(&self, id: &str) -> bool {
        self.later.iter().any(|video| video.id == id)
    }

    pub fn set_later(&mut self, video: &Video, on: bool) {
        put(&mut self.later, video, on, |kept| kept.id == video.id);
    }

    pub fn is_liked(&self, id: &str) -> bool {
        self.liked.iter().any(|video| video.id == id)
    }

    pub fn set_liked(&mut self, video: &Video, on: bool) {
        put(&mut self.liked, video, on, |kept| kept.id == video.id);
    }

    pub fn is_following(&self, channel: &str) -> bool {
        self.channels.iter().any(|kept| kept.id == channel)
    }

    /// Berlangganan kanal, atau berhenti. Unggahan kanal yang tidak
    /// dilanggani lagi ikut hilang dari daftar terbaru.
    pub fn set_following(&mut self, channel: &Channel, on: bool) {
        put(&mut self.channels, channel, on, |kept| kept.id == channel.id);
        if !on {
            self.latest.retain(|video| video.owner.id.as_deref() != Some(channel.id.as_str()));
        }
    }

    pub fn is_saved(&self, playlist: &str) -> bool {
        self.playlists.iter().any(|kept| kept.id == playlist)
    }

    pub fn set_saved(&mut self, playlist: &Playlist, on: bool) {
        put(&mut self.playlists, playlist, on, |kept| kept.id == playlist.id);
    }

    /// Mengganti daftar unggahan terbaru, diurutkan dari yang paling baru.
    /// Foto kanalnya diisi dari daftar langganan.
    pub fn set_latest(&mut self, mut videos: Vec<Video>, at: u64) {
        let uploaded = |video: &Video| {
            video.published.as_deref().and_then(|date| date.strip_prefix('@')?.parse::<u64>().ok()).unwrap_or(0)
        };
        // Urutan yang tidak bertanggal pasti dibiarkan seperti datangnya.
        videos.sort_by_key(|video| std::cmp::Reverse(uploaded(video)));
        videos.truncate(LATEST_KEPT);
        for video in &mut videos {
            let channel = self.channels.iter().find(|channel| video.owner.id.as_deref() == Some(channel.id.as_str()));
            if let Some(channel) = channel {
                video.owner = channel.as_owner();
            }
        }
        self.latest = videos;
        self.latest_at = at;
    }
}

impl Library {
    fn entry(&self, id: &str) -> Option<&Watched> {
        self.history.iter().find(|watched| watched.video.id == id)
    }

    /// Bagian video yang sudah ditonton, kalau pernah ditonton.
    pub fn share(&self, id: &str) -> Option<f32> {
        self.entry(id).map(|watched| if watched.is_unfinished() { watched.share() } else { 1.0 })
    }

    /// Detik untuk melanjutkan video yang belum selesai.
    pub fn resume(&self, id: &str) -> Option<u32> {
        self.entry(id).filter(|watched| watched.is_unfinished()).map(|watched| watched.position)
    }

    /// Mencatat sampai mana video ditonton. Videonya pindah ke urutan
    /// teratas riwayat.
    pub fn watched(&mut self, video: &Video, position: u32, length: u32, at: u64) {
        let entry = Watched { video: video.clone(), at, position, length };
        match self.history.first_mut() {
            Some(first) if first.video.id == video.id => *first = entry,
            _ => {
                self.history.retain(|kept| kept.video.id != video.id);
                self.history.insert(0, entry);
                self.history.truncate(HISTORY_KEPT);
            }
        }
    }

    pub fn forget(&mut self, id: &str) {
        self.history.retain(|kept| kept.video.id != id);
        self.picks.retain(|picks| picks.from != id);
    }

    pub fn clear_history(&mut self) {
        self.history.clear();
        self.picks.clear();
    }

    /// Mengingat video terkait dari video yang ditonton, untuk anjuran di
    /// beranda.
    pub fn remember_related(&mut self, from: &str, related: &[Video]) {
        let videos: Vec<Video> = related.iter().filter(|video| !video.short).take(PICKS_EACH).cloned().collect();
        self.picks.retain(|picks| picks.from != from);
        if !videos.is_empty() {
            self.picks.insert(0, Picks { from: from.to_owned(), videos });
            self.picks.truncate(PICKS_KEPT);
        }
    }

    /// Anjuran dari video-video yang terakhir ditonton, bergantian asalnya,
    /// tanpa yang sudah ditonton.
    pub fn suggested(&self, most: usize) -> Vec<Video> {
        let mut chosen: Vec<Video> = Vec::new();
        for place in 0..PICKS_EACH {
            for picks in &self.picks {
                let Some(video) = picks.videos.get(place) else { continue };
                if self.entry(&video.id).is_none() && !chosen.iter().any(|kept| kept.id == video.id) {
                    chosen.push(video.clone());
                }
                if chosen.len() == most {
                    return chosen;
                }
            }
        }
        chosen
    }

    /// Video yang ditinggalkan di tengah jalan.
    pub fn unfinished(&self) -> impl Iterator<Item = &Watched> {
        self.history.iter().filter(|watched| watched.is_unfinished())
    }

    pub fn searched(&mut self, query: &str) {
        self.searches.retain(|kept| !kept.eq_ignore_ascii_case(query));
        self.searches.insert(0, query.to_owned());
        self.searches.truncate(SEARCHES_KEPT);
    }
}

/// Akun Google yang tersimpan di komputer ini.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavedAccount {
    /// Kuki sesi untuk www.youtube.com.
    pub cookies: Vec<(String, String)>,
    /// Nama, foto, dan daftar akun saat terakhir dimuat, untuk ditampilkan
    /// sebelum YouTube sempat ditanya lagi.
    pub account: Account,
    #[serde(default)]
    pub lists: Lists,
}

impl std::fmt::Debug for SavedAccount {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "SavedAccount({} kuki, {:?})", self.cookies.len(), self.account.name)
    }
}

/// Tempat pengaturan dan koleksi disimpan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Store {
    /// Kosong kalau tidak ada folder yang bisa dipakai. Tidak ada yang
    /// disimpan dalam keadaan itu.
    folder: Option<PathBuf>,
    /// Folder datanya di sebelah program karena ada `portabel.txt`.
    portable: bool,
}

impl Store {
    /// Folder data menurut aturan di atas berkas ini.
    pub fn locate() -> Store {
        if let Some(folder) = std::env::var_os("BFTX_VIDEO_DATA").filter(|folder| !folder.is_empty()) {
            return Store::at(PathBuf::from(folder));
        }
        let beside = std::env::current_exe().ok().and_then(|program| program.parent().map(Path::to_path_buf));
        if let Some(beside) = beside.filter(|folder| folder.join(PORTABLE_MARK).is_file()) {
            return Store { folder: Some(beside.join("data")), portable: true };
        }
        Store {
            folder: std::env::var_os("APPDATA").map(|appdata| PathBuf::from(appdata).join(FOLDER)),
            portable: false,
        }
    }

    pub fn at(folder: PathBuf) -> Store {
        Store { folder: Some(folder), portable: false }
    }

    /// Simpanan yang tidak menyimpan apa-apa.
    pub fn nowhere() -> Store {
        Store { folder: None, portable: false }
    }

    /// Pintasan menu Start dipakai: menurut pengaturan, atau bawaannya ada
    /// kecuali dalam mode portabel.
    pub fn wants_start_menu(&self, settings: &Settings) -> bool {
        settings.start_menu.unwrap_or(!self.portable)
    }

    pub fn folder(&self) -> Option<&Path> {
        self.folder.as_deref()
    }

    pub fn load_settings(&self) -> Settings {
        self.load(SETTINGS)
    }

    pub fn load_library(&self) -> Library {
        self.load(LIBRARY)
    }

    pub fn save_settings(&self, settings: &Settings) -> Result<(), String> {
        self.save(SETTINGS, settings)
    }

    pub fn save_library(&self, library: &Library) -> Result<(), String> {
        self.save(LIBRARY, library)
    }

    /// Akun yang tersimpan. Kosong kalau belum masuk, atau kalau berkasnya
    /// tidak bisa dibuka, misalnya karena disalin dari komputer lain.
    pub fn load_account(&self) -> Option<SavedAccount> {
        let folder = self.folder.as_ref()?;
        let plain = vault::unprotect(&fs::read(folder.join(ACCOUNT)).ok()?).ok()?;
        serde_json::from_slice(&plain).ok()
    }

    /// Menyimpan akun, terenkripsi.
    pub fn save_account(&self, saved: &SavedAccount) -> Result<(), String> {
        let Some(folder) = &self.folder else { return Ok(()) };
        let plain = serde_json::to_vec(saved).map_err(|err| err.to_string())?;
        write(folder, ACCOUNT, &vault::protect(&plain)?)
    }

    /// Menghapus akun yang tersimpan.
    pub fn clear_account(&self) {
        if let Some(folder) = &self.folder {
            let _ = fs::remove_file(folder.join(ACCOUNT));
            let _ = fs::remove_file(folder.join(format!("{ACCOUNT}.tmp")));
        }
    }

    fn load<T: DeserializeOwned + Default>(&self, name: &str) -> T {
        let Some(folder) = &self.folder else { return T::default() };
        let path = folder.join(name);
        let Ok(bytes) = fs::read(&path) else { return T::default() };
        match serde_json::from_slice(&bytes) {
            Ok(value) => value,
            Err(_) => {
                // Disisihkan supaya tidak tertimpa berkas kosong.
                let _ = fs::rename(&path, folder.join(format!("{name}.rusak")));
                T::default()
            }
        }
    }

    fn save<T: Serialize>(&self, name: &str, value: &T) -> Result<(), String> {
        let Some(folder) = &self.folder else { return Ok(()) };
        write(folder, name, &serde_json::to_vec(value).map_err(|err| err.to_string())?)
    }
}

/// Menulis berkas `name` di `folder` lewat berkas sementara.
fn write(folder: &Path, name: &str, bytes: &[u8]) -> Result<(), String> {
    fs::create_dir_all(folder).map_err(|err| format!("{}: {err}", folder.display()))?;
    let path = folder.join(name);
    let temporary = folder.join(format!("{name}.tmp"));
    fs::write(&temporary, bytes).map_err(|err| format!("{}: {err}", temporary.display()))?;
    fs::rename(&temporary, &path).map_err(|err| format!("{}: {err}", path.display()))
}

#[cfg(test)]
mod tests {
    use bftx_video_core::model::Owner;

    use super::*;

    fn video(id: &str) -> Video {
        Video {
            id: id.to_owned(),
            title: format!("Video {id}"),
            owner: Owner { name: "Kanal".to_owned(), id: Some("UCa".to_owned()), avatar: None },
            seconds: Some(600),
            ..Video::default()
        }
    }

    fn channel(id: &str) -> Channel {
        Channel {
            id: id.to_owned(),
            name: format!("Kanal {id}"),
            avatar: Some("foto".to_owned()),
            ..Channel::default()
        }
    }

    /// Folder kosong baru di folder sementara sistem.
    fn scratch(name: &str) -> PathBuf {
        let folder = std::env::temp_dir().join(format!("bftx-video-uji-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        folder
    }

    fn ids(videos: &[Video]) -> Vec<&str> {
        videos.iter().map(|video| video.id.as_str()).collect()
    }

    #[test]
    fn history_remembers_where_each_video_stopped() {
        let mut library = Library::default();
        library.watched(&video("a"), 30, 600, 1);
        library.watched(&video("b"), 590, 600, 2);
        library.watched(&video("a"), 300, 600, 3);
        let order: Vec<&str> = library.history.iter().map(|watched| watched.video.id.as_str()).collect();
        assert_eq!(order, ["a", "b"], "yang ditonton lagi pindah ke atas, tanpa kembar");
        assert_eq!(library.share("a"), Some(0.5));
        assert_eq!(library.resume("a"), Some(300));
        assert_eq!(
            (library.share("b"), library.resume("b")),
            (Some(1.0), None),
            "tinggal sepuluh detik berarti selesai"
        );
        assert_eq!((library.share("c"), library.resume("c")), (None, None));
        assert_eq!(library.unfinished().count(), 1);

        // Baru dibuka sebentar, dan siaran langsung: tidak ada yang bisa
        // dilanjutkan.
        library.watched(&video("d"), 4, 600, 4);
        library.watched(&video("e"), 0, 0, 5);
        assert_eq!((library.resume("d"), library.resume("e")), (None, None));

        library.forget("a");
        assert_eq!(library.share("a"), None);
        for number in 0..HISTORY_KEPT + 5 {
            library.watched(&video(&number.to_string()), 1, 2, 6);
        }
        assert_eq!(library.history.len(), HISTORY_KEPT);
        library.clear_history();
        assert!(library.history.is_empty());
    }

    #[test]
    fn suggestions_take_turns_and_skip_what_was_watched() {
        let mut library = Library::default();
        let mut short = video("pendek");
        short.short = true;
        library.remember_related("x", &[video("x1"), short, video("x2"), video("sama")]);
        library.remember_related("y", &[video("y1"), video("sama"), video("y2")]);
        assert_eq!(ids(&library.suggested(9)), ["y1", "x1", "sama", "x2", "y2"]);
        assert_eq!(ids(&library.suggested(2)), ["y1", "x1"]);
        library.watched(&video("x1"), 1, 600, 1);
        assert_eq!(ids(&library.suggested(9)), ["y1", "sama", "x2", "y2"]);
        for number in 0..PICKS_KEPT + 2 {
            library.remember_related(&number.to_string(), &[video("z")]);
        }
        assert_eq!(library.picks.len(), PICKS_KEPT);
    }

    #[test]
    fn subscriptions_and_their_latest_videos() {
        let mut lists = Lists::default();
        lists.set_following(&channel("UCa"), true);
        lists.set_following(&channel("UCb"), true);
        assert!(lists.is_following("UCa"));
        let upload = |id: &str, owner: &str, at: u64| {
            let mut video = video(id);
            video.owner.id = Some(owner.to_owned());
            video.published = Some(format!("@{at}"));
            video
        };
        lists.set_latest(vec![upload("lama", "UCa", 10), upload("baru", "UCb", 30), upload("tengah", "UCa", 20)], 99);
        assert_eq!(ids(&lists.latest), ["baru", "tengah", "lama"]);
        assert_eq!(lists.latest[0].owner.avatar.as_deref(), Some("foto"), "fotonya dari daftar langganan");
        lists.set_following(&channel("UCa"), false);
        assert_eq!(ids(&lists.latest), ["baru"], "unggahan kanal yang dilepas ikut hilang");

        // Halaman langganan akun menulis umurnya, bukan tanggalnya, dan sudah
        // urut.
        let aged = |id: &str| Video { published: Some("2 hari lalu".to_owned()), ..video(id) };
        lists.set_latest(vec![aged("c"), aged("a"), aged("b")], 100);
        assert_eq!(ids(&lists.latest), ["c", "a", "b"]);
    }

    #[test]
    fn lists_and_searches() {
        let mut lists = Lists::default();
        for id in ["a", "b", "a"] {
            lists.set_later(&video(id), true);
        }
        assert_eq!(ids(&lists.later), ["b", "a"], "yang sudah ada tidak pindah tempat");
        lists.set_later(&video("a"), false);
        lists.set_later(&video("a"), false);
        assert!(!lists.is_later("a") && lists.is_later("b"));
        lists.set_liked(&video("a"), true);
        assert!(lists.is_liked("a"));
        let playlist = Playlist { id: "PLx".to_owned(), ..Playlist::default() };
        lists.set_saved(&playlist, true);
        assert!(lists.is_saved("PLx"));
        lists.set_saved(&playlist, false);
        assert!(!lists.is_saved("PLx"));

        let mut library = Library::default();
        for query in ["satu", "dua", "SATU"] {
            library.searched(query);
        }
        assert_eq!(library.searches, ["SATU", "dua"]);
    }

    #[test]
    fn saves_and_loads_from_a_folder() {
        let folder = scratch("simpan");
        let store = Store::at(folder.clone());
        // Belum ada berkas: nilai bawaan.
        assert_eq!(store.load_settings(), Settings::default());
        assert_eq!(store.load_library(), Library::default());

        let settings = Settings {
            volume: 0.25,
            quality: Some(720),
            rate: 1.5,
            wide: true,
            mini: [0.0, 0.25],
            ..Settings::default()
        };
        let mut library = Library::default();
        library.watched(&video("a"), 30, 600, 1);
        library.lists.set_later(&video("b"), true);
        library.lists.set_following(&channel("UCa"), true);
        library.searched("kucing");
        store.save_settings(&settings).unwrap();
        store.save_library(&library).unwrap();
        assert_eq!(store.load_settings(), settings);
        assert_eq!(store.load_library(), library);
        assert!(!folder.join("koleksi.json.tmp").exists(), "berkas sementara sudah diganti namanya");

        // Isian yang hilang memakai nilai bawaan, isian yang tidak dikenal dilewati.
        fs::write(folder.join(SETTINGS), r#"{"volume": 0.4, "tema": "gelap"}"#).unwrap();
        assert_eq!(store.load_settings(), Settings { volume: 0.4, ..Settings::default() });

        // Berkas rusak disisihkan, tidak ditimpa.
        fs::write(folder.join(LIBRARY), "{ bukan json").unwrap();
        assert_eq!(store.load_library(), Library::default());
        assert!(folder.join("koleksi.json.rusak").exists());
        assert!(!folder.join(LIBRARY).exists());

        let _ = fs::remove_dir_all(&folder);
    }

    /// Berkas dari versi 0.1.0, sebelum daftarnya dikelompokkan.
    #[test]
    fn collections_from_older_versions_still_open() {
        let old = r#"{
            "history": [{ "video": { "id": "a", "title": "Video a" }, "at": 5, "position": 30, "length": 600 }],
            "later": [{ "id": "b", "title": "Video b" }],
            "liked": [],
            "channels": [{ "id": "UCa", "name": "Kanal" }],
            "playlists": [],
            "picks": [],
            "latest": [{ "id": "c", "title": "Video c" }],
            "latest_at": 1766380000,
            "searches": ["kucing"]
        }"#;
        let library: Library = serde_json::from_str(old).unwrap();
        assert_eq!((library.history.len(), library.searches.len()), (1, 1));
        assert_eq!((ids(&library.lists.later), ids(&library.lists.latest)), (vec!["b"], vec!["c"]));
        assert_eq!((library.lists.channels.len(), library.lists.latest_at), (1, 1_766_380_000));
        // Ditulis lagi dengan bentuk yang sama, jadi versi lama pun masih bisa
        // membacanya.
        let written = serde_json::to_value(&library).unwrap();
        assert_eq!(written["later"][0]["id"], "b");
        assert!(written.get("lists").is_none());
    }

    #[test]
    fn the_account_is_kept_encrypted() {
        let folder = scratch("akun");
        let store = Store::at(folder.clone());
        assert_eq!(store.load_account(), None);

        let mut lists = Lists::default();
        lists.set_later(&video("a"), true);
        let saved = SavedAccount {
            cookies: vec![("SAPISID".to_owned(), "nilai-rekaan-rahasia".to_owned())],
            account: Account { name: "Sari Contoh".to_owned(), handle: None, photo: None },
            lists,
        };
        store.save_account(&saved).unwrap();
        let on_disk = fs::read(folder.join(ACCOUNT)).unwrap();
        for secret in ["nilai-rekaan-rahasia", "Sari Contoh", "Video a"] {
            let found = on_disk.windows(secret.len()).any(|window| window == secret.as_bytes());
            assert!(!found, "{secret} tersimpan apa adanya");
        }
        assert_eq!(store.load_account(), Some(saved.clone()));
        assert!(!format!("{saved:?}").contains("nilai-rekaan"), "isi kuki tidak ikut tertulis di log");

        // Berkas yang tidak bisa dibuka dianggap belum masuk.
        fs::write(folder.join(ACCOUNT), b"bukan data DPAPI").unwrap();
        assert_eq!(store.load_account(), None);

        store.save_account(&saved).unwrap();
        fs::write(folder.join("akun.bin.tmp"), b"sisa").unwrap();
        store.clear_account();
        assert_eq!(fs::read_dir(&folder).unwrap().count(), 0, "tidak ada yang tertinggal setelah keluar");

        Store::nowhere().save_account(&saved).unwrap();
        assert_eq!(Store::nowhere().load_account(), None);
        let _ = fs::remove_dir_all(&folder);
    }

    #[test]
    fn start_menu_follows_the_mode_unless_chosen() {
        let normal = Store::at(PathBuf::from("data"));
        let portable = Store { folder: Some(PathBuf::from("data")), portable: true };
        let unset = Settings::default();
        assert!(normal.wants_start_menu(&unset), "bawaannya ada");
        assert!(!portable.wants_start_menu(&unset), "mode portabel tidak meninggalkan jejak");
        assert!(portable.wants_start_menu(&Settings { start_menu: Some(true), ..Settings::default() }));
        assert!(!normal.wants_start_menu(&Settings { start_menu: Some(false), ..Settings::default() }));
    }

    #[test]
    fn nowhere_keeps_nothing() {
        let store = Store::nowhere();
        store.save_settings(&Settings { volume: 0.1, ..Settings::default() }).unwrap();
        assert_eq!(store.load_settings(), Settings::default());
        assert_eq!(store.folder(), None);
    }
}
