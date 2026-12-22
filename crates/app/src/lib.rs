//! Jendela aplikasi BFTX Video.
//!
//! [`view`] menggambar jendela dari keadaan yang diberikan. [`App`]
//! menyambungkannya ke mesin: beranda, pencarian, dan keterangan video dimuat
//! di utas sendiri, gambar dimuat oleh [`images`], dan videonya diputar oleh
//! [`player`].
//!
//! Pekerjaan yang tidak menggambar, seperti mencatat riwayat, kontrol media
//! Windows, dan beralih ke video berikutnya, dijalankan di
//! [`eframe::App::logic`].

// Pemutarnya bagian dari Windows, jadi seluruh jendelanya hanya ada di sana.
#![cfg(windows)]

mod gerak;
pub mod identity;
pub mod images;
pub mod media;
mod pages;
mod paint;
mod parts;
pub mod player;
pub mod queue;
pub mod store;
mod system;
pub mod theme;
pub mod view;
pub mod watch;
mod widgets;

use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use bftx_video_core::model::{
    Channel, ChannelFeed, ChannelPage, ChannelTab, Comments, Details, Feed, Filter, Item, More, PlaylistPage,
    SearchPage, Shelf, Topic, Video, credit, short_views,
};
use bftx_video_core::youtube::{CaptionTrack, Cue, Link, parse_link};
use bftx_video_core::{Engine, Error, Playable, time};
use eframe::egui_wgpu::{RenderState, WgpuSetup, WgpuSetupCreateNew};
use eframe::{egui, wgpu};

use crate::images::{Fetcher, Images};
use crate::media::{Command, MediaControls, Now};
use crate::player::{Pace, Player, Screen, Snapshot, Source, State};
use crate::queue::Queue;
use crate::store::{Library, Settings, Store};
use crate::view::{
    Action, ChannelView, Content, Home, Load, PlaylistView, Replies, Route, Search, TabView, ViewState, Watching,
    WindowAction,
};

/// Nama aplikasi, dipakai untuk judul jendela.
pub const NAME: &str = "BFTX Video";

/// Ukuran jendela saat pertama kali dibuka, dan yang paling kecil.
const WINDOW: [f32; 2] = [1240.0, 800.0];
const SMALLEST: [f32; 2] = [900.0, 600.0];

/// Pengaturan jendela dengan ukuran jendela terakhir yang diingat `store`.
pub fn options_for(store: &Store) -> eframe::NativeOptions {
    let settings = store.load_settings();
    let size = settings.window.map_or(WINDOW, |[width, height]| [width.max(SMALLEST[0]), height.max(SMALLEST[1])]);
    let mut options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(NAME)
            .with_inner_size(size)
            .with_maximized(settings.maximized)
            .with_min_inner_size(SMALLEST)
            // Bilah judul Windows diganti bilah atas aplikasi sendiri.
            .with_decorations(false)
            .with_icon(Arc::new(theme::icon())),
        ..Default::default()
    };
    options.wgpu_options.wgpu_setup = graphics();
    options
}

/// Pengaturan kartu grafis: hanya DX12, karena gambar video dipindahkan ke
/// jendela lewat tekstur Direct3D, dengan kartu grafis hemat daya dan pemakaian
/// memori sekecilnya. Bawaan eframe memesan blok memori besar di muka dan
/// memuat pengandar untuk semua penggambar.
fn graphics() -> WgpuSetup {
    let mut setup = WgpuSetupCreateNew::without_display_handle();
    setup.instance_descriptor.backends = wgpu::Backends::DX12;
    setup.power_preference = wgpu::PowerPreference::from_env().unwrap_or(wgpu::PowerPreference::LowPower);
    let usual = Arc::clone(&setup.device_descriptor);
    setup.device_descriptor = Arc::new(move |adapter| wgpu::DeviceDescriptor {
        memory_hints: wgpu::MemoryHints::MemoryUsage,
        ..usual(adapter)
    });
    WgpuSetup::CreateNew(setup)
}

/// Membuka jendela dan menjalankan aplikasi sampai jendelanya ditutup.
///
/// Sebelum jendelanya dibuat, aplikasi ini memakai pengenal `BFTX.Video` dan
/// memastikan pintasannya ada di menu Start, kalau pintasan itu dipakai. Dari
/// situ Windows membaca namanya untuk kontrol media.
pub fn run() -> eframe::Result {
    let store = Store::locate();
    if store.wants_start_menu(&store.load_settings()) {
        identity::prepare();
    }
    let options = options_for(&store);
    eframe::run_native(
        NAME,
        options,
        Box::new(move |creation| {
            Ok(Box::new(App::with_store(&creation.egui_ctx, store, creation.wgpu_render_state.clone())))
        }),
    )
}

/// Halaman kanal dan playlist yang disimpan, supaya kembali ke sana tidak
/// memuat ulang.
const PAGES_KEPT: usize = 24;
/// Panjang riwayat untuk tombol kembali.
const HISTORY_KEPT: usize = 60;
/// Pengaturan yang berubah disimpan setelah tidak berubah selama ini.
const SETTINGS_SETTLE: Duration = Duration::from_secs(2);
/// Saran diminta setelah ketikan berhenti selama ini.
const SUGGEST_SETTLE: Duration = Duration::from_millis(150);
/// Posisi video dicatat tiap sekian lama, dan ditulis ke berkas lebih jarang.
const RECORD_EVERY: Duration = Duration::from_secs(5);
const WRITE_EVERY: Duration = Duration::from_secs(30);
/// Beranda dan topik dimuat ulang kalau sudah lebih lama dari ini.
const TOPICS_AGE: Duration = Duration::from_secs(40 * 60);
/// Unggahan langganan diperiksa lagi kalau sudah lebih lama dari ini, dalam
/// detik.
const LATEST_AGE: u64 = 15 * 60;
/// Hitungan mundur sebelum video berikutnya diputar.
const COUNTDOWN: Duration = Duration::from_secs(6);
/// Video yang menunggu unduhan selama ini tanpa maju dianggap terputus.
const STALLED: Duration = Duration::from_secs(25);
/// Video yang terputus disambung sendiri paling banyak sekian kali.
const RETRIES: u32 = 2;
/// Permintaan unggahan langganan yang jalan bersamaan.
const CHECKERS: usize = 6;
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
    Open {
        ticket: u64,
        id: String,
    },
    /// Memasang ulang video yang sama dengan kualitas lain.
    Rebuild {
        ticket: u64,
        playable: Arc<Playable>,
    },
    Details {
        ticket: u64,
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
    /// Unggahan terbaru kanal-kanal langganan.
    Latest(Vec<Channel>),
    /// ID kanal dari nama pengenalnya.
    Resolve(String),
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
        outcome: Result<Box<Opened>, String>,
    },
    Rebuild {
        ticket: u64,
        source: Result<Box<Source>, String>,
    },
    Details {
        ticket: u64,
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
    Latest(Vec<Video>),
    Resolve(Result<String, String>),
    /// Pemutar Windows selesai dibuka.
    Player(Result<Box<Player>, String>),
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
                    List::Tab { .. } | List::Playlist(_) => More::Browse,
                };
                Arrival::More { list, feed: youtube.more(from, &token).map_err(|err| err.to_string()) }
            }
            Request::Open { ticket, id } => Arrival::Open { ticket, outcome: open(engine, pace, &id).map(Box::new) },
            Request::Rebuild { ticket, playable } => {
                Arrival::Rebuild { ticket, source: Source::build(engine, &playable, pace).map(Box::new) }
            }
            Request::Details { ticket, id } => Arrival::Details { ticket, details: loaded(youtube.details(&id)) },
            Request::Comments { ticket, part, token } => {
                Arrival::Comments { ticket, part, comments: loaded(youtube.comments(&token)) }
            }
            Request::Captions { ticket, index, track } => {
                Arrival::Captions { ticket, index, cues: loaded(youtube.captions(&track, None)) }
            }
            Request::Latest(channels) => Arrival::Latest(latest(engine, &channels)),
            Request::Resolve(handle) => Arrival::Resolve(youtube.resolve(&handle).map_err(|err| err.to_string())),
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
            Request::Open { ticket, .. } => Arrival::Open { ticket, outcome: Err(detail.to_owned()) },
            Request::Rebuild { ticket, .. } => Arrival::Rebuild { ticket, source: Err(detail.to_owned()) },
            Request::Details { ticket, .. } => Arrival::Details { ticket, details: failed(detail) },
            Request::Comments { ticket, part, .. } => Arrival::Comments { ticket, part, comments: failed(detail) },
            Request::Captions { ticket, index, .. } => Arrival::Captions { ticket, index, cues: failed(detail) },
            Request::Latest(_) => Arrival::Latest(Vec::new()),
            Request::Resolve(_) => Arrival::Resolve(Err(detail.to_owned())),
        }
    }
}

fn open(engine: &Arc<Engine>, pace: &Arc<Pace>, id: &str) -> Result<Opened, String> {
    let playable = Arc::new(engine.playable(id).map_err(|err| reason(&err))?);
    let source = Source::build(engine, &playable, pace)?;
    Ok(Opened { playable, source })
}

/// Kenapa sebuah video tidak bisa dibuka, untuk pengguna.
fn reason(err: &Error) -> String {
    match err {
        Error::Network(_) => "Tidak bisa terhubung ke YouTube. Periksa sambungan internet, lalu coba lagi.".to_owned(),
        Error::Unplayable { status, .. } if status == "LOGIN_REQUIRED" => {
            "YouTube meminta masuk akun untuk video ini, dan aplikasi ini memutar video tanpa akun.".to_owned()
        }
        Error::Unplayable { reason, .. } if !reason.is_empty() => format!("Kata YouTube: {reason}"),
        Error::NoFormat => "YouTube tidak memberi format yang bisa diputar aplikasi ini.".to_owned(),
        other => format!("Penyebabnya: {other}."),
    }
}

/// Unggahan terbaru dari semua kanal, ditanyakan beberapa sekaligus.
fn latest(engine: &Engine, channels: &[Channel]) -> Vec<Video> {
    let next = AtomicUsize::new(0);
    let found = Mutex::new(Vec::new());
    thread::scope(|scope| {
        for _ in 0..channels.len().min(CHECKERS) {
            scope.spawn(|| {
                while let Some(channel) = channels.get(next.fetch_add(1, Ordering::Relaxed)) {
                    let Ok(mut videos) = engine.youtube.latest(&channel.id) else { continue };
                    for video in &mut videos {
                        video.owner = channel.as_owner();
                    }
                    found.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).append(&mut videos);
                }
            });
        }
    });
    found.into_inner().unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn loaded<T>(outcome: Result<T, Error>) -> Load<T> {
    match outcome {
        Ok(value) => Load::Ready(value),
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

pub struct App {
    engine: Arc<Engine>,
    pace: Arc<Pace>,
    /// Penggambar jendela, tempat gambar video dipasang.
    render: Option<RenderState>,
    /// Pemutar Windows. Baru dibuka saat video pertama dibuka.
    player: Option<Box<Player>>,
    opening_player: bool,
    screen: Option<Screen>,
    /// Video yang sudah siap, selama pemutarnya belum terbuka.
    waiting_source: Option<(Source, f64)>,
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

    topics: HashMap<Topic, Load<Vec<Shelf>>>,
    topics_at: Instant,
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
    checking: bool,

    watching: Option<Watching>,
    playable: Option<Arc<Playable>>,
    /// Nomor video yang sedang dibuka. Jawaban dengan nomor lain dilewati.
    ticket: u64,
    /// Video yang pernah dibuka, untuk tombol kembali.
    known: HashMap<String, Video>,
    /// Detik mulai video yang sedang dibuka.
    start_from: f64,
    queue: Queue,
    countdown: Option<Countdown>,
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
    awake: bool,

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
    /// videonya dipasang ke `render`.
    pub fn with_store(ctx: &egui::Context, store: Store, render: Option<RenderState>) -> App {
        theme::install(ctx);
        let engine = Arc::new(Engine::new());
        let for_images = Arc::clone(&engine);
        let fetch: Fetcher = Arc::new(move |url: &str| for_images.image(url).map_err(|err| err.to_string()));
        let (for_arrivals, arrivals) = mpsc::channel();
        let settings = store.load_settings();
        let library = store.load_library();
        let pace = Arc::new(Pace::new(settings.speed));
        pace.set_wanted(settings.quality);
        let now = Instant::now();
        let mut app = App {
            engine,
            pace,
            screen: render.clone().map(Screen::new),
            render,
            player: None,
            opening_player: false,
            waiting_source: None,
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
            topics: HashMap::new(),
            topics_at: now,
            home: Home::default(),
            search: None,
            search_id: 0,
            suggestions: Vec::new(),
            typed: None,
            suggest_number: 0,
            channels: HashMap::new(),
            playlists: HashMap::new(),
            play_when_loaded: None,
            checking: false,
            watching: None,
            playable: None,
            ticket: 0,
            known: HashMap::new(),
            start_from: 0.0,
            queue: Queue::default(),
            countdown: None,
            ended: false,
            retries: 0,
            last_position: 0.0,
            last_moved: now,
            recorded: now,
            qualities: Vec::new(),
            height: 0,
            sharpen_at: None,
            awake: false,
            media: None,
            media_tried: false,
            title: NAME.to_owned(),
            arrivals,
            for_arrivals,
            ctx: ctx.clone(),
        };
        app.home.suggested = app.library.suggested(SUGGESTED_ITEMS);
        app.load_topics();
        if time::now().saturating_sub(app.library.latest_at) > LATEST_AGE {
            app.check_subscriptions();
        }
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

    pub fn library(&self) -> &Library {
        &self.library
    }

    pub fn settings(&self) -> &Settings {
        &self.settings
    }

    pub fn images(&self) -> &Images {
        &self.images
    }

    /// Keadaan pemutar saat ini.
    pub fn snapshot(&self) -> Snapshot {
        self.player.as_ref().map(|player| player.snapshot()).unwrap_or_default()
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
        self.suggest(ctx);

        let snapshot = self.snapshot();
        self.follow_player(ctx, &snapshot);
        self.count_down(ctx);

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
                next: self.queue.next().is_some() || self.settings.autoplay,
                previous: self.queue.previous().is_some(),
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
    }

    /// Menggambar satu bingkai dan menjalankan apa yang diminta pengguna.
    pub fn frame(&mut self, ui: &mut egui::Ui) {
        self.images.begin_frame();
        let snapshot = self.snapshot();
        let picture = match (&mut self.screen, &self.player) {
            (Some(screen), Some(player)) => screen.picture(player.surfaces()),
            _ => None,
        };
        let countdown = self.countdown.as_ref().map(|countdown| {
            (&countdown.video, countdown.until.saturating_duration_since(Instant::now()).as_secs_f64())
        });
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
            checking: self.checking,
            library: &self.library,
            settings: &self.settings,
            start_menu: self.store.wants_start_menu(&self.settings),
            data_folder: self.store.folder(),
            watching: self.watching.as_ref(),
            queue: &self.queue,
            countdown,
            player: &snapshot,
            picture,
            qualities: &self.qualities,
            fullscreen: self.fullscreen,
        };
        let actions = view::draw(ui, &mut self.view, &mut self.images, &content);
        self.follow_height();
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
        }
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
            watching.failure = Some(message);
            if let Some(player) = &mut self.player {
                player.unload();
            }
        }
    }

    /// Mencatat sampai mana videonya ditonton.
    fn record(&mut self, snapshot: &Snapshot) {
        self.recorded = Instant::now();
        let Some(watching) = self.watching.as_ref().filter(|_| self.settings.keep_history) else { return };
        if snapshot.live {
            self.library.watched(&watching.video, 0, 0, time::now());
        } else if snapshot.position >= 3.0 {
            let (position, length) = (snapshot.position as u32, snapshot.length as u32);
            self.library.watched(&watching.video, position, length, time::now());
        } else {
            return;
        }
        self.library_changed = true;
    }

    /// Video selesai. Antrean dilanjutkan, atau hitungan mundur ke video
    /// terkait dimulai.
    fn finished(&mut self) {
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

    /// Membuka halaman tonton sebuah video dan memutarnya.
    fn watch(&mut self, video: Video, from: Option<u32>) {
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
        let last = self.snapshot();
        if self.watching.is_some() && last.state != State::Ended {
            self.record(&last);
        }
        self.countdown = None;
        self.waiting_source = None;
        self.playable = None;
        self.sharpen_at = None;
        self.qualities.clear();
        self.retries = 0;
        self.last_position = 0.0;
        self.ended = false;
        self.start_from = from.or_else(|| self.library.resume(&video.id).map(f64::from)).unwrap_or(0.0);
        if let Some(player) = &mut self.player {
            player.unload();
        }
        self.view.deck.reset();

        self.ticket += 1;
        let (ticket, id) = (self.ticket, video.id.clone());
        if self.known.len() > 200 {
            self.known.clear();
        }
        self.known.insert(id.clone(), video.clone());
        self.watching = Some(Watching::started(video));
        self.open_player();
        self.send(Request::Open { ticket, id: id.clone() });
        self.send(Request::Details { ticket, id: id.clone() });
        if matches!(self.route, Route::Watch(_)) {
            self.go(Route::Watch(id));
        }
    }

    /// Meminta alamat baru untuk video yang sama dan melanjutkannya dari detik
    /// `from`.
    fn reopen(&mut self, from: f64) {
        self.start_from = from;
        self.waiting_source = None;
        self.last_moved = Instant::now();
        self.ticket += 1;
        let ticket = self.ticket;
        let Some(watching) = &mut self.watching else { return };
        watching.opening = true;
        watching.failure = None;
        let missing = !matches!(watching.details, Load::Ready(_));
        if missing {
            watching.details = Load::Loading;
        }
        let id = watching.video.id.clone();
        self.open_player();
        self.send(Request::Open { ticket, id: id.clone() });
        if missing {
            self.send(Request::Details { ticket, id });
        }
    }

    /// Membuka pemutar Windows di utas lain, sekali saja.
    fn open_player(&mut self) {
        if self.player.is_some() || self.opening_player {
            return;
        }
        self.opening_player = true;
        let adapter = self.render.as_ref().and_then(player::adapter);
        let pace = Arc::clone(&self.pace);
        let sender = self.for_arrivals.clone();
        let (ctx, repaint) = (self.ctx.clone(), self.ctx.clone());
        let spawned = thread::Builder::new().name("bftx-video-pemutar".to_owned()).spawn(move || {
            let player = Player::new(adapter, pace, move || repaint.request_repaint_after(NEXT_PICTURE));
            let _ = sender.send(Arrival::Player(player.map(Box::new)));
            ctx.request_repaint();
        });
        if let Err(err) = spawned {
            self.accept(Arrival::Player(Err(err.to_string())));
        }
    }

    /// Memasang video yang sudah siap, atau menyimpannya sampai pemutarnya
    /// terbuka.
    fn install(&mut self, source: Source, from: f64) {
        self.qualities = source.variants.iter().rev().map(|variant| variant.quality).collect();
        self.qualities.dedup();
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

    /// Menyiapkan ulang video yang sama, supaya kualitas yang baru langsung
    /// terlihat.
    fn rebuild(&mut self) {
        if let Some(playable) = self.playable.clone() {
            let ticket = self.ticket;
            self.send(Request::Rebuild { ticket, playable });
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
                if let Some(player) = &mut self.player {
                    player.set_rate(rate);
                }
            }
            Action::SetQuality(quality) => {
                self.settings.quality = quality;
                self.settings_changed = Some(Instant::now());
                self.pace.set_wanted(quality);
                if let Some(player) = &self.player {
                    player.set_quality(quality);
                }
                self.rebuild();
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
            Action::Next => self.next(),
            Action::Previous => {
                if let Some(index) = self.queue.index.checked_sub(1)
                    && let Some(video) = self.queue.go(index).cloned()
                {
                    self.open(video, None);
                }
            }
            Action::StopCountdown => self.countdown = None,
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
                // Halaman terakhir sebelum mulai menonton.
                match self.history.iter().rposition(|route| !matches!(route, Route::Watch(_))) {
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
                let kept = self.library.toggle_later(&video);
                self.save_library();
                self.view.say(&self.ctx, if kept { "Disimpan di Tonton nanti" } else { "Dihapus dari Tonton nanti" });
            }
            Action::ToggleLike(video) => {
                self.library.toggle_like(&video);
                self.save_library();
            }
            Action::ToggleFollow(channel) => {
                let kept = self.library.toggle_follow(&channel);
                if kept {
                    self.check_subscriptions();
                } else {
                    self.library.latest.retain(|video| video.owner.id.as_deref() != Some(channel.id.as_str()));
                }
                self.save_library();
            }
            Action::ToggleSave(playlist) => {
                self.library.toggle_save(&playlist);
                self.save_library();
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
            Action::CheckSubscriptions => self.check_subscriptions(),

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
            Action::SetStartMenu(on) => self.set_start_menu(on),
            Action::OpenDataFolder => {
                if let Some(folder) = self.store.folder() {
                    let _ = std::fs::create_dir_all(folder);
                    let _ = std::process::Command::new("explorer").arg(folder).spawn();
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
        if self.fullscreen && !matches!(self.route, Route::Watch(_)) {
            self.set_fullscreen(false);
        }
        // Kata pencarian tetap terlihat selama yang dibuka hasil pencariannya.
        match &self.route {
            Route::Search => {
                self.view.query = self.search.as_ref().map(|search| search.query.clone()).unwrap_or_default();
            }
            Route::Home | Route::Topic(_) | Route::Subscriptions | Route::Library | Route::Settings => {
                self.view.query.clear();
            }
            Route::Channel(_) | Route::Playlist(_) | Route::Watch(_) => {}
        }
        match self.route.clone() {
            Route::Home | Route::Topic(_) => {
                self.home.suggested = self.library.suggested(SUGGESTED_ITEMS);
                if self.topics_at.elapsed() > TOPICS_AGE {
                    self.load_topics();
                }
            }
            Route::Subscriptions => {
                if time::now().saturating_sub(self.library.latest_at) > LATEST_AGE {
                    self.check_subscriptions();
                }
            }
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
            Route::Search | Route::Library | Route::Settings => {}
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
            Some(Link::Video { id, start }) => {
                let video = self.known.get(&id).cloned().unwrap_or_else(|| Video { id, ..Video::default() });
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

    fn load_topics(&mut self) {
        self.topics_at = Instant::now();
        for topic in Topic::ALL {
            self.load_topic(topic);
        }
    }

    /// Memuat topik. Isi lamanya tetap tampil sampai yang baru datang.
    fn load_topic(&mut self, topic: Topic) {
        if self.topics.get(&topic).and_then(Load::ready).is_none() {
            self.topics.insert(topic, Load::Loading);
        }
        self.send(Request::Topic(topic));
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
            _ => return,
        };
        self.send(Request::More { list, token });
    }

    fn retry(&mut self) {
        match self.route.clone() {
            Route::Home => {
                let broken: Vec<Topic> = Topic::ALL
                    .into_iter()
                    .filter(|topic| !matches!(self.topics.get(topic), Some(Load::Ready(_) | Load::Loading)))
                    .collect();
                for topic in broken {
                    self.load_topic(topic);
                }
            }
            Route::Topic(topic) => {
                self.topics.insert(topic, Load::Loading);
                self.send(Request::Topic(topic));
            }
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
            Route::Watch(_) | Route::Subscriptions | Route::Library | Route::Settings => {}
        }
    }

    fn check_subscriptions(&mut self) {
        if self.library.channels.is_empty() || self.checking {
            return;
        }
        self.checking = true;
        self.send(Request::Latest(self.library.channels.clone()));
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
        if let Some(player) = &self.player {
            player.set_volume(self.settings.volume, self.settings.muted);
        }
    }

    fn set_fullscreen(&mut self, on: bool) {
        if on == self.fullscreen {
            return;
        }
        if on {
            let Some(id) = self.watching.as_ref().map(|watching| watching.video.id.clone()) else { return };
            self.fullscreen = true;
            self.go(Route::Watch(id));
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
        let snapshot = self.snapshot();
        self.record(&snapshot);
        self.ticket += 1;
        self.watching = None;
        self.playable = None;
        self.waiting_source = None;
        self.countdown = None;
        self.qualities.clear();
        self.queue.clear();
        if let Some(player) = &mut self.player {
            player.unload();
        }
        self.save_library();
        if matches!(self.route, Route::Watch(_)) {
            self.apply(Action::Shrink);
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
                    let _ = identity::ensure_shortcut(&shortcut, &exe, identity::APP_ID);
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
            Command::Next => self.next(),
            Command::Previous => self.apply(Action::Previous),
            Command::Seek(to) => self.seek(to),
        }
    }

    /// Mendaftarkan jendela ke kontrol media Windows, sekali saja. Windows
    /// menahan jendelanya sekitar 40 milidetik untuk ini, jadi ditunggu sampai
    /// video pertama berjalan. Saat dibuka, gambarnya masih berpindah dari
    /// kartunya dan akan tersendat.
    fn attach_media(&mut self, frame: &eframe::Frame) {
        use raw_window_handle::{HasWindowHandle, RawWindowHandle};
        if self.media_tried || !matches!(self.snapshot().state, State::Playing | State::Paused) {
            return;
        }
        self.media_tried = true;
        let handle = frame.window_handle().ok().map(|handle| handle.as_raw());
        let Some(RawWindowHandle::Win32(handle)) = handle else { return };
        let repaint = self.ctx.clone();
        self.media = MediaControls::attach(handle.hwnd.get(), move || repaint.request_repaint()).ok();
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

    /// Menulis semua yang belum tersimpan, saat jendelanya ditutup.
    pub fn save(&mut self) {
        let snapshot = self.snapshot();
        if self.watching.is_some() {
            self.record(&snapshot);
        }
        if self.library_changed {
            self.save_library();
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
                let settled =
                    Topic::ALL.iter().all(|topic| self.topics.get(topic).is_some_and(|shelves| !shelves.is_loading()));
                // Disusun setelah semua topik datang, supaya gambar besarnya
                // tidak berganti-ganti selama dimuat.
                if settled {
                    self.home = arrange(&self.topics, self.library.suggested(SUGGESTED_ITEMS));
                }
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
            Arrival::Open { ticket, outcome } if ticket == self.ticket => self.accept_video(outcome),
            Arrival::Rebuild { ticket, source: Ok(source) } if ticket == self.ticket => {
                if let Some(player) = &mut self.player {
                    self.last_moved = Instant::now();
                    player.replace(*source);
                }
            }
            Arrival::Details { ticket, details } if ticket == self.ticket => self.accept_details(details),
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
            Arrival::Latest(videos) => {
                self.checking = false;
                // Tidak ada satu pun yang terbaca berarti internetnya terputus.
                if !videos.is_empty() {
                    self.library.set_latest(videos, time::now());
                    self.library_changed = true;
                }
            }
            Arrival::Resolve(Ok(id)) => self.go(Route::Channel(id)),
            Arrival::Resolve(Err(_)) => self.view.say(&self.ctx, "Kanal itu tidak ditemukan"),
            Arrival::Player(outcome) => {
                self.opening_player = false;
                match outcome {
                    Ok(mut player) => {
                        player.set_volume(self.settings.volume, self.settings.muted);
                        player.set_rate(self.settings.rate);
                        self.player = Some(player);
                        if let Some((source, from)) = self.waiting_source.take() {
                            self.install(source, from);
                        }
                    }
                    Err(message) => {
                        self.waiting_source = None;
                        if let Some(watching) = &mut self.watching {
                            watching.opening = false;
                            watching.failure = Some(message);
                        }
                    }
                }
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

    fn accept_video(&mut self, outcome: Result<Box<Opened>, String>) {
        let Some(watching) = &mut self.watching else { return };
        let opened = match outcome {
            Ok(opened) => *opened,
            Err(message) => {
                watching.opening = false;
                watching.failure = Some(message);
                return;
            }
        };
        let stream = &opened.playable.stream;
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
        watching.storyboard.clone_from(&stream.storyboard);
        if watching.tracks.is_empty() {
            watching.tracks.clone_from(&stream.captions);
            watching.track = choose_track(&watching.tracks, self.settings.caption_language.as_deref());
        }
        // Siaran langsung selalu mulai dari yang terkini, dan video yang
        // hampir selesai diulang dari awal.
        let end = stream.seconds.map_or(f64::MAX, |seconds| f64::from(seconds) - 5.0);
        let from = if stream.live || self.start_from >= end { 0.0 } else { self.start_from };
        self.playable = Some(opened.playable);
        self.install(opened.source, from);
        self.load_captions();
    }

    fn accept_details(&mut self, details: Load<Details>) {
        let Some(watching) = &mut self.watching else { return };
        if let Load::Ready(details) = &details {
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
            if self.settings.keep_history {
                self.library.remember_related(&video.id, &details.related);
                self.library_changed = true;
            }
        }
        watching.details = details;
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

impl eframe::App for App {
    fn logic(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        self.attach_media(frame);
        self.tick(ctx);
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.frame(ui);
    }

    fn on_exit(&mut self) {
        self.save();
        // Gambar videonya dilepas sebelum penggambar jendelanya.
        self.screen = None;
        self.player = None;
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
    fn continuations_are_joined_once() {
        let mut feed = Feed { items: vec![Item::Video(video("a"))], more: Some("1".to_owned()) };
        append(&mut feed, Feed { items: vec![Item::Video(video("a")), Item::Video(video("b"))], more: None });
        assert_eq!((feed.items.len(), feed.more), (2, None));
    }
}
