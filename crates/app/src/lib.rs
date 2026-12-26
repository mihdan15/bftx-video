//! Jendela aplikasi BFTX Video.
//!
//! [`view`] menggambar jendela dari keadaan yang diberikan. [`App`]
//! menyambungkannya ke mesin: beranda, pencarian, dan keterangan video dimuat
//! di utas sendiri, gambar dimuat oleh [`images`], dan videonya diputar oleh
//! [`player`].
//!
//! Pekerjaan yang tidak menggambar, seperti mencatat riwayat, kontrol media
//! Windows, dan beralih ke video berikutnya, dijalankan di
//! [`window::Program::logic`].

// Pemutarnya bagian dari Windows, jadi seluruh jendelanya hanya ada di sana.
#![cfg(windows)]

pub mod account;
pub mod captions;
pub mod clicks;
mod gerak;
pub mod gpu;
pub mod identity;
pub mod images;
pub mod login;
pub mod logo;
pub mod media;
mod pages;
mod paint;
mod parts;
pub mod player;
pub mod queue;
pub mod reel;
pub mod rescue;
pub mod settings;
mod shorts;
pub mod sleep;
pub mod store;
mod system;
pub mod theme;
pub mod toast;
mod vault;
pub mod view;
pub mod watch;
mod widgets;
pub mod window;

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::Path;
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;
use std::time::{Duration, Instant};

use bftx_video_core::account::Session;
use bftx_video_core::hls::{Variant, choose_sound};
use bftx_video_core::model::{
    Account, Channel, ChannelFeed, ChannelPage, ChannelTab, Comments, Details, Feed, Filter, Item, LATER, LIKED, More,
    PlaylistPage, SearchPage, Shelf, Topic, Video, credit, short_views,
};
use bftx_video_core::uploads::{Checked, Memory};
use bftx_video_core::youtube::{CaptionTrack, Client, Cue, Link, parse_link};
use bftx_video_core::{Engine, Error, Playable, time, update};

use crate::account::{AccountState, Mark, Personal, Portion, Pressed, Section};
use crate::gpu::Canvas;
use crate::images::{Fetcher, Images};
use crate::login::SignIn;
use crate::media::{Command, MediaControls, Now};
use crate::player::{Pace, Player, Screen, Snapshot, Source, Stash, State, Strain};
use crate::queue::Queue;
use crate::reel::{Answer, Question, Reel};
use crate::sleep::{Choice, Timer};
use crate::store::{Library, Lists, News, SavedAccount, Settings, Store};
use crate::toast::{Notice, Toasts};
use crate::view::{
    Action, ChannelView, Content, Failure, Home, Load, PlaylistView, Replies, Route, Search, TabView, UpdateState,
    ViewState, Watching, WindowAction,
};

/// Nama aplikasi, dipakai untuk judul jendela.
pub const NAME: &str = "BFTX Video";

/// Ukuran jendela saat pertama kali dibuka, dan yang paling kecil.
const WINDOW: [f32; 2] = [1240.0, 800.0];
const SMALLEST: [f32; 2] = [900.0, 600.0];

/// Pengaturan jendela dengan ukuran jendela terakhir yang diingat `store`.
pub fn options_for(store: &Store) -> window::Options {
    let settings = store.load_settings();
    let size = settings.window.map_or(WINDOW, |[width, height]| [width.max(SMALLEST[0]), height.max(SMALLEST[1])]);
    let viewport = egui::ViewportBuilder::default()
        .with_title(NAME)
        .with_inner_size(size)
        .with_maximized(settings.maximized)
        .with_min_inner_size(SMALLEST)
        // Bilah judul Windows diganti bilah atas aplikasi sendiri.
        .with_decorations(false);
    window::Options { viewport, icon: logo::icon }
}

/// Membuka jendela dan menjalankan aplikasi sampai jendelanya ditutup.
///
/// Sebelum jendelanya dibuat, aplikasi ini memakai pengenal `BFTX.Video` dan
/// memastikan pintasannya ada di menu Start, kalau pintasan itu dipakai. Dari
/// situ Windows membaca namanya untuk kontrol media.
pub fn run() -> Result<(), window::Error> {
    login::clean_leftovers();
    let store = Store::locate();
    if store.wants_start_menu(&store.load_settings()) {
        identity::prepare();
    }
    let options = options_for(&store);
    window::run(options, move |ctx, frame| Box::new(App::with_store(ctx, store, Some(frame.canvas()))))
}

/// Halaman kanal dan playlist yang disimpan, supaya kembali ke sana tidak
/// memuat ulang.
const PAGES_KEPT: usize = 24;
/// Panjang riwayat untuk tombol kembali.
const HISTORY_KEPT: usize = 60;
/// Deretan Shorts yang diingat, supaya kembali ke sana melanjutkan Shorts yang
/// sama.
const REELS_KEPT: usize = 12;
/// Shorts yang ditinggalkan sebelum selama ini tidak ditanyakan keterangannya.
const SKIM: Duration = Duration::from_millis(300);
/// Pemberitahuan saat timer tidur menghentikan videonya.
const SLEPT: &str = "Timer tidur selesai";
/// Suaranya senyap selama ini setelah timer tidur menjeda videonya, karena
/// Windows baru berhenti berbunyi sesaat sesudahnya.
const HUSH: Duration = Duration::from_millis(500);
/// Shorts yang baru ditinggalkan dilepas setelah selama ini, begitu halamannya
/// selesai bergeser.
const SLID: Duration = Duration::from_millis(400);
/// Pengaturan yang berubah disimpan setelah tidak berubah selama ini.
const SETTINGS_SETTLE: Duration = Duration::from_secs(2);
/// Saran diminta setelah ketikan berhenti selama ini.
const SUGGEST_SETTLE: Duration = Duration::from_millis(150);
/// Posisi video dicatat tiap sekian lama, dan ditulis ke berkas lebih jarang.
const RECORD_EVERY: Duration = Duration::from_secs(5);
const WRITE_EVERY: Duration = Duration::from_secs(30);
/// Beranda dan topik dimuat ulang kalau sudah lebih lama dari ini.
const TOPICS_AGE: Duration = Duration::from_secs(40 * 60);
/// Versi baru aplikasi dicari tiap sekian lama, dan lebih cepat kalau tadi
/// gagal.
const UPDATE_EVERY: Duration = Duration::from_secs(24 * 60 * 60);
const UPDATE_RETRY: Duration = Duration::from_secs(60 * 60);
/// Unggahan langganan diperiksa lagi kalau sudah lebih lama dari ini.
const LATEST_AGE: Duration = Duration::from_secs(15 * 60);
/// Kanal yang loncengnya menyala diperiksa tiap sekian lama, dan lebih cepat
/// kalau tadi tidak ada yang menjawab.
const NEWS_EVERY: Duration = Duration::from_secs(30 * 60);
const NEWS_RETRY: Duration = Duration::from_secs(5 * 60);
/// Jeda sebelum kanal yang belum pernah dibaca diperiksa, setelah pemeriksaan
/// yang lain.
const NEWS_PAUSE: Duration = Duration::from_secs(10);
/// Kanal akun yang ditanya dalam satu pemeriksaan. Yang lain menunggu giliran.
const NEWS_MOST: usize = 120;
/// Bagian Koleksi milik akun dimuat ulang saat halamannya dibuka, kalau sudah
/// lebih lama dari ini. Isinya bisa berubah dari ponsel.
const COLLECTION_AGE: Duration = Duration::from_secs(60);
/// Bagian akun yang dipakai di luar halamannya sendiri: di sisi kiri, di
/// beranda, dan untuk menandai tombol.
const BASICS: [Section; 5] =
    [Section::Identity, Section::Latest, Section::Channels, Section::Later, Section::Playlists];
/// Bagian akun di halaman Koleksi.
const COLLECTION: [Section; 4] = [Section::History, Section::Later, Section::Liked, Section::Playlists];
/// Hitungan mundur sebelum video berikutnya diputar.
const COUNTDOWN: Duration = Duration::from_secs(6);
/// Video yang menunggu unduhan selama ini tanpa maju dianggap terputus.
const STALLED: Duration = Duration::from_secs(25);
/// Video yang terputus disambung sendiri paling banyak sekian kali.
const RETRIES: u32 = 2;
/// Batas kualitas karena komputernya pernah kewalahan berlaku selama ini,
/// dalam detik. Sesudah itu dicoba lagi.
const LIMIT_AGE: u64 = 24 * 60 * 60;
/// Batas pertama untuk komputer yang jendelanya digambar prosesor (480p), dan
/// untuk yang kartu grafisnya belum mengenal DirectX 11 (720p 30 gambar per
/// detik).
const LIMIT_SLOW: u64 = 854 * 480 * 30;
const LIMIT_OLD: u64 = 1280 * 720 * 30;
/// Jeda permintaan gambar ulang untuk tiap gambar video. Permintaan tanpa jeda
/// membuat egui menggambar dua kali, jadi separuhnya terbuang.
const NEXT_PICTURE: Duration = Duration::from_millis(1);
const HERO_ITEMS: usize = 5;
const SUGGESTED_ITEMS: usize = 16;

/// Komentar mana yang diminta.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Part {
    /// Potongan pertama, atau urutan lain.
    First,
    More,
    Replies(String),
    MoreReplies(String),
}

/// Daftar mana yang dilanjutkan.
#[derive(Debug, Clone, PartialEq, Eq)]
enum List {
    Search(u64),
    /// Tab sebuah kanal. `fresh` mengganti isinya, untuk urutan lain.
    Tab {
        channel: String,
        tab: ChannelTab,
        sort: usize,
        fresh: bool,
    },
    Playlist(String),
    Related(u64),
    /// Deretan di halaman milik akun.
    Account {
        turn: u64,
        section: Section,
    },
}

/// Kanal mana yang unggahannya diperiksa.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Check {
    /// Semua kanal langganan di komputer ini, untuk halaman Langganan.
    Everything,
    /// Kanal langganan akun yang loncengnya menyala.
    Ringing,
    /// Kanal yang loncengnya baru dinyalakan.
    Started,
}

/// Yang diminta ke mesin. Dijalankan di utas tersendiri.
#[derive(Clone)]
enum Request {
    Topic(Topic),
    Search {
        id: u64,
        query: String,
        filter: Filter,
    },
    Suggest {
        number: u64,
        prefix: String,
    },
    Channel(String),
    Tab {
        channel: String,
        tab: ChannelTab,
        params: String,
    },
    Playlist(String),
    More {
        list: List,
        token: String,
    },
    /// Alamat dan daftar video, siap diputar. `ticket` membedakan jawaban
    /// untuk video yang sudah diganti.
    /// `sound` suara pilihan pengguna, seperti di [`Settings::sound`], dan
    /// `stash` tempat potongannya disimpan kalau yang dibuka Shorts.
    Open {
        ticket: u64,
        id: String,
        sound: Option<String>,
        stash: Option<Arc<Stash>>,
    },
    /// Memasang ulang video yang sama dengan kualitas atau suara lain.
    Rebuild {
        ticket: u64,
        playable: Arc<Playable>,
        sound: usize,
        stash: Option<Arc<Stash>>,
    },
    /// Shorts sesudah yang sudah ada di deretan bernomor `number`.
    Reel {
        number: u64,
        question: Question,
    },
    /// `signed` benar kalau dibaca selama masuk dengan akun.
    Details {
        ticket: u64,
        signed: bool,
        id: String,
    },
    Comments {
        ticket: u64,
        part: Part,
        token: String,
    },
    Captions {
        ticket: u64,
        index: usize,
        track: CaptionTrack,
    },
    /// Unggahan terbaru kanal-kanal itu, paling banyak `most` kanal.
    Uploads {
        check: Check,
        channels: Vec<Channel>,
        memory: Memory,
        most: usize,
    },
    /// ID kanal dari nama pengenalnya.
    Resolve(String),
    /// Buka jendela masuk Google dan tunggu sampai selesai. `turn` membedakan
    /// jawaban untuk akun yang sudah ditinggalkan.
    SignIn {
        turn: u64,
        window: login::Handle,
    },
    /// Coba sesi yang baru ke YouTube.
    Welcome {
        turn: u64,
        session: Session,
    },
    /// Satu bagian akun.
    Section {
        turn: u64,
        section: Section,
    },
    /// Teruskan sebuah tombol ke akun YouTube.
    Mark {
        turn: u64,
        mark: Mark,
        on: bool,
    },
    /// Nomor versi aplikasi yang terakhir dirilis.
    Update,
}

/// Video yang siap dipasang ke pemutar.
struct Opened {
    playable: Arc<Playable>,
    source: Source,
}

/// Jawaban sebuah [`Request`].
enum Arrival {
    Topic(Topic, Load<Vec<Shelf>>),
    Search {
        id: u64,
        page: Load<SearchPage>,
    },
    Suggest {
        number: u64,
        list: Vec<String>,
    },
    Channel {
        id: String,
        page: Load<ChannelPage>,
    },
    Tab {
        channel: String,
        tab: ChannelTab,
        feed: Load<ChannelFeed>,
    },
    Playlist {
        id: String,
        page: Load<PlaylistPage>,
    },
    More {
        list: List,
        feed: Result<Feed, String>,
    },
    Open {
        ticket: u64,
        outcome: Result<Box<Opened>, Failure>,
    },
    Rebuild {
        ticket: u64,
        source: Result<Box<Source>, String>,
    },
    Reel {
        number: u64,
        answer: Answer,
    },
    Details {
        ticket: u64,
        signed: bool,
        details: Load<Details>,
    },
    Comments {
        ticket: u64,
        part: Part,
        comments: Load<Comments>,
    },
    Captions {
        ticket: u64,
        index: usize,
        cues: Load<Vec<Cue>>,
    },
    Uploads {
        check: Check,
        checked: Checked,
    },
    Resolve(Result<String, String>),
    SignIn {
        turn: u64,
        outcome: SignIn,
    },
    Welcome {
        turn: u64,
        session: Session,
        outcome: Result<Account, Error>,
    },
    Section {
        turn: u64,
        section: Section,
        portion: Load<Portion>,
    },
    Mark {
        turn: u64,
        mark: Mark,
        on: bool,
        done: bool,
    },
    Update(Result<String, String>),
    /// Pemutar Windows selesai dibuka.
    Player(Result<Box<Player>, String>),
    /// Pemutar kedua, untuk Shorts berikutnya, selesai dibuka.
    Behind(Result<Box<Player>, String>),
}

impl Request {
    /// Menjalankan permintaan. Boleh menunggu jaringan.
    fn run(self, engine: &Arc<Engine>, pace: &Arc<Pace>) -> Arrival {
        let youtube = &engine.youtube;
        match self {
            Request::Topic(topic) => Arrival::Topic(topic, loaded(youtube.topic(topic))),
            Request::Search { id, query, filter } => {
                Arrival::Search { id, page: loaded(youtube.search(&query, filter)) }
            }
            Request::Suggest { number, prefix } => {
                Arrival::Suggest { number, list: youtube.suggest(&prefix).unwrap_or_default() }
            }
            Request::Channel(id) => {
                let page = loaded(youtube.channel(&id));
                Arrival::Channel { id, page }
            }
            Request::Tab { channel, tab, params } => {
                let feed = loaded(youtube.channel_tab(&channel, &params));
                Arrival::Tab { channel, tab, feed }
            }
            Request::Playlist(id) => {
                let page = loaded(youtube.playlist(&id));
                Arrival::Playlist { id, page }
            }
            Request::More { list, token } => {
                let from = match list {
                    List::Search(_) => More::Search,
                    List::Related(_) => More::Related,
                    List::Tab { .. } => More::Channel,
                    List::Playlist(_) => More::Playlist,
                    List::Account { .. } => More::Account,
                };
                Arrival::More { list, feed: youtube.more(from, &token).map_err(|err| err.to_string()) }
            }
            Request::Open { ticket, id, sound, stash } => {
                let opened = open(engine, pace, &id, sound.as_deref(), stash.as_ref());
                Arrival::Open { ticket, outcome: opened.map(Box::new) }
            }
            Request::Rebuild { ticket, playable, sound, stash } => {
                let source = Source::build(engine, &playable, sound, pace, stash.as_ref());
                Arrival::Rebuild { ticket, source: source.map(Box::new) }
            }
            Request::Reel { number, question } => Arrival::Reel { number, answer: question.ask(youtube) },
            Request::Details { ticket, signed, id } => {
                Arrival::Details { ticket, signed, details: loaded(youtube.details(&id)) }
            }
            Request::Comments { ticket, part, token } => {
                Arrival::Comments { ticket, part, comments: loaded(youtube.comments(&token)) }
            }
            Request::Captions { ticket, index, track } => {
                Arrival::Captions { ticket, index, cues: loaded(youtube.captions(&track, None)) }
            }
            Request::Uploads { check, channels, memory, most } => {
                Arrival::Uploads { check, checked: youtube.uploads(&channels, memory, most) }
            }
            Request::Resolve(handle) => Arrival::Resolve(youtube.resolve(&handle).map_err(|err| err.to_string())),
            Request::SignIn { turn, window } => Arrival::SignIn { turn, outcome: login::sign_in(&window) },
            Request::Welcome { turn, session } => Arrival::Welcome { turn, session, outcome: youtube.account() },
            Request::Section { turn, section } => {
                Arrival::Section { turn, section, portion: loaded(portion(youtube, section)) }
            }
            Request::Mark { turn, mark, on } => {
                let done = mark.send(youtube, on).is_ok();
                Arrival::Mark { turn, mark, on, done }
            }
            Request::Update => Arrival::Update(engine.latest_version().map_err(|err| err.to_string())),
        }
    }

    /// Jawaban untuk permintaan yang tidak sempat dijalankan.
    fn failed(self, detail: &str) -> Arrival {
        match self {
            Request::Topic(topic) => Arrival::Topic(topic, failed(detail)),
            Request::Search { id, .. } => Arrival::Search { id, page: failed(detail) },
            Request::Suggest { number, .. } => Arrival::Suggest { number, list: Vec::new() },
            Request::Channel(id) => Arrival::Channel { id, page: failed(detail) },
            Request::Tab { channel, tab, .. } => Arrival::Tab { channel, tab, feed: failed(detail) },
            Request::Playlist(id) => Arrival::Playlist { id, page: failed(detail) },
            Request::More { list, .. } => Arrival::More { list, feed: Err(detail.to_owned()) },
            Request::Open { ticket, .. } => Arrival::Open { ticket, outcome: Err(detail.to_owned().into()) },
            Request::Rebuild { ticket, .. } => Arrival::Rebuild { ticket, source: Err(detail.to_owned()) },
            Request::Reel { number, question } => Arrival::Reel { number, answer: question.failed(detail) },
            Request::Details { ticket, signed, .. } => Arrival::Details { ticket, signed, details: failed(detail) },
            Request::Comments { ticket, part, .. } => Arrival::Comments { ticket, part, comments: failed(detail) },
            Request::Captions { ticket, index, .. } => Arrival::Captions { ticket, index, cues: failed(detail) },
            Request::Uploads { check, memory, .. } => {
                Arrival::Uploads { check, checked: Checked { memory, ..Checked::default() } }
            }
            Request::Resolve(_) => Arrival::Resolve(Err(detail.to_owned())),
            Request::SignIn { turn, .. } => Arrival::SignIn { turn, outcome: SignIn::Failed(detail.to_owned()) },
            Request::Welcome { turn, session } => {
                Arrival::Welcome { turn, session, outcome: Err(Error::Network(detail.to_owned())) }
            }
            Request::Section { turn, section } => Arrival::Section { turn, section, portion: failed(detail) },
            Request::Mark { turn, mark, on } => Arrival::Mark { turn, mark, on, done: false },
            Request::Update => Arrival::Update(Err(detail.to_owned())),
        }
    }
}

/// Memuat satu bagian akun.
fn portion(youtube: &Client, section: Section) -> Result<Portion, Error> {
    let own = |id: &str| -> Result<Portion, Error> {
        Ok(Portion::Videos(youtube.playlist(id)?.feed.videos().cloned().collect()))
    };
    Ok(match section {
        Section::Identity => Portion::Identity(youtube.account()?),
        Section::Home => Portion::Feed(youtube.recommendations()?),
        Section::Latest => Portion::Feed(youtube.subscriptions()?),
        Section::History => Portion::Feed(youtube.history()?),
        Section::Channels => Portion::Channels(youtube.subscribed_channels()?),
        Section::Playlists => Portion::Playlists(youtube.playlists()?),
        Section::Later => own(LATER)?,
        Section::Liked => own(LIKED)?,
    })
}

/// Membuka sebuah video dengan suara pilihan pengguna, `sound`. Untuk Shorts
/// bagian awalnya langsung diambil ke `stash`.
fn open(
    engine: &Arc<Engine>,
    pace: &Arc<Pace>,
    id: &str,
    sound: Option<&str>,
    stash: Option<&Arc<Stash>>,
) -> Result<Opened, Failure> {
    let playable = Arc::new(engine.playable(id).map_err(|err| failure(&err))?);
    let source = Source::build(engine, &playable, choose_sound(&playable.master.sounds, sound), pace, stash)?;
    Ok(Opened { playable, source })
}

/// Keterangan untuk sambungan yang gagal karena sertifikatnya. Sebab yang
/// paling sering di komputer lama: jamnya salah karena baterai papan induknya
/// habis.
const CLOCK: &str = "Sambungan amannya ditolak. Periksa apakah jam dan tanggal komputer ini benar.";

fn blames_the_certificate(message: &str) -> bool {
    message.contains("certificate")
}

/// Kenapa sebuah video tidak bisa dibuka, untuk pengguna.
fn failure(err: &Error) -> Failure {
    let reason = match err {
        Error::Network(message) if blames_the_certificate(message) => {
            format!("Tidak bisa terhubung ke YouTube. {CLOCK}")
        }
        Error::Network(_) => "Tidak bisa terhubung ke YouTube. Periksa sambungan internet, lalu coba lagi.".to_owned(),
        Error::Unplayable { status, .. } if status == "LOGIN_REQUIRED" => {
            "YouTube meminta masuk akun untuk video ini. Aplikasi ini selalu memutar video tanpa akun, jadi videonya hanya bisa dibuka di youtube.com.".to_owned()
        }
        Error::Unplayable { reason, .. } if !reason.is_empty() => format!("Kata YouTube: {reason}"),
        Error::NoFormat => "YouTube tidak memberi format yang bisa diputar aplikasi ini.".to_owned(),
        other => format!("Penyebabnya: {other}."),
    };
    // Jawabannya selalu diminta dalam bahasa Indonesia.
    let bare = |reason: &str| reason.is_empty() || reason.trim_end_matches('.').ends_with("tidak tersedia");
    let unexplained = matches!(err, Error::Unplayable { status, reason } if status == "UNPLAYABLE" && bare(reason));
    Failure { reason, unexplained }
}

fn loaded<T>(outcome: Result<T, Error>) -> Load<T> {
    match outcome {
        Ok(value) => Load::Ready(value),
        Err(Error::Network(message)) if blames_the_certificate(&message) => {
            Load::Failed { offline: true, detail: CLOCK.to_owned() }
        }
        Err(err) => Load::Failed { offline: matches!(err, Error::Network(_)), detail: err.to_string() },
    }
}

fn failed<T>(detail: &str) -> Load<T> {
    Load::Failed { offline: false, detail: detail.to_owned() }
}

/// Judul jendela: video yang sedang ditonton, supaya terbaca dari bilah tugas.
fn window_title(video: Option<&Video>) -> String {
    match video {
        Some(video) if !video.title.is_empty() && !video.owner.name.is_empty() => {
            format!("{} \u{00B7} {}", video.title, video.owner.name)
        }
        Some(video) if !video.title.is_empty() => video.title.clone(),
        _ => NAME.to_owned(),
    }
}

/// Subtitle yang dipasang untuk sebuah video: bahasa yang terakhir dipilih
/// pengguna, Indonesia, lalu Inggris. Yang ditulis pengunggah didahulukan dari
/// yang dibuat otomatis.
fn choose_track(tracks: &[CaptionTrack], wanted: Option<&str>) -> Option<usize> {
    let base = |language: &str| language.split('-').next().unwrap_or("").to_ascii_lowercase();
    let find = |language: &str, automatic: bool| {
        tracks.iter().position(|track| track.automatic == automatic && base(&track.language) == base(language))
    };
    let languages = wanted.into_iter().chain(["id", "en"]);
    let chosen = languages.into_iter().find_map(|language| find(language, false).or_else(|| find(language, true)));
    chosen.or(if tracks.is_empty() { None } else { Some(0) })
}

/// Video terkait yang diputar setelah ini: yang pertama yang belum ditonton
/// dan bukan siaran langsung.
fn following<'a>(related: &'a [Video], seen: &HashSet<&str>) -> Option<&'a Video> {
    use bftx_video_core::model::Broadcast;
    let fresh = related.iter().find(|video| video.broadcast == Broadcast::No && !seen.contains(video.id.as_str()));
    fresh.or_else(|| related.iter().find(|video| video.broadcast == Broadcast::No))
}

/// Sisa waktu sampai pekerjaan yang terakhir selesai pada `last`, dalam detik
/// sejak 1970, dikerjakan lagi. Kalau `last` di masa depan, jam komputernya
/// pernah salah, jadi langsung dikerjakan.
fn until_due(last: u64, every: Duration, now: u64) -> Duration {
    now.checked_sub(last).map_or(Duration::ZERO, |passed| every.saturating_sub(Duration::from_secs(passed)))
}

/// Bahan beranda yang disusun dari topik.
fn arrange(topics: &HashMap<Topic, Load<Vec<Shelf>>>, suggested: Vec<Video>) -> Home {
    let shelves = |topic: Topic| topics.get(&topic).and_then(Load::ready).map_or(&[][..], Vec::as_slice);
    let plain = |shelf: &'_ Shelf| -> Vec<Video> {
        let videos = shelf.items.iter().filter_map(Item::as_video);
        videos.filter(|video| !video.short && !video.is_live() && video.seconds.is_some()).cloned().collect()
    };
    let first = |topic: Topic, place: usize| -> Option<Video> {
        let videos = shelves(topic).iter().map(plain).find(|videos| videos.len() >= 3)?;
        videos.into_iter().nth(place)
    };
    // Tiap rak berita satu peristiwa. Yang diambil video pertamanya.
    let mut seen = HashSet::new();
    let news: Vec<Video> = shelves(Topic::News)
        .iter()
        .filter_map(|shelf| plain(shelf).into_iter().next())
        .filter(|video| seen.insert(video.id.clone()))
        .take(8)
        .collect();

    let wanted = [
        suggested.first().cloned(),
        first(Topic::Music, 0),
        first(Topic::Gaming, 0),
        first(Topic::Sports, 0),
        news.first().cloned(),
        first(Topic::Music, 1),
        first(Topic::Sports, 1),
    ];
    let mut seen = HashSet::new();
    let hero = wanted.into_iter().flatten().filter(|video| seen.insert(video.id.clone())).take(HERO_ITEMS).collect();
    Home { hero, suggested, news }
}

/// Hitungan mundur ke video berikutnya.
struct Countdown {
    video: Video,
    until: Instant,
}

/// Batas beban video untuk komputer yang belum pernah kewalahan, menurut kartu
/// grafisnya.
fn first_limit(canvas: Option<&Canvas>) -> Option<u64> {
    let canvas = canvas?;
    if canvas.is_slow() { Some(LIMIT_SLOW) } else { (!canvas.is_modern()).then_some(LIMIT_OLD) }
}

/// Pemutar kedua, hanya selama Shorts ditonton. Shorts berikutnya disiapkan di
/// sini, jadi begitu digeser langsung jalan. Kedua pemutarnya bertukar tempat
/// tiap kali digeser.
#[derive(Default)]
struct Behind {
    player: Option<Box<Player>>,
    screen: Option<Screen>,
    /// Sudah diminta dibuka. Yang gagal dibuka tidak diminta lagi.
    asked: bool,
    holds: Holds,
}

/// Isi pemutar kedua.
#[derive(Default)]
enum Holds {
    #[default]
    Nothing,
    /// Shorts yang baru ditinggalkan. Gambarnya masih terlihat selama
    /// halamannya bergeser.
    Left { id: String, until: Instant },
    /// Shorts berikutnya. `playable` kosong selama belum siap.
    Next { ticket: u64, id: String, playable: Option<Arc<Playable>> },
    /// Shorts berikutnya tidak bisa disiapkan. Dibuka seperti biasa saat
    /// digeser ke sana.
    Refused,
}

impl Behind {
    /// Mengosongkan pemutarnya.
    fn clear(&mut self) {
        self.holds = Holds::Nothing;
        if let Some(player) = &mut self.player {
            player.unload();
        }
    }
}

/// Menutup pemutar yang tidak dipakai lagi. Windows bisa menahan jendelanya
/// sebentar untuk itu, jadi dikerjakan di utas lain.
fn discard(player: Option<Box<Player>>) {
    if let Some(player) = player {
        let _ = thread::Builder::new().name("bftx-video-tutup".to_owned()).spawn(move || drop(player));
    }
}

pub struct App {
    engine: Arc<Engine>,
    pace: Arc<Pace>,
    /// Tempat gambar video dipasang di penggambar jendela. Kosong di pengujian.
    canvas: Option<Canvas>,
    /// Pemutar Windows. Baru dibuka saat video pertama dibuka.
    player: Option<Box<Player>>,
    opening_player: bool,
    screen: Option<Screen>,
    /// Video yang sudah siap, selama pemutarnya belum terbuka.
    waiting_source: Option<(Source, f64)>,
    behind: Behind,
    /// Pemutar kedua yang sudah selesai dipakai. Ditutup di bingkai berikutnya,
    /// karena gambarnya bisa masih digambar di bingkai ini.
    retired: Option<Behind>,
    images: Images,
    view: ViewState,

    route: Route,
    /// Halaman-halaman sebelumnya, untuk tombol kembali.
    history: Vec<Route>,
    /// Halaman yang ditinggalkan dengan tombol kembali, untuk tombol maju.
    forward: Vec<Route>,
    fullscreen: bool,
    /// Jendelanya tetap di tempatnya. Lihat [`App::hold_window`].
    held: bool,

    store: Store,
    settings: Settings,
    /// Saat pengaturan terakhir berubah, selama belum disimpan.
    settings_changed: Option<Instant>,
    library: Library,
    /// Koleksi berubah sejak terakhir ditulis ke berkas.
    library_changed: bool,
    library_written: Instant,

    account: AccountState,
    /// Sesi akun yang sedang dipakai, untuk disimpan.
    session: Option<Session>,
    /// Nomor akun yang sedang dipakai atau dicoba. Jawaban dengan nomor lain
    /// dilewati.
    turn: u64,
    /// Jendela masuk Google yang sedang terbuka.
    sign_in: Option<login::Handle>,
    /// Kapan tiap bagian akun terakhir diminta.
    loaded_at: HashMap<Section, Instant>,
    pressed: Pressed,
    /// Akun atau daftarnya berubah sejak terakhir ditulis ke berkas.
    account_changed: bool,
    account_written: Instant,

    topics: HashMap<Topic, Load<Vec<Shelf>>>,
    /// Kapan tiap topik terakhir diminta.
    topics_at: HashMap<Topic, Instant>,
    home: Home,
    search: Option<Search>,
    search_id: u64,
    suggestions: Vec<String>,
    /// Ketikan yang sarannya belum diminta, dan kapan terakhir berubah.
    typed: Option<(String, Instant)>,
    suggest_number: u64,
    channels: HashMap<String, ChannelView>,
    playlists: HashMap<String, PlaylistView>,
    /// Playlist yang diputar begitu isinya selesai dimuat.
    play_when_loaded: Option<String>,
    /// Kanal yang unggahannya sedang diperiksa.
    checking: Option<Check>,
    /// Semua kanalnya diperiksa lagi setelah pemeriksaan yang sedang berjalan.
    check_again: bool,

    news: News,
    /// Isi [`App::news`] yang terakhir ditulis ke berkas.
    news_written: News,
    /// Kapan kanal yang loncengnya menyala diperiksa lagi.
    news_due: Instant,
    /// Daftar unggahan terbaru dari akun sudah pernah tampil.
    stream_seen: bool,
    /// Notifikasi yang belum diteruskan ke Windows.
    notices: Vec<Notice>,
    toasts: Option<Toasts>,

    watching: Option<Watching>,
    playable: Option<Arc<Playable>>,
    /// Nomor video yang sedang dibuka. Jawaban dengan nomor lain dilewati.
    ticket: u64,
    /// Nomor terakhir yang pernah dibagikan.
    tickets: u64,
    /// Deretan Shorts yang pernah dibuka, menurut nomornya di
    /// [`Route::Shorts`].
    reels: BTreeMap<u64, Reel>,
    reel_number: u64,
    /// Deretan yang Shorts-nya sedang ditonton.
    reeling: Option<u64>,
    /// Potongan Shorts yang disimpan selama deretannya ditonton.
    stash: Option<Arc<Stash>>,
    /// Kapan keterangan Shorts yang baru dibuka diminta.
    details_at: Option<Instant>,
    /// Shorts ini sudah berulang dari awal.
    looped: bool,
    /// Video yang pernah dibuka, untuk tombol kembali.
    known: HashMap<String, Video>,
    /// Detik mulai video yang sedang dibuka.
    start_from: f64,
    queue: Queue,
    countdown: Option<Countdown>,
    /// Ulangi video yang sedang ditonton begitu selesai.
    repeat: bool,
    /// Timer tidur yang sedang berjalan.
    sleep: Option<Timer>,
    /// Sampai kapan suaranya tetap senyap setelah timer itu menjeda videonya.
    hushed: Option<Instant>,
    /// Akhir video ini sudah ditangani.
    ended: bool,
    retries: u32,
    /// Posisi terakhir yang terbaca, dan kapan terakhir bergerak.
    last_position: f64,
    last_moved: Instant,
    recorded: Instant,
    qualities: Vec<u32>,
    /// Tinggi gambar video yang terakhir diberitahukan ke pemutar.
    height: u32,
    /// Kapan kualitasnya disesuaikan setelah gambarnya membesar.
    sharpen_at: Option<Instant>,
    /// Gambar yang sampai di layar, untuk tahu komputernya kuat atau tidak.
    strain: Strain,
    awake: bool,

    update: UpdateState,
    /// Kapan versi baru dicari lagi.
    update_due: Instant,

    media: Option<MediaControls>,
    media_tried: bool,
    /// Judul jendela yang terakhir dipasang.
    title: String,
    arrivals: Receiver<Arrival>,
    for_arrivals: Sender<Arrival>,
    ctx: egui::Context,
}

impl App {
    /// Aplikasi dengan pengaturan dan koleksi dari `store`, yang gambar
    /// videonya dipasang ke `canvas`.
    pub fn with_store(ctx: &egui::Context, store: Store, canvas: Option<Canvas>) -> App {
        App::with_engine(ctx, Engine::new(), store, canvas)
    }

    /// Seperti [`App::with_store`], dengan mesin yang ditentukan. Untuk
    /// pengujian.
    #[doc(hidden)]
    pub fn with_engine(ctx: &egui::Context, engine: Engine, store: Store, canvas: Option<Canvas>) -> App {
        theme::install(ctx);
        let engine = Arc::new(engine);
        let for_images = Arc::clone(&engine);
        let fetch: Fetcher = Arc::new(move |url: &str| for_images.image(url).map_err(|err| err.to_string()));
        let (for_arrivals, arrivals) = mpsc::channel();
        let settings = store.load_settings();
        let library = store.load_library();
        let news = store.load_news();
        let pace = Arc::new(Pace::new(settings.speed));
        pace.set_wanted(settings.quality);
        let known = settings.load_limit > 0 && time::now().saturating_sub(settings.load_limited) < LIMIT_AGE;
        pace.set_limit(if known { Some(settings.load_limit) } else { first_limit(canvas.as_ref()) });
        let now = Instant::now();
        let update_due = now + until_due(settings.update_checked, UPDATE_EVERY, time::now());
        let update = match &settings.update_found {
            Some(found) if update::is_newer(found, update::RUNNING) => UpdateState::Newer(found.clone()),
            _ => UpdateState::Unknown,
        };
        let mut app = App {
            engine,
            pace,
            screen: canvas.clone().map(Screen::new),
            canvas,
            player: None,
            opening_player: false,
            waiting_source: None,
            behind: Behind::default(),
            retired: None,
            images: Images::new(ctx, fetch),
            view: ViewState::default(),
            route: Route::Home,
            history: Vec::new(),
            forward: Vec::new(),
            fullscreen: false,
            held: false,
            store,
            settings,
            settings_changed: None,
            library,
            library_changed: false,
            library_written: now,
            account: AccountState::SignedOut,
            session: None,
            turn: 0,
            sign_in: None,
            loaded_at: HashMap::new(),
            pressed: Pressed::default(),
            account_changed: false,
            account_written: now,
            topics: HashMap::new(),
            topics_at: HashMap::new(),
            home: Home::default(),
            search: None,
            search_id: 0,
            suggestions: Vec::new(),
            typed: None,
            suggest_number: 0,
            channels: HashMap::new(),
            playlists: HashMap::new(),
            play_when_loaded: None,
            checking: None,
            check_again: false,
            news_written: news.clone(),
            news,
            news_due: now,
            stream_seen: false,
            notices: Vec::new(),
            toasts: None,
            watching: None,
            playable: None,
            ticket: 0,
            tickets: 0,
            reels: BTreeMap::new(),
            reel_number: 0,
            reeling: None,
            stash: None,
            details_at: None,
            looped: false,
            known: HashMap::new(),
            start_from: 0.0,
            queue: Queue::default(),
            countdown: None,
            repeat: false,
            sleep: None,
            hushed: None,
            ended: false,
            retries: 0,
            last_position: 0.0,
            last_moved: now,
            recorded: now,
            qualities: Vec::new(),
            height: 0,
            sharpen_at: None,
            strain: Strain::default(),
            awake: false,
            update,
            update_due,
            media: None,
            media_tried: false,
            title: NAME.to_owned(),
            arrivals,
            for_arrivals,
            ctx: ctx.clone(),
        };
        app.home.suggested = app.library.suggested(SUGGESTED_ITEMS);
        app.reopen_account();
        app.follow_bells();
        app.load_route();
        app.check_if_old();
        app
    }

    pub fn route(&self) -> &Route {
        &self.route
    }

    pub fn topics(&self) -> &HashMap<Topic, Load<Vec<Shelf>>> {
        &self.topics
    }

    pub fn home(&self) -> &Home {
        &self.home
    }

    pub fn search(&self) -> Option<&Search> {
        self.search.as_ref()
    }

    pub fn channel(&self, id: &str) -> Option<&ChannelView> {
        self.channels.get(id)
    }

    pub fn playlist(&self, id: &str) -> Option<&PlaylistView> {
        self.playlists.get(id)
    }

    pub fn watching(&self) -> Option<&Watching> {
        self.watching.as_ref()
    }

    pub fn queue(&self) -> &Queue {
        &self.queue
    }

    /// Deretan Shorts di halaman yang sedang dibuka.
    pub fn reel(&self) -> Option<&Reel> {
        match &self.route {
            Route::Shorts(number) => self.reels.get(number),
            _ => None,
        }
    }

    /// Shorts berikutnya sudah siap di pemutar kedua. Untuk program pemeriksa.
    pub fn next_is_ready(&self) -> bool {
        matches!(self.behind.holds, Holds::Next { playable: Some(_), .. })
    }

    pub fn library(&self) -> &Library {
        &self.library
    }

    pub fn account(&self) -> &AccountState {
        &self.account
    }

    /// Daftar yang sedang dipakai: milik akun selama masuk, atau yang di
    /// komputer ini.
    pub fn lists(&self) -> &Lists {
        self.account.personal().map_or(&self.library.lists, |personal| &personal.lists)
    }

    pub fn settings(&self) -> &Settings {
        &self.settings
    }

    pub fn update(&self) -> &UpdateState {
        &self.update
    }

    /// Yang diketahui tentang unggahan kanal langganan.
    pub fn news(&self) -> &News {
        &self.news
    }

    /// Bagian Pengaturan yang sedang terbuka.
    pub fn settings_section(&self) -> Option<settings::Section> {
        self.view.settings_section()
    }

    /// Notifikasi yang belum diteruskan ke Windows. Untuk pengujian.
    pub fn notices(&self) -> &[Notice] {
        &self.notices
    }

    /// Unggahan kanal langganan sedang diperiksa.
    pub fn is_checking(&self) -> bool {
        self.checking.is_some()
    }

    /// Memeriksa kanal yang loncengnya menyala tanpa menunggu waktunya. Untuk
    /// pengujian.
    #[doc(hidden)]
    pub fn check_now(&mut self) {
        self.news.checked = 0;
        self.news_due = Instant::now();
        self.follow_news(&self.ctx.clone());
    }

    pub fn images(&self) -> &Images {
        &self.images
    }

    /// Keadaan pemutar saat ini.
    pub fn snapshot(&self) -> Snapshot {
        self.player.as_ref().map(|player| player.snapshot()).unwrap_or_default()
    }

    /// Video yang sedang ditonton diulang terus.
    pub fn repeat(&self) -> bool {
        self.repeat
    }

    /// Timer tidur yang sedang berjalan.
    pub fn sleep(&self) -> Option<sleep::Shown> {
        self.sleep.map(|timer| timer.shown(Instant::now()))
    }

    /// Volume yang sedang dipakai pemutarnya. Untuk program pemeriksa.
    pub fn volume_in_use(&self) -> Option<f64> {
        self.player.as_ref().map(|player| player.volume())
    }

    /// Letak gambar video di jendela, di halamannya atau di video kecil.
    pub fn picture_rect(&self) -> Option<egui::Rect> {
        self.view.deck.picture_rect()
    }

    /// Jendelanya sudah terdaftar di kontrol media Windows.
    pub fn media_attached(&self) -> bool {
        self.media.is_some()
    }

    /// Pekerjaan satu bingkai yang tidak menggambar: jawaban dari jaringan,
    /// riwayat, video berikutnya, kontrol media, dan penyimpanan.
    pub fn tick(&mut self, ctx: &egui::Context) {
        while let Ok(arrival) = self.arrivals.try_recv() {
            self.accept(arrival);
        }
        // Mesinnya melepas sesi yang ditolak YouTube.
        if self.account.personal().is_some() && !self.engine.youtube.signed_in() {
            self.leave(AccountState::Expired);
            self.view.say(ctx, "Sesi akun Google sudah habis");
        }
        self.suggest(ctx);

        let snapshot = self.snapshot();
        self.follow_player(ctx, &snapshot);
        self.follow_reel(ctx, &snapshot);
        self.follow_sleep(ctx, &snapshot);
        let repeats = self.repeats();
        if let Some(player) = &mut self.player {
            player.set_repeat(repeats);
        }
        self.count_down(ctx);
        if self.settings.check_updates {
            let wait = self.update_due.saturating_duration_since(Instant::now());
            if wait.is_zero() {
                self.check_update();
            } else {
                ctx.request_repaint_after(wait);
            }
        }
        self.follow_news(ctx);
        let clicks = self.toasts.as_ref().map(Toasts::clicks).unwrap_or_default();
        for notice in clicks {
            self.open_notice(notice);
        }

        let title = window_title(self.watching.as_ref().map(|watching| &watching.video));
        if title != self.title {
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(title.clone()));
            self.title = title;
        }
        let playing = snapshot.state == State::Playing;
        if playing != self.awake {
            self.awake = playing;
            system::keep_screen_on(playing);
        }
        self.follow_window(ctx);

        let commands = self.media.as_ref().map(MediaControls::commands).unwrap_or_default();
        for command in commands {
            self.media_command(command, &snapshot);
        }
        if let Some(media) = &mut self.media {
            media.update(&Now {
                video: self.watching.as_ref().map(|watching| &watching.video),
                player: &snapshot,
                next: self.reeling.is_some() || self.queue.next().is_some() || self.settings.autoplay,
                previous: match self.reeling.and_then(|number| self.reels.get(&number)) {
                    Some(reel) => reel.index > 0,
                    None => self.queue.previous().is_some(),
                },
            });
        }

        if let Some(changed) = self.settings_changed {
            let waited = changed.elapsed();
            if waited >= SETTINGS_SETTLE {
                self.save_settings();
            } else {
                ctx.request_repaint_after(SETTINGS_SETTLE - waited);
            }
        }
        if self.library_changed && self.library_written.elapsed() >= WRITE_EVERY {
            self.save_library();
        }
        if self.account_changed && self.account_written.elapsed() >= WRITE_EVERY {
            self.save_account();
        }
    }

    /// Menggambar satu bingkai dan menjalankan apa yang diminta pengguna.
    pub fn frame(&mut self, ui: &mut egui::Ui) {
        if let Some(retired) = self.retired.take() {
            discard(retired.player);
        }
        if self.route == Route::Subscriptions && ui.input(|input| input.viewport().focused == Some(true)) {
            self.saw_uploads();
        }
        self.images.begin_frame();
        let snapshot = self.snapshot();
        let shown = |screen: &mut Option<Screen>, player: &Option<Box<Player>>| {
            screen.as_mut().zip(player.as_ref()).and_then(|(screen, player)| screen.picture(player.surfaces()))
        };
        let picture = shown(&mut self.screen, &self.player);
        let left = match &self.behind.holds {
            Holds::Left { id, .. } => {
                shown(&mut self.behind.screen, &self.behind.player).map(|picture| (id.as_str(), picture))
            }
            _ => None,
        };
        let countdown = self.countdown.as_ref().map(|countdown| {
            (&countdown.video, countdown.until.saturating_duration_since(Instant::now()).as_secs_f64())
        });
        let personal = self.account.personal();
        let content = Content {
            route: &self.route,
            can_go_back: !self.history.is_empty(),
            can_go_forward: !self.forward.is_empty(),
            home: &self.home,
            topics: &self.topics,
            search: self.search.as_ref(),
            suggestions: &self.suggestions,
            channel: match &self.route {
                Route::Channel(id) => self.channels.get(id),
                _ => None,
            },
            playlist: match &self.route {
                Route::Playlist(id) => self.playlists.get(id),
                _ => None,
            },
            checking: personal.map_or(self.checking.is_some(), |personal| personal.is_waiting(Section::Latest)),
            unseen: self.news.unseen.len(),
            account: &self.account,
            lists: personal.map_or(&self.library.lists, |personal| &personal.lists),
            library: &self.library,
            settings: &self.settings,
            start_menu: self.store.wants_start_menu(&self.settings),
            data_folder: self.store.folder(),
            update: &self.update,
            watching: self.watching.as_ref(),
            queue: &self.queue,
            reel: match &self.route {
                Route::Shorts(number) => self.reels.get(number),
                _ => None,
            },
            countdown,
            repeat: self.repeat,
            sleep: self.sleep(),
            player: &snapshot,
            picture,
            left,
            qualities: &self.qualities,
            fullscreen: self.fullscreen,
        };
        let actions = view::draw(ui, &mut self.view, &mut self.images, &content);
        self.follow_height();
        self.follow_strain(&snapshot);
        for action in actions {
            self.apply(action);
        }
    }

    /// Memberi tahu pemutar sebesar apa gambarnya di layar. Kalau gambarnya
    /// membesar, misalnya jadi layar penuh, bagian yang sudah terunduh dengan
    /// kualitas rendah diganti. Video kecil di pojok tidak dihitung, supaya
    /// gambarnya tidak buram saat halamannya dibuka lagi.
    fn follow_height(&mut self) {
        let height = self.view.deck.height;
        let on_page = self.view.deck.on_page || self.fullscreen;
        let Some(player) = &self.player else { return };
        if !on_page || height == 0 || height == self.height {
            return;
        }
        let grown = self.height > 0 && height * 4 > self.height * 5;
        self.height = height;
        player.set_height(height);
        if grown {
            self.sharpen_at = Some(Instant::now() + Duration::from_millis(400));
            self.prepare_again();
        }
    }

    /// Menurunkan kualitas otomatis kalau gambarnya terus tertinggal padahal
    /// unduhannya cukup. Yang sudah terunduh dengan kualitas lama diganti,
    /// supaya tidak patah-patah sampai habis.
    fn follow_strain(&mut self, snapshot: &Snapshot) {
        let Some(player) = &self.player else { return };
        let Some(playing) = player.playing().cloned() else { return };
        let steady = snapshot.state == State::Playing
            && !snapshot.live
            && snapshot.rate <= 1.0
            && snapshot.buffered - snapshot.position > 2.0
            && self.pace.wanted().is_none();
        if !self.strain.watch(Instant::now(), player.surfaces().seen(), f64::from(playing.fps), steady) {
            return;
        }
        let Some(quality) = self.pace.ease(player.variants(), &playing) else { return };
        self.settings.load_limit = self.pace.limit().unwrap_or_default();
        self.settings.load_limited = time::now();
        self.settings_changed = Some(Instant::now());
        self.view.say(&self.ctx, format!("Kualitas diturunkan ke {quality}p supaya tidak patah-patah"));
        self.rebuild();
    }

    /// Mengikuti pemutar: mencatat posisi, menyambung yang terputus, dan
    /// menyiapkan video berikutnya setelah selesai.
    fn follow_player(&mut self, ctx: &egui::Context, snapshot: &Snapshot) {
        let Some(watching) = &self.watching else { return };
        if watching.opening || watching.failure.is_some() || self.player.is_none() {
            self.last_moved = Instant::now();
            return;
        }
        if (snapshot.position - self.last_position).abs() > 0.01 || snapshot.state != State::Waiting {
            self.last_moved = Instant::now();
        }
        self.looped |= snapshot.position + 1.0 < self.last_position;
        if snapshot.position > 0.0 {
            self.last_position = snapshot.position;
        }
        match &snapshot.state {
            State::Failed(message) => self.interrupted(message.clone()),
            State::Waiting if self.last_moved.elapsed() > STALLED => {
                self.interrupted("Videonya berhenti terunduh. Periksa sambungan internet, lalu coba lagi.".to_owned());
            }
            State::Waiting => ctx.request_repaint_after(Duration::from_secs(1)),
            State::Playing => {
                self.ended = false;
                if snapshot.position > self.start_from + 60.0 {
                    self.retries = 0;
                }
                if self.recorded.elapsed() >= RECORD_EVERY {
                    self.record(snapshot);
                }
            }
            State::Ended if !self.ended => {
                self.ended = true;
                self.record(snapshot);
                self.finished();
            }
            _ => {}
        }
        if self.sharpen_at.is_some_and(|at| at <= Instant::now()) {
            self.sharpen_at = None;
            if self.player.as_ref().is_some_and(|player| player.falls_short()) {
                self.rebuild();
            }
        }
    }

    /// Videonya terputus: disambung lagi dari tempat yang sama dengan alamat
    /// baru, dan baru dilaporkan kalau tetap gagal.
    fn interrupted(&mut self, message: String) {
        if self.retries < RETRIES {
            self.retries += 1;
            self.reopen(self.last_position);
        } else if let Some(watching) = &mut self.watching {
            watching.failure = Some(message.into());
            if let Some(player) = &mut self.player {
                player.unload();
            }
        }
    }

    /// Mencatat sampai mana videonya ditonton.
    fn record(&mut self, snapshot: &Snapshot) {
        self.recorded = Instant::now();
        let Some(watching) = self.watching.as_ref().filter(|_| self.settings.keep_history) else { return };
        let length = snapshot.length as u32;
        if snapshot.live {
            self.library.watched(&watching.video, 0, 0, time::now());
        } else if snapshot.position < 3.0 && !(self.looped && self.reeling.is_some()) {
            return;
        } else {
            // Shorts selalu dibuka dari awal, jadi tidak pernah dianggap belum
            // selesai.
            let position = if self.reeling.is_some() { length } else { snapshot.position as u32 };
            self.library.watched(&watching.video, position, length, time::now());
        }
        self.library_changed = true;
    }

    /// Shorts diulang sampai digeser, dan video lain kalau diminta. Timer tidur
    /// yang menunggu akhir videonya didahulukan.
    fn repeats(&self) -> bool {
        self.reeling.is_some() || self.repeat && !self.stops_at_the_end()
    }

    /// Video selesai. Antrean dilanjutkan, atau hitungan mundur ke video
    /// terkait dimulai.
    fn finished(&mut self) {
        if self.repeats() {
            return self.seek(0.0);
        }
        if self.stops_at_the_end() {
            self.sleep = None;
            self.repeat = false;
            return self.view.say(&self.ctx, SLEPT);
        }
        if let Some(next) = self.queue.next().cloned() {
            let index = self.queue.index + 1;
            self.queue.go(index);
            self.open(next, None);
            return;
        }
        if !self.settings.autoplay {
            return;
        }
        if let Some(video) = self.next_related() {
            self.countdown = Some(Countdown { video, until: Instant::now() + COUNTDOWN });
        }
    }

    fn next_related(&self) -> Option<Video> {
        let related = &self.watching.as_ref()?.details.ready()?.related;
        let recent = self.library.history.iter().take(30).map(|watched| watched.video.id.as_str());
        let seen: HashSet<&str> = recent.chain(self.known.keys().map(String::as_str)).collect();
        following(related, &seen).cloned()
    }

    fn count_down(&mut self, ctx: &egui::Context) {
        let Some(countdown) = &self.countdown else { return };
        let left = countdown.until.saturating_duration_since(Instant::now());
        if left.is_zero() {
            self.next();
        } else {
            ctx.request_repaint_after(left.min(Duration::from_millis(200)));
        }
    }

    /// Timer tidurnya menunggu video ini selesai.
    fn stops_at_the_end(&self) -> bool {
        self.sleep.is_some_and(|timer| timer.choice == Choice::EndOfVideo)
    }

    /// Mengikuti timer tidur: suaranya memelan di detik-detik terakhir, lalu
    /// videonya dijeda. Yang masih dimuat dijeda begitu mulai jalan.
    fn follow_sleep(&mut self, ctx: &egui::Context, snapshot: &Snapshot) {
        let now = Instant::now();
        if let Some(until) = self.hushed {
            if until > now {
                ctx.request_repaint_after(until - now);
            } else {
                self.hushed = None;
                self.apply_volume();
            }
        }
        let Some(left) = self.sleep.and_then(|timer| timer.left(now)) else { return };
        if left < sleep::FADE {
            self.apply_volume();
        }
        if !left.is_zero() {
            // Sampai angka detiknya di layar berganti.
            return ctx.request_repaint_after(Duration::from_nanos(u64::from(left.subsec_nanos()) + 1_000_000));
        }
        let opening = self.watching.as_ref().is_some_and(|watching| watching.opening && watching.failure.is_none());
        if opening || snapshot.state == State::Waiting {
            return;
        }
        let playing = snapshot.state == State::Playing;
        if playing || self.countdown.is_some() {
            self.view.say(ctx, SLEPT);
        }
        if playing {
            self.toggle_pause();
        }
        self.countdown = None;
        self.sleep = None;
        self.hushed = Some(now + HUSH);
        ctx.request_repaint_after(HUSH);
    }

    /// Video berikutnya: yang sedang dihitung mundur, antrean, lalu video
    /// terkait.
    fn next(&mut self) {
        if let Some(countdown) = self.countdown.take() {
            self.queue.open(&countdown.video);
            return self.open(countdown.video, None);
        }
        if let Some(video) = self.queue.next().cloned() {
            let index = self.queue.index + 1;
            self.queue.go(index);
            return self.open(video, None);
        }
        if let Some(video) = self.next_related() {
            self.queue.open(&video);
            self.open(video, None);
        }
    }

    /// Membuka halaman tonton sebuah video dan memutarnya. Shorts dibuka di
    /// halamannya sendiri.
    fn watch(&mut self, video: Video, from: Option<u32>) {
        if video.short {
            return self.open_reel(Reel::of(vec![video], 0, None));
        }
        let id = video.id.clone();
        let same = self.watching.as_ref().is_some_and(|watching| watching.video.id == id && watching.failure.is_none());
        if same {
            if let (Some(from), Some(player)) = (from, &self.player) {
                player.seek(f64::from(from));
            }
        } else {
            self.queue.open(&video);
            self.open(video, from.map(f64::from));
        }
        self.go(Route::Watch(id));
    }

    /// Memutar video tanpa mengganti halaman, kecuali yang sedang dibuka
    /// halaman tonton. `from` detik mulainya, atau kosong untuk melanjutkan
    /// dari tempat terakhir ditonton.
    fn open(&mut self, video: Video, from: Option<f64>) {
        self.leave_reel();
        let id = video.id.clone();
        if self.news.saw(&id) {
            self.save_news();
        }
        let from = from.or_else(|| self.library.resume(&id).map(f64::from)).unwrap_or(0.0);
        self.switch_to(video, from);
        self.ask_to_open();
        self.load_details();
        if matches!(self.route, Route::Watch(_)) {
            self.go(Route::Watch(id));
        }
    }

    /// Mengganti video yang sedang ditonton. Yang tadi dicatat dulu di
    /// riwayat. Pemutarnya belum disentuh.
    fn switch_to(&mut self, video: Video, from: f64) {
        let last = self.snapshot();
        if self.watching.is_some() && last.state != State::Ended {
            self.record(&last);
        }
        self.countdown = None;
        self.repeat = false;
        self.waiting_source = None;
        self.playable = None;
        self.sharpen_at = None;
        self.details_at = None;
        self.qualities.clear();
        self.retries = 0;
        self.last_position = 0.0;
        self.last_moved = Instant::now();
        self.looped = false;
        self.ended = false;
        self.start_from = from;
        self.view.deck.reset();
        if self.known.len() > 200 {
            self.known.clear();
        }
        self.known.insert(video.id.clone(), video.clone());
        self.watching = Some(Watching::started(video));
    }

    /// Meminta alamat video yang baru dipilih, dengan pemutar yang kosong.
    fn ask_to_open(&mut self) {
        let Some(id) = self.watching.as_ref().map(|watching| watching.video.id.clone()) else { return };
        if let Some(player) = &mut self.player {
            player.unload();
        }
        self.open_player();
        self.ticket = self.new_ticket();
        self.send(self.opening(self.ticket, id));
    }

    fn new_ticket(&mut self) -> u64 {
        self.tickets += 1;
        self.tickets
    }

    fn opening(&self, ticket: u64, id: String) -> Request {
        Request::Open { ticket, id, sound: self.settings.sound.clone(), stash: self.stash.clone() }
    }

    /// Meminta alamat baru untuk video yang sama dan melanjutkannya dari detik
    /// `from`.
    fn reopen(&mut self, from: f64) {
        self.start_from = from;
        self.waiting_source = None;
        self.last_moved = Instant::now();
        self.ticket = self.new_ticket();
        let Some(watching) = &mut self.watching else { return };
        watching.opening = true;
        watching.failure = None;
        let missing = !matches!(watching.details, Load::Ready(_));
        if missing {
            watching.details = Load::Loading;
        }
        let id = watching.video.id.clone();
        self.open_player();
        self.send(self.opening(self.ticket, id));
        if missing {
            self.load_details();
        }
    }

    /// Meminta keterangan video yang sedang ditonton.
    fn load_details(&mut self) {
        let Some(watching) = &self.watching else { return };
        let (id, signed) = (watching.video.id.clone(), self.account.personal().is_some());
        self.send(Request::Details { ticket: self.ticket, signed, id });
    }

    /// Membuka pemutar Windows di utas lain, sekali saja.
    fn open_player(&mut self) {
        if self.player.is_some() || self.opening_player {
            return;
        }
        self.opening_player = true;
        self.start_player(Arrival::Player);
    }

    /// Membuka sebuah pemutar Windows di utas lain, dan mengabarkannya sebagai
    /// `arrival`.
    fn start_player(&mut self, arrival: fn(Result<Box<Player>, String>) -> Arrival) {
        let adapter = self.canvas.as_ref().and_then(Canvas::adapter);
        let pace = Arc::clone(&self.pace);
        let sender = self.for_arrivals.clone();
        let (ctx, repaint) = (self.ctx.clone(), self.ctx.clone());
        let spawned = thread::Builder::new().name("bftx-video-pemutar".to_owned()).spawn(move || {
            let player = Player::new(adapter, pace, move || repaint.request_repaint_after(NEXT_PICTURE));
            let _ = sender.send(arrival(player.map(Box::new)));
            ctx.request_repaint();
        });
        if let Err(err) = spawned {
            self.accept(arrival(Err(err.to_string())));
        }
    }

    /// Pemutarnya, dan pemutar kedua selama Shorts ditonton.
    fn players(&mut self) -> impl Iterator<Item = &mut Box<Player>> {
        self.player.iter_mut().chain(self.behind.player.iter_mut())
    }

    /// Memasang pengaturan pengguna ke pemutar yang baru dibuka.
    fn set_up(&self, player: &mut Player) {
        player.set_volume(self.volume(), self.settings.muted);
        player.set_rate(self.settings.rate);
        player.set_repeat(self.repeats());
    }

    /// Membuka sebuah deretan Shorts di halamannya.
    fn open_reel(&mut self, reel: Reel) {
        self.reel_number += 1;
        while self.reels.len() >= REELS_KEPT {
            self.reels.pop_first();
        }
        self.reels.insert(self.reel_number, reel);
        self.go(Route::Shorts(self.reel_number));
    }

    /// Mulai atau melanjutkan deretan Shorts yang halamannya sedang dibuka.
    fn enter_reel(&mut self, number: u64) {
        if self.reeling == Some(number) {
            return;
        }
        if self.watching.is_some() {
            self.stop_video();
        }
        self.queue.clear();
        self.reels.entry(number).or_default();
        self.start_reel(number);
        self.extend_reel(number);
    }

    /// Memutar Shorts yang sedang ditunjuk deretannya, kalau sudah ditemukan.
    fn start_reel(&mut self, number: u64) {
        let Some(video) = self.reels.get(&number).and_then(Reel::current).cloned() else { return };
        self.reeling = Some(number);
        self.stash = Some(Arc::default());
        self.switch_to(video, 0.0);
        self.details_at = Some(Instant::now() + SKIM);
        self.ask_to_open();
    }

    /// Mencari Shorts berikutnya kalau deretannya hampir habis.
    fn extend_reel(&mut self, number: u64) {
        let history = &self.library.history;
        let watched = || {
            let shorts = history.iter().filter(|watched| watched.video.short);
            shorts.map(|watched| watched.video.id.clone()).collect()
        };
        if let Some(question) = self.reels.get_mut(&number).and_then(|reel| reel.question(watched)) {
            self.send(Request::Reel { number, question });
        }
    }

    fn accept_reel(&mut self, number: u64, answer: Answer) {
        let Some(grown) = self.reels.get_mut(&number).map(|reel| reel.extend(answer)) else { return };
        if self.route != Route::Shorts(number) {
            return;
        }
        if self.reeling.is_none() {
            self.start_reel(number);
        }
        // Yang tidak bertambah baru dicoba lagi saat digeser berikutnya.
        if grown {
            self.extend_reel(number);
        }
    }

    /// Pindah ke Shorts sesudahnya, atau sebelumnya. Kedua pemutarnya bertukar
    /// tempat, jadi yang sudah disiapkan langsung jalan, dan yang ditinggalkan
    /// masih terlihat selama halamannya bergeser.
    fn step_reel(&mut self, forward: bool) {
        let Some(number) = self.reeling else { return };
        let moved = self.reels.get_mut(&number).and_then(|reel| reel.step(forward).cloned());
        let Some(video) = moved else { return self.extend_reel(number) };
        let id = video.id.clone();
        let left = self.watching.as_ref().map(|watching| watching.video.id.clone()).unwrap_or_default();
        self.switch_to(video, 0.0);
        self.details_at = Some(Instant::now() + SKIM);

        let held = std::mem::take(&mut self.behind.holds);
        if let (Some(front), Some(back)) = (&mut self.player, &mut self.behind.player) {
            front.pause();
            std::mem::swap(front, back);
            std::mem::swap(&mut self.screen, &mut self.behind.screen);
            self.behind.holds = Holds::Left { id: left, until: Instant::now() + SLID };
        }
        match held {
            Holds::Next { ticket, id: next, playable } if next == id => {
                // Jawaban yang masih ditunggu diterima sebagai video ini.
                self.ticket = ticket;
                if let Some(playable) = playable {
                    self.show_prepared(playable);
                }
            }
            _ => self.ask_to_open(),
        }
        self.extend_reel(number);
    }

    /// Menjalankan Shorts yang sudah siap di pemutarnya.
    fn show_prepared(&mut self, playable: Arc<Playable>) {
        let Some(player) = &self.player else { return };
        self.qualities = qualities(player.variants());
        let sound = player.sound().unwrap_or(0);
        player.play();
        self.describe(&playable, sound);
        if let Some(watching) = &mut self.watching {
            watching.opening = false;
        }
        self.playable = Some(playable);
        self.load_captions();
        self.apply_sound();
    }

    /// Mengikuti Shorts yang sedang ditonton: meminta keterangannya, melepas
    /// yang sudah bergeser keluar, dan menyiapkan yang berikutnya.
    fn follow_reel(&mut self, ctx: &egui::Context, snapshot: &Snapshot) {
        let Some(number) = self.reeling else { return };
        let now = Instant::now();
        if let Some(at) = self.details_at {
            if at <= now {
                self.details_at = None;
                self.load_details();
            } else {
                ctx.request_repaint_after(at - now);
            }
        }
        match &self.behind.holds {
            Holds::Left { until, .. } if *until <= now => self.behind.clear(),
            Holds::Left { until, .. } => ctx.request_repaint_after(*until - now),
            _ => {}
        }
        let started = matches!(snapshot.state, State::Playing | State::Paused);
        if !started || !matches!(self.behind.holds, Holds::Nothing) {
            return;
        }
        if self.behind.player.is_none() {
            if !std::mem::replace(&mut self.behind.asked, true) {
                self.start_player(Arrival::Behind);
            }
            return;
        }
        let Some(id) = self.reels.get(&number).and_then(Reel::next).map(|video| video.id.clone()) else { return };
        let ticket = self.new_ticket();
        self.behind.holds = Holds::Next { ticket, id: id.clone(), playable: None };
        self.send(self.opening(ticket, id));
    }

    /// Shorts berikutnya sudah punya alamat, tinggal dipasang di pemutar kedua.
    fn accept_prepared(&mut self, outcome: Result<Box<Opened>, Failure>) {
        let Holds::Next { playable, .. } = &mut self.behind.holds else { return };
        match (outcome, &mut self.behind.player) {
            (Ok(opened), Some(player)) => {
                player.hold(opened.source);
                *playable = Some(opened.playable);
            }
            _ => self.behind.holds = Holds::Refused,
        }
    }

    /// Menyiapkan Shorts berikutnya dari awal, karena pengaturannya berubah.
    fn prepare_again(&mut self) {
        if matches!(self.behind.holds, Holds::Next { .. } | Holds::Refused) {
            self.behind.clear();
        }
    }

    /// Meninggalkan deretan Shorts. Tidak ada yang tetap jalan di pojok.
    fn leave_reel(&mut self) {
        if self.reeling.is_none() {
            return;
        }
        self.stop_video();
        self.reeling = None;
        self.stash = None;
        self.retired = Some(std::mem::take(&mut self.behind));
        self.ctx.request_repaint();
    }

    /// Memasang video yang sudah siap, atau menyimpannya sampai pemutarnya
    /// terbuka.
    fn install(&mut self, source: Source, from: f64) {
        self.qualities = qualities(&source.variants);
        match &mut self.player {
            Some(player) => {
                if let Some(watching) = &mut self.watching {
                    watching.opening = false;
                }
                self.last_moved = Instant::now();
                player.load(source, from);
            }
            None => self.waiting_source = Some((source, from)),
        }
    }

    /// Menyiapkan ulang video yang sama, supaya kualitas atau suara yang baru
    /// langsung dipakai.
    fn rebuild(&mut self) {
        if let (Some(playable), Some(watching)) = (self.playable.clone(), &self.watching) {
            let (ticket, sound, stash) = (self.ticket, watching.sound, self.stash.clone());
            self.send(Request::Rebuild { ticket, playable, sound, stash });
        }
    }

    /// Memakai suara pilihan pengguna untuk video yang sedang ditonton.
    fn apply_sound(&mut self) {
        let Some(watching) = &mut self.watching else { return };
        let chosen = choose_sound(&watching.sounds, self.settings.sound.as_deref());
        if watching.sound != chosen {
            watching.sound = chosen;
            self.rebuild();
        }
    }

    /// Memasang video yang disiapkan ulang.
    fn accept_rebuilt(&mut self, source: Result<Box<Source>, String>) {
        let Some(watching) = &mut self.watching else { return };
        match source {
            // Suaranya sudah diganti lagi selagi yang ini disiapkan.
            Ok(source) if source.sound != watching.sound => {}
            Ok(source) => match (&mut self.player, &mut self.waiting_source) {
                (Some(player), _) => {
                    self.last_moved = Instant::now();
                    player.replace(*source);
                }
                (None, Some((waiting, _))) => *waiting = *source,
                (None, None) => {}
            },
            // Kualitas yang gagal disiapkan ulang tetap berganti di segmen
            // berikutnya. Suaranya tidak, jadi pilihannya dikembalikan.
            Err(_) => {
                let waiting = self.waiting_source.as_ref().map(|(source, _)| source.sound);
                let playing = self.player.as_ref().and_then(|player| player.sound()).or(waiting);
                if let Some(playing) = playing.filter(|playing| *playing != watching.sound) {
                    watching.sound = playing;
                    self.view.say(&self.ctx, "Suaranya tidak bisa diganti");
                }
            }
        }
    }

    fn apply(&mut self, action: Action) {
        match action {
            Action::Go(route) => self.go(route),
            Action::Back => {
                if let Some(route) = self.history.pop() {
                    let left = std::mem::replace(&mut self.route, route);
                    self.forward.push(left);
                    self.entered();
                }
            }
            Action::Forward => {
                if let Some(route) = self.forward.pop() {
                    let left = std::mem::replace(&mut self.route, route);
                    self.history.push(left);
                    self.entered();
                }
            }
            Action::Typed(text) => {
                self.typed = Some((text, Instant::now()));
                self.ctx.request_repaint_after(SUGGEST_SETTLE);
            }
            Action::Search(text) => self.look_for(text),
            Action::SetFilter(filter) => {
                if let Some(query) = self.search.as_ref().map(|search| search.query.clone()) {
                    self.start_search(query, filter);
                }
            }
            Action::ForgetSearches => {
                self.library.searches.clear();
                self.save_library();
            }
            Action::Watch { video, from } => self.watch(video, from),
            Action::WatchShorts { videos, index, more } => self.open_reel(Reel::of(videos, index, more)),
            Action::BrowseShorts => self.open_reel(Reel::default()),
            Action::WatchPlaylist { title, videos, index } => self.watch_playlist(title, videos, index),
            Action::PlayPlaylist(playlist) => {
                let ready = self.playlists.get(&playlist.id).and_then(|view| view.page.ready());
                match ready.map(|page| page.feed.videos().cloned().collect::<Vec<_>>()) {
                    Some(videos) => self.watch_playlist(playlist.title, videos, 0),
                    None => {
                        self.view.say(&self.ctx, "Membuka playlist");
                        self.play_when_loaded = Some(playlist.id.clone());
                        self.load_playlist(playlist.id);
                    }
                }
            }
            Action::PlayNext(video) => match &self.watching {
                None => self.watch(video, None),
                Some(watching) => {
                    let current = watching.video.clone();
                    self.queue.open(&current);
                    self.queue.add_next(video);
                    self.view.say(&self.ctx, "Diputar setelah video ini");
                }
            },
            Action::JumpTo(index) => {
                if index != self.queue.index
                    && let Some(video) = self.queue.go(index).cloned()
                {
                    self.open(video, None);
                }
            }
            Action::Dequeue(index) => self.queue.remove(index),
            Action::ClearQueue => self.queue.clear(),
            Action::OpenTab(tab) => self.open_tab(tab),
            Action::SortTab(sort) => self.sort_tab(sort),
            Action::More => self.load_more(),
            Action::MoreRelated => {
                let ticket = self.ticket;
                let Some(watching) = self.watching.as_mut().filter(|watching| !watching.loading_related) else {
                    return;
                };
                let token = watching.details.ready().and_then(|details| details.more_related.clone());
                if let Some(token) = token {
                    watching.loading_related = true;
                    self.send(Request::More { list: List::Related(ticket), token });
                }
            }
            Action::Comments => {
                let ticket = self.ticket;
                let Some(watching) = &mut self.watching else { return };
                let token = watching.details.ready().and_then(|details| details.comments.clone());
                if let Some(token) =
                    token.filter(|_| !matches!(watching.comments, Some(Load::Loading | Load::Ready(_))))
                {
                    watching.comments = Some(Load::Loading);
                    self.send(Request::Comments { ticket, part: Part::First, token });
                }
            }
            Action::MoreComments => {
                let ticket = self.ticket;
                let Some(watching) = self.watching.as_mut().filter(|watching| !watching.loading_comments) else {
                    return;
                };
                let shown = watching.comments.as_ref().and_then(Load::ready);
                if let Some(token) = shown.and_then(|comments| comments.more.clone()) {
                    watching.loading_comments = true;
                    self.send(Request::Comments { ticket, part: Part::More, token });
                }
            }
            Action::SortComments(sort) => {
                let ticket = self.ticket;
                let Some(watching) = &mut self.watching else { return };
                let Some(Load::Ready(comments)) = &mut watching.comments else { return };
                let Some((_, token)) = comments.sorts.get(sort).cloned() else { return };
                comments.list.clear();
                comments.more = None;
                watching.comment_sort = sort;
                watching.loading_comments = true;
                watching.replies.clear();
                self.send(Request::Comments { ticket, part: Part::First, token });
            }
            Action::Replies(key) => {
                let ticket = self.ticket;
                let Some(watching) = &mut self.watching else { return };
                match watching.replies.get_mut(&key) {
                    Some(view) if !matches!(view.list, Load::Failed { .. }) => view.open = !view.open,
                    _ => {
                        let view = Replies { open: true, list: Load::Loading, loading_more: false };
                        watching.replies.insert(key.clone(), view);
                        self.send(Request::Comments { ticket, part: Part::Replies(key.clone()), token: key });
                    }
                }
            }
            Action::MoreReplies(key) => {
                let ticket = self.ticket;
                let Some(view) = self.watching.as_mut().and_then(|watching| watching.replies.get_mut(&key)) else {
                    return;
                };
                let token = view.list.ready().and_then(|list| list.more.clone()).filter(|_| !view.loading_more);
                if let Some(token) = token {
                    view.loading_more = true;
                    self.send(Request::Comments { ticket, part: Part::MoreReplies(key), token });
                }
            }

            Action::TogglePause => self.toggle_pause(),
            Action::Seek(to) => self.seek(to),
            Action::SeekBy(step) => {
                let snapshot = self.snapshot();
                self.seek((snapshot.position + step).clamp(snapshot.start, snapshot.length.max(snapshot.start)));
            }
            Action::SetVolume(volume) => {
                self.settings.volume = volume.clamp(0.0, 1.0);
                self.settings.muted = false;
                self.volume_changed();
            }
            Action::ToggleMute => {
                self.settings.muted = !self.settings.muted;
                // Volume nol tidak bisa dibunyikan, jadi dinaikkan sedikit.
                if !self.settings.muted && self.settings.volume < 0.01 {
                    self.settings.volume = 0.3;
                }
                self.volume_changed();
            }
            Action::SetRate(rate) => {
                self.settings.rate = rate;
                self.settings_changed = Some(Instant::now());
                self.players().for_each(|player| player.set_rate(rate));
            }
            Action::SetQuality(quality) => {
                self.settings.quality = quality;
                self.settings_changed = Some(Instant::now());
                self.pace.set_wanted(quality);
                if quality.is_none() {
                    // Memilih otomatis lagi juga berarti mencoba lagi.
                    self.settings.load_limit = 0;
                    self.pace.set_limit(first_limit(self.canvas.as_ref()));
                }
                if let Some(player) = &self.player {
                    player.set_quality(quality);
                }
                self.rebuild();
                self.prepare_again();
            }
            Action::ToggleCaptions => {
                self.settings.captions = !self.settings.captions;
                self.settings_changed = Some(Instant::now());
                if self.settings.captions {
                    let wanted = self.settings.caption_language.clone();
                    if let Some(watching) = self.watching.as_mut().filter(|watching| watching.track.is_none()) {
                        watching.track = choose_track(&watching.tracks, wanted.as_deref());
                    }
                }
                self.load_captions();
            }
            Action::SetTrack(track) => {
                self.settings.captions = track.is_some();
                self.settings_changed = Some(Instant::now());
                if let Some(watching) = &mut self.watching
                    && let Some(chosen) = track.and_then(|track| watching.tracks.get(track))
                {
                    self.settings.caption_language = Some(chosen.language.clone());
                    if watching.track != track {
                        watching.track = track;
                        watching.cues = Load::Ready(Vec::new());
                    }
                }
                self.load_captions();
            }
            Action::SetCaptionLook(look) => {
                self.settings.caption_look = look;
                self.settings_changed = Some(Instant::now());
            }
            Action::SetSound(sound) => {
                self.settings.sound = sound;
                self.settings_changed = Some(Instant::now());
                self.apply_sound();
                self.prepare_again();
            }
            Action::Next if self.reeling.is_some() => self.step_reel(true),
            Action::Previous if self.reeling.is_some() => self.step_reel(false),
            Action::Next => self.next(),
            Action::Previous => {
                if let Some(index) = self.queue.index.checked_sub(1)
                    && let Some(video) = self.queue.go(index).cloned()
                {
                    self.open(video, None);
                }
            }
            Action::StopCountdown => self.countdown = None,
            Action::SetRepeat(on) => {
                self.repeat = on;
                // Yang sudah selesai langsung diputar lagi.
                if on && self.ended {
                    self.seek(0.0);
                }
            }
            Action::SetSleep(choice) => {
                self.sleep = choice.map(|choice| Timer::start(choice, Instant::now()));
                self.hushed = None;
                self.apply_volume();
            }
            Action::SetWide(wide) => {
                self.settings.wide = wide;
                self.settings_changed = Some(Instant::now());
                self.view.deck.to_top = true;
            }
            Action::PlaceMini(place) => {
                self.settings.mini = place;
                self.settings_changed = Some(Instant::now());
            }
            Action::SetFullscreen(on) => self.set_fullscreen(on),
            Action::Shrink => {
                self.set_fullscreen(false);
                // Halaman terakhir sebelum mulai menonton. Halaman Shorts
                // menghentikan videonya, jadi dilewati juga.
                let watched = |route: &Route| matches!(route, Route::Watch(_) | Route::Shorts(_));
                match self.history.iter().rposition(|route| !watched(route)) {
                    Some(place) => {
                        let route = self.history[place].clone();
                        self.history.truncate(place);
                        let left = std::mem::replace(&mut self.route, route);
                        self.forward = vec![left];
                        self.entered();
                    }
                    None => self.go(Route::Home),
                }
            }
            Action::CloseVideo => self.close_video(),
            Action::RetryVideo => {
                self.retries = 0;
                self.reopen(self.last_position.max(self.start_from));
            }

            Action::ToggleLater(video) => {
                let kept = self.toggle(Mark::Later(video));
                self.view.say(&self.ctx, if kept { "Disimpan di Tonton nanti" } else { "Dihapus dari Tonton nanti" });
            }
            Action::ToggleLike(video) => {
                self.toggle(Mark::Liked(video));
            }
            Action::ToggleFollow(channel) => {
                let kept = self.toggle(Mark::Following(channel));
                // Selama masuk, unggahannya baru ada setelah YouTube mencatat
                // langganannya.
                if kept && self.account.personal().is_none() {
                    self.check_subscriptions();
                }
            }
            Action::ToggleSave(playlist) => {
                self.toggle(Mark::Saved(playlist));
            }
            Action::Forget(id) => {
                self.library.forget(&id);
                self.home.suggested = self.library.suggested(SUGGESTED_ITEMS);
                self.save_library();
            }
            Action::ClearHistory => {
                self.library.clear_history();
                self.home.suggested.clear();
                self.save_library();
                self.view.say(&self.ctx, "Riwayat dihapus");
            }
            Action::CheckSubscriptions if self.account.personal().is_some() => {
                self.load_section(Section::Latest);
                self.refresh(&[Section::Channels], LATEST_AGE);
            }
            Action::CheckSubscriptions => self.check_subscriptions(),
            Action::SetNotify(on) => {
                self.settings.set_notify(on);
                self.bells_changed();
                let text = if on {
                    "Video baru diberitahukan selama aplikasi ini terbuka"
                } else {
                    "Video baru tidak diberitahukan lagi"
                };
                self.view.say(&self.ctx, text);
            }
            Action::SetBell { channel, on } => {
                self.settings.set_bell(&channel.id, on);
                self.bells_changed();
                let what = if on { "diberitahukan selama aplikasi ini terbuka" } else { "tidak diberitahukan lagi" };
                self.view.say(&self.ctx, format!("Video baru dari {} {what}", channel.name));
            }

            Action::Copy { text, note } => {
                self.ctx.copy_text(text);
                self.view.say(&self.ctx, note);
            }
            Action::OpenOutside(address) => {
                self.pause();
                system::open_address(&address);
            }
            Action::OpenLink(address) => {
                if !self.open_link(&address) {
                    system::open_address(&address);
                }
            }
            Action::SetAutoplay(on) => {
                self.settings.autoplay = on;
                if !on {
                    self.countdown = None;
                }
                self.save_settings();
            }
            Action::SetKeepHistory(on) => {
                self.settings.keep_history = on;
                self.save_settings();
            }
            Action::OpenSettings(section) => self.view.open_settings(&self.ctx, section),
            Action::SetStartMenu(on) => self.set_start_menu(on),
            Action::OpenDataFolder => {
                if let Some(folder) = self.store.folder() {
                    let _ = std::fs::create_dir_all(folder);
                    let _ = std::process::Command::new("explorer").arg(folder).spawn();
                }
            }
            Action::CheckUpdate => self.check_update(),
            Action::SetCheckUpdates(on) => {
                self.settings.check_updates = on;
                self.save_settings();
            }
            Action::SignIn => self.start_sign_in(),
            Action::CancelSignIn => self.cancel_sign_in(),
            Action::SignOut => {
                if self.account.personal().is_some() {
                    self.leave(AccountState::SignedOut);
                    self.view.say(&self.ctx, "Sudah keluar dari akun Google");
                }
            }
            Action::Retry => self.retry(),
            Action::Window(action) => {
                let command = match action {
                    WindowAction::Minimize => egui::ViewportCommand::Minimized(true),
                    WindowAction::ToggleMaximize => {
                        let maximized = self.ctx.input(|input| input.viewport().maximized.unwrap_or(false));
                        egui::ViewportCommand::Maximized(!maximized)
                    }
                    WindowAction::Close => egui::ViewportCommand::Close,
                    WindowAction::Drag => egui::ViewportCommand::StartDrag,
                    WindowAction::Resize(direction) => egui::ViewportCommand::BeginResize(direction),
                };
                self.window(command);
            }
        }
    }

    fn go(&mut self, route: Route) {
        if route == self.route {
            return;
        }
        let from = std::mem::replace(&mut self.route, route);
        self.history.push(from);
        if self.history.len() > HISTORY_KEPT {
            self.history.remove(0);
        }
        self.forward.clear();
        self.entered();
    }

    /// Dipanggil tiap halaman yang dibuka berganti: memuat isinya kalau belum
    /// ada, atau kalau tadi gagal.
    fn entered(&mut self) {
        if self.fullscreen && !matches!(self.route, Route::Watch(_) | Route::Shorts(_)) {
            self.set_fullscreen(false);
        }
        if self.reeling.is_some_and(|number| self.route != Route::Shorts(number)) {
            self.leave_reel();
        }
        // Kata pencarian tetap terlihat selama yang dibuka hasil pencariannya.
        match &self.route {
            Route::Search => {
                self.view.query = self.search.as_ref().map(|search| search.query.clone()).unwrap_or_default();
            }
            Route::Home | Route::Topic(_) | Route::Shorts(_) | Route::Subscriptions | Route::Library => {
                self.view.query.clear()
            }
            Route::Channel(_) | Route::Playlist(_) | Route::Watch(_) => {}
        }
        if self.route == Route::Home {
            self.home.suggested = self.library.suggested(SUGGESTED_ITEMS);
        }
        if self.route == Route::Subscriptions {
            self.saw_uploads();
        }
        self.load_route();
    }

    /// Memuat isi halaman yang sedang dibuka kalau belum ada, tadi gagal, atau
    /// sudah lama.
    fn load_route(&mut self) {
        let personal = self.account.personal();
        let signed = personal.is_some();
        let general = personal.is_none_or(|personal| !personal.has_home());
        match self.route.clone() {
            Route::Home => {
                self.refresh(&[Section::Home], TOPICS_AGE);
                // Saat aplikasi baru dibuka, yang lain menunggu berandanya.
                if self.loaded_at.contains_key(&Section::Latest) {
                    self.refresh(&BASICS, LATEST_AGE);
                }
                if general {
                    self.need_topics(&Topic::ALL);
                }
            }
            Route::Topic(topic) => self.need_topics(&[topic]),
            Route::Subscriptions if signed => self.refresh(&[Section::Latest, Section::Channels], LATEST_AGE),
            Route::Library if signed => self.refresh(&COLLECTION, COLLECTION_AGE),
            Route::Subscriptions => self.check_if_old(),
            Route::Channel(id) => {
                let fine = self.channels.get(&id).is_some_and(|view| !matches!(view.page, Load::Failed { .. }));
                if !fine {
                    self.load_channel(id);
                }
            }
            Route::Playlist(id) => {
                let fine = self.playlists.get(&id).is_some_and(|view| !matches!(view.page, Load::Failed { .. }));
                if !fine {
                    self.load_playlist(id);
                }
            }
            Route::Watch(id) => {
                let current = self.watching.as_ref().is_some_and(|watching| watching.video.id == id);
                if !current {
                    let video = self.known.get(&id).cloned().unwrap_or_else(|| Video { id, ..Video::default() });
                    self.queue.open(&video);
                    self.open(video, None);
                }
            }
            Route::Shorts(number) => self.enter_reel(number),
            Route::Search | Route::Library => {}
        }
    }

    /// Mencari `text`, atau langsung membukanya kalau berupa alamat YouTube.
    fn look_for(&mut self, text: String) {
        self.typed = None;
        self.suggest_number += 1;
        if self.open_link(&text) {
            self.view.query.clear();
            return;
        }
        self.view.query.clone_from(&text);
        if self.settings.keep_history {
            self.library.searched(&text);
            self.library_changed = true;
        }
        self.start_search(text, Filter::All);
        self.go(Route::Search);
    }

    /// Membuka alamat YouTube di aplikasi. Salah kalau `text` bukan alamat
    /// yang dikenal.
    fn open_link(&mut self, text: &str) -> bool {
        match parse_link(text) {
            Some(Link::Video { id, start, short }) => {
                let video = self.known.get(&id).cloned().unwrap_or_else(|| Video { id, short, ..Video::default() });
                self.watch(video, start);
            }
            Some(Link::Playlist(id)) => self.go(Route::Playlist(id)),
            Some(Link::Channel(id)) => self.go(Route::Channel(id)),
            Some(Link::Handle(handle)) => self.send(Request::Resolve(handle)),
            None => return false,
        }
        true
    }

    fn start_search(&mut self, query: String, filter: Filter) {
        self.search_id += 1;
        let id = self.search_id;
        self.search = Some(Search { id, query: query.clone(), filter, page: Load::Loading, loading_more: false });
        self.send(Request::Search { id, query, filter });
    }

    /// Meminta saran setelah ketikannya berhenti sebentar.
    fn suggest(&mut self, ctx: &egui::Context) {
        let Some((_, at)) = &self.typed else { return };
        let waited = at.elapsed();
        if waited < SUGGEST_SETTLE {
            ctx.request_repaint_after(SUGGEST_SETTLE - waited);
            return;
        }
        let Some((text, _)) = self.typed.take() else { return };
        let prefix = text.trim().to_owned();
        self.suggest_number += 1;
        if prefix.is_empty() || parse_link(&prefix).is_some() {
            self.suggestions.clear();
            return;
        }
        self.send(Request::Suggest { number: self.suggest_number, prefix });
    }

    fn watch_playlist(&mut self, title: String, videos: Vec<Video>, index: usize) {
        let Some(video) = videos.get(index).cloned() else {
            return self.view.say(&self.ctx, "Playlist ini kosong");
        };
        self.queue = Queue::playlist(title, videos, index);
        let id = video.id.clone();
        self.open(video, None);
        self.go(Route::Watch(id));
    }

    /// Memuat topik yang belum ada, kosong, tadi gagal, atau sudah lama.
    fn need_topics(&mut self, topics: &[Topic]) {
        for topic in topics {
            let fine = match self.topics.get(topic) {
                Some(Load::Ready(shelves)) => !shelves.is_empty(),
                Some(Load::Loading) => true,
                Some(Load::Failed { .. }) | None => false,
            };
            let recent = self.topics_at.get(topic).is_some_and(|at| at.elapsed() <= TOPICS_AGE);
            if !fine || !recent {
                self.load_topic(*topic);
            }
        }
    }

    /// Memuat topik. Isi lamanya tetap tampil sampai yang baru datang.
    fn load_topic(&mut self, topic: Topic) {
        self.topics_at.insert(topic, Instant::now());
        if self.topics.get(&topic).and_then(Load::ready).is_none_or(Vec::is_empty) {
            self.topics.insert(topic, Load::Loading);
        }
        self.send(Request::Topic(topic));
    }

    /// Menyusun ulang bahan beranda: dari rekomendasi akun, atau dari topik
    /// setelah semuanya datang, supaya gambar besarnya tidak berganti-ganti
    /// selama dimuat.
    fn arrange_home(&mut self) {
        let suggested = self.library.suggested(SUGGESTED_ITEMS);
        if let Some(personal) = self.account.personal().filter(|personal| personal.has_home()) {
            self.home = Home { hero: personal.top(HERO_ITEMS), suggested, news: Vec::new() };
            return;
        }
        let settled =
            Topic::ALL.iter().all(|topic| self.topics.get(topic).is_some_and(|shelves| !shelves.is_loading()));
        if settled {
            self.home = arrange(&self.topics, suggested);
        }
    }

    /// Memakai lagi akun dari terakhir kali aplikasi dibuka.
    fn reopen_account(&mut self) {
        let Some(saved) = self.store.load_account() else { return };
        let Some(session) = Session::new(saved.cookies) else { return self.store.clear_account() };
        self.engine.youtube.set_session(Some(session.clone()));
        self.session = Some(session);
        self.account = AccountState::SignedIn(Box::new(Personal::known(saved.account, saved.lists)));
    }

    /// Membuka halaman masuk Google di jendelanya sendiri.
    fn start_sign_in(&mut self) {
        if matches!(self.account, AccountState::SignedIn(_) | AccountState::SigningIn { .. }) {
            return;
        }
        self.pause();
        self.turn += 1;
        let window = login::Handle::default();
        self.sign_in = Some(window.clone());
        self.account = AccountState::SigningIn { checking: false };
        self.send(Request::SignIn { turn: self.turn, window });
    }

    fn cancel_sign_in(&mut self) {
        if !matches!(self.account, AccountState::SigningIn { .. }) {
            return;
        }
        self.turn += 1;
        if let Some(window) = self.sign_in.take() {
            window.close();
        }
        self.engine.youtube.set_session(None);
        self.account = AccountState::SignedOut;
    }

    /// Jendela masuknya selesai atau ditutup.
    fn accept_sign_in(&mut self, outcome: SignIn) {
        self.sign_in = None;
        self.window(egui::ViewportCommand::Focus);
        match outcome {
            SignIn::Signed(session) => self.welcome(session),
            SignIn::Cancelled => self.account = AccountState::SignedOut,
            SignIn::Failed(detail) => self.sign_in_failed(detail),
        }
    }

    fn sign_in_failed(&mut self, detail: String) {
        self.engine.youtube.set_session(None);
        self.account = AccountState::Failed(detail);
        // Pengaturan yang sedang terbuka menampilkan sebabnya sendiri.
        if self.view.settings_section().is_some() {
            self.view.open_settings(&self.ctx, Some(settings::Section::Account));
        } else {
            self.view.show_account(&self.ctx);
        }
    }

    /// Mencoba sesi yang baru ke YouTube.
    fn welcome(&mut self, session: Session) {
        self.engine.youtube.set_session(Some(session.clone()));
        self.account = AccountState::SigningIn { checking: true };
        self.send(Request::Welcome { turn: self.turn, session });
    }

    /// Masuk dengan `session` tanpa jendela Google. Untuk pengujian.
    #[doc(hidden)]
    pub fn sign_in_with(&mut self, session: Session) {
        self.turn += 1;
        self.welcome(session);
    }

    fn accept_welcome(&mut self, session: Session, outcome: Result<Account, Error>) {
        let known = outcome.is_ok();
        let account = match outcome {
            Ok(account) => account,
            Err(Error::SignedOut) => {
                let detail =
                    "Google menerima masuknya, tetapi YouTube tidak mengenali sesinya. Coba masuk sekali lagi.";
                return self.sign_in_failed(detail.to_owned());
            }
            // Jaringan yang terputus sebentar tidak membatalkan masuknya. Nama
            // dan fotonya ditanyakan lagi bersama bagian lain.
            Err(_) => Account { name: "Akun Google".to_owned(), ..Account::default() },
        };
        self.view.say(&self.ctx, format!("Masuk sebagai {}", account.name));
        let mut personal = Personal::known(account, Lists::default());
        self.loaded_at.clear();
        if known {
            personal.progress.insert(Section::Identity, Load::Ready(()));
            self.loaded_at.insert(Section::Identity, Instant::now());
        }
        self.session = Some(session);
        self.account = AccountState::SignedIn(Box::new(personal));
        self.follow_bells();
        self.save_account();
        self.refresh(&[Section::Home], TOPICS_AGE);
        self.refresh(&BASICS, LATEST_AGE);
        self.account_switched();
    }

    /// Berhenti memakai akun dan menghapusnya dari komputer ini. Daftar yang di
    /// komputer ini tampil lagi.
    fn leave(&mut self, state: AccountState) {
        self.turn += 1;
        self.engine.youtube.set_session(None);
        self.session = None;
        self.account = state;
        self.account_changed = false;
        self.store.clear_account();
        self.loaded_at.clear();
        self.pressed.clear();
        // Tonton nanti dan video yang disukai hanya bisa dibuka pemiliknya.
        let private = |route: &Route| matches!(route, Route::Playlist(id) if id == LATER || id == LIKED);
        self.history.retain(|route| !private(route));
        self.forward.retain(|route| !private(route));
        if private(&self.route) {
            self.route = Route::Library;
        }
        self.follow_bells();
        self.account_switched();
        self.check_if_old();
    }

    /// Menyesuaikan yang sedang tampil setelah akunnya berganti. Isi playlist
    /// dan keterangan video bergantung pada siapa yang membacanya.
    fn account_switched(&mut self) {
        self.playlists.clear();
        self.play_when_loaded = None;
        if let Some(watching) = &mut self.watching {
            watching.liked = None;
        }
        self.load_details();
        self.home = Home { suggested: self.library.suggested(SUGGESTED_ITEMS), ..Home::default() };
        self.arrange_home();
        self.load_route();
    }

    /// Memuat satu bagian akun, kecuali sedang dimuat. Isi lamanya tetap tampil
    /// sampai yang baru datang.
    fn load_section(&mut self, section: Section) {
        let turn = self.turn;
        let Some(personal) = self.account.personal_mut() else { return };
        if matches!(personal.progress.get(&section), Some(Load::Loading)) {
            return;
        }
        personal.progress.insert(section, Load::Loading);
        self.loaded_at.insert(section, Instant::now());
        self.send(Request::Section { turn, section });
    }

    /// Memuat bagian akun yang belum ada, tadi gagal, atau lebih lama dari
    /// `age`.
    fn refresh(&mut self, sections: &[Section], age: Duration) {
        for section in sections {
            let Some(personal) = self.account.personal() else { return };
            let recent = self.loaded_at.get(section).is_some_and(|at| at.elapsed() <= age);
            if !recent || personal.failure(*section).is_some() {
                self.load_section(*section);
            }
        }
    }

    fn accept_section(&mut self, section: Section, portion: Load<Portion>) {
        let Some(personal) = self.account.personal_mut() else { return };
        let progress = match portion {
            Load::Ready(portion) => {
                personal.put(section, portion, time::now());
                self.pressed.apply(personal);
                self.account_changed = true;
                Load::Ready(())
            }
            Load::Failed { offline, detail } => Load::Failed { offline, detail },
            Load::Loading => return,
        };
        personal.progress.insert(section, progress);
        let general = !personal.has_home();
        match section {
            Section::Home => {
                self.arrange_home();
                self.refresh(&BASICS, LATEST_AGE);
                if general && self.route == Route::Home {
                    self.need_topics(&Topic::ALL);
                }
            }
            Section::Channels => self.follow_bells(),
            Section::Latest => self.stream_seen = false,
            _ => {}
        }
        if !self.expects_account() {
            self.pressed.caught_up();
        }
    }

    /// Masih menunggu isi akun yang bisa jadi belum menghitung tombol yang
    /// baru ditekan.
    fn expects_account(&self) -> bool {
        self.account.personal().is_some_and(Personal::is_loading)
            || self.watching.as_ref().is_some_and(|watching| watching.details.is_loading())
    }

    /// Yang ditunjukkan sebuah tombol sekarang.
    fn is_on(&self, mark: &Mark) -> bool {
        let watching = self.watching.as_ref();
        let liked = match mark {
            Mark::Liked(video) => watching.filter(|watching| watching.video.id == video.id).and_then(|it| it.liked),
            _ => None,
        };
        liked.unwrap_or_else(|| mark.is_on(self.lists()))
    }

    fn set_mark(&mut self, mark: &Mark, on: bool) {
        if let (Mark::Liked(video), Some(watching)) = (mark, &mut self.watching)
            && watching.video.id == video.id
            && watching.liked.is_some()
        {
            watching.liked = Some(on);
        }
        match &mut self.account {
            AccountState::SignedIn(personal) => {
                personal.set(mark, on);
                self.account_changed = true;
            }
            _ => mark.set(&mut self.library.lists, on),
        }
        if let Mark::Following(channel) = mark {
            if !on {
                self.settings.bells.remove(&channel.id);
            }
            self.bells_changed();
        }
    }

    /// Menekan sebuah tombol: memasukkan ke daftar, atau mengeluarkan. Selama
    /// masuk, YouTube diberi tahu juga. Mengembalikan keadaan barunya.
    fn toggle(&mut self, mark: Mark) -> bool {
        let on = !self.is_on(&mark);
        self.set_mark(&mark, on);
        if self.account.personal().is_none() {
            self.save_library();
        } else if self.pressed.press(&mark, on) {
            self.send(Request::Mark { turn: self.turn, mark, on });
        }
        on
    }

    /// Jawaban YouTube untuk sebuah tombol.
    fn accept_mark(&mut self, mark: Mark, on: bool, done: bool) {
        let wanted = self.pressed.answered(&mark).unwrap_or(on);
        if done && self.expects_account() {
            self.pressed.settle(mark.clone(), on);
        }
        // Tombolnya sudah ditekan lagi selama ditunggu.
        if done && wanted != on {
            self.pressed.press(&mark, wanted);
            return self.send(Request::Mark { turn: self.turn, mark, on: wanted });
        }
        if !done && wanted == on {
            self.set_mark(&mark, !on);
            self.view.say(&self.ctx, "Tidak tersimpan di akun YouTube. Coba lagi.");
        }
        // Kanal yang baru dilanggani, atau yang batal dilepas, membawa
        // unggahannya.
        if matches!(mark, Mark::Following(_)) && self.is_on(&mark) {
            self.load_section(Section::Latest);
        }
    }

    fn load_channel(&mut self, id: String) {
        if self.channels.len() >= PAGES_KEPT {
            self.channels.clear();
        }
        let view = ChannelView { page: Load::Loading, tab: ChannelTab::Home, tabs: HashMap::new() };
        self.channels.insert(id.clone(), view);
        self.send(Request::Channel(id));
    }

    fn load_playlist(&mut self, id: String) {
        if self.playlists.len() >= PAGES_KEPT {
            self.playlists.clear();
        }
        self.playlists.insert(id.clone(), PlaylistView { page: Load::Loading, loading_more: false });
        self.send(Request::Playlist(id));
    }

    fn open_tab(&mut self, tab: ChannelTab) {
        let Route::Channel(id) = &self.route else { return };
        let id = id.clone();
        let Some(view) = self.channels.get_mut(&id) else { return };
        view.tab = tab;
        let known = view.tabs.get(&tab).is_some_and(|tab| !matches!(tab.feed, Load::Failed { .. }));
        let Some(page) = view.page.ready() else { return };
        if known || tab == ChannelTab::Home {
            return;
        }
        let Some((_, params)) = page.tabs.iter().find(|(found, _)| *found == tab) else { return };
        let params = params.clone();
        view.tabs.insert(tab, TabView { feed: Load::Loading, sort: 0, loading_more: false });
        self.send(Request::Tab { channel: id, tab, params });
    }

    fn sort_tab(&mut self, sort: usize) {
        let Route::Channel(id) = &self.route else { return };
        let id = id.clone();
        let Some(view) = self.channels.get_mut(&id) else { return };
        let tab = view.tab;
        let Some(shown) = view.tabs.get_mut(&tab) else { return };
        let Some(token) = shown.feed.ready().and_then(|feed| feed.sorts.get(sort)).map(|(_, token)| token.clone())
        else {
            return;
        };
        shown.sort = sort;
        shown.loading_more = true;
        self.send(Request::More { list: List::Tab { channel: id, tab, sort, fresh: true }, token });
    }

    /// Meminta lanjutan daftar di halaman yang sedang dibuka.
    fn load_more(&mut self) {
        let (list, token) = match &self.route {
            Route::Search => {
                let Some(search) = self.search.as_mut().filter(|search| !search.loading_more) else { return };
                let Some(token) = search.page.ready().and_then(|page| page.feed.more.clone()) else { return };
                search.loading_more = true;
                (List::Search(search.id), token)
            }
            Route::Channel(id) => {
                let Some(view) = self.channels.get_mut(id) else { return };
                let tab = view.tab;
                let Some(shown) = view.tabs.get_mut(&tab).filter(|shown| !shown.loading_more) else { return };
                let Some(token) = shown.feed.ready().and_then(|feed| feed.feed.more.clone()) else { return };
                shown.loading_more = true;
                (List::Tab { channel: id.clone(), tab, sort: shown.sort, fresh: false }, token)
            }
            Route::Playlist(id) => {
                let Some(view) = self.playlists.get_mut(id).filter(|view| !view.loading_more) else { return };
                let Some(token) = view.page.ready().and_then(|page| page.feed.more.clone()) else { return };
                view.loading_more = true;
                (List::Playlist(id.clone()), token)
            }
            Route::Home | Route::Subscriptions | Route::Library => {
                let section = match self.route {
                    Route::Home => Section::Home,
                    Route::Subscriptions => Section::Latest,
                    _ => Section::History,
                };
                let stream = self.account.personal_mut().and_then(|personal| personal.stream_mut(section));
                let Some(stream) = stream.filter(|stream| !stream.loading_more) else { return };
                let Some(token) = stream.more.clone() else { return };
                stream.loading_more = true;
                (List::Account { turn: self.turn, section }, token)
            }
            Route::Topic(_) | Route::Watch(_) | Route::Shorts(_) => return,
        };
        self.send(Request::More { list, token });
    }

    fn retry(&mut self) {
        match self.route.clone() {
            Route::Home | Route::Topic(_) | Route::Subscriptions | Route::Library => self.load_route(),
            Route::Search => {
                if let Some((query, filter)) = self.search.as_ref().map(|search| (search.query.clone(), search.filter))
                {
                    self.start_search(query, filter);
                }
            }
            Route::Channel(id) => match self.channels.get(&id) {
                Some(view) if view.page.ready().is_some() => self.open_tab(view.tab),
                _ => self.load_channel(id),
            },
            Route::Playlist(id) => self.load_playlist(id),
            Route::Shorts(number) => {
                if let Some(watching) = &mut self.watching
                    && matches!(watching.details, Load::Failed { .. })
                {
                    watching.details = Load::Loading;
                    self.load_details();
                }
                self.extend_reel(number);
            }
            Route::Watch(_) => {}
        }
    }

    /// Memeriksa unggahan semua kanal langganan di komputer ini.
    fn check_subscriptions(&mut self) {
        // Yang sedang berjalan belum tentu menanyakan semuanya.
        self.check_again = self.checking.is_some();
        let channels = self.library.lists.channels.clone();
        self.check_uploads(Check::Everything, channels, usize::MAX);
    }

    /// Seperti [`App::check_subscriptions`], kalau sudah lama tidak diperiksa.
    /// Tidak selama masuk, karena daftar itu tidak tampil.
    fn check_if_old(&mut self) {
        let age = time::now().saturating_sub(self.library.lists.latest_at);
        let running = self.checking == Some(Check::Everything);
        if self.account.personal().is_none() && age > LATEST_AGE.as_secs() && !running {
            self.check_subscriptions();
        }
    }

    fn check_uploads(&mut self, check: Check, channels: Vec<Channel>, most: usize) {
        self.news_due = Instant::now() + NEWS_EVERY;
        if channels.is_empty() || self.checking.is_some() {
            return;
        }
        self.checking = Some(check);
        self.send(Request::Uploads { check, channels, memory: self.news.memory.clone(), most });
    }

    fn accept_uploads(&mut self, check: Check, checked: Checked) {
        self.checking = None;
        let again = std::mem::take(&mut self.check_again);
        // Tidak ada satu pun yang menjawab berarti internetnya terputus.
        if checked.uploads.is_empty() {
            self.news_due = Instant::now() + NEWS_RETRY;
            return;
        }
        let now = time::now();
        self.library.lists.add_latest(checked.uploads);
        self.library_changed = true;
        if check == Check::Everything {
            self.library.lists.latest_at = now;
        }
        if check != Check::Started {
            self.news.checked = now;
        }
        if !self.news.memory.is_empty() {
            self.news.memory = checked.memory;
            self.follow_bells();
            self.news_due = self.news_due.max(Instant::now() + NEWS_PAUSE);
            self.tell(checked.fresh);
            self.save_news();
        }
        if again && self.account.personal().is_none() {
            self.check_subscriptions();
        }
    }

    /// Memeriksa kanal yang loncengnya menyala, kalau sudah waktunya. Berjalan
    /// juga selama jendelanya diperkecil.
    fn follow_news(&mut self, ctx: &egui::Context) {
        if self.checking.is_some() || self.news.memory.is_empty() {
            return;
        }
        let wait = self.news_due.saturating_duration_since(Instant::now());
        if !wait.is_zero() {
            return ctx.request_repaint_after(wait);
        }
        let everyone = until_due(self.news.checked, NEWS_EVERY, time::now()).is_zero();
        if everyone && self.account.personal().is_none() {
            return self.check_subscriptions();
        }
        let memory = &self.news.memory;
        let due = |id: &str| if everyone { memory.follows(id) } else { memory.is_unasked(id) };
        let channels = self.lists().channels.iter().filter(|channel| due(&channel.id)).cloned().collect();
        self.check_uploads(if everyone { Check::Ringing } else { Check::Started }, channels, NEWS_MOST);
    }

    /// Menyamakan ingatannya dengan kanal yang loncengnya menyala, dan
    /// menentukan kapan diperiksa lagi. Kanal yang belum pernah dibaca
    /// diperiksa segera, supaya unggahan sesudah ini dikenali sebagai yang
    /// baru.
    fn follow_bells(&mut self) {
        let lists = self.account.personal().map_or(&self.library.lists, |personal| &personal.lists);
        let ringing = lists.channels.iter().map(|channel| channel.id.as_str()).filter(|id| self.settings.rings(id));
        self.news.memory.follow(ringing);
        let memory = &self.news.memory;
        self.news.unseen.retain(|unseen| memory.follows(&unseen.channel));
        let wait =
            if memory.has_unasked() { Duration::ZERO } else { until_due(self.news.checked, NEWS_EVERY, time::now()) };
        self.news_due = Instant::now() + wait;
    }

    fn bells_changed(&mut self) {
        self.save_settings();
        self.follow_bells();
        self.save_news();
    }

    /// Memberitahukan video baru yang belum dilihat pengguna.
    fn tell(&mut self, mut fresh: Vec<Video>) {
        let personal = self.account.personal();
        // Daftar di komputer ini sudah memuatnya, dan sedang dilihat.
        let looking =
            self.route == Route::Subscriptions && self.ctx.input(|input| input.viewport().focused == Some(true));
        if looking && personal.is_none() {
            return;
        }
        let listed = personal.filter(|_| self.stream_seen).map(|personal| &personal.latest);
        fresh.retain(|video| {
            let same = |other: &Video| other.id == video.id;
            let seen = listed.is_some_and(|latest| latest.videos.iter().chain(&latest.shorts).any(same));
            let watched = self.library.share(&video.id).is_some()
                || self.watching.as_ref().is_some_and(|watching| same(&watching.video));
            let follows = video.owner.id.as_deref().is_some_and(|channel| self.news.memory.follows(channel));
            follows && !watched && !seen
        });
        if fresh.is_empty() {
            return;
        }
        for video in fresh.iter().rev() {
            self.news.arrived(video);
        }
        // Daftar akunnya dimuat ulang supaya sudah memuat video itu saat
        // halamannya dibuka.
        if self.route != Route::Subscriptions {
            self.load_section(Section::Latest);
        }
        if self.store.wants_start_menu(&self.settings) {
            self.notices.extend(Notice::gather(fresh));
        } else {
            self.view.say(&self.ctx, toast::summary(&fresh));
        }
    }

    /// Halaman Langganan sedang dilihat pengguna.
    fn saw_uploads(&mut self) {
        self.stream_seen = true;
        if !self.news.unseen.is_empty() {
            self.news.unseen.clear();
            self.save_news();
        }
    }

    /// Meneruskan notifikasi yang menunggu ke Windows. Bunyinya dimatikan
    /// selama ada video yang diputar.
    fn show_notices(&mut self) {
        if self.notices.is_empty() {
            return;
        }
        let notices = std::mem::take(&mut self.notices);
        // Jendela pemeriksa tidak boleh memunculkan apa pun di layar.
        if self.held {
            return;
        }
        let quiet = self.snapshot().state == State::Playing;
        let toasts = self.toasts.get_or_insert_with(|| {
            let ctx = self.ctx.clone();
            Toasts::new(Arc::clone(&self.engine), move || ctx.request_repaint())
        });
        toasts.show(notices, quiet);
    }

    /// Membuka video yang notifikasinya diklik, di jendela yang dibawa ke
    /// depan, dan menutup Pengaturan yang menghalanginya. Notifikasi tentang
    /// beberapa video membuka halaman Langganan.
    #[doc(hidden)]
    pub fn open_notice(&mut self, notice: Notice) {
        self.window(egui::ViewportCommand::Minimized(false));
        self.window(egui::ViewportCommand::Focus);
        self.view.close_settings();
        self.apply(match notice {
            Notice::Video(video) => Action::Watch { video, from: None },
            Notice::Several(_) => Action::Go(Route::Subscriptions),
        });
    }

    /// Mencari versi baru aplikasi. Versi baru yang sudah diketahui tetap
    /// tampil selama itu.
    fn check_update(&mut self) {
        self.update_due = Instant::now() + UPDATE_EVERY;
        if self.update == UpdateState::Checking {
            return;
        }
        if !matches!(self.update, UpdateState::Newer(_)) {
            self.update = UpdateState::Checking;
        }
        self.send(Request::Update);
    }

    fn accept_update(&mut self, found: Result<String, String>) {
        let Ok(found) = found else {
            self.update_due = Instant::now() + UPDATE_RETRY;
            if self.update == UpdateState::Checking {
                self.update = UpdateState::Failed;
            }
            return;
        };
        let newer = update::is_newer(&found, update::RUNNING);
        self.update = if newer { UpdateState::Newer(found.clone()) } else { UpdateState::Latest };
        self.settings.update_checked = time::now();
        self.settings.update_found = Some(found);
        self.save_settings();
    }

    fn toggle_pause(&mut self) {
        let snapshot = self.snapshot();
        let Some(player) = &self.player else { return };
        if snapshot.state == State::Playing {
            player.pause();
            self.record(&snapshot);
        } else {
            self.countdown = None;
            self.ended = false;
            player.play();
        }
    }

    fn pause(&self) {
        if let Some(player) = &self.player {
            player.pause();
        }
    }

    fn seek(&mut self, to: f64) {
        self.countdown = None;
        self.ended = false;
        self.last_moved = Instant::now();
        let ended = self.snapshot().state == State::Ended;
        if let Some(player) = &self.player {
            player.seek(to);
            if ended {
                player.play();
            }
        }
    }

    fn volume_changed(&mut self) {
        self.settings_changed = Some(Instant::now());
        self.apply_volume();
    }

    fn apply_volume(&mut self) {
        let (volume, muted) = (self.volume(), self.settings.muted);
        self.players().for_each(|player| player.set_volume(volume, muted));
    }

    /// Volume untuk pemutar: pilihan pengguna, dipelankan menjelang akhir timer
    /// tidur.
    fn volume(&self) -> f32 {
        if self.hushed.is_some() {
            return 0.0;
        }
        let left = self.sleep.and_then(|timer| timer.left(Instant::now()));
        self.settings.volume * left.map_or(1.0, sleep::loudness)
    }

    fn set_fullscreen(&mut self, on: bool) {
        if on == self.fullscreen {
            return;
        }
        if on {
            let Some(id) = self.watching.as_ref().map(|watching| watching.video.id.clone()) else { return };
            self.fullscreen = true;
            if self.reeling.is_none() {
                self.go(Route::Watch(id));
            }
        }
        self.fullscreen = on;
        self.window(egui::ViewportCommand::Fullscreen(on));
    }

    /// Memindahkan jendela atau mengubah ukurannya.
    fn window(&self, command: egui::ViewportCommand) {
        if !self.held {
            self.ctx.send_viewport_cmd(command);
        }
    }

    /// Setelah ini layar penuh dan tombol jendela hanya mengubah isi jendela.
    /// Untuk pemeriksa di `examples`, yang jendelanya di luar layar dan tidak
    /// boleh muncul di monitor.
    pub fn hold_window(&mut self) {
        self.held = true;
    }

    fn close_video(&mut self) {
        self.stop_video();
        self.queue.clear();
        self.save_library();
        if matches!(self.route, Route::Watch(_)) {
            self.apply(Action::Shrink);
        }
    }

    /// Menghentikan videonya dan mencatat sampai mana ditonton.
    fn stop_video(&mut self) {
        let snapshot = self.snapshot();
        self.record(&snapshot);
        if self.stops_at_the_end() {
            self.sleep = None;
        }
        self.ticket = self.new_ticket();
        self.watching = None;
        self.playable = None;
        self.waiting_source = None;
        self.countdown = None;
        self.sharpen_at = None;
        self.details_at = None;
        self.qualities.clear();
        if let Some(player) = &mut self.player {
            player.unload();
        }
    }

    /// Meminta isi subtitle yang dipilih, kalau subtitle menyala dan isinya
    /// belum ada.
    fn load_captions(&mut self) {
        let ticket = self.ticket;
        let Some(watching) = self.watching.as_mut().filter(|_| self.settings.captions) else { return };
        let empty = watching.cues.ready().is_none_or(Vec::is_empty) && !watching.cues.is_loading();
        let Some(index) = watching.track.filter(|_| empty) else { return };
        let Some(track) = watching.tracks.get(index).cloned() else { return };
        watching.cues = Load::Loading;
        self.send(Request::Captions { ticket, index, track });
    }

    fn set_start_menu(&mut self, on: bool) {
        self.settings.start_menu = Some(on);
        self.save_settings();
        let shortcut = identity::shortcut_path(identity::SHORTCUT_NAME);
        let exe = std::env::current_exe().ok();
        let _ = thread::Builder::new().name("bftx-video-pintasan".to_owned()).spawn(move || {
            let Some(shortcut) = shortcut else { return };
            match (on, exe) {
                (true, Some(exe)) => {
                    let _ = identity::ensure_shortcut(&shortcut, &exe, identity::APP_ID, &identity::CLICK_CLASS);
                }
                (false, _) => {
                    let _ = identity::remove_shortcut(&shortcut);
                }
                (true, None) => {}
            }
        });
    }

    /// Tombol dari kontrol media Windows.
    fn media_command(&mut self, command: Command, snapshot: &Snapshot) {
        match command {
            Command::Play if snapshot.state != State::Playing => self.toggle_pause(),
            Command::Pause if snapshot.state == State::Playing => self.toggle_pause(),
            Command::Play | Command::Pause => {}
            Command::Next => self.apply(Action::Next),
            Command::Previous => self.apply(Action::Previous),
            Command::Seek(to) => self.seek(to),
        }
    }

    /// Mendaftarkan jendela ke kontrol media Windows, sekali saja. Windows
    /// menahan jendelanya sekitar 40 milidetik untuk ini, jadi ditunggu sampai
    /// video pertama berjalan. Saat dibuka, gambarnya masih berpindah dari
    /// kartunya dan akan tersendat.
    fn attach_media(&mut self, window: isize) {
        if self.media_tried || !matches!(self.snapshot().state, State::Playing | State::Paused) {
            return;
        }
        self.media_tried = true;
        let repaint = self.ctx.clone();
        self.media = MediaControls::attach(window, move || repaint.request_repaint()).ok();
    }

    /// Mencatat ukuran jendela dan dibesarkan atau tidaknya, untuk dibuka
    /// dengan ukuran yang sama lain kali. Ukuran layar penuh tidak dicatat.
    fn follow_window(&mut self, ctx: &egui::Context) {
        let (inner, maximized, fullscreen) = ctx.input(|input| {
            let viewport = input.viewport();
            (viewport.inner_rect, viewport.maximized, viewport.fullscreen.unwrap_or(false))
        });
        let Some(maximized) = maximized else { return };
        if fullscreen || self.fullscreen {
            return;
        }
        let mut changed = maximized != self.settings.maximized;
        self.settings.maximized = maximized;
        if let Some(inner) = inner.filter(|_| !maximized) {
            let size = [inner.width().round(), inner.height().round()];
            changed |= self.settings.window != Some(size);
            self.settings.window = Some(size);
        }
        if changed {
            self.settings_changed = Some(Instant::now());
        }
    }

    fn save_settings(&mut self) {
        self.settings_changed = None;
        self.settings.speed = self.pace.speed();
        // Kalau gagal, pengaturan hanya tidak diingat. Aplikasi tetap jalan.
        let _ = self.store.save_settings(&self.settings);
    }

    fn save_library(&mut self) {
        self.library_changed = false;
        self.library_written = Instant::now();
        let _ = self.store.save_library(&self.library);
    }

    fn save_news(&mut self) {
        if self.news != self.news_written {
            let _ = self.store.save_news(&self.news);
            self.news_written = self.news.clone();
        }
    }

    fn save_account(&mut self) {
        self.account_changed = false;
        self.account_written = Instant::now();
        let (Some(session), Some(personal)) = (&self.session, self.account.personal()) else { return };
        let saved = SavedAccount {
            cookies: session.cookies().to_vec(),
            account: personal.account.clone(),
            lists: personal.lists.clone(),
        };
        let _ = self.store.save_account(&saved);
    }

    /// Menulis semua yang belum tersimpan, saat jendelanya ditutup.
    pub fn save(&mut self) {
        let snapshot = self.snapshot();
        if self.watching.is_some() {
            self.record(&snapshot);
        }
        if self.library_changed {
            self.save_library();
        }
        if self.account_changed {
            self.save_account();
        }
        self.save_settings();
    }

    /// Menjalankan permintaan di utas sendiri, supaya jendela tidak menunggu
    /// jaringan. Jawabannya diambil [`App::tick`].
    fn send(&mut self, request: Request) {
        let engine = Arc::clone(&self.engine);
        let pace = Arc::clone(&self.pace);
        let sender = self.for_arrivals.clone();
        let ctx = self.ctx.clone();
        let work = request.clone();
        let spawned = thread::Builder::new().name("bftx-video-muat".to_owned()).spawn(move || {
            let _ = sender.send(work.run(&engine, &pace));
            ctx.request_repaint();
        });
        if let Err(err) = spawned {
            self.accept(request.failed(&err.to_string()));
        }
    }

    /// Menyimpan jawaban dari utas pemuat. Jawaban untuk video, pencarian, atau
    /// halaman yang sudah diganti dilewati.
    fn accept(&mut self, arrival: Arrival) {
        match arrival {
            Arrival::Topic(topic, shelves) => {
                // Topik yang gagal dimuat ulang tidak menghapus isi lamanya.
                let keep =
                    matches!(shelves, Load::Failed { .. }) && self.topics.get(&topic).and_then(Load::ready).is_some();
                if !keep {
                    self.topics.insert(topic, shelves);
                }
                self.arrange_home();
            }
            Arrival::Search { id, page } => {
                if let Some(search) = self.search.as_mut().filter(|search| search.id == id) {
                    search.page = page;
                }
            }
            Arrival::Suggest { number, list } => {
                if number == self.suggest_number {
                    self.suggestions = list;
                }
            }
            Arrival::Channel { id, page } => {
                let Some(view) = self.channels.get_mut(&id) else { return };
                view.page = page;
                // Kanal tanpa rak di berandanya langsung membuka tab video.
                let first = view.page.ready().and_then(|page| {
                    let empty = page.shelves.iter().all(|shelf| shelf.items.is_empty());
                    page.tabs.iter().map(|(tab, _)| *tab).find(|tab| *tab != ChannelTab::Home).filter(|_| empty)
                });
                if let Some(tab) = first.filter(|_| self.route == Route::Channel(id)) {
                    self.open_tab(tab);
                }
            }
            Arrival::Tab { channel, tab, mut feed } => {
                let Some(view) = self.channels.get_mut(&channel) else { return };
                if let (Load::Ready(page), Load::Ready(feed)) = (&view.page, &mut feed) {
                    credit(&mut feed.feed.items, &page.channel.as_owner());
                }
                if let Some(shown) = view.tabs.get_mut(&tab) {
                    shown.feed = feed;
                }
            }
            Arrival::Playlist { id, page } => {
                let Some(view) = self.playlists.get_mut(&id) else { return };
                view.page = page;
                if self.play_when_loaded.as_ref() != Some(&id) {
                    return;
                }
                self.play_when_loaded = None;
                match view.page.ready().map(|page| (page.playlist.title.clone(), page.feed.videos().cloned().collect()))
                {
                    Some((title, videos)) => self.watch_playlist(title, videos, 0),
                    None => self.view.say(&self.ctx, "Playlist ini tidak bisa dibuka"),
                }
            }
            Arrival::More { list, feed } => self.accept_more(list, feed),
            Arrival::Reel { number, answer } => self.accept_reel(number, answer),
            Arrival::Open { ticket, outcome } if ticket == self.ticket => self.accept_video(outcome),
            Arrival::Open { ticket, outcome } if matches!(&self.behind.holds, Holds::Next { ticket: next, .. } if *next == ticket) =>
            {
                self.accept_prepared(outcome);
            }
            Arrival::Rebuild { ticket, source } if ticket == self.ticket => self.accept_rebuilt(source),
            Arrival::Details { ticket, signed, details }
                if ticket == self.ticket && signed == self.account.personal().is_some() =>
            {
                self.accept_details(details);
            }
            Arrival::Comments { ticket, part, comments } if ticket == self.ticket => {
                self.accept_comments(part, comments);
            }
            Arrival::Captions { ticket, index, cues } if ticket == self.ticket => {
                if let Some(watching) = self.watching.as_mut().filter(|watching| watching.track == Some(index)) {
                    if matches!(cues, Load::Failed { .. }) {
                        self.view.say(&self.ctx, "Subtitle tidak bisa dimuat");
                    }
                    watching.cues = cues;
                }
            }
            // Jawaban untuk video yang sudah diganti.
            Arrival::Open { .. }
            | Arrival::Rebuild { .. }
            | Arrival::Details { .. }
            | Arrival::Comments { .. }
            | Arrival::Captions { .. } => {}
            Arrival::Uploads { check, checked } => self.accept_uploads(check, checked),
            Arrival::Update(found) => self.accept_update(found),
            Arrival::SignIn { turn, outcome } if turn == self.turn => self.accept_sign_in(outcome),
            Arrival::Welcome { turn, session, outcome } if turn == self.turn => self.accept_welcome(session, outcome),
            Arrival::Section { turn, section, portion } if turn == self.turn => self.accept_section(section, portion),
            Arrival::Mark { turn, mark, on, done } if turn == self.turn => self.accept_mark(mark, on, done),
            // Jawaban untuk akun yang sudah ditinggalkan.
            Arrival::SignIn { .. } | Arrival::Welcome { .. } | Arrival::Section { .. } | Arrival::Mark { .. } => {}
            Arrival::Resolve(Ok(id)) => self.go(Route::Channel(id)),
            Arrival::Resolve(Err(_)) => self.view.say(&self.ctx, "Kanal itu tidak ditemukan"),
            Arrival::Player(outcome) => {
                self.opening_player = false;
                match outcome {
                    Ok(mut player) => {
                        self.set_up(&mut player);
                        self.player = Some(player);
                        if let Some((source, from)) = self.waiting_source.take() {
                            self.install(source, from);
                        }
                    }
                    Err(message) => {
                        self.waiting_source = None;
                        if let Some(watching) = &mut self.watching {
                            watching.opening = false;
                            watching.failure = Some(message.into());
                        }
                    }
                }
            }
            Arrival::Behind(outcome) => {
                let Ok(mut player) = outcome else { return };
                // Deretannya sudah ditinggalkan selagi pemutarnya dibuka.
                if self.reeling.is_none() || self.behind.player.is_some() {
                    return discard(Some(player));
                }
                self.set_up(&mut player);
                self.behind.player = Some(player);
                self.behind.screen = self.canvas.clone().map(Screen::new);
            }
        }
    }

    fn accept_more(&mut self, list: List, feed: Result<Feed, String>) {
        let broken = feed.is_err();
        // Lanjutan yang gagal menutup daftarnya, supaya tidak diminta terus.
        let mut feed = feed.unwrap_or_default();
        match list {
            List::Search(id) => {
                let Some(search) = self.search.as_mut().filter(|search| search.id == id) else { return };
                search.loading_more = false;
                if let Load::Ready(page) = &mut search.page {
                    append(&mut page.feed, feed);
                }
            }
            List::Tab { channel, tab, sort, fresh } => {
                let Some(view) = self.channels.get_mut(&channel) else { return };
                if let Load::Ready(page) = &view.page {
                    credit(&mut feed.items, &page.channel.as_owner());
                }
                let Some(shown) = view.tabs.get_mut(&tab).filter(|shown| shown.sort == sort) else { return };
                shown.loading_more = false;
                if let Load::Ready(shown) = &mut shown.feed {
                    if fresh && !broken {
                        shown.feed = feed;
                    } else {
                        append(&mut shown.feed, feed);
                    }
                }
            }
            List::Playlist(id) => {
                let Some(view) = self.playlists.get_mut(&id) else { return };
                view.loading_more = false;
                if let Load::Ready(page) = &mut view.page {
                    append(&mut page.feed, feed);
                }
            }
            List::Account { turn, section } => {
                let personal = self.account.personal_mut().filter(|_| turn == self.turn);
                let stream = personal.and_then(|personal| personal.stream_mut(section));
                // Deretan yang sementara itu dimuat ulang tidak disambung.
                let Some(stream) = stream.filter(|stream| stream.loading_more) else { return };
                stream.extend(feed);
            }
            List::Related(ticket) => {
                let Some(watching) = self.watching.as_mut().filter(|_| ticket == self.ticket) else { return };
                watching.loading_related = false;
                if let Load::Ready(details) = &mut watching.details {
                    details.more_related = feed.more.take();
                    let mut seen: HashSet<String> = details.related.iter().map(|video| video.id.clone()).collect();
                    let videos = feed.items.into_iter().filter_map(|item| match item {
                        Item::Video(video) if !video.short => Some(video),
                        _ => None,
                    });
                    details.related.extend(videos.filter(|video| seen.insert(video.id.clone())));
                }
            }
        }
        if broken {
            self.view.say(&self.ctx, "Lanjutannya tidak bisa dimuat");
        }
    }

    fn accept_video(&mut self, outcome: Result<Box<Opened>, Failure>) {
        let Some(watching) = &mut self.watching else { return };
        let opened = match outcome {
            Ok(opened) => *opened,
            Err(failure) => {
                watching.opening = false;
                watching.failure = Some(failure);
                return;
            }
        };
        let stream = &opened.playable.stream;
        // Siaran langsung selalu mulai dari yang terkini, dan video yang
        // hampir selesai diulang dari awal.
        let end = stream.seconds.map_or(f64::MAX, |seconds| f64::from(seconds) - 5.0);
        let from = if stream.live || self.start_from >= end { 0.0 } else { self.start_from };
        self.describe(&opened.playable, opened.source.sound);
        self.playable = Some(opened.playable);
        self.install(opened.source, from);
        self.load_captions();
        // Pilihannya bisa berubah selagi videonya dibuka.
        self.apply_sound();
    }

    /// Melengkapi yang ditonton dengan keterangan dari video yang sudah
    /// terbuka. `sound` suara yang dipasang.
    fn describe(&mut self, playable: &Playable, sound: usize) {
        let Some(watching) = &mut self.watching else { return };
        let stream = &playable.stream;
        // Video yang dibuka dari alamat belum punya keterangan apa-apa.
        let video = &mut watching.video;
        if video.title.is_empty() {
            video.title.clone_from(&stream.title);
        }
        if video.owner.name.is_empty() {
            video.owner.name.clone_from(&stream.channel);
        }
        if video.owner.id.is_none() {
            video.owner.id.clone_from(&stream.channel_id);
        }
        if video.seconds.is_none() {
            video.seconds = stream.seconds;
        }
        self.known.insert(video.id.clone(), video.clone());
        if let Some(reel) = self.reeling.and_then(|number| self.reels.get_mut(&number)) {
            reel.learn(video);
        }
        watching.storyboard.clone_from(&stream.storyboard);
        if watching.tracks.is_empty() {
            watching.tracks.clone_from(&stream.captions);
            watching.track = choose_track(&watching.tracks, self.settings.caption_language.as_deref());
        }
        watching.sounds.clone_from(&playable.master.sounds);
        watching.sound = sound;
    }

    fn accept_details(&mut self, details: Load<Details>) {
        let Some(watching) = &mut self.watching else { return };
        // Keterangan yang gagal dimuat ulang tidak menghapus yang lama.
        if matches!(details, Load::Failed { .. }) && watching.details.ready().is_some() {
            return;
        }
        let mut following = None;
        if let Load::Ready(details) = &details {
            let chosen = self.pressed.chosen(&Mark::Liked(watching.video.clone()));
            watching.liked = details.liked.map(|liked| chosen.unwrap_or(liked));
            let channel = Mark::Following(details.channel.clone());
            let chosen = self.pressed.chosen(&channel);
            // Halaman tanpa keterangan kanal tidak mengatakan apa-apa tentang
            // langganannya.
            let subscribed = details.subscribed.filter(|_| !details.channel.id.is_empty());
            following = subscribed.map(|on| (channel, chosen.unwrap_or(on)));
            let video = &mut watching.video;
            if video.title.is_empty() {
                video.title.clone_from(&details.title);
            }
            if !details.channel.id.is_empty() {
                video.owner = details.channel.as_owner();
            }
            if video.views.is_none() {
                video.views = details.views.as_deref().map(short_views);
            }
            if video.published.is_none() {
                video.published.clone_from(&details.age);
            }
            self.known.insert(video.id.clone(), video.clone());
            if let Some(reel) = self.reeling.and_then(|number| self.reels.get_mut(&number)) {
                reel.learn(video);
            } else if self.settings.keep_history {
                self.library.remember_related(&video.id, &details.related);
                self.library_changed = true;
            }
        }
        watching.details = details;
        // Daftar kanalnya disamakan dengan yang dikatakan YouTube di sini.
        if let Some((channel, on)) = following.filter(|(channel, on)| channel.is_on(self.lists()) != *on) {
            self.set_mark(&channel, on);
        }
        if !self.expects_account() {
            self.pressed.caught_up();
        }
    }

    fn accept_comments(&mut self, part: Part, comments: Load<Comments>) {
        let Some(watching) = &mut self.watching else { return };
        match part {
            Part::First => {
                watching.loading_comments = false;
                // Jawaban untuk urutan lain tidak selalu mengulang pilihan
                // urutannya.
                let known = watching
                    .comments
                    .as_ref()
                    .and_then(Load::ready)
                    .map(|known| (known.sorts.clone(), known.total.clone()));
                let mut comments = comments;
                if let (Load::Ready(fresh), Some((sorts, total))) = (&mut comments, known) {
                    if fresh.sorts.is_empty() {
                        fresh.sorts = sorts;
                    }
                    if fresh.total.is_none() {
                        fresh.total = total;
                    }
                }
                watching.comments = Some(comments);
            }
            Part::More => {
                watching.loading_comments = false;
                if let Some(Load::Ready(shown)) = &mut watching.comments {
                    extend(shown, comments);
                }
            }
            Part::Replies(key) => {
                if let Some(view) = watching.replies.get_mut(&key) {
                    view.list = comments;
                }
            }
            Part::MoreReplies(key) => {
                if let Some(view) = watching.replies.get_mut(&key) {
                    view.loading_more = false;
                    if let Load::Ready(shown) = &mut view.list {
                        extend(shown, comments);
                    }
                }
            }
        }
    }

    /// Folder data, kalau ada.
    pub fn data_folder(&self) -> Option<&Path> {
        self.store.folder()
    }

    /// Menjalankan `action` seolah-olah diminta dari jendela. Dipakai program
    /// pemeriksa.
    pub fn perform(&mut self, action: Action) {
        self.apply(action);
    }
}

/// Pilihan kualitas sebuah video, dari yang terbesar.
fn qualities(variants: &[Variant]) -> Vec<u32> {
    let mut qualities: Vec<u32> = variants.iter().rev().map(|variant| variant.quality).collect();
    qualities.dedup();
    qualities
}

/// Menyambung `more` ke `feed`, tanpa mengulang yang sudah ada.
fn append(feed: &mut Feed, more: Feed) {
    let key = |item: &Item| match item {
        Item::Video(video) => video.id.clone(),
        Item::Playlist(playlist) => playlist.id.clone(),
        Item::Channel(channel) => channel.id.clone(),
    };
    let mut seen: HashSet<String> = feed.items.iter().map(key).collect();
    feed.items.extend(more.items.into_iter().filter(|item| seen.insert(key(item))));
    feed.more = more.more;
}

fn extend(shown: &mut Comments, more: Load<Comments>) {
    match more {
        Load::Ready(more) => {
            shown.list.extend(more.list);
            shown.more = more.more;
        }
        _ => shown.more = None,
    }
}

impl window::Program for App {
    fn logic(&mut self, ctx: &egui::Context, frame: &window::Frame) {
        self.attach_media(frame.handle());
        self.tick(ctx);
        self.show_notices();
    }

    fn ui(&mut self, ui: &mut egui::Ui) {
        self.frame(ui);
    }

    fn background(&self) -> egui::Color32 {
        theme::BG
    }

    fn closing(&mut self) {
        self.save();
        if let Some(toasts) = &self.toasts {
            toasts.clear();
        }
        // Gambar videonya dilepas sebelum penggambar jendelanya.
        self.screen = None;
        self.player = None;
        self.behind = Behind::default();
        self.retired = None;
    }
}

#[cfg(test)]
mod tests {
    use bftx_video_core::model::{Broadcast, Owner};

    use super::*;

    fn video(id: &str) -> Video {
        Video { id: id.to_owned(), title: id.to_owned(), seconds: Some(200), ..Video::default() }
    }

    #[test]
    fn window_title_follows_the_video() {
        assert_eq!(window_title(None), "BFTX Video");
        let mut shown = video("Kereta malam");
        assert_eq!(window_title(Some(&shown)), "Kereta malam");
        shown.owner = Owner { name: "Senja Kala".to_owned(), ..Owner::default() };
        assert_eq!(window_title(Some(&shown)), "Kereta malam \u{00B7} Senja Kala");
        shown.title.clear();
        assert_eq!(window_title(Some(&shown)), "BFTX Video");
    }

    #[test]
    fn a_refusal_is_unexplained_only_without_a_cause() {
        let refused = |status: &str, reason: &str| {
            failure(&Error::Unplayable { status: status.to_owned(), reason: reason.to_owned() })
        };
        let bare = refused("UNPLAYABLE", "Video ini tidak tersedia");
        assert_eq!((bare.reason.as_str(), bare.unexplained), ("Kata YouTube: Video ini tidak tersedia", true));
        assert!(refused("UNPLAYABLE", "").unexplained);
        assert!(!refused("UNPLAYABLE", "Video ini memerlukan pembayaran untuk ditonton").unexplained);
        assert!(!refused("UNPLAYABLE", "Video ini tidak tersedia di negara Anda").unexplained);
        assert!(!refused("LOGIN_REQUIRED", "Video ini bersifat pribadi").unexplained);
        assert!(!refused("ERROR", "Video ini tidak tersedia").unexplained, "videonya sudah tidak ada");
        assert!(!failure(&Error::Network("putus".to_owned())).unexplained);
    }

    #[test]
    fn a_wrong_clock_is_named_instead_of_the_internet() {
        let expired = || Error::Network("rustls: invalid peer certificate: certificate expired".to_owned());
        assert!(failure(&expired()).reason.contains("jam dan tanggal"));
        assert!(failure(&Error::Network("putus".to_owned())).reason.contains("sambungan internet"));
        let Load::Failed { offline: true, detail } = loaded::<()>(Err(expired())) else { panic!("seharusnya gagal") };
        assert_eq!(detail, CLOCK);
    }

    #[test]
    fn the_next_video_is_a_fresh_one() {
        let mut related = vec![video("a"), video("b"), video("c")];
        related[0].broadcast = Broadcast::Live;
        let pick = |seen: &[&str]| following(&related, &seen.iter().copied().collect()).map(|video| video.id.clone());
        assert_eq!(pick(&[]).as_deref(), Some("b"), "siaran langsung tidak pernah selesai");
        assert_eq!(pick(&["b"]).as_deref(), Some("c"));
        assert_eq!(pick(&["b", "c"]).as_deref(), Some("b"), "semuanya sudah ditonton");
        assert!(following(&[], &HashSet::new()).is_none());
    }

    #[test]
    fn home_is_made_of_every_topic() {
        let shelf = |ids: &[&str]| Shelf {
            title: "Rak".to_owned(),
            items: ids.iter().map(|id| Item::Video(video(id))).collect(),
        };
        let live = |id: &str| Item::Video(Video { broadcast: Broadcast::Live, seconds: None, ..video(id) });
        let mut topics = HashMap::new();
        topics.insert(Topic::Music, Load::Ready(vec![shelf(&["x"]), shelf(&["m1", "m2", "m3"])]));
        topics.insert(Topic::Gaming, Load::Ready(vec![shelf(&["g1", "g2", "g3"])]));
        topics.insert(Topic::Sports, Load::Failed { offline: true, detail: String::new() });
        let mut story = shelf(&["n1", "n2"]);
        story.items.insert(0, live("langsung"));
        topics.insert(Topic::News, Load::Ready(vec![story, shelf(&["n1"]), shelf(&["n3"])]));

        let home = arrange(&topics, vec![video("s1"), video("m1")]);
        let ids = |videos: &[Video]| videos.iter().map(|video| video.id.clone()).collect::<Vec<_>>().join(" ");
        assert_eq!(ids(&home.hero), "s1 m1 g1 n1 m2");
        assert_eq!(ids(&home.news), "n1 n3", "satu video per peristiwa, tanpa pengulangan");
        assert_eq!(arrange(&HashMap::new(), Vec::new()), Home::default());
    }

    #[test]
    fn a_daily_task_waits_for_the_next_day() {
        let (day, hour) = (Duration::from_secs(86_400), 3_600);
        assert_eq!(until_due(0, day, 1_800_000_000), Duration::ZERO, "belum pernah");
        assert_eq!(until_due(1_800_000_000, day, 1_800_000_000 + hour), Duration::from_secs(23 * hour));
        assert_eq!(until_due(1_800_000_000, day, 1_800_000_000 + 25 * hour), Duration::ZERO);
        assert_eq!(until_due(1_800_000_000, day, 1_700_000_000), Duration::ZERO, "jamnya pernah salah");
    }

    #[test]
    fn continuations_are_joined_once() {
        let mut feed = Feed { items: vec![Item::Video(video("a"))], more: Some("1".to_owned()) };
        append(&mut feed, Feed { items: vec![Item::Video(video("a")), Item::Video(video("b"))], more: None });
        assert_eq!((feed.items.len(), feed.more), (2, None));
    }
}
