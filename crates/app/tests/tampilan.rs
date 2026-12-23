//! Uji tampilan tanpa membuka jendela. Keadaannya dibuat di sini dari isi
//! karangan, jadi tidak ada jaringan, tidak ada video sungguhan, dan tidak ada
//! suara.
//!
//! Uji `potret` menggambar tiap keadaan ke berkas PNG untuk dilihat mata. Ia
//! butuh penggambar wgpu, jadi tidak ikut `cargo test` biasa:
//!
//! ```text
//! BFTX_VIDEO_POTRET=/folder/tujuan cargo test -p bftx-video-app --test tampilan -- --ignored
//! ```

mod bahan;

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use bftx_video_app::account::{AccountState, Personal, Section, Stream};
use bftx_video_app::captions::{Backing, CaptionLook, Edge, Ink, Size, Spot};
use bftx_video_app::images::{Fetcher, Images};
use bftx_video_app::player::{Picture, Snapshot, State};
use bftx_video_app::queue::Queue;
use bftx_video_app::reel::Reel;
use bftx_video_app::settings;
use bftx_video_app::sleep::{self, Choice};
use bftx_video_app::store::{Library, Settings};
use bftx_video_app::theme;
use bftx_video_app::view::{
    self, Action, ChannelView, Content, Failure, Home, Load, PlaylistView, Replies, Route, Search, TabView,
    UpdateState, ViewState, Watching, WindowAction,
};
use bftx_video_core::Engine;
use bftx_video_core::model::{
    ChannelFeed, ChannelPage, ChannelTab, Details, Feed, Filter, Item, LATER, LIKED, More, PlaylistPage, SearchPage,
    Shelf, Topic, Video,
};
use bftx_video_core::youtube::Cue;
use eframe::egui::{
    self, ColorImage, Event, Id, Key, Modifiers, PointerButton, Pos2, Rect, ResizeDirection, Role, TextureHandle,
    TextureOptions, Vec2, accesskit::Toggled, pos2, vec2,
};
use egui_kittest::kittest::{NodeT as _, Queryable as _};
use egui_kittest::{Harness, HarnessBuilder};

use crate::bahan::film;

const WINDOW: Vec2 = vec2(1240.0, 800.0);
const SMALLEST: Vec2 = vec2(900.0, 600.0);
/// Jendela yang cukup tinggi supaya semua isi halaman terlihat. Klik di uji
/// ini klik tetikus sungguhan, jadi yang diklik harus ada di layar.
const TALL: Vec2 = vec2(1240.0, 2800.0);

const OFFLINE: &str = "Tidak bisa terhubung ke YouTube. Periksa sambungan internet, lalu coba lagi.";

/// Keadaan yang digambar, sebelum pemuat gambarnya ada.
struct Setup {
    route: Route,
    /// Pengaturan terbuka di bagian ini sejak awal.
    dialog: Option<settings::Section>,
    can_go_back: bool,
    can_go_forward: bool,
    home: Home,
    topics: HashMap<Topic, Load<Vec<Shelf>>>,
    search: Option<Search>,
    suggestions: Vec<String>,
    channel: Option<ChannelView>,
    playlist: Option<PlaylistView>,
    checking: bool,
    unseen: usize,
    account: AccountState,
    library: Library,
    settings: Settings,
    start_menu: bool,
    data_folder: Option<PathBuf>,
    update: UpdateState,
    watching: Option<Watching>,
    queue: Queue,
    reel: Option<Reel>,
    countdown: Option<(Video, f64)>,
    repeat: bool,
    sleep: Option<sleep::Shown>,
    player: Snapshot,
    /// Gambar videonya. Kosong selama belum ada gambar yang datang.
    picture: Option<ColorImage>,
    /// Shorts yang baru ditinggalkan, dan gambarnya.
    left: Option<(String, ColorImage)>,
    qualities: Vec<u32>,
    fullscreen: bool,
    fetch: Fetcher,
}

impl Default for Setup {
    fn default() -> Setup {
        Setup {
            route: Route::Home,
            dialog: None,
            can_go_back: false,
            can_go_forward: false,
            home: Home::default(),
            topics: Topic::ALL.into_iter().map(|topic| (topic, Load::Ready(Vec::new()))).collect(),
            search: None,
            suggestions: Vec::new(),
            channel: None,
            playlist: None,
            checking: false,
            unseen: 0,
            account: AccountState::SignedOut,
            library: Library::default(),
            settings: Settings::default(),
            start_menu: true,
            data_folder: None,
            update: UpdateState::Unknown,
            watching: None,
            queue: Queue::default(),
            reel: None,
            countdown: None,
            repeat: false,
            sleep: None,
            player: Snapshot { rate: 1.0, ..Snapshot::default() },
            picture: None,
            left: None,
            qualities: vec![1080, 720, 480, 360, 240, 144],
            fullscreen: false,
            fetch: Arc::new(|_: &str| Err("uji ini tidak memuat gambar".to_owned())),
        }
    }
}

struct Scene {
    state: ViewState,
    images: Images,
    setup: Setup,
    texture: Option<TextureHandle>,
    left: Option<TextureHandle>,
    /// Semua yang diminta pengguna sejak adegan dibuat.
    actions: Vec<Action>,
}

/// Adegan dijalankan sebagai aplikasi eframe, supaya isi jendelanya sama persis
/// dengan jendela sungguhan: tanpa tepi tambahan dari alat uji.
impl eframe::App for Scene {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.images.begin_frame();
        let setup = &self.setup;
        let picture = |texture: &TextureHandle| Picture { id: texture.id(), size: texture.resolution_vec2() };
        let content = Content {
            route: &setup.route,
            can_go_back: setup.can_go_back,
            can_go_forward: setup.can_go_forward,
            home: &setup.home,
            topics: &setup.topics,
            search: setup.search.as_ref(),
            suggestions: &setup.suggestions,
            channel: setup.channel.as_ref(),
            playlist: setup.playlist.as_ref(),
            checking: setup.checking,
            unseen: setup.unseen,
            account: &setup.account,
            lists: setup.account.personal().map_or(&setup.library.lists, |personal| &personal.lists),
            library: &setup.library,
            settings: &setup.settings,
            start_menu: setup.start_menu,
            data_folder: setup.data_folder.as_deref(),
            update: &setup.update,
            watching: setup.watching.as_ref(),
            queue: &setup.queue,
            reel: setup.reel.as_ref(),
            countdown: setup.countdown.as_ref().map(|(video, left)| (video, *left)),
            repeat: setup.repeat,
            sleep: setup.sleep,
            player: &setup.player,
            picture: self.texture.as_ref().map(picture),
            left: setup.left.as_ref().zip(self.left.as_ref()).map(|((id, _), left)| (id.as_str(), picture(left))),
            qualities: &setup.qualities,
            fullscreen: setup.fullscreen,
        };
        let actions = view::draw(ui, &mut self.state, &mut self.images, &content);
        self.actions.extend(actions);
    }
}

fn builder(size: Vec2) -> HarnessBuilder<Scene> {
    // Geseran rak, pudar gambar, dan pergantian video besar butuh beberapa
    // bingkai sampai tenang.
    Harness::builder().with_size(size).with_max_steps(24)
}

/// Gambar video buatan: langit, matahari, dan rel.
fn frame(size: [usize; 2]) -> ColorImage {
    let (width, height) = (size[0] as f32, size[1] as f32);
    let pixels = (0..size[0] * size[1]).map(|at| {
        let (x, y) = ((at % size[0]) as f32 / width, (at / size[0]) as f32 / height);
        let from_sun = ((x - 0.68) * width / height).hypot(y - 0.4);
        if y > 0.72 {
            let rail = ((x - 0.5).abs() / (y - 0.6) - 0.9).abs() < 0.07;
            if rail { egui::Color32::from_rgb(190, 180, 170) } else { egui::Color32::from_rgb(46, 40, 52) }
        } else if from_sun < 0.13 {
            egui::Color32::from_rgb(255, 214, 150)
        } else {
            let part = |from: f32, to: f32| (from + (to - from) * y / 0.72) as u8;
            egui::Color32::from_rgb(part(54.0, 222.0), part(60.0, 130.0), part(110.0, 120.0))
        }
    });
    ColorImage::new(size, pixels.collect())
}

fn build(builder: HarnessBuilder<Scene>, setup: Setup) -> Harness<'static, Scene> {
    builder.build_eframe(|creation| {
        let ctx = &creation.egui_ctx;
        theme::install(ctx);
        let images = Images::new(ctx, Arc::clone(&setup.fetch));
        let load = |picture: ColorImage| ctx.load_texture("video-uji", picture, TextureOptions::LINEAR);
        let texture = setup.picture.clone().map(load);
        let left = setup.left.clone().map(|(_, picture)| load(picture));
        let mut state = ViewState::default();
        if setup.dialog.is_some() {
            state.open_settings(ctx, setup.dialog);
        }
        Scene { state, images, setup, texture, left, actions: Vec::new() }
    })
}

fn harness_sized(setup: Setup, size: Vec2) -> Harness<'static, Scene> {
    build(builder(size), setup)
}

fn harness(setup: Setup) -> Harness<'static, Scene> {
    harness_sized(setup, WINDOW)
}

/// Mengambil semua permintaan yang terkumpul dan mengosongkannya.
fn taken(harness: &mut Harness<'_, Scene>) -> Vec<Action> {
    std::mem::take(&mut harness.state_mut().actions)
}

/// Mengeklik tombol bernama `label`. Dicari bersama perannya, karena tombol
/// yang sedang ditunjuk juga menampilkan namanya sebagai keterangan.
fn press(harness: &mut Harness<'_, Scene>, label: &str) {
    press_role(harness, Role::Button, label);
}

fn press_role(harness: &mut Harness<'_, Scene>, role: Role, label: &str) {
    harness.get_by_role_and_label(role, label).click();
    harness.run_ok();
}

/// Seperti [`press_role`], untuk yang letaknya masih di bawah tepi gulungan.
fn reach(harness: &mut Harness<'_, Scene>, role: Role, label: &str) {
    harness.get_by_role_and_label(role, label).scroll_to_me();
    harness.run_ok();
    press_role(harness, role, label);
}

fn has_button(harness: &Harness<'_, Scene>, label: &str) -> bool {
    harness.query_by_role_and_label(Role::Button, label).is_some()
}

fn says(harness: &Harness<'_, Scene>, text: &str) -> bool {
    harness.query_by_label(text).is_some()
}

/// Ada tulisan yang memuat `text`, misalnya keterangan sebuah pengaturan.
fn mentions(harness: &Harness<'_, Scene>, text: &str) -> bool {
    harness.query_all_by_label_contains(text).next().is_some()
}

/// Ada tulisan `text` yang bukan tombol, misalnya judul sebuah rak.
fn has_heading(harness: &Harness<'_, Scene>, text: &str) -> bool {
    harness.query_by_role_and_label(Role::Label, text).is_some()
}

fn key(harness: &mut Harness<'_, Scene>, key: Key) {
    harness.key_press(key);
    harness.run_ok();
}

fn watch(video: &Video) -> Action {
    Action::Watch { video: video.clone(), from: None }
}

fn offline() -> String {
    "jaringan gagal: tidak ada sambungan".to_owned()
}

fn failed<T>() -> Load<T> {
    Load::Failed { offline: true, detail: offline() }
}

fn at_home() -> Setup {
    Setup { home: bahan::home(), topics: bahan::topics(), fetch: bahan::painter(), ..Setup::default() }
}

/// Selama masuk dengan akun `personal`. Topik belum pernah diminta, seperti
/// saat aplikasi baru dibuka.
fn signed_in(personal: Personal) -> Setup {
    let home = Home { hero: personal.top(5), ..Home::default() };
    Setup {
        account: AccountState::SignedIn(Box::new(personal)),
        home,
        topics: HashMap::new(),
        fetch: bahan::painter(),
        ..Setup::default()
    }
}

/// Akun yang baru saja masuk: semuanya masih dimuat.
fn arriving() -> Personal {
    let progress = bahan::SECTIONS.map(|section| (section, Load::Loading)).into();
    Personal { account: bahan::personal().account, progress, ..Personal::default() }
}

/// Pemutar di tengah video sepanjang hampir 24 menit.
fn playing() -> Snapshot {
    Snapshot {
        state: State::Playing,
        position: 240.0,
        start: 0.0,
        length: 1437.0,
        buffered: 300.0,
        rate: 1.0,
        live: false,
        quality: Some(720),
    }
}

/// Video pertama yang sedang ditonton, dengan semua keterangannya.
fn watching() -> Watching {
    let video = bahan::videos()[0].clone();
    let stream = bahan::stream(&video);
    let cue = |start: f64, text: &str| Cue { start, end: start + 6.0, text: text.to_owned() };
    Watching {
        details: Load::Ready(bahan::details(&video)),
        comments: Some(Load::Ready(bahan::comments())),
        storyboard: stream.storyboard,
        tracks: stream.captions,
        track: Some(0),
        cues: Load::Ready(vec![cue(100.0, "Baris yang sudah lewat"), cue(238.0, "Keretanya berangkat tepat waktu")]),
        sounds: bahan::sounds(),
        opening: false,
        ..Watching::started(video)
    }
}

fn on_watch_page() -> Setup {
    let watching = watching();
    Setup {
        route: Route::Watch(watching.video.id.clone()),
        can_go_back: true,
        queue: Queue { title: None, videos: vec![watching.video.clone()], index: 0 },
        watching: Some(watching),
        player: playing(),
        picture: Some(frame([640, 360])),
        fetch: bahan::painter(),
        ..Setup::default()
    }
}

/// Deretan Shorts yang pertamanya belum ditemukan.
fn empty_reel(search: Load<()>) -> Reel {
    let mut reel = Reel::of(Vec::new(), 0, None);
    reel.search = search;
    reel
}

/// Halaman Shorts dengan yang kedua dari empat sedang diputar.
fn on_shorts() -> Setup {
    let reel = Reel::of(bahan::shorts(), 1, None);
    let video = reel.current().unwrap().clone();
    Setup {
        route: Route::Shorts(1),
        can_go_back: true,
        watching: Some(Watching {
            details: Load::Ready(bahan::details(&video)),
            comments: Some(Load::Ready(bahan::comments())),
            tracks: bahan::stream(&video).captions,
            track: Some(0),
            cues: Load::Ready(vec![Cue { start: 10.0, end: 20.0, text: "Ayamnya jalan duluan".to_owned() }]),
            opening: false,
            ..Watching::started(video)
        }),
        reel: Some(reel),
        player: Snapshot { position: 12.0, length: 41.0, buffered: 30.0, quality: Some(1080), ..playing() },
        picture: Some(frame([360, 640])),
        fetch: bahan::painter(),
        ..Setup::default()
    }
}

fn found() -> Search {
    let mut items: Vec<Item> = bahan::videos().into_iter().take(3).map(Item::Video).collect();
    if let Item::Video(video) = &mut items[0] {
        video.snippet = Some("Perjalanan sembilan jam di gerbong ekonomi, dari sore sampai pagi.".to_owned());
    }
    items.insert(0, Item::Channel(bahan::channel("Jalan Rel", "1,26 jt subscriber")));
    items.push(Item::Playlist(bahan::playlists()[2].clone()));
    Search {
        id: 1,
        query: "kereta".to_owned(),
        filter: Filter::All,
        page: Load::Ready(SearchPage { feed: Feed { items, more: None }, shorts: bahan::shorts(), corrected: None }),
        loading_more: false,
    }
}

fn channel_view(tab: ChannelTab) -> ChannelView {
    let all = |videos: Vec<Video>| videos.into_iter().map(Item::Video).collect::<Vec<_>>();
    let tabs = [ChannelTab::Home, ChannelTab::Videos, ChannelTab::Shorts, ChannelTab::Playlists];
    let page = ChannelPage {
        channel: bahan::channel("Jalan Rel", "1,26 jt subscriber"),
        banner: Some("https://yt3.googleusercontent.com/spanduk=w1060".to_owned()),
        videos: Some("214 video".to_owned()),
        tabs: tabs.into_iter().map(|tab| (tab, "kunci".to_owned())).collect(),
        shelves: vec![Shelf { title: "Populer".to_owned(), items: all(bahan::videos()) }],
    };
    let sorts = vec![("Terbaru".to_owned(), "a".to_owned()), ("Populer".to_owned(), "b".to_owned())];
    let feed = ChannelFeed { feed: bahan::feed(bahan::videos()), sorts };
    let view = TabView { feed: Load::Ready(feed), sort: 0, loading_more: false };
    ChannelView { page: Load::Ready(page), tab, tabs: HashMap::from([(ChannelTab::Videos, view)]) }
}

fn playlist_view() -> PlaylistView {
    let page = PlaylistPage {
        playlist: bahan::playlists()[2].clone(),
        description: Some("Sembilan perjalanan, dari yang terpendek.".to_owned()),
        feed: bahan::feed(bahan::videos()),
    };
    PlaylistView { page: Load::Ready(page), loading_more: false }
}

/// Koleksi yang sudah dipakai beberapa hari.
fn used_library() -> Library {
    let mut library = Library::default();
    let videos = bahan::videos();
    library.watched(&videos[3], 3600, 3605, 1);
    library.watched(&videos[1], 400, 912, 2);
    library.watched(&videos[0], 240, 1437, 3);
    let lists = &mut library.lists;
    lists.set_later(&videos[2], true);
    lists.set_later(&videos[6], true);
    lists.set_liked(&videos[4], true);
    for name in ["Jalan Rel", "Senja Kala", "Dapur Bu Sari"] {
        lists.set_following(&bahan::channel(name, "310 rb subscriber"), true);
    }
    lists.set_latest(videos[4..].to_vec(), 5);
    lists.set_saved(&bahan::playlists()[0], true);
    library.searched("resep rendang");
    library.searched("kereta malam");
    library
}

#[test]
fn home_opens_with_a_big_video_and_shelves() {
    let mut harness = harness_sized(at_home(), TALL);
    harness.run_ok();
    let hero = &bahan::home().hero[0];
    for title in ["Mirip dengan yang baru ditonton", "Shorts"] {
        assert!(has_heading(&harness, title), "{title}");
    }
    for title in ["Video klip terbaru", "Video game yang ramai ditonton", "Sedang live", "Olahraga", "Playlist musik"] {
        assert!(has_button(&harness, &format!("Buka {title}")), "{title}");
    }

    press(&mut harness, &format!("Tonton {}", hero.title));
    press(&mut harness, "Tonton nanti");
    // Gambar kecil di kanan mengganti video besarnya.
    press(&mut harness, "Tampilkan Game nomor 1");
    press(&mut harness, "Tonton Game nomor 1");
    press(&mut harness, "Buka Sedang live");
    assert_eq!(
        taken(&mut harness),
        [
            watch(hero),
            Action::ToggleLater(hero.clone()),
            watch(&bahan::more_videos("Game")[0]),
            Action::Go(Route::Topic(Topic::Live)),
        ]
    );
}

#[test]
fn the_big_video_turns_by_itself_unless_pointed_at() {
    // Satu bingkai uji berjarak 0,25 detik.
    let mut harness = harness(at_home());
    harness.hover_at(pos2(700.0, 200.0));
    let first = format!("Tonton {}", bahan::home().hero[0].title);
    harness.run_steps(60);
    assert!(has_button(&harness, &first), "tidak berganti selama ditunjuk");
    harness.remove_cursor();
    harness.run_steps(24);
    assert!(!has_button(&harness, &first), "berganti sendiri");
    assert!(has_button(&harness, "Tonton Game nomor 1"));
}

#[test]
fn home_continues_what_was_left_and_skips_what_is_on_screen() {
    let mut setup = Setup { library: used_library(), ..at_home() };
    let mut harness = harness_sized(setup, TALL);
    harness.run_ok();
    for title in ["Lanjutkan menonton", "Terbaru dari langganan"] {
        assert!(has_button(&harness, &format!("Buka {title}")), "{title}");
    }

    // Video yang sedang diputar sudah terlihat di pojok jendela.
    setup = Setup { library: Library::default(), ..at_home() };
    setup.library.watched(&bahan::videos()[0], 240, 1437, 3);
    let watching = watching();
    setup.watching = Some(watching);
    setup.player = playing();
    let mut harness = harness_sized(setup, TALL);
    harness.run_ok();
    assert!(!has_button(&harness, "Buka Lanjutkan menonton"));
}

#[test]
fn home_and_topics_explain_what_went_wrong() {
    let topics = || Topic::ALL.into_iter().map(|topic| (topic, failed())).collect::<HashMap<_, _>>();
    for route in [Route::Home, Route::Topic(Topic::News)] {
        let mut harness = harness(Setup { topics: topics(), route: route.clone(), ..Setup::default() });
        harness.run_ok();
        assert!(says(&harness, OFFLINE), "{route:?}");
        press(&mut harness, "Coba lagi");
        assert_eq!(taken(&mut harness), [Action::Retry]);
    }
    // Selama dimuat tidak ada pesan apa pun yang keliru.
    let topics = Topic::ALL.into_iter().map(|topic| (topic, Load::Loading)).collect();
    let mut harness = harness(Setup { topics, ..Setup::default() });
    harness.run_steps(4);
    assert!(!says(&harness, OFFLINE) && !has_button(&harness, "Coba lagi"));
}

#[test]
fn cards_open_videos_channels_and_their_menu() {
    let setup = Setup { route: Route::Topic(Topic::News), topics: bahan::topics(), ..Setup::default() };
    let mut harness = harness_sized(setup, TALL);
    harness.run_ok();
    // Dari rak kedua, yang isinya kartu biasa.
    let video = bahan::more_videos("Kabar")[0].clone();
    let card = "Kabar nomor 1, Kanal Kabar, 5:01";
    let channel = Route::Channel("UCKanalKabar".to_owned());
    press(&mut harness, card);
    harness.get_all_by_role_and_label(Role::Button, "Buka kanal Kanal Kabar").next().unwrap().click();
    harness.run_ok();
    assert_eq!(taken(&mut harness), [watch(&video), Action::Go(channel.clone())]);

    // Klik kanan membuka pilihannya, dan memilih satu menutupnya.
    let choose = |harness: &mut Harness<'_, Scene>, choice: &str| {
        harness.get_by_role_and_label(Role::Button, card).click_secondary();
        harness.run_ok();
        press(harness, choice);
        assert!(!has_button(harness, "Salin tautan"), "menunya tertutup");
    };
    choose(&mut harness, "Putar berikutnya");
    choose(&mut harness, "Buka kanal");
    choose(&mut harness, "Salin tautan");
    choose(&mut harness, "Buka di YouTube");
    let address = "https://www.youtube.com/watch?v=Kabar----01".to_owned();
    assert_eq!(
        taken(&mut harness),
        [
            Action::PlayNext(video.clone()),
            Action::Go(channel),
            Action::Copy { text: address.clone(), note: "Tautan disalin" },
            Action::OpenOutside(address),
        ]
    );

    // Tombol jam di atas gambar muncul saat kartunya ditunjuk.
    harness.get_by_role_and_label(Role::Button, card).hover();
    harness.run_ok();
    press(&mut harness, "Tonton nanti");
    assert_eq!(taken(&mut harness), [Action::ToggleLater(video)]);
}

#[test]
fn the_big_shelf_unfolds_its_other_videos() {
    let setup = Setup { route: Route::Topic(Topic::News), topics: bahan::topics(), ..Setup::default() };
    let mut harness = harness_sized(setup, TALL);
    harness.run_ok();
    let last = "Berita nomor 5, Kanal Berita, 5:05";
    assert!(has_button(&harness, "Berita nomor 4, Kanal Berita, 5:04") && !has_button(&harness, last));
    press(&mut harness, "Tampilkan 1 video lagi");
    assert!(!has_button(&harness, "Tampilkan 1 video lagi"));
    press(&mut harness, last);
    assert_eq!(taken(&mut harness), [watch(&bahan::more_videos("Berita")[4])]);
}

#[test]
fn a_narrow_window_has_one_video_size() {
    let mut harness = harness_sized(on_watch_page(), SMALLEST);
    wake_controls(&mut harness);
    assert!(has_button(&harness, "Layar penuh") && !has_button(&harness, "Selebar jendela"));
    key(&mut harness, Key::T);
    assert!(taken(&mut harness).is_empty());
}

#[test]
fn shelves_slide_sideways() {
    let route = Route::Channel("UCJalanRel".to_owned());
    let mut harness = harness(Setup { route, channel: Some(channel_view(ChannelTab::Home)), ..Setup::default() });
    harness.run_ok();
    // Tiga kartu muat berdampingan, jadi yang keempat memulai bagian kedua.
    let (first, fourth) =
        ("Naik Kereta Malam ke Surabaya, Jalan Rel, 23:57", "Belajar Rust dari Nol, Kelas Kode, 1:00:05");
    let left = |harness: &Harness<'_, Scene>, card: &str| {
        harness.query_by_role_and_label(Role::Button, card).map(|card| card.rect().left())
    };
    let start = left(&harness, first).expect("kartu pertama terlihat");
    press(&mut harness, "Geser Populer ke kanan");
    harness.run_steps(40);
    let moved = left(&harness, fourth).expect("kartu keempat terlihat");
    assert!((moved - start).abs() < 1.0, "kartu keempat menempati tempat kartu pertama: {start} dan {moved}");
    press(&mut harness, "Geser Populer ke kiri");
    harness.run_steps(40);
    let back = left(&harness, first).expect("kartu pertama terlihat lagi");
    assert!((back - start).abs() < 1.0);
    assert!(taken(&mut harness).is_empty());
}

#[test]
fn sidebar_and_history_buttons_navigate() {
    let setup = Setup { can_go_back: true, library: used_library(), ..Setup::default() };
    let mut harness = harness(setup);
    harness.run_ok();
    let places = [
        ("Beranda", Route::Home),
        ("Langganan", Route::Subscriptions),
        ("Koleksi", Route::Library),
        ("Musik", Route::Topic(Topic::Music)),
        ("Live", Route::Topic(Topic::Live)),
        ("Senja Kala", Route::Channel("UCSenjaKala".to_owned())),
    ];
    for (name, route) in places {
        press(&mut harness, name);
        assert_eq!(taken(&mut harness), [Action::Go(route)], "{name}");
    }
    press(&mut harness, "Shorts");
    press(&mut harness, "Pengaturan");
    assert_eq!(taken(&mut harness), [Action::BrowseShorts, Action::OpenSettings(None)]);
    press(&mut harness, "Kembali");
    // Tombol maju ada tetapi belum bisa dipakai.
    harness.get_by_role_and_label(Role::Button, "Maju").click();
    harness.run_ok();
    assert_eq!(taken(&mut harness), [Action::Back]);

    harness.state_mut().setup.can_go_forward = true;
    harness.key_press_modifiers(Modifiers::ALT, Key::ArrowRight);
    harness.key_press_modifiers(Modifiers::ALT, Key::ArrowLeft);
    harness.run_ok();
    assert_eq!(taken(&mut harness), [Action::Forward, Action::Back]);
}

#[test]
fn a_new_version_is_offered_in_the_sidebar() {
    const OFFER: &str = "Versi 9.9.9 tersedia";
    let setup = Setup { update: UpdateState::Newer("9.9.9".to_owned()), library: used_library(), ..Setup::default() };
    for size in [WINDOW, SMALLEST] {
        let mut harness = harness_sized(Setup { update: setup.update.clone(), ..Setup::default() }, size);
        harness.run_ok();
        press(&mut harness, OFFER);
        press(&mut harness, "Pengaturan");
        let site = Action::OpenOutside("https://video.bftx.site".to_owned());
        assert_eq!(taken(&mut harness), [site, Action::OpenSettings(None)]);
    }
    // Kanal langganan tetap tampil di atasnya.
    let mut offered = harness(setup);
    offered.run_ok();
    assert!(has_button(&offered, "Senja Kala") && has_button(&offered, OFFER));
    offered.state_mut().setup.settings.check_updates = false;
    offered.run_ok();
    assert!(!has_button(&offered, OFFER), "pemberitahuannya dimatikan");
}

#[test]
fn new_videos_are_counted_in_the_sidebar() {
    for size in [WINDOW, SMALLEST] {
        let mut harness = harness_sized(Setup { unseen: 3, ..Setup::default() }, size);
        harness.run_ok();
        press(&mut harness, "Langganan, 3 video baru");
        harness.state_mut().setup.unseen = 0;
        harness.run_ok();
        press(&mut harness, "Langganan");
        assert_eq!(taken(&mut harness), [Action::Go(Route::Subscriptions), Action::Go(Route::Subscriptions)]);
    }
}

/// Lonceng di halaman kanal mengatur satu kanal, dan tombol di halaman
/// Langganan mengatur semuanya.
#[test]
fn bells_choose_whose_new_videos_are_told() {
    const RING: &str = "Beri tahu video baru";
    let route = Route::Channel("UCJalanRel".to_owned());
    let setup = Setup { route, channel: Some(channel_view(ChannelTab::Home)), ..Setup::default() };
    let mut harness = harness_sized(setup, TALL);
    harness.run_ok();
    assert!(!has_button(&harness, RING), "kanalnya belum dilanggani");
    let channel = bahan::channel("Jalan Rel", "1,26 jt subscriber");
    harness.state_mut().setup.library.lists.set_following(&channel, true);
    harness.run_ok();
    press(&mut harness, RING);
    harness.state_mut().setup.settings.set_bell(&channel.id, true);
    harness.run_ok();
    press(&mut harness, "Berhenti memberi tahu video baru");
    let bell = |on: bool| Action::SetBell { channel: channel.clone(), on };
    assert_eq!(taken(&mut harness), [bell(true), bell(false)]);

    let setup = Setup { route: Route::Subscriptions, library: used_library(), ..Setup::default() };
    let mut harness = harness_sized(setup, WINDOW);
    harness.run_ok();
    press(&mut harness, RING);
    harness.state_mut().setup.settings.set_notify(true);
    harness.run_ok();
    press(&mut harness, "Video baru diberitahukan, klik untuk berhenti");
    assert_eq!(taken(&mut harness), [Action::SetNotify(true), Action::SetNotify(false)]);
}

#[test]
fn settings_tell_whose_new_videos_are_told() {
    let setup = Setup { dialog: Some(settings::Section::Notify), library: used_library(), ..Setup::default() };
    let mut harness = harness(setup);
    harness.run_ok();
    press_role(&mut harness, Role::Switch, "Beri tahu video baru");
    harness.state_mut().setup.settings.set_notify(true);
    harness.run_ok();
    press_role(&mut harness, Role::Switch, "Beri tahu video baru");
    assert_eq!(taken(&mut harness), [Action::SetNotify(true), Action::SetNotify(false)]);
}

#[test]
fn window_is_moved_resized_and_closed_by_the_app() {
    // Langkah waktunya dibuat pendek, supaya dua klik masih terhitung klik dua
    // kali.
    let mut harness = build(builder(WINDOW).with_step_dt(0.05), Setup::default());
    harness.run_ok();
    press(&mut harness, "Kecilkan");
    press(&mut harness, "Besarkan");
    press(&mut harness, "Tutup");
    use WindowAction::{Close, Minimize, ToggleMaximize};
    assert_eq!(taken(&mut harness), [Action::Window(Minimize), Action::Window(ToggleMaximize), Action::Window(Close)]);

    // Menyeret bidang kosong bilah atas menggeser jendela.
    let empty = pos2(960.0, 28.0);
    harness.hover_at(empty);
    harness.drag_at(empty);
    harness.step();
    harness.hover_at(empty + vec2(40.0, 30.0));
    harness.step();
    harness.drop_at(empty + vec2(40.0, 30.0));
    harness.run_ok();
    assert_eq!(taken(&mut harness), [Action::Window(WindowAction::Drag)]);

    // Klik dua kali di tempat yang sama membesarkan jendela.
    double_click(&mut harness, empty);
    assert_eq!(taken(&mut harness), [Action::Window(ToggleMaximize)]);

    for (pos, direction) in [
        (pos2(2.0, 380.0), ResizeDirection::West),
        (pos2(WINDOW.x - 2.0, WINDOW.y - 2.0), ResizeDirection::SouthEast),
        (pos2(600.0, WINDOW.y - 2.0), ResizeDirection::South),
    ] {
        harness.hover_at(pos);
        harness.drag_at(pos);
        harness.step();
        harness.drop_at(pos);
        harness.run_ok();
        assert_eq!(taken(&mut harness), [Action::Window(WindowAction::Resize(direction))], "{direction:?}");
    }
}

fn double_click(harness: &mut Harness<'_, Scene>, pos: Pos2) {
    for pressed in [true, false, true, false] {
        let button = PointerButton::Primary;
        harness.event(Event::PointerButton { pos, button, pressed, modifiers: Modifiers::NONE });
    }
    harness.run_ok();
}

/// Mengetik di kolom cari.
fn type_query(harness: &mut Harness<'_, Scene>, text: &str) {
    harness.key_press_modifiers(Modifiers::COMMAND, Key::F);
    harness.run_ok();
    harness.event(Event::Text(text.to_owned()));
    harness.run_ok();
}

#[test]
fn typing_offers_suggestions_and_enter_searches() {
    let suggestions = ["kereta api", "kereta malam", "kereta gantung"].map(str::to_owned).to_vec();
    let mut harness = harness(Setup { suggestions: suggestions.clone(), ..Setup::default() });
    harness.run_ok();
    assert!(!has_button(&harness, "kereta api"), "baru tampil saat mengetik");
    type_query(&mut harness, "kereta");
    assert_eq!(taken(&mut harness), [Action::Typed("kereta".to_owned())]);
    assert!(suggestions.iter().all(|offer| has_button(&harness, offer)));
    key(&mut harness, Key::Enter);
    assert_eq!(taken(&mut harness), [Action::Search("kereta".to_owned())]);
    assert!(!has_button(&harness, "kereta api"), "daftarnya tertutup setelah mencari");

    // Panah memilih saran.
    type_query(&mut harness, " m");
    taken(&mut harness);
    key(&mut harness, Key::ArrowDown);
    key(&mut harness, Key::ArrowDown);
    key(&mut harness, Key::Enter);
    assert_eq!(taken(&mut harness), [Action::Search("kereta malam".to_owned())]);
    assert_eq!(harness.state().state.query, "kereta malam");

    // Esc menutup daftarnya tanpa menghapus tulisannya, dan saran bisa diklik.
    type_query(&mut harness, "x");
    key(&mut harness, Key::Escape);
    assert!(!has_button(&harness, "kereta gantung"));
    type_query(&mut harness, "y");
    taken(&mut harness);
    press(&mut harness, "kereta gantung");
    assert_eq!(taken(&mut harness), [Action::Search("kereta gantung".to_owned())]);
    press(&mut harness, "Hapus tulisan");
    assert_eq!(taken(&mut harness), [Action::Typed(String::new())]);
}

#[test]
fn an_empty_field_offers_past_searches() {
    let mut harness = harness(Setup { library: used_library(), ..Setup::default() });
    harness.run_ok();
    key(&mut harness, Key::Slash);
    harness.run_ok();
    press(&mut harness, "resep rendang");
    assert_eq!(taken(&mut harness), [Action::Search("resep rendang".to_owned())]);
    press(&mut harness, "Hapus tulisan");
    harness.run_ok();
    press(&mut harness, "Hapus riwayat pencarian");
    assert_eq!(taken(&mut harness), [Action::Typed(String::new()), Action::ForgetSearches]);
}

#[test]
fn search_results_open_and_filter() {
    let setup = Setup { route: Route::Search, search: Some(found()), ..Setup::default() };
    let mut harness = harness_sized(setup, TALL);
    harness.run_ok();
    let videos = bahan::videos();
    press(&mut harness, "Naik Kereta Malam ke Surabaya, Jalan Rel, 23:57");
    press(&mut harness, "Kanal Jalan Rel");
    press(&mut harness, "Langganan Jalan Rel");
    press(&mut harness, "Playlist Kereta dari Ujung ke Ujung");
    press(&mut harness, "Kanal");
    press(&mut harness, "Semua");
    let mut first = videos[0].clone();
    first.snippet = Some("Perjalanan sembilan jam di gerbong ekonomi, dari sore sampai pagi.".to_owned());
    assert_eq!(
        taken(&mut harness),
        [
            watch(&first),
            Action::Go(Route::Channel("UCJalanRel".to_owned())),
            Action::ToggleFollow(bahan::channel("Jalan Rel", "1,26 jt subscriber")),
            Action::Go(Route::Playlist("PLaaaaaaaa3".to_owned())),
            Action::SetFilter(Filter::Channels),
        ],
        "penyaring yang sedang dipakai tidak meminta apa-apa"
    );
    assert!(has_heading(&harness, "Shorts"));
}

#[test]
fn search_states_are_explained() {
    let search = |page: Load<SearchPage>, filter: Filter| Search { page, filter, ..found() };
    let show = |search: Option<Search>| {
        let mut harness = harness(Setup { route: Route::Search, search, ..Setup::default() });
        harness.run_steps(6);
        harness
    };
    assert!(says(&show(None), "Cari video"));
    let empty = || Load::Ready(SearchPage::default());
    assert!(says(&show(Some(search(empty(), Filter::All))), "Tidak ada hasil untuk \"kereta\"."));
    assert!(says(&show(Some(search(empty(), Filter::Live))), "Tidak ada hasil untuk \"kereta\" di pilihan Live."));

    let mut corrected = found();
    corrected.page.ready_mut().unwrap().corrected = Some("kereta api".to_owned());
    assert!(says(&show(Some(corrected)), "Yang ditampilkan hasil untuk \"kereta api\"."));

    let mut harness = show(Some(search(failed(), Filter::All)));
    assert!(says(&harness, OFFLINE));
    press(&mut harness, "Coba lagi");
    assert_eq!(taken(&mut harness), [Action::Retry]);
    // Kalau bukan karena internet, sebabnya ikut ditulis.
    let failure = Load::Failed { offline: false, detail: "YouTube menjawab 500".to_owned() };
    let harness = show(Some(search(failure, Filter::All)));
    assert!(says(&harness, "Pencarian tidak berhasil.") && says(&harness, "YouTube menjawab 500"));
}

#[test]
fn channel_page_has_tabs_and_sorting() {
    let route = Route::Channel("UCJalanRel".to_owned());
    let setup = Setup { route: route.clone(), channel: Some(channel_view(ChannelTab::Home)), ..Setup::default() };
    let mut harness = harness_sized(setup, TALL);
    harness.run_ok();
    assert!(says(&harness, "Jalan Rel") && says(&harness, "@jalanrel · 1,26 jt subscriber · 214 video"));
    press(&mut harness, "Langganan Jalan Rel");
    press(&mut harness, "Video");
    let channel = bahan::channel("Jalan Rel", "1,26 jt subscriber");
    assert_eq!(taken(&mut harness), [Action::ToggleFollow(channel), Action::OpenTab(ChannelTab::Videos)]);

    let setup = Setup { route, channel: Some(channel_view(ChannelTab::Videos)), ..Setup::default() };
    let mut harness = harness_sized(setup, TALL);
    harness.run_ok();
    press(&mut harness, "Populer");
    press(&mut harness, "Merakit Sepeda Tua, Bengkel Pak Min, 30:22");
    assert_eq!(taken(&mut harness), [Action::SortTab(1), watch(&bahan::videos()[7])]);
}

#[test]
fn playlist_page_plays_from_any_row() {
    let setup =
        Setup { route: Route::Playlist("PLaaaaaaaa3".to_owned()), playlist: Some(playlist_view()), ..Setup::default() };
    let mut harness = harness_sized(setup, TALL);
    harness.run_ok();
    let title = "Kereta dari Ujung ke Ujung";
    let from = |index: usize| Action::WatchPlaylist { title: title.to_owned(), videos: bahan::videos(), index };
    press(&mut harness, &format!("Putar semua {title}"));
    press(&mut harness, "Belajar Rust dari Nol, Kelas Kode, 1:00:05");
    press(&mut harness, "Simpan");
    assert_eq!(taken(&mut harness), [from(0), from(3), Action::ToggleSave(bahan::playlists()[2].clone())]);

    press(&mut harness, &format!("Acak {title}"));
    let shuffled = taken(&mut harness);
    let [Action::WatchPlaylist { videos, index: 0, .. }] = shuffled.as_slice() else { panic!("{shuffled:?}") };
    let ids = |videos: &[Video]| {
        let mut ids: Vec<String> = videos.iter().map(|video| video.id.clone()).collect();
        ids.sort();
        ids
    };
    assert_eq!(ids(videos), ids(&bahan::videos()), "isinya sama, urutannya saja yang berubah");
}

#[test]
fn library_and_subscriptions_start_empty_and_fill_up() {
    for (route, text) in [(Route::Library, "Koleksi masih kosong"), (Route::Subscriptions, "Belum ada langganan")] {
        let mut harness = harness(Setup { route, ..Setup::default() });
        harness.run_ok();
        assert!(says(&harness, text), "{text}");
    }

    let setup = Setup { route: Route::Library, library: used_library(), ..Setup::default() };
    let mut harness = harness_sized(setup, TALL);
    harness.run_ok();
    for title in ["Riwayat", "Tonton nanti", "Disukai", "Playlist tersimpan"] {
        assert!(says(&harness, title), "{title}");
    }
    let card = "Rendang di Dapur Kecil, Dapur Bu Sari, 15:12";
    harness.get_by_role_and_label(Role::Button, card).click_secondary();
    harness.run_ok();
    press(&mut harness, "Hapus dari riwayat");
    assert_eq!(taken(&mut harness), [Action::Forget("video-aaa02".to_owned())]);

    let setup = Setup { route: Route::Subscriptions, library: used_library(), ..Setup::default() };
    let mut harness = harness_sized(setup, TALL);
    harness.run_ok();
    press(&mut harness, "Periksa lagi");
    press(&mut harness, "Kanal Dapur Bu Sari");
    let channel = Route::Channel("UCDapurBuSari".to_owned());
    assert_eq!(taken(&mut harness), [Action::CheckSubscriptions, Action::Go(channel)]);
}

#[test]
fn the_account_button_explains_every_state() {
    let failure = "Jendela masuknya tidak bisa dibuka.".to_owned();
    let states = [
        (AccountState::SignedOut, "Masuk dengan akun Google", "Buka halaman Google", Action::SignIn),
        (AccountState::SigningIn { checking: false }, "Menunggu halaman Google", "Batalkan", Action::CancelSignIn),
        (AccountState::SigningIn { checking: true }, "Memeriksa akun", "Batalkan", Action::CancelSignIn),
        (AccountState::Expired, "Sesi akunnya sudah habis", "Masuk lagi", Action::SignIn),
        (AccountState::Failed(failure.clone()), "Masuk belum berhasil", "Coba lagi", Action::SignIn),
    ];
    for (account, title, button, action) in states {
        let mut harness = harness(Setup { account, ..at_home() });
        // Tombolnya berputar selama menunggu, jadi bingkainya tidak pernah
        // tenang.
        harness.run_steps(4);
        assert!(!says(&harness, title), "menunya tertutup: {title}");
        harness.get_by_role_and_label(Role::Button, "Akun Google").click();
        harness.run_steps(6);
        assert!(says(&harness, title), "{title}");
        assert_eq!(says(&harness, &failure), title == "Masuk belum berhasil");
        harness.get_by_role_and_label(Role::Button, button).click();
        harness.run_steps(6);
        assert_eq!(taken(&mut harness), [action], "{title}");
        assert!(!says(&harness, title), "menunya menutup setelah dipilih: {title}");
    }

    let mut harness = harness(signed_in(bahan::personal()));
    harness.run_ok();
    press(&mut harness, "Akun Google");
    assert!(says(&harness, "Sari Contoh") && says(&harness, "@saricontoh"));
    press(&mut harness, "Akun dan pengaturan");
    press(&mut harness, "Akun Google");
    press(&mut harness, "Keluar");
    let account = Some(settings::Section::Account);
    assert_eq!(taken(&mut harness), [Action::OpenSettings(account), Action::SignOut]);
}

#[test]
fn a_failed_sign_in_opens_its_explanation() {
    let failure = "Jendela masuknya tidak bisa dibuka.";
    let mut harness = harness(Setup { account: AccountState::Failed(failure.to_owned()), ..at_home() });
    harness.run_ok();
    assert!(!says(&harness, failure));
    let ctx = harness.ctx.clone();
    harness.state_mut().state.show_account(&ctx);
    harness.run_ok();
    assert!(says(&harness, failure), "terbuka tanpa diklik");
    // Klik di luarnya menutupnya, dan tidak terbuka lagi sendiri.
    let elsewhere = pos2(600.0, 700.0);
    harness.hover_at(elsewhere);
    harness.drag_at(elsewhere);
    harness.drop_at(elsewhere);
    harness.run_ok();
    assert!(!says(&harness, failure));
}

#[test]
fn the_account_home_is_made_of_recommendations() {
    let mut setup = signed_in(bahan::personal());
    setup.library.watched(&bahan::videos()[0], 240, 1437, 3);
    let mut harness = harness_sized(setup, TALL);
    harness.run_ok();
    for title in ["Rekomendasi", "Shorts", "Rekomendasi lainnya"] {
        assert!(has_heading(&harness, title), "{title}");
    }
    for title in ["Lanjutkan menonton", "Terbaru dari langganan"] {
        assert!(has_button(&harness, &format!("Buka {title}")), "{title}");
    }
    assert!(!says(&harness, "Olahraga nomor 1") && !has_button(&harness, "Buka Video klip terbaru"));
    let hero = &bahan::recommended()[0];
    press(&mut harness, &format!("Tonton {}", hero.title));
    // Yang tampil besar tidak diulang di kisinya. Kartunya hanya ada di rak
    // yang belum selesai ditonton.
    let card = "Naik Kereta Malam ke Surabaya, Jalan Rel, 23:57";
    assert_eq!(harness.get_all_by_role_and_label(Role::Button, card).count(), 1);
    press(&mut harness, "Buka Terbaru dari langganan");
    assert_eq!(taken(&mut harness), [watch(hero), Action::Go(Route::Subscriptions)]);
}

#[test]
fn account_rows_continue_near_their_end() {
    for route in [Route::Home, Route::Subscriptions] {
        let mut personal = bahan::personal();
        personal.home.more = Some("rekomendasi".to_owned());
        personal.latest.more = Some("langganan".to_owned());
        let mut harness = harness_sized(Setup { route: route.clone(), ..signed_in(personal.clone()) }, TALL);
        harness.run_steps(4);
        let asked = taken(&mut harness);
        assert!(!asked.is_empty() && asked.iter().all(|action| *action == Action::More), "{route:?}: {asked:?}");

        personal.home.loading_more = true;
        personal.latest.loading_more = true;
        let mut harness = harness_sized(Setup { route: route.clone(), ..signed_in(personal) }, TALL);
        harness.run_steps(4);
        assert_eq!(taken(&mut harness), [], "tidak diminta dua kali di {route:?}");
        let mut harness = harness_sized(Setup { route, ..signed_in(bahan::personal()) }, TALL);
        harness.run_steps(4);
        assert_eq!(taken(&mut harness), [], "tidak ada lanjutannya");
    }
}

#[test]
fn the_account_home_waits_or_falls_back() {
    // Selama rekomendasinya ditunggu tidak ada pesan yang keliru.
    let mut harness = harness(signed_in(arriving()));
    harness.run_steps(4);
    assert!(!says(&harness, "Rekomendasi") && !has_button(&harness, "Coba lagi") && !says(&harness, OFFLINE));

    // Akun yang riwayatnya dimatikan tidak diberi rekomendasi.
    let personal = Personal { home: Stream::default(), ..bahan::personal() };
    let setup = Setup { account: AccountState::SignedIn(Box::new(personal)), ..at_home() };
    let mut harness = harness_sized(setup, TALL);
    harness.run_ok();
    assert!(has_button(&harness, "Buka Video klip terbaru") && has_button(&harness, "Buka Terbaru dari langganan"));
    assert!(!says(&harness, "Rekomendasi"));
}

#[test]
fn the_account_fills_the_sidebar_and_marks_its_videos() {
    let mut harness = harness_sized(Setup { library: used_library(), ..signed_in(bahan::personal()) }, TALL);
    harness.run_ok();
    press(&mut harness, "Bengkel Pak Min");
    assert_eq!(taken(&mut harness), [Action::Go(Route::Channel("UCBengkelPakMin".to_owned()))]);

    // Tombol suka mengikuti yang dikatakan YouTube tentang video ini, bukan
    // daftar yang sudah dimuat.
    let (like, unlike) = ("Suka, 111 rb", "Batal suka, 111 rb");
    for (liked, label) in [(None, like), (Some(false), like), (Some(true), unlike)] {
        let mut setup = Setup { account: signed_in(bahan::personal()).account, ..on_watch_page() };
        setup.watching.as_mut().unwrap().liked = liked;
        let mut harness = harness_sized(setup, TALL);
        harness.run_ok();
        assert!(has_button(&harness, label), "{liked:?}");
    }
    let mut setup = Setup { library: used_library(), ..on_watch_page() };
    let watching = setup.watching.as_mut().unwrap();
    watching.video = bahan::videos()[4].clone();
    let mut harness = harness_sized(setup, TALL);
    harness.run_ok();
    assert!(has_button(&harness, unlike), "tanpa akun, daftarnya yang dipakai");
}

#[test]
fn the_account_collection_opens_its_lists() {
    let mut personal = bahan::personal();
    personal.history.more = Some("riwayat".to_owned());
    let setup = Setup { route: Route::Library, library: used_library(), ..signed_in(personal) };
    let mut harness = harness_sized(setup, vec2(1240.0, 3600.0));
    harness.run_ok();
    for title in ["Sari Contoh", "Riwayat di komputer ini", "Riwayat YouTube", "Tonton nanti", "Disukai", "Playlist"] {
        assert!(harness.query_all_by_label(title).count() > 0, "{title}");
    }
    assert!(!has_button(&harness, "Tampilkan yang lebih lama"), "belum dibuka seluruhnya");
    // Berurutan dari atas: riwayat YouTube, Tonton nanti, lalu Disukai.
    let whole = |harness: &mut Harness<'_, Scene>, place: usize| {
        let mut buttons: Vec<_> = harness.get_all_by_role_and_label(Role::Button, "Tampilkan semua").collect();
        buttons.sort_by(|a, b| a.rect().top().total_cmp(&b.rect().top()));
        buttons[place].click();
        harness.run_ok();
    };
    whole(&mut harness, 1);
    whole(&mut harness, 2);
    let own = |id: &str| Action::Go(Route::Playlist(id.to_owned()));
    assert_eq!(taken(&mut harness), [own(LATER), own(LIKED)]);
    whole(&mut harness, 0);
    press(&mut harness, "Tampilkan yang lebih lama");
    assert_eq!(taken(&mut harness), [Action::More]);
}

#[test]
fn account_pages_say_what_is_missing() {
    let empty = Personal {
        progress: bahan::SECTIONS.map(|section| (section, Load::Ready(()))).into(),
        account: bahan::personal().account,
        ..Personal::default()
    };
    let mut harness = harness_sized(Setup { route: Route::Library, ..signed_in(empty.clone()) }, TALL);
    harness.run_ok();
    assert_eq!(harness.query_all_by_label("Belum ada isinya.").count(), 4);
    let mut harness = harness_sized(Setup { route: Route::Subscriptions, ..signed_in(empty) }, WINDOW);
    harness.run_ok();
    assert!(says(&harness, "Belum ada langganan") && !has_button(&harness, "Masuk dengan akun Google"));

    let mut broken = arriving();
    broken.progress = bahan::SECTIONS.map(|section| (section, failed())).into();
    broken.progress.insert(Section::Liked, Load::Failed { offline: false, detail: "server menjawab 500".to_owned() });
    let mut harness = harness_sized(Setup { route: Route::Library, ..signed_in(broken.clone()) }, TALL);
    harness.run_ok();
    assert_eq!(harness.query_all_by_label("Tidak bisa terhubung ke YouTube.").count(), 3);
    assert!(says(&harness, "Bagian ini tidak bisa dimuat."));
    harness.get_all_by_role_and_label(Role::Button, "Coba lagi").next().unwrap().click();
    harness.run_ok();
    assert_eq!(taken(&mut harness), [Action::Retry]);
    let mut harness = harness_sized(Setup { route: Route::Subscriptions, ..signed_in(broken) }, WINDOW);
    harness.run_ok();
    assert!(says(&harness, OFFLINE));

    // Selama dimuat tidak ada yang disebut kosong atau gagal.
    for route in [Route::Library, Route::Subscriptions] {
        let setup = Setup { route, checking: true, ..signed_in(arriving()) };
        let mut harness = harness_sized(setup, TALL);
        harness.run_steps(4);
        for text in ["Belum ada isinya.", "Belum ada langganan", OFFLINE, "Tidak bisa terhubung ke YouTube."] {
            assert!(!says(&harness, text), "{text}");
        }
    }
}

#[test]
fn own_playlists_have_no_save_button() {
    let playlist = |id: &str, owner: &str, setup: Setup| {
        let mut view = playlist_view();
        if let Load::Ready(page) = &mut view.page {
            page.playlist.owner.name = owner.to_owned();
        }
        let mut harness = harness(Setup { route: Route::Playlist(id.to_owned()), playlist: Some(view), ..setup });
        harness.run_ok();
        has_button(&harness, "Simpan")
    };
    assert!(playlist("PLaaaaaaaa3", "Sari Contoh", at_home()), "tanpa akun semua playlist milik orang lain");
    let account = || signed_in(bahan::personal());
    assert!(!playlist("PLaaaaaaaa3", "Sari Contoh", account()));
    assert!(!playlist(LATER, "", account()));
    let mut personal = bahan::personal();
    personal.lists.playlists.clear();
    assert!(playlist("PLaaaaaaaa3", "Jalan Rel", signed_in(personal)));
}

#[test]
fn empty_pages_offer_to_sign_in() {
    for route in [Route::Library, Route::Subscriptions] {
        let mut harness = harness_sized(Setup { route: route.clone(), ..Setup::default() }, WINDOW);
        harness.run_ok();
        press(&mut harness, "Masuk dengan akun Google");
        assert_eq!(taken(&mut harness), [Action::SignIn], "{route:?}");
        let account = AccountState::SigningIn { checking: false };
        let mut harness = harness_sized(Setup { route, account, ..Setup::default() }, WINDOW);
        harness.run_steps(4);
        assert!(!has_button(&harness, "Masuk dengan akun Google"), "jendelanya sudah terbuka");
    }
}

#[test]
fn settings_show_the_account() {
    let at_settings = |account: AccountState| {
        let dialog = Some(settings::Section::Account);
        let mut harness = harness(Setup { dialog, account, ..Setup::default() });
        harness.run_steps(4);
        harness
    };
    let mut harness = at_settings(AccountState::SignedOut);
    press(&mut harness, "Buka halaman Google");
    assert_eq!(taken(&mut harness), [Action::SignIn]);
    let mut harness = at_settings(AccountState::SigningIn { checking: false });
    harness.get_by_role_and_label(Role::Button, "Batalkan").click();
    harness.run_steps(4);
    assert_eq!(taken(&mut harness), [Action::CancelSignIn]);
    let mut harness = at_settings(signed_in(bahan::personal()).account);
    assert!(says(&harness, "Sari Contoh") && says(&harness, "@saricontoh"));
    press(&mut harness, "Keluar dari akun Google");
    assert_eq!(taken(&mut harness), [Action::SignOut]);
}

#[test]
fn settings_send_their_choices() {
    let folder = PathBuf::from("C:\\Data\\BFTX Video");
    let dialog = Some(settings::Section::Playback);
    let setup = Setup { dialog, library: used_library(), data_folder: Some(folder), ..Setup::default() };
    let mut harness = harness(setup);
    harness.run_ok();
    press(&mut harness, "720p");
    press(&mut harness, "Inggris");
    press_role(&mut harness, Role::Switch, "Lanjut ke video berikutnya");
    press_role(&mut harness, Role::Tab, "Subtitle");
    press_role(&mut harness, Role::Switch, "Tampilkan subtitle");
    assert!(!has_button(&harness, "Kembalikan seperti semula"), "tampilannya masih yang semula");
    reach(&mut harness, Role::RadioButton, "Ukuran: Besar");
    reach(&mut harness, Role::RadioButton, "Letak: Atas");
    press_role(&mut harness, Role::Tab, "Data");
    assert!(mentions(&harness, "C:\\Data\\BFTX Video"));
    press_role(&mut harness, Role::Switch, "Catat video yang ditonton");
    press(&mut harness, "Hapus riwayat tontonan");
    press(&mut harness, "Hapus riwayat pencarian");
    press(&mut harness, "Buka folder data");
    press_role(&mut harness, Role::Tab, "Menu Start");
    press_role(&mut harness, Role::Switch, "Tampilkan di menu Start");
    press_role(&mut harness, Role::Tab, "Tentang");
    press(&mut harness, "Buka halaman BFTX Video di GitHub");
    press(&mut harness, "Buka situs BFTX Video");
    assert_eq!(
        taken(&mut harness),
        [
            Action::SetQuality(Some(720)),
            Action::SetSound(Some("en".to_owned())),
            Action::SetAutoplay(false),
            Action::ToggleCaptions,
            Action::SetCaptionLook(CaptionLook { size: Size::Large, ..CaptionLook::default() }),
            Action::SetCaptionLook(CaptionLook { spot: Spot::Top, ..CaptionLook::default() }),
            Action::SetKeepHistory(false),
            Action::ClearHistory,
            Action::ForgetSearches,
            Action::OpenDataFolder,
            Action::SetStartMenu(false),
            Action::OpenOutside("https://github.com/mihdan15/bftx-video".to_owned()),
            Action::OpenOutside("https://video.bftx.site".to_owned()),
        ]
    );
}

/// Pengaturan melayang di atas halaman, yang tidak ikut bereaksi selama itu.
#[test]
fn settings_float_over_the_page() {
    let is_open = |harness: &Harness<'_, Scene>| harness.query_by_role_and_label(Role::Dialog, "Pengaturan").is_some();
    let open = |harness: &mut Harness<'_, Scene>, section: Option<settings::Section>| {
        let ctx = harness.ctx.clone();
        harness.state_mut().state.open_settings(&ctx, section);
        harness.run_ok();
    };
    let chosen = |harness: &Harness<'_, Scene>, title: &str| {
        harness.get_by_role_and_label(Role::Tab, title).accesskit_node().toggled() == Some(Toggled::True)
    };
    let mut harness = harness(on_watch_page());
    harness.run_ok();
    harness.key_press_modifiers(Modifiers::COMMAND, Key::Comma);
    harness.run_ok();
    assert_eq!(taken(&mut harness), [Action::OpenSettings(None)]);

    assert!(!is_open(&harness));
    open(&mut harness, None);
    assert!(is_open(&harness) && chosen(&harness, "Akun Google"), "yang pertama akunnya");
    for pressed in [Key::Space, Key::F, Key::M, Key::ArrowRight, Key::N, Key::I] {
        key(&mut harness, pressed);
    }
    harness.key_press_modifiers(Modifiers::ALT, Key::ArrowLeft);
    harness.run_ok();
    assert_eq!(taken(&mut harness), [], "tombol halaman di belakangnya tidak berlaku");

    // Bagian yang terakhir dibuka tampil lagi, setelah ditutup dengan silang,
    // Esc, atau klik di luarnya.
    press_role(&mut harness, Role::Tab, "Pintasan");
    press(&mut harness, "Tutup pengaturan");
    assert!(!is_open(&harness));
    open(&mut harness, None);
    assert!(chosen(&harness, "Pintasan") && mentions(&harness, "Putar dan jeda: Spasi atau K"));
    key(&mut harness, Key::Escape);
    assert!(!is_open(&harness));
    open(&mut harness, Some(settings::Section::About));
    assert!(chosen(&harness, "Tentang") && !chosen(&harness, "Pintasan"));
    let outside = harness.get_by_role_and_label(Role::Button, "Suka, 111 rb").rect().center();
    let outside = pos2(outside.x, WINDOW.y - 20.0);
    tap_at(&mut harness, outside);
    harness.run_ok();
    assert!(!is_open(&harness));
    assert_eq!(taken(&mut harness), [], "kliknya hanya menutup");
    press(&mut harness, "Suka, 111 rb");
    assert_eq!(taken(&mut harness).len(), 1);
}

#[test]
fn settings_can_be_searched() {
    let mut harness = harness(Setup { dialog: Some(settings::Section::Account), ..Setup::default() });
    harness.run_ok();
    let field = Id::unique("cari-pengaturan");
    let focused = |harness: &Harness<'_, Scene>| harness.ctx.memory(|memory| memory.has_focus(field));
    // Garis miringnya membuka kolom cari dan tidak ikut tertulis.
    harness.key_press(Key::Slash);
    harness.event(Event::Text("/".to_owned()));
    harness.run_ok();
    assert!(focused(&harness));
    harness.event(Event::Text("dub".to_owned()));
    harness.run_ok();
    assert!(harness.query_by_role_and_label(Role::Tab, "Data").is_none(), "hasilnya menggantikan daftar bagian");
    press(&mut harness, "Bahasa audio, Pemutaran");
    press(&mut harness, "Indonesia");
    assert_eq!(taken(&mut harness), [Action::SetSound(Some("id".to_owned()))]);

    // Enter membuka hasil pertama. Esc mengosongkan kolomnya dulu, baru
    // menutup jendelanya.
    key(&mut harness, Key::Escape);
    harness.key_press_modifiers(Modifiers::COMMAND, Key::F);
    harness.run_ok();
    harness.event(Event::Text("cek versi".to_owned()));
    harness.run_ok();
    key(&mut harness, Key::Enter);
    assert!(has_button(&harness, "Cek versi baru"));
    key(&mut harness, Key::Escape);
    assert!(harness.query_by_role_and_label(Role::Tab, "Data").is_some());
    harness.event(Event::Text("/".to_owned()));
    harness.run_ok();
    harness.event(Event::Text("kulkas".to_owned()));
    harness.run_ok();
    assert!(says(&harness, "Tidak ada pengaturan yang cocok dengan \"kulkas\"."));
    key(&mut harness, Key::Escape);
    key(&mut harness, Key::Escape);
    assert!(harness.query_by_role_and_label(Role::Dialog, "Pengaturan").is_none());
}

/// Semua bagian muat di jendela terkecil, tanpa yang keluar dari tepinya.
#[test]
fn settings_fit_the_smallest_window() {
    for size in [WINDOW, SMALLEST] {
        let library = used_library();
        let folder = Some(PathBuf::from("C:\\Users\\Pengguna\\AppData\\Roaming\\BFTX Video"));
        let update = UpdateState::Newer("9.9.9".to_owned());
        let setup =
            Setup { dialog: Some(settings::Section::Account), library, data_folder: folder, update, ..at_home() };
        let mut harness = harness_sized(setup, size);
        harness.run_ok();
        let edge = harness.get_by_role_and_label(Role::Dialog, "Pengaturan").rect();
        assert!(Rect::from_min_size(Pos2::ZERO, size).contains_rect(edge), "{edge:?}");
        for section in settings::Section::all() {
            let tab = harness.get_by_role_and_label(Role::Tab, section.title()).rect();
            assert!(edge.contains_rect(tab), "{section:?} di {tab:?}");
            press_role(&mut harness, Role::Tab, section.title());
            let dialog = harness.get_by_role_and_label(Role::Dialog, "Pengaturan");
            let mut seen = 0;
            for role in [Role::Switch, Role::Button, Role::RadioButton, Role::Label] {
                for node in dialog.query_all_by_role(role) {
                    let (rect, name) = (node.rect(), node.accesskit_node().label());
                    let inside = edge.left() <= rect.left() && rect.right() <= edge.right();
                    assert!(inside, "{section:?} selebar {}: {name:?} di {rect:?}", size.x);
                    seen += 1;
                }
            }
            assert!(seen > 3, "{section:?} hanya berisi {seen}");
        }
    }
}

#[test]
fn settings_tell_whether_there_is_a_new_version() {
    let mut harness = harness(Setup { dialog: Some(settings::Section::About), ..Setup::default() });
    let states = [
        (UpdateState::Unknown, "Versi baru belum pernah dicek.", "Cek versi baru"),
        (UpdateState::Latest, "Ini versi terbaru.", "Cek lagi"),
        (UpdateState::Failed, "Versi baru tidak bisa dicek. Periksa sambungan internet.", "Cek lagi"),
    ];
    for (state, about, button) in states {
        harness.state_mut().setup.update = state;
        harness.run_ok();
        assert!(mentions(&harness, about), "{about}");
        press(&mut harness, button);
        assert_eq!(taken(&mut harness), [Action::CheckUpdate]);
    }
    harness.state_mut().setup.update = UpdateState::Checking;
    harness.run_ok();
    assert!(mentions(&harness, "Mencari versi baru di GitHub."));
    press(&mut harness, "Cek versi baru");
    assert_eq!(taken(&mut harness), [], "sudah sedang dicari");

    harness.state_mut().setup.update = UpdateState::Newer("9.9.9".to_owned());
    harness.run_ok();
    assert!(mentions(&harness, "Versi 9.9.9 sudah bisa diunduh."));
    press(&mut harness, "Buka halaman unduhan");
    press_role(&mut harness, Role::Switch, "Beri tahu kalau ada versi baru");
    let site = Action::OpenOutside("https://video.bftx.site".to_owned());
    assert_eq!(taken(&mut harness), [site, Action::SetCheckUpdates(false)]);
}

/// Suara dan tampilan yang dipilih saat menonton juga terlihat di Pengaturan.
#[test]
fn settings_show_what_was_chosen_while_watching() {
    let mut setup = Setup { dialog: Some(settings::Section::Playback), ..Setup::default() };
    setup.settings.sound = Some("es-US.10".to_owned());
    setup.settings.caption_look.ink = Ink::Yellow;
    let mut harness = harness(setup);
    harness.run_ok();
    // Bahasa selain Indonesia dan Inggris ikut ditawarkan selama dipakai, dan
    // mengekliknya tidak mengubah apa-apa.
    press(&mut harness, "Spanyol");
    assert_eq!(taken(&mut harness), []);
    press(&mut harness, "Asli");
    press_role(&mut harness, Role::Tab, "Subtitle");
    reach(&mut harness, Role::RadioButton, "Warna: Kuning");
    reach(&mut harness, Role::Button, "Kembalikan seperti semula");
    assert_eq!(taken(&mut harness), [Action::SetSound(None), Action::SetCaptionLook(CaptionLook::default())]);
}

#[test]
fn watch_page_describes_the_video() {
    let mut harness = harness_sized(on_watch_page(), TALL);
    harness.run_ok();
    let video = watching().video;
    press(&mut harness, "Suka, 111 rb");
    press(&mut harness, "Tonton nanti");
    press(&mut harness, "Salin tautan");
    press(&mut harness, "Langganan Jalan Rel");
    press(&mut harness, "Buka kanal Jalan Rel");
    press_role(&mut harness, Role::Switch, "Lanjut otomatis");
    press(&mut harness, "Belajar Rust dari Nol, Kelas Kode, 1:00:05");
    assert_eq!(
        taken(&mut harness),
        [
            Action::ToggleLike(video.clone()),
            Action::ToggleLater(video.clone()),
            Action::Copy { text: video.address(), note: "Tautan disalin" },
            Action::ToggleFollow(bahan::channel("Jalan Rel", "1,26 jt subscriber")),
            Action::Go(Route::Channel("UCJalanRel".to_owned())),
            Action::SetAutoplay(false),
            watch(&bahan::videos()[3]),
        ]
    );

    // Keterangannya dilipat sampai diminta. Tanggal lengkapnya ikut terbuka.
    assert!(says(&harness, "1.204.331 x ditonton · 3 minggu lalu"));
    harness.get_all_by_role_and_label(Role::Button, "Selengkapnya").next().unwrap().click();
    harness.run_ok();
    assert!(says(&harness, "1.204.331 x ditonton · 1 Des 2026"));
    press(&mut harness, "Ringkas");
    assert!(says(&harness, "1.204.331 x ditonton · 3 minggu lalu"));
}

#[test]
fn chapters_jump_to_their_time() {
    let mut harness = harness_sized(on_watch_page(), TALL);
    harness.run_ok();
    press(&mut harness, "Bab Tiba di Surabaya, 20:00");
    assert_eq!(taken(&mut harness), [Action::Seek(1200.0)]);
}

#[test]
fn comments_load_sort_and_unfold() {
    let mut setup = on_watch_page();
    setup.watching.as_mut().unwrap().comments = None;
    let mut harness = harness_sized(setup, TALL);
    harness.run_steps(3);
    assert!(taken(&mut harness).contains(&Action::Comments), "diminta begitu hampir terlihat");

    let mut harness = harness_sized(on_watch_page(), TALL);
    harness.run_ok();
    assert!(says(&harness, "5.284 komentar") && says(&harness, "Disematkan"));
    press(&mut harness, "Terbaru");
    press(&mut harness, "2 balasan");
    press(&mut harness, "Buka kanal @rina_sore");
    assert_eq!(
        taken(&mut harness),
        [
            Action::SortComments(1),
            Action::Replies("kunci-balasan".to_owned()),
            Action::Go(Route::Channel("UCrinasore".to_owned())),
        ]
    );

    let mut setup = on_watch_page();
    let view = Replies { open: true, list: Load::Ready(bahan::answers()), loading_more: false };
    setup.watching.as_mut().unwrap().replies.insert("kunci-balasan".to_owned(), view);
    let mut harness = harness_sized(setup, TALL);
    harness.run_ok();
    assert!(says(&harness, "@dewi"));
    press(&mut harness, "Sembunyikan balasan");
    assert_eq!(taken(&mut harness), [Action::Replies("kunci-balasan".to_owned())]);
}

#[test]
fn comments_that_are_off_or_live_say_so() {
    let mut setup = on_watch_page();
    let watching = setup.watching.as_mut().unwrap();
    watching.comments = None;
    watching.details.ready_mut().unwrap().comments = None;
    let mut harness = harness_sized(setup, TALL);
    harness.run_ok();
    assert!(says(&harness, "Komentar video ini dimatikan."));

    harness.state_mut().setup.player = Snapshot { live: true, position: 1430.0, ..playing() };
    harness.run_ok();
    assert!(says(&harness, "Chat siaran langsung hanya bisa dibaca di YouTube."));
    press(&mut harness, "Buka di YouTube");
    assert_eq!(taken(&mut harness), [Action::OpenOutside(watching_address())]);
}

fn watching_address() -> String {
    watching().video.address()
}

/// Menggerakkan penunjuk di atas video supaya kendalinya tampil.
fn wake_controls(harness: &mut Harness<'_, Scene>) {
    harness.hover_at(pos2(400.0, 250.0));
    harness.step();
    harness.hover_at(pos2(404.0, 252.0));
    harness.run_steps(4);
}

/// Seperti [`wake_controls`], di halaman Shorts.
fn wake_shorts(harness: &mut Harness<'_, Scene>) {
    let center = WINDOW.to_pos2() * 0.5 + vec2(112.0, 0.0);
    harness.hover_at(center);
    harness.step();
    harness.hover_at(center + vec2(3.0, 2.0));
    harness.run_steps(4);
}

#[test]
fn player_buttons_send_their_commands() {
    let mut harness = harness(on_watch_page());
    wake_controls(&mut harness);
    press(&mut harness, "Jeda");
    press(&mut harness, "Video berikutnya");
    press(&mut harness, "Bisukan");
    press(&mut harness, "Subtitle");
    press(&mut harness, "Kecilkan ke pojok");
    press(&mut harness, "Selebar jendela");
    press(&mut harness, "Layar penuh");
    assert_eq!(
        taken(&mut harness),
        [
            Action::TogglePause,
            Action::Next,
            Action::ToggleMute,
            Action::ToggleCaptions,
            Action::Shrink,
            Action::SetWide(true),
            Action::SetFullscreen(true),
        ]
    );
    assert!(!has_button(&harness, "Video sebelumnya"), "tidak ada yang sebelumnya");

    // Mengeklik gambarnya menjeda, mengekliknya dua kali membuka layar penuh.
    harness.hover_at(pos2(300.0, 200.0));
    harness.drag_at(pos2(300.0, 200.0));
    harness.drop_at(pos2(300.0, 200.0));
    harness.run_ok();
    assert_eq!(taken(&mut harness), [Action::TogglePause]);
}

#[test]
fn the_timeline_seeks_where_it_is_clicked() {
    let mut harness = harness(on_watch_page());
    wake_controls(&mut harness);
    let bar = harness.get_by_role_and_label(Role::Slider, "Posisi").rect();
    let middle = bar.center();
    harness.hover_at(middle);
    harness.drag_at(middle);
    harness.drop_at(middle);
    harness.run_ok();
    let actions = taken(&mut harness);
    let [Action::Seek(to)] = actions.as_slice() else { panic!("{actions:?}") };
    assert!((to - 1437.0 / 2.0).abs() < 4.0, "{to}");
}

#[test]
fn keys_control_the_player_unless_a_field_is_in_use() {
    let mut harness = harness(on_watch_page());
    harness.run_ok();
    for (pressed, expected) in [
        (Key::Space, Action::TogglePause),
        (Key::K, Action::TogglePause),
        (Key::L, Action::Seek(250.0)),
        (Key::M, Action::ToggleMute),
        (Key::F, Action::SetFullscreen(true)),
        (Key::T, Action::SetWide(true)),
        (Key::C, Action::ToggleCaptions),
        (Key::N, Action::Next),
        (Key::I, Action::Shrink),
        (Key::Num5, Action::Seek(718.5)),
    ] {
        key(&mut harness, pressed);
        assert_eq!(taken(&mut harness), [expected], "{pressed:?}");
        harness.run_steps(12);
    }
    harness.key_press_modifiers(Modifiers::SHIFT, Key::Period);
    harness.run_ok();
    assert_eq!(taken(&mut harness), [Action::SetRate(1.25)]);
    key(&mut harness, Key::ArrowUp);
    assert_eq!(taken(&mut harness), [Action::SetVolume(0.85)]);

    // Selama mengetik, huruf masuk ke kolom cari.
    type_query(&mut harness, "m");
    key(&mut harness, Key::M);
    key(&mut harness, Key::Space);
    assert_eq!(taken(&mut harness), [Action::Typed("m".to_owned())]);
}

#[test]
fn gear_menu_sets_quality_speed_and_captions() {
    let mut harness = harness(on_watch_page());
    wake_controls(&mut harness);
    press(&mut harness, "Setelan video");
    press(&mut harness, "Kualitas");
    press_role(&mut harness, Role::RadioButton, "360p");
    // Menunya kembali ke daftar utama.
    press(&mut harness, "Kecepatan");
    press_role(&mut harness, Role::RadioButton, "1,5x");
    // Tombol subtitle di bilah kendali bernama sama, tetapi lebih sempit.
    let rows = harness.get_all_by_role_and_label(Role::Button, "Subtitle");
    rows.filter(|row| row.rect().width() > 100.0).for_each(|row| row.click());
    harness.run_ok();
    press_role(&mut harness, Role::RadioButton, "Inggris (dibuat otomatis)");
    assert_eq!(taken(&mut harness), [Action::SetQuality(Some(360)), Action::SetRate(1.5), Action::SetTrack(Some(1))]);
}

#[test]
fn gear_menu_switches_between_the_original_and_its_dubs() {
    let mut harness = harness(on_watch_page());
    wake_controls(&mut harness);
    press(&mut harness, "Setelan video");
    press(&mut harness, "Audio");
    press_role(&mut harness, Role::RadioButton, "Inggris");
    assert_eq!(taken(&mut harness), [Action::SetSound(Some("en.3".to_owned()))]);
    harness.state_mut().setup.watching.as_mut().unwrap().sound = 2;
    harness.run_ok();
    press(&mut harness, "Audio");
    press_role(&mut harness, Role::RadioButton, "Indonesia");
    assert_eq!(taken(&mut harness), [Action::SetSound(None)], "yang asli tidak mengunci bahasanya");

    // Video dengan satu suara tidak punya yang dipilih.
    harness.state_mut().setup.watching.as_mut().unwrap().sounds.truncate(1);
    harness.run_ok();
    assert!(has_button(&harness, "Kualitas") && !has_button(&harness, "Audio"));
}

/// Nama satu-satunya pilihan yang bertanda centang di menu yang terbuka.
fn chosen_option(harness: &Harness<'_, Scene>) -> String {
    let options = harness.get_all_by_role(Role::RadioButton).map(|option| option.accesskit_node());
    let chosen: Vec<String> =
        options.filter(|node| node.toggled() == Some(Toggled::True)).filter_map(|node| node.label()).collect();
    let [chosen] = chosen.as_slice() else { panic!("{chosen:?}") };
    chosen.clone()
}

/// Timer setengah jam yang sudah berjalan sebentar.
const RUNNING: sleep::Shown = sleep::Shown { choice: Choice::After(30), left: Some(1772) };

#[test]
fn gear_menu_sets_the_sleep_timer() {
    let mut harness = harness(on_watch_page());
    wake_controls(&mut harness);
    assert!(!has_button(&harness, "Timer tidur"), "tanpa timer tidak ada tandanya di kendali");
    press(&mut harness, "Setelan video");
    press(&mut harness, "Timer tidur");
    assert_eq!(chosen_option(&harness), "Mati");
    press_role(&mut harness, Role::RadioButton, "30 menit");
    // Menunya kembali ke daftar utama.
    press(&mut harness, "Timer tidur");
    press_role(&mut harness, Role::RadioButton, "2 jam");
    press(&mut harness, "Timer tidur");
    press_role(&mut harness, Role::RadioButton, "Akhir video ini");
    press(&mut harness, "Timer tidur");
    press_role(&mut harness, Role::RadioButton, "Mati");
    let chosen = [Some(Choice::After(30)), Some(Choice::After(120)), Some(Choice::EndOfVideo), None];
    assert_eq!(taken(&mut harness), chosen.map(Action::SetSleep));
}

#[test]
fn the_moon_shows_the_time_left_and_opens_the_choices() {
    let mut harness = harness(Setup { sleep: Some(RUNNING), ..on_watch_page() });
    wake_controls(&mut harness);
    let moon = "Timer tidur: video berhenti dalam 29:32";
    press(&mut harness, moon);
    assert_eq!(chosen_option(&harness), "30 menit");
    // Mengekliknya sekali lagi menutup menunya.
    press(&mut harness, moon);
    assert!(harness.query_by_role_and_label(Role::RadioButton, "30 menit").is_none());
    // Dari halaman lain di menu itu, pilihannya langsung terbuka.
    press(&mut harness, "Setelan video");
    press(&mut harness, "Kecepatan");
    press(&mut harness, moon);
    press_role(&mut harness, Role::RadioButton, "45 menit");
    assert_eq!(taken(&mut harness), [Action::SetSleep(Some(Choice::After(45)))]);

    let last = sleep::Shown { choice: Choice::EndOfVideo, left: None };
    harness.state_mut().setup.sleep = Some(last);
    wake_controls(&mut harness);
    assert!(has_button(&harness, "Timer tidur: berhenti di akhir video ini"));
}

#[test]
fn a_video_can_be_repeated_until_told_otherwise() {
    let mut harness = harness(on_watch_page());
    wake_controls(&mut harness);
    assert!(!has_button(&harness, "Berhenti mengulang"), "tandanya hanya tampil selama diulang");
    press(&mut harness, "Setelan video");
    press(&mut harness, "Ulangi video");
    harness.state_mut().setup.repeat = true;
    harness.run_steps(2);
    // Menunya tetap terbuka, jadi bisa langsung dimatikan lagi.
    press(&mut harness, "Ulangi video");
    press(&mut harness, "Berhenti mengulang");
    let expected = [true, false, false].map(Action::SetRepeat);
    assert_eq!(taken(&mut harness), expected);

    // Siaran langsung tidak punya akhir, dan Shorts selalu diulang.
    let live = Snapshot { live: true, ..playing() };
    let mut harness = crate::harness(Setup { player: live, ..on_watch_page() });
    wake_controls(&mut harness);
    press(&mut harness, "Setelan video");
    assert!(has_button(&harness, "Timer tidur") && !has_button(&harness, "Ulangi video"), "siaran langsung");
    let mut harness = crate::harness(on_shorts());
    harness.run_ok();
    wake_shorts(&mut harness);
    press(&mut harness, "Setelan video");
    assert!(has_button(&harness, "Timer tidur") && !has_button(&harness, "Ulangi video"), "Shorts");
}

#[test]
fn only_videos_that_end_can_stop_at_their_end() {
    let live = Snapshot { live: true, ..playing() };
    let mut harness = harness(Setup { player: live, sleep: Some(RUNNING), ..on_watch_page() });
    wake_controls(&mut harness);
    press(&mut harness, "Timer tidur: video berhenti dalam 29:32");
    let offers =
        |harness: &Harness<'_, Scene>, name: &str| harness.query_by_role_and_label(Role::RadioButton, name).is_some();
    assert!(offers(&harness, "2 jam") && !offers(&harness, "Akhir video ini"), "siaran langsung");

    // Shorts diulang sampai digeser.
    let mut harness = crate::harness(Setup { sleep: Some(RUNNING), ..on_shorts() });
    harness.run_ok();
    wake_shorts(&mut harness);
    press(&mut harness, "Timer tidur: video berhenti dalam 29:32");
    assert!(offers(&harness, "2 jam") && !offers(&harness, "Akhir video ini"), "Shorts");
}

#[test]
fn gear_menu_changes_how_captions_look() {
    let mut harness = harness(on_watch_page());
    wake_controls(&mut harness);
    open_look_menu(&mut harness);
    press_role(&mut harness, Role::RadioButton, "Tepi huruf: Garis");
    press_role(&mut harness, Role::RadioButton, "Latar: Tidak ada");
    assert_eq!(
        taken(&mut harness),
        [
            Action::SetCaptionLook(CaptionLook { edge: Edge::Outline, ..CaptionLook::default() }),
            Action::SetCaptionLook(CaptionLook { backing: Backing::None, ..CaptionLook::default() }),
        ]
    );
    // Kembali ke daftar subtitle, lalu ke daftar utama.
    press(&mut harness, "Tampilan subtitle");
    assert!(harness.query_by_role_and_label(Role::RadioButton, "Mati").is_some());
}

#[test]
fn fullscreen_shows_only_the_video() {
    let mut harness = harness(Setup { fullscreen: true, ..on_watch_page() });
    harness.run_ok();
    assert!(!has_button(&harness, "Beranda") && !has_button(&harness, "Suka, 111 rb"));
    wake_controls(&mut harness);
    assert!(has_button(&harness, "Jeda"));
    // Kendalinya hilang kalau penunjuknya diam.
    harness.run_steps(24);
    assert!(!has_button(&harness, "Jeda"));
    key(&mut harness, Key::Escape);
    assert_eq!(taken(&mut harness), [Action::SetFullscreen(false)]);
}

#[test]
fn a_small_player_follows_to_other_pages() {
    let video = watching().video;
    let mut harness = harness(Setup { route: Route::Library, ..on_watch_page() });
    harness.run_ok();
    press(&mut harness, "Jeda");
    press(&mut harness, "Tutup video");
    assert_eq!(taken(&mut harness), [Action::TogglePause, Action::CloseVideo]);
    let card = harness.get_by_role_and_label(Role::Button, &format!("Kembali ke {}", video.title)).rect();
    assert!(card.right() < WINDOW.x && card.bottom() < WINDOW.y && card.left() > WINDOW.x / 2.0, "{card:?}");
    let picture = card.center() - vec2(0.0, 40.0);
    harness.hover_at(picture);
    harness.drag_at(picture);
    harness.drop_at(picture);
    harness.run_ok();
    assert_eq!(taken(&mut harness), [Action::Go(Route::Watch(video.id))]);

    // Di halamannya sendiri videonya tidak digambar dua kali.
    let mut harness = harness_sized(on_watch_page(), WINDOW);
    harness.run_ok();
    assert!(!has_button(&harness, "Tutup video") && !has_button(&harness, "Sembunyikan video kecil"));
}

/// Beranda dengan video kecil di atasnya.
fn in_the_corner() -> Setup {
    Setup { home: bahan::home(), topics: bahan::topics(), route: Route::Home, ..on_watch_page() }
}

/// Adegan yang berjalan 60 bingkai sedetik, untuk melihat tengah animasinya.
fn in_motion(setup: Setup, size: Vec2) -> Harness<'static, Scene> {
    let mut harness = build(builder(size).with_step_dt(1.0 / 60.0), setup);
    harness.run_steps(40);
    harness
}

/// Kartu video kecilnya.
fn small_player(harness: &Harness<'_, Scene>) -> Rect {
    harness.get_by_role_and_label(Role::Button, &format!("Kembali ke {}", watching().video.title)).rect()
}

/// Menekan di `from` lalu bergerak ke `to` dalam `steps` bingkai, tanpa
/// melepasnya. Kartunya harus selalu tepat di bawah penunjuk, kecuali
/// tertahan tepi lembar isi.
fn drag_small_player(harness: &mut Harness<'_, Scene>, from: Pos2, to: Pos2, steps: usize) {
    let grip = from - small_player(harness).min;
    harness.hover_at(from);
    harness.drag_at(from);
    harness.step();
    for step in 1..=steps {
        let at = from.lerp(to, step as f32 / steps as f32);
        harness.hover_at(at);
        harness.step();
        let card = small_player(harness);
        let sheet = sheet(harness);
        assert!(sheet.expand(0.5).contains_rect(card), "{card:?} keluar dari {sheet:?}");
        // Geseran baru dianggap geseran setelah 6 titik.
        if (at - from).length() > 8.0 {
            let expected = at - grip;
            let inside = Rect::from_min_max(sheet.min, sheet.max - card.size()).shrink(18.0);
            let expected = inside.clamp(expected);
            // Letaknya dibulatkan ke piksel utuh.
            assert!((card.min - expected).abs().max_elem() < 0.51, "{:?} seharusnya {expected:?}", card.min);
        }
    }
}

/// Lembar isi: seluruh jendela di bawah bilah atas dan di kanan sisi kiri,
/// dengan tepi tipis.
fn sheet(harness: &Harness<'_, Scene>) -> Rect {
    let window = harness.ctx.content_rect();
    let side = harness.get_by_role_and_label(Role::Button, "Beranda").rect();
    // Sisi kirinya 232 titik, atau 68 kalau diringkas menjadi ikon saja.
    let left = if side.width() > 100.0 { 232.0 } else { 68.0 };
    Rect::from_min_max(pos2(left, 56.0), window.max - Vec2::splat(8.0))
}

/// Melepas video kecil di `at` dan menjalankan permintaannya seperti
/// aplikasinya. Mengembalikan tempat yang disimpan.
fn drop_small_player(harness: &mut Harness<'_, Scene>, at: Pos2) -> [f32; 2] {
    harness.drop_at(at);
    // Permintaannya dijalankan setelah bingkai saat dilepas, sebelum bingkai
    // berikutnya.
    harness.step();
    let actions = taken(harness);
    let [Action::PlaceMini(place)] = actions.as_slice() else { panic!("{actions:?}") };
    harness.state_mut().setup.settings.mini = *place;
    *place
}

#[test]
fn the_small_player_can_be_dragged_anywhere() {
    let mut harness = in_motion(in_the_corner(), WINDOW);
    let first = small_player(&harness);
    let sheet = sheet(&harness);
    assert!((sheet.max - first.max - Vec2::splat(18.0)).length() < 0.6, "awalnya di pojok kanan bawah: {first:?}");

    // Dipegang di gambarnya, digeser ke tengah, ditahan, lalu dilepas.
    let grab = first.min + vec2(120.0, 90.0);
    let to = grab + vec2(-300.0, -200.0);
    drag_small_player(&mut harness, grab, to, 12);
    harness.run_steps(10);
    assert!(taken(&mut harness).is_empty(), "belum dilepas");
    drop_small_player(&mut harness, to);
    harness.run_steps(30);
    let rest = small_player(&harness);
    assert!((rest.min - (first.min + (to - grab))).length() < 1.0, "{rest:?}");
    assert!(taken(&mut harness).is_empty(), "sekali geser sekali simpan");
    assert!(harness.run_ok().is_some(), "setelah diam tidak ada yang meminta bingkai baru");

    // Kliknya tetap membuka videonya, juga di tempat barunya.
    let picture = rest.center() - vec2(0.0, 40.0);
    harness.hover_at(picture);
    harness.drag_at(picture);
    harness.drop_at(picture);
    harness.run_ok();
    assert_eq!(taken(&mut harness), [Action::Go(Route::Watch(watching().video.id))]);
}

#[test]
fn the_small_player_sticks_to_edges_and_corners() {
    let mut harness = in_motion(in_the_corner(), WINDOW);
    let sheet = sheet(&harness);
    let first = small_player(&harness);
    let grab = first.min + vec2(60.0, first.height() - 20.0);
    // Dilepas 30 titik dari batas kiri dan atas.
    let to = sheet.min + Vec2::splat(18.0 + 30.0) + (grab - first.min);
    drag_small_player(&mut harness, grab, to, 20);
    harness.run_steps(10);
    assert_eq!(drop_small_player(&mut harness, to), [0.0, 0.0]);
    harness.step();
    let gliding = small_player(&harness);
    harness.run_steps(30);
    let rest = small_player(&harness);
    assert!((rest.min - sheet.min - Vec2::splat(18.0)).length() < 0.6, "{rest:?}");
    assert!(gliding.min.x > rest.min.x + 4.0, "meluncur, tidak melompat: {gliding:?}");

    // Di bagian bawahnya juga bisa dipegang, dan jauh di luar jendela kartunya
    // tertahan di pojok.
    let grab = rest.center_bottom() - vec2(80.0, 15.0);
    let far = pos2(WINDOW.x + 400.0, WINDOW.y + 300.0);
    drag_small_player(&mut harness, grab, far, 16);
    harness.run_steps(10);
    assert_eq!(drop_small_player(&mut harness, far), [1.0, 1.0]);
}

#[test]
fn the_small_player_keeps_moving_a_little_when_thrown() {
    let mut harness = in_motion(in_the_corner(), WINDOW);
    let sheet = sheet(&harness);
    let first = small_player(&harness);
    let grab = first.center();
    // Dilepas selagi bergerak ke kiri 20 titik per bingkai, 1200 sedetik.
    let to = grab - vec2(300.0, 0.0);
    drag_small_player(&mut harness, grab, to, 15);
    let left_at = small_player(&harness).min.x;
    let place = drop_small_player(&mut harness, to);
    harness.run_steps(30);
    let rest = small_player(&harness);
    assert!((80.0..160.0).contains(&(left_at - rest.min.x)), "dari {left_at} ke {rest:?}");
    assert_eq!(place[1], 1.0, "tetap di tepi bawah");
    assert!(sheet.contains_rect(rest));
}

#[test]
fn small_player_buttons_work_and_can_start_a_drag() {
    let mut harness = in_motion(in_the_corner(), SMALLEST);
    let close = harness.get_by_role_and_label(Role::Button, "Tutup video").rect().center();
    let to = close - vec2(200.0, 120.0);
    drag_small_player(&mut harness, close, to, 10);
    harness.run_steps(10);
    drop_small_player(&mut harness, to);
    harness.run_steps(30);
    assert!(taken(&mut harness).is_empty(), "menggeser dari tombol tidak menutup videonya");
    press(&mut harness, "Jeda");
    press(&mut harness, "Tutup video");
    assert_eq!(taken(&mut harness), [Action::TogglePause, Action::CloseVideo]);
}

/// Letak gambar videonya di tiap bingkai selama `steps` bingkai.
fn follow_picture(harness: &mut Harness<'_, Scene>, steps: usize) -> Vec<Rect> {
    let mut path = Vec::new();
    for _ in 0..steps {
        harness.step();
        path.push(harness.state().state.deck.picture_rect().expect("videonya digambar"));
    }
    path
}

/// Gambarnya bergerak dari `from` ke `to` tanpa melompat, dan selesai dalam
/// sepertiga detik.
fn assert_flies(path: &[Rect], from: Rect, to: Rect) {
    let whole = (to.center() - from.center()).length();
    assert!(whole > 60.0, "jaraknya cukup jauh untuk diuji: {whole}");
    let mut last = from;
    for (index, rect) in path.iter().enumerate() {
        let step = (rect.center() - last.center()).length();
        assert!(step < whole * 0.2, "bingkai {index} melompat {step} dari {whole}: {last:?} ke {rect:?}");
        let (gone, left) = ((rect.center() - from.center()).length(), (to.center() - rect.center()).length());
        assert!(gone + left < whole + 1.0, "bingkai {index} tetap di garis lurusnya");
        last = *rect;
    }
    let near = |a: Rect, b: Rect| (a.min - b.min).length() < 0.6 && (a.max - b.max).length() < 0.6;
    assert!(near(path[20], to), "sudah sampai: {:?} seharusnya {to:?}", path[20]);
}

#[test]
fn the_picture_flies_between_the_page_and_the_corner() {
    let mut harness = in_motion(Setup { route: Route::Home, ..in_the_corner() }, WINDOW);
    let small = harness.state().state.deck.picture_rect().unwrap();
    assert_eq!(small.size(), vec2(336.0, 189.0));

    // Ke halaman tonton.
    let watch = Route::Watch(watching().video.id);
    harness.state_mut().setup.route = watch.clone();
    let path = follow_picture(&mut harness, 24);
    let large = *path.last().unwrap();
    assert!(large.width() > 700.0, "{large:?}");
    assert_flies(&path, small, large);
    assert!(!has_button(&harness, "Tutup video"), "video kecilnya tidak ikut tampil");

    // Dan kembali ke pojok.
    harness.state_mut().setup.route = Route::Home;
    let path = follow_picture(&mut harness, 24);
    assert_flies(&path, large, small);
    assert!(harness.run_ok().is_some(), "setelah sampai tidak ada yang meminta bingkai baru");

    // Berbalik di tengah jalan melanjutkan dari tempatnya sekarang.
    harness.state_mut().setup.route = watch;
    let half = *follow_picture(&mut harness, 9).last().unwrap();
    assert!(half.width() > small.width() + 60.0 && half.width() < large.width() - 60.0, "{half:?}");
    harness.state_mut().setup.route = Route::Home;
    let path = follow_picture(&mut harness, 24);
    assert_flies(&path, half, small);
}

#[test]
fn a_clicked_card_grows_into_the_player() {
    let setup = Setup { route: Route::Topic(Topic::News), ..at_home() };
    let mut harness = in_motion(setup, TALL);
    let video = bahan::more_videos("Kabar")[0].clone();
    let card = harness.get_by_role_and_label(Role::Button, "Kabar nomor 1, Kanal Kabar, 5:01");
    let area = card.rect();
    card.click();
    harness.step();
    assert_eq!(taken(&mut harness), [watch(&video)]);

    // Yang dikerjakan aplikasinya saat sebuah video dibuka.
    let scene = harness.state_mut();
    scene.state.deck.reset();
    scene.setup.route = Route::Watch(video.id.clone());
    scene.setup.watching = Some(Watching::started(video));
    let path = follow_picture(&mut harness, 24);
    let first = path[0];
    assert!(area.expand(24.0).contains(first.center()), "mulai dari kartunya {area:?}: {first:?}");
    assert!(first.width() < area.width() + 40.0, "{first:?}");
    let large = *path.last().unwrap();
    assert!(large.width() > 700.0, "{large:?}");
    assert_flies(&path, first, large);
}

#[test]
fn a_scrolled_video_shrinks_in_place_of_flying() {
    // Di halamannya sendiri video kecil hanya memudar masuk, karena yang besar
    // sudah tergulung ke luar layar.
    let mut harness = in_motion(on_watch_page(), WINDOW);
    let large = harness.state().state.deck.picture_rect().unwrap();
    harness.hover_at(large.center());
    harness.step();
    let wheel = Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta: vec2(0.0, -2000.0),
        phase: egui::TouchPhase::Move,
        source: egui::MouseWheelSource::Unknown,
        modifiers: Modifiers::NONE,
    };
    harness.event(wheel);
    let path = follow_picture(&mut harness, 60);
    let small = *path.last().unwrap();
    assert_eq!(small.size(), vec2(336.0, 189.0), "{small:?}");
    assert!(
        path.iter().all(|rect| rect.width() > 700.0 || rect.width() == 336.0),
        "tidak ada ukuran di antaranya: {path:?}"
    );
    assert!(has_button(&harness, "Sembunyikan video kecil"));
}

/// Tab Shorts sebuah kanal, yang daftarnya masih ada lanjutannya.
fn shorts_tab() -> Setup {
    let mut view = channel_view(ChannelTab::Shorts);
    let feed = Feed { more: Some("LANJUT".to_owned()), ..bahan::feed(bahan::shorts()) };
    let tab = TabView { feed: Load::Ready(ChannelFeed { feed, sorts: Vec::new() }), sort: 0, loading_more: false };
    view.tabs.insert(ChannelTab::Shorts, tab);
    Setup { route: Route::Channel("UCJalanRel".to_owned()), channel: Some(view), library: used_library(), ..at_home() }
}

/// Mengerjakan yang dikerjakan aplikasinya saat Shorts ke-`index` dibuka.
fn open_short(harness: &mut Harness<'_, Scene>, index: usize) {
    let scene = harness.state_mut();
    scene.state.deck.reset();
    scene.setup.route = Route::Shorts(1);
    scene.setup.reel = Some(Reel::of(bahan::shorts(), index, None));
    scene.setup.watching = Some(Watching::started(bahan::shorts()[index].clone()));
}

/// Nama kartu sebuah Shorts dari kanal Kisah Kota.
fn short_name(video: &Video) -> String {
    format!("{}, Kisah Kota", video.title)
}

/// Bilah judul Shorts, yang ikut bergeser bersama videonya.
fn short_title(harness: &Harness<'_, Scene>, video: &Video) -> Option<Rect> {
    harness.query_by_role_and_label(Role::Button, &format!("Deskripsi {}", video.title)).map(|node| node.rect())
}

/// Memutar roda tetikus `notches` takik di `at`. Positif ke atas.
fn turn_wheel(harness: &mut Harness<'_, Scene>, at: Pos2, notches: f32) {
    harness.hover_at(at);
    harness.step();
    harness.event(Event::MouseWheel {
        unit: egui::MouseWheelUnit::Line,
        delta: vec2(0.0, notches),
        phase: egui::TouchPhase::Move,
        source: egui::MouseWheelSource::Unknown,
        modifiers: Modifiers::NONE,
    });
    harness.step();
}

#[test]
fn a_shorts_card_opens_its_whole_row() {
    let shorts = bahan::shorts();
    let open = |index: usize, more: Option<(More, String)>| Action::WatchShorts { videos: shorts.clone(), index, more };
    let mut harness = harness_sized(Setup { route: Route::Search, search: Some(found()), ..Setup::default() }, TALL);
    harness.run_ok();
    press(&mut harness, &short_name(&shorts[2]));
    assert_eq!(taken(&mut harness), [open(2, None)]);

    // Shorts sebuah kanal membawa lanjutan daftarnya.
    let mut harness = harness_sized(shorts_tab(), TALL);
    harness.run_ok();
    taken(&mut harness);
    press(&mut harness, &short_name(&shorts[1]));
    let actions = taken(&mut harness);
    assert!(actions.contains(&open(1, Some((More::Channel, "LANJUT".to_owned())))), "{actions:?}");
}

#[test]
fn a_clicked_short_grows_into_its_page() {
    let shorts = bahan::shorts();
    let mut harness = in_motion(shorts_tab(), WINDOW);
    let card = harness.get_by_role_and_label(Role::Button, &short_name(&shorts[1])).rect();
    tap_at(&mut harness, card.center());
    assert!(taken(&mut harness).iter().any(|action| matches!(action, Action::WatchShorts { index: 1, .. })));
    open_short(&mut harness, 1);
    // Selama gambarnya berpindah dari kartunya, tulisan di atasnya belum ada.
    harness.run_steps(8);
    assert!(short_title(&harness, &shorts[1]).is_none() && has_button(&harness, "Shorts berikutnya"));
    harness.run_steps(16);
    assert!(short_title(&harness, &shorts[1]).is_some());

    // Dari tempat lain, misalnya tautan, halamannya langsung lengkap.
    let mut harness = in_motion(Setup { route: Route::Library, ..Setup::default() }, WINDOW);
    open_short(&mut harness, 1);
    harness.step();
    assert!(short_title(&harness, &shorts[1]).is_some());
}

#[test]
fn a_short_has_its_buttons_beside_it() {
    let video = bahan::shorts()[1].clone();
    let mut harness = harness(on_shorts());
    harness.run_ok();
    for label in [
        "Suka, 111 rb",
        "Tonton nanti",
        "Salin tautan",
        "Shorts sebelumnya",
        "Shorts berikutnya",
        "Langganan Kisah Kota",
        "Buka kanal Kisah Kota",
    ] {
        press(&mut harness, label);
    }
    assert_eq!(
        taken(&mut harness),
        [
            Action::ToggleLike(video.clone()),
            Action::ToggleLater(video.clone()),
            Action::Copy { text: format!("https://www.youtube.com/shorts/{}", video.id), note: "Tautan disalin" },
            Action::Previous,
            Action::Next,
            Action::ToggleFollow(bahan::channel("Kisah Kota", "1,26 jt subscriber")),
            Action::Go(Route::Channel("UCKisahKota".to_owned())),
        ]
    );
    assert!(has_button(&harness, "Shorts"), "sisi kirinya tetap ada");
    assert!(!has_button(&harness, "Tutup video"), "tidak ada video kecil");

    // Kendali di tepi atas videonya.
    let center = WINDOW.to_pos2() * 0.5 + vec2(112.0, 0.0);
    harness.hover_at(center);
    harness.step();
    harness.hover_at(center + vec2(3.0, 2.0));
    harness.run_steps(4);
    for label in ["Jeda", "Bisukan", "Subtitle", "Layar penuh"] {
        press(&mut harness, label);
    }
    let expected = [Action::TogglePause, Action::ToggleMute, Action::ToggleCaptions, Action::SetFullscreen(true)];
    assert_eq!(taken(&mut harness), expected);
    // Mengeklik videonya menjeda.
    harness.hover_at(center);
    harness.drag_at(center);
    harness.drop_at(center);
    harness.run_ok();
    assert_eq!(taken(&mut harness), [Action::TogglePause]);

    // Yang pertama tidak punya sebelumnya.
    harness.state_mut().setup.reel.as_mut().unwrap().index = 0;
    harness.run_steps(40);
    harness.get_by_role_and_label(Role::Button, "Shorts sebelumnya").click();
    harness.run_ok();
    assert_eq!(taken(&mut harness), []);
}

#[test]
fn wheel_and_keys_move_between_shorts() {
    let mut harness = harness(on_shorts());
    harness.run_ok();
    let stage = pos2(620.0, 400.0);
    turn_wheel(&mut harness, stage, -1.0);
    harness.run_steps(12);
    turn_wheel(&mut harness, stage, 1.0);
    assert_eq!(taken(&mut harness), [Action::Next, Action::Previous]);
    turn_wheel(&mut harness, pos2(100.0, 400.0), -1.0);
    assert_eq!(taken(&mut harness), [], "di luar halamannya");

    for (pressed, expected) in [
        (Key::ArrowDown, Action::Next),
        (Key::ArrowUp, Action::Previous),
        (Key::N, Action::Next),
        (Key::Space, Action::TogglePause),
        (Key::M, Action::ToggleMute),
        (Key::F, Action::SetFullscreen(true)),
        (Key::ArrowRight, Action::Seek(17.0)),
    ] {
        key(&mut harness, pressed);
        assert_eq!(taken(&mut harness), [expected], "{pressed:?}");
        harness.run_steps(12);
    }
    key(&mut harness, Key::I);
    assert_eq!(taken(&mut harness), [], "Shorts tidak mengecil ke pojok");
}

#[test]
fn the_next_short_slides_in_from_below() {
    let shorts = bahan::shorts();
    let mut harness = in_motion(Setup { left: Some((shorts[1].id.clone(), frame([360, 640]))), ..on_shorts() }, WINDOW);
    let resting = short_title(&harness, &shorts[1]).unwrap();
    assert!(short_title(&harness, &shorts[2]).is_none(), "yang lain belum digambar");

    // Yang dikerjakan aplikasinya saat pindah ke Shorts berikutnya.
    let setup = &mut harness.state_mut().setup;
    setup.reel.as_mut().unwrap().index = 2;
    setup.watching = Some(Watching::started(shorts[2].clone()));
    let mut last = f32::INFINITY;
    let mut both = 0;
    for frame in 0..22 {
        harness.step();
        let below = short_title(&harness, &shorts[2]);
        if let (Some(above), Some(below)) = (short_title(&harness, &shorts[1]), below) {
            both += 1;
            let height = WINDOW.y - 64.0;
            assert!(
                (below.center().y - above.center().y - height).abs() < 1.0,
                "bingkai {frame}: satu halaman jaraknya"
            );
            assert!(below.center().y <= last, "bingkai {frame}: tidak pernah mundur");
            last = below.center().y;
        }
    }
    assert!((8..=20).contains(&both), "keduanya terlihat selama bergeser: {both} bingkai");
    assert!(short_title(&harness, &shorts[1]).is_none(), "yang lama sudah pergi");
    let now = short_title(&harness, &shorts[2]).unwrap();
    assert!((now.min - resting.min).length() < 1.0, "{now:?} di tempat {resting:?}");
    harness.run_ok();
}

#[test]
fn comments_of_a_short_open_beside_it() {
    let mut setup = on_shorts();
    // Komentarnya baru diminta saat lembarnya dibuka.
    setup.watching.as_mut().unwrap().comments = None;
    let mut harness = harness(setup);
    harness.run_ok();
    assert_eq!(taken(&mut harness), []);
    press(&mut harness, "Komentar, 5,2 rb");
    assert_eq!(taken(&mut harness)[0], Action::Comments);
    harness.state_mut().setup.watching.as_mut().unwrap().comments = Some(Load::Ready(bahan::comments()));
    harness.run_ok();
    assert!(says(&harness, "5.284 komentar"));
    press(&mut harness, "2 balasan");
    assert_eq!(taken(&mut harness), [Action::Replies("kunci-balasan".to_owned())]);

    // Roda tetikus di atas lembarnya menggulung komentar.
    let panel = harness.get_by_label("5.284 komentar").rect().center() + vec2(0.0, 200.0);
    turn_wheel(&mut harness, panel, -1.0);
    assert_eq!(taken(&mut harness), []);
    // Tombol Escape menutup lembarnya lebih dulu.
    key(&mut harness, Key::Escape);
    harness.run_steps(12);
    assert_eq!(taken(&mut harness), []);
    assert!(!says(&harness, "5.284 komentar"));

    // Deskripsinya dibuka dari judulnya, dan lembarnya tetap terbuka di
    // Shorts berikutnya.
    press(&mut harness, "Deskripsi Ayam menyeberang");
    harness.run_steps(12);
    assert!(says(&harness, "1.204.331 x ditonton · 1 Des 2026") && has_button(&harness, "Tutup deskripsi"));
    let next = bahan::shorts()[2].clone();
    let setup = &mut harness.state_mut().setup;
    setup.reel.as_mut().unwrap().index = 2;
    let details = Details { description: String::new(), ..bahan::details(&next) };
    setup.watching = Some(Watching { details: Load::Ready(details), opening: false, ..Watching::started(next) });
    harness.run_steps(30);
    assert!(says(&harness, "Shorts ini tanpa deskripsi."));
    harness.state_mut().setup.watching.as_mut().unwrap().details = failed();
    harness.run_ok();
    assert!(says(&harness, "Deskripsinya tidak bisa dimuat."));
    press(&mut harness, "Coba lagi");
    press(&mut harness, "Tutup deskripsi");
    harness.run_steps(12);
    assert_eq!(taken(&mut harness), [Action::Retry]);
    assert!(!has_button(&harness, "Tutup deskripsi"));
}

#[test]
fn full_screen_shorts_hide_everything_else() {
    let mut harness = harness(Setup { fullscreen: true, ..on_shorts() });
    harness.run_steps(24);
    assert!(!has_button(&harness, "Beranda") && !has_button(&harness, "Jeda"));
    assert!(!has_button(&harness, "Shorts berikutnya"), "tombolnya hilang kalau penunjuknya diam");
    wake_controls(&mut harness);
    press(&mut harness, "Shorts berikutnya");
    press(&mut harness, "Keluar dari layar penuh");
    assert_eq!(taken(&mut harness), [Action::Next, Action::SetFullscreen(false)]);
    turn_wheel(&mut harness, pos2(60.0, 400.0), -1.0);
    key(&mut harness, Key::Escape);
    assert_eq!(taken(&mut harness), [Action::Next, Action::SetFullscreen(false)]);
}

#[test]
fn shorts_that_do_not_play_or_load_say_so() {
    let mut setup = on_shorts();
    setup.watching.as_mut().unwrap().failure = Some("Kata YouTube: Video ini bersifat pribadi".to_owned().into());
    setup.player = Snapshot { rate: 1.0, ..Snapshot::default() };
    setup.picture = None;
    let mut harness = harness(setup);
    harness.run_ok();
    assert!(says(&harness, "Video ini tidak bisa diputar di sini"));
    press(&mut harness, "Coba lagi");
    press(&mut harness, "Buka di YouTube");
    press(&mut harness, "Shorts berikutnya");
    let address = format!("https://www.youtube.com/shorts/{}", bahan::shorts()[1].id);
    assert_eq!(taken(&mut harness), [Action::RetryVideo, Action::OpenOutside(address), Action::Next]);

    // Deretannya sendiri: masih dicari, atau tidak bisa dimuat.
    let empty =
        |search: Load<()>| Setup { route: Route::Shorts(1), reel: Some(empty_reel(search)), ..Setup::default() };
    let mut harness = harness_sized(empty(Load::Loading), WINDOW);
    harness.run_steps(4);
    assert!(says(&harness, "Mencari Shorts"));
    let mut harness = harness_sized(empty(failed()), WINDOW);
    harness.run_ok();
    assert!(says(&harness, OFFLINE));
    press(&mut harness, "Coba lagi");
    assert_eq!(taken(&mut harness), [Action::Retry]);
}

#[test]
fn a_small_window_fits_a_short_with_its_comments() {
    let inside = Rect::from_min_size(Pos2::ZERO, SMALLEST);
    for open in [false, true] {
        let mut harness = harness_sized(on_shorts(), SMALLEST);
        harness.run_ok();
        if open {
            press(&mut harness, "Komentar, 5,2 rb");
            harness.run_steps(12);
        }
        let names = [
            "Shorts sebelumnya",
            "Shorts berikutnya",
            "Suka, 111 rb",
            "Komentar, 5,2 rb",
            "Tonton nanti",
            "Salin tautan",
            "Deskripsi Ayam menyeberang",
            "Buka kanal Kisah Kota",
            "Langganan Kisah Kota",
        ];
        let rects = names.map(|name| harness.get_by_role_and_label(Role::Button, name).rect());
        for (index, (name, rect)) in names.iter().zip(rects).enumerate() {
            assert!(inside.contains_rect(rect), "{name} di {rect:?}");
            for (other, place) in names.iter().zip(rects).skip(index + 1) {
                assert!(!rect.shrink(1.0).intersects(place), "{name} {rect:?} dan {other} {place:?}");
            }
        }
        if open {
            let panel = harness.get_by_label("5.284 komentar").rect();
            assert!(rects.iter().all(|rect| rect.right() < panel.left()), "lembarnya tidak menutupi tombol");
        }
    }
}

#[test]
fn a_finished_video_counts_down_to_the_next() {
    let next = bahan::videos()[1].clone();
    let ended = Snapshot { state: State::Ended, position: 1437.0, ..playing() };
    let mut harness = harness(Setup { countdown: Some((next.clone(), 4.2)), player: ended.clone(), ..on_watch_page() });
    harness.run_steps(3);
    assert!(says(&harness, "Video berikutnya dalam 5 detik"));
    harness.get_by_role_and_label(Role::Button, "Putar sekarang").click();
    harness.run_steps(2);
    harness.get_by_role_and_label(Role::Button, "Batal").click();
    harness.run_steps(2);
    assert_eq!(taken(&mut harness), [Action::Next, Action::StopCountdown]);

    let mut harness = harness_sized(Setup { player: ended, ..on_watch_page() }, WINDOW);
    harness.run_ok();
    harness.get_all_by_role_and_label(Role::Button, "Putar lagi").next().unwrap().click();
    harness.run_ok();
    assert_eq!(taken(&mut harness), [Action::TogglePause]);
}

#[test]
fn a_video_that_cannot_play_gives_the_reason() {
    let mut setup = on_watch_page();
    setup.watching.as_mut().unwrap().failure = Some("Kata YouTube: Video ini bersifat pribadi".to_owned().into());
    setup.player = Snapshot { rate: 1.0, ..Snapshot::default() };
    setup.picture = None;
    let mut harness = harness(setup);
    harness.run_ok();
    assert!(says(&harness, "Kata YouTube: Video ini bersifat pribadi"));
    press(&mut harness, "Coba lagi");
    press(&mut harness, "Buka di YouTube");
    assert_eq!(taken(&mut harness), [Action::RetryVideo, Action::OpenOutside(watching_address())]);
}

/// Video anak yang ditolak YouTube tanpa menyebut sebabnya.
fn refused_for_kids() -> Setup {
    let mut setup = on_watch_page();
    let watching = setup.watching.as_mut().unwrap();
    watching.details.ready_mut().unwrap().for_kids = true;
    let reason = "Kata YouTube: Video ini tidak tersedia".to_owned();
    watching.failure = Some(Failure { reason, unexplained: true });
    setup.player = Snapshot { rate: 1.0, ..Snapshot::default() };
    setup.picture = None;
    setup
}

#[test]
fn a_refused_video_for_kids_says_why() {
    let kids = "Video khusus anak-anak tidak bisa diputar di sini";
    let advice = "YouTube hanya memutarnya di situs dan aplikasinya sendiri.";
    let other = ["Video ini tidak bisa diputar di sini", "Kata YouTube: Video ini tidak tersedia"];

    let mut harness = harness(refused_for_kids());
    harness.run_ok();
    assert!(says(&harness, kids) && says(&harness, advice));
    assert!(!other.iter().any(|text| says(&harness, text)));
    press(&mut harness, "Buka di YouTube");
    assert_eq!(taken(&mut harness), [Action::OpenOutside(watching_address())]);

    // Penolakannya bisa datang sebelum keterangan videonya.
    let mut watching = |change: fn(&mut Watching)| {
        change(harness.state_mut().setup.watching.as_mut().unwrap());
        harness.run_ok();
        (says(&harness, kids), other.map(|text| says(&harness, text)))
    };
    assert_eq!(watching(|watching| watching.details = Load::Loading), (false, [true, true]));
    assert_eq!(watching(|watching| *watching = refused_for_kids().watching.unwrap()), (true, [false, false]));
    // Kalau sambungannya yang putus, itu yang ditulis.
    assert_eq!(watching(|watching| watching.failure.as_mut().unwrap().unexplained = false), (false, [true, true]));

    // Di video kecil hanya muat satu kalimat.
    let mut small = harness_sized(Setup { route: Route::Library, ..refused_for_kids() }, WINDOW);
    small.run_ok();
    assert!(says(&small, kids) && !says(&small, advice));
}

#[test]
fn the_buttons_under_the_video_never_overlap() {
    for name in ["Rel", "Sahabat Kereta Malam dan Kisah Perjalanannya"] {
        for (width, following) in
            [900.0, 1010.0, 1130.0, 1240.0, 1400.0, 1900.0].iter().flat_map(|width| [(*width, false), (*width, true)])
        {
            let mut setup = on_watch_page();
            let details = setup.watching.as_mut().unwrap().details.ready_mut().unwrap();
            details.channel.name = name.to_owned();
            details.likes = Some("999 rb".to_owned());
            let channel = details.channel.clone();
            setup.library.lists.set_following(&channel, following);
            let mut harness = harness_sized(setup, vec2(width, 1000.0));
            harness.run_ok();
            let follow = if following {
                format!("Berlangganan {name}, klik untuk berhenti")
            } else {
                format!("Langganan {name}")
            };
            let page = harness.get_by_role_and_label(Role::Button, &format!("Buka kanal {name}")).rect();
            let places = [follow.as_str(), "Suka, 999 rb", "Tonton nanti", "Salin tautan"]
                .map(|label| harness.get_by_role_and_label(Role::Button, label).rect());
            let all: Vec<Rect> = std::iter::once(page).chain(places).collect();
            for (index, one) in all.iter().enumerate() {
                for other in &all[index + 1..] {
                    assert!(!one.expand(3.0).intersects(*other), "{name}, lebar {width}: {one:?} dan {other:?}");
                }
            }
        }
    }
}

#[test]
fn live_videos_know_how_far_behind_they_are() {
    let edge = Snapshot { live: true, start: 0.0, length: 1437.0, position: 1420.0, ..playing() };
    let mut harness = harness(Setup { player: edge.clone(), ..on_watch_page() });
    wake_controls(&mut harness);
    assert!(has_button(&harness, "Siaran langsung"));
    harness.state_mut().setup.player = Snapshot { position: 900.0, ..edge };
    wake_controls(&mut harness);
    press(&mut harness, "Kembali ke siaran terkini");
    assert_eq!(taken(&mut harness), [Action::Seek(1437.0)]);
}

#[test]
fn the_queue_lists_what_comes_next() {
    let mut setup = on_watch_page();
    setup.queue = Queue::playlist("Kereta dari Ujung ke Ujung".to_owned(), bahan::videos(), 1);
    setup.watching.as_mut().unwrap().details.ready_mut().unwrap().related.clear();
    let mut harness = harness(setup);
    harness.run_ok();
    assert!(says(&harness, "Kereta dari Ujung ke Ujung") && says(&harness, "2 / 8"));
    press(&mut harness, "Belajar Rust dari Nol, Kelas Kode, 1:00:05");
    press(&mut harness, "Kosongkan antrean");
    wake_controls(&mut harness);
    press(&mut harness, "Video sebelumnya");
    assert_eq!(taken(&mut harness), [Action::JumpTo(3), Action::ClearQueue, Action::Previous]);
}

#[test]
fn smallest_window_keeps_every_control() {
    let inside = Rect::from_min_size(Pos2::ZERO, SMALLEST);
    let mut harness = harness_sized(on_watch_page(), SMALLEST);
    wake_controls(&mut harness);
    for name in
        ["Tutup", "Beranda", "Pengaturan", "Jeda", "Video berikutnya", "Setelan video", "Layar penuh", "Kembali"]
    {
        let rect = harness.get_by_role_and_label(Role::Button, name).rect();
        assert!(inside.contains_rect(rect), "{name} di {rect:?}");
    }
    // Timer tidurnya tidak menutupi waktu video.
    harness.state_mut().setup.sleep = Some(sleep::Shown { choice: Choice::After(120), left: Some(7199) });
    wake_controls(&mut harness);
    let moon = harness.get_by_role_and_label(Role::Button, "Timer tidur: video berhenti dalam 1:59:59").rect();
    let volume = harness.get_by_role_and_label(Role::Slider, "Volume").rect();
    assert!(moon.width() > 60.0 && moon.left() > volume.right() + 100.0, "{moon:?} {volume:?}");
    let mut harness = harness_sized(Setup { library: used_library(), ..at_home() }, SMALLEST);
    harness.run_ok();
    let hero = format!("Tonton {}", bahan::home().hero[0].title);
    for name in [hero.as_str(), "Tonton nanti", "Olahraga", "Pengaturan"] {
        let rect = harness.get_by_role_and_label(Role::Button, name).rect();
        assert!(inside.contains_rect(rect), "{name} di {rect:?}");
    }

    // Tombol akun yang paling lebar pun tidak menutupi tetangganya.
    for account in [AccountState::Expired, signed_in(bahan::personal()).account] {
        let mut harness = harness_sized(Setup { account, ..at_home() }, SMALLEST);
        harness.run_ok();
        let account = harness.get_by_role_and_label(Role::Button, "Akun Google").rect();
        let field = harness.get_by_role(Role::TextInput).rect();
        let window = harness.get_by_role_and_label(Role::Button, "Kecilkan").rect();
        assert!(field.right() < account.left() && account.right() < window.left(), "{field:?} {account:?} {window:?}");
        assert!(field.width() > 240.0, "{field:?}");
        // Menunya tetap di dalam jendela.
        press(&mut harness, "Akun Google");
        let last = if has_button(&harness, "Keluar") { "Keluar" } else { "Masuk lagi" };
        let row = harness.get_all_by_role_and_label(Role::Button, last).last().unwrap().rect();
        assert!(inside.contains_rect(row), "{row:?}");
    }
}

/// Menjalankan bingkai sampai tidak ada lagi gambar yang baru selesai dimuat.
fn settle(harness: &mut Harness<'_, Scene>) {
    let (mut last, mut calm) = (usize::MAX, 0);
    for _ in 0..600 {
        harness.step();
        let count = harness.state().images.usage().0;
        if count == last && harness.state().images.waiting() == 0 {
            calm += 1;
            if calm >= 12 {
                return;
            }
        } else {
            (last, calm) = (count, 0);
        }
        thread::sleep(Duration::from_millis(4));
    }
}

#[test]
fn only_pictures_on_screen_are_fetched() {
    let asked = Arc::new(Mutex::new(Vec::<String>::new()));
    let record = Arc::clone(&asked);
    let fetch: Fetcher = Arc::new(move |url: &str| {
        record.lock().unwrap().push(url.to_owned());
        Ok(bahan::painted(url))
    });
    let mut harness = harness_sized(Setup { fetch, ..at_home() }, SMALLEST);
    // Video besar yang ditunjuk tidak berganti, jadi gambarnya tidak bertambah.
    harness.hover_at(pos2(500.0, 200.0));
    settle(&mut harness);

    let asked = asked.lock().unwrap().clone();
    assert!(asked.iter().any(|url| url.contains("video-aaa03")), "video besarnya dimuat: {asked:?}");
    // Rak olahraga ada jauh di bawah.
    assert!(!asked.iter().any(|url| url.contains("Olahraga-04")), "{asked:?}");
    assert!(asked.len() < 24, "{} gambar diminta: {asked:?}", asked.len());
    // Kartu kecil memakai gambar kecil.
    assert!(asked.iter().any(|url| url.ends_with("/mqdefault.jpg")), "{asked:?}");
}

/// Menggambar tiap keadaan ke PNG.
#[test]
#[ignore = "butuh penggambar wgpu dan folder tujuan di BFTX_VIDEO_POTRET"]
fn potret() {
    let folder = PathBuf::from(std::env::var("BFTX_VIDEO_POTRET").expect("isi BFTX_VIDEO_POTRET dengan folder tujuan"));
    std::fs::create_dir_all(&folder).expect("folder tujuan bisa dibuat");

    let captioned = |mut setup: Setup| {
        setup.settings.captions = true;
        setup
    };
    let with_queue = |mut setup: Setup| {
        setup.queue = Queue::playlist("Kereta dari Ujung ke Ujung".to_owned(), bahan::videos(), 0);
        setup
    };
    let upright = Setup { picture: Some(frame([360, 640])), ..on_watch_page() };
    let mut private = on_watch_page();
    private.watching.as_mut().unwrap().failure = Some("Kata YouTube: Video ini bersifat pribadi".to_owned().into());
    private.picture = None;
    let opening = Setup {
        watching: Some(Watching::started(bahan::videos()[0].clone())),
        player: Snapshot { rate: 1.0, ..Snapshot::default() },
        picture: None,
        ..on_watch_page()
    };
    let nothing: HashMap<Topic, Load<Vec<Shelf>>> =
        Topic::ALL.into_iter().map(|topic| (topic, Load::Loading)).collect();
    let broken: HashMap<Topic, Load<Vec<Shelf>>> = Topic::ALL.into_iter().map(|topic| (topic, failed())).collect();
    let topic = |topic: Topic| Setup { route: Route::Topic(topic), can_go_back: true, ..at_home() };
    let searching = |search: Search| Setup {
        route: Route::Search,
        search: Some(search),
        can_go_back: true,
        fetch: bahan::painter(),
        ..Setup::default()
    };
    let channel = |tab: ChannelTab| Setup {
        route: Route::Channel("UCJalanRel".to_owned()),
        channel: Some(channel_view(tab)),
        library: used_library(),
        ..at_home()
    };
    let settings = |section: settings::Section| Setup {
        dialog: Some(section),
        library: used_library(),
        data_folder: Some(PathBuf::from("C:\\Users\\Pengguna\\AppData\\Roaming\\BFTX Video")),
        ..at_home()
    };
    let next = Setup {
        countdown: Some((bahan::videos()[1].clone(), 4.2)),
        player: Snapshot { state: State::Ended, position: 1437.0, ..playing() },
        ..on_watch_page()
    };
    let corner = || Setup { library: used_library(), ..in_the_corner() };
    let looking = |look: CaptionLook, mut setup: Setup| {
        setup.settings.captions = true;
        setup.settings.caption_look = look;
        setup
    };
    let bold = CaptionLook {
        size: Size::Large,
        ink: Ink::Yellow,
        backing: Backing::None,
        edge: Edge::Outline,
        ..CaptionLook::default()
    };
    let high = CaptionLook {
        size: Size::Huge,
        backing: Backing::Thin,
        edge: Edge::Shadow,
        spot: Spot::Top,
        ..CaptionLook::default()
    };
    let mut refused = on_shorts();
    refused.watching.as_mut().unwrap().failure = Some("Kata YouTube: Video ini bersifat pribadi".to_owned().into());
    refused.picture = None;
    refused.player = Snapshot { rate: 1.0, ..Snapshot::default() };
    let unopened = Setup {
        watching: Some(Watching::started(bahan::shorts()[1].clone())),
        player: Snapshot { rate: 1.0, ..Snapshot::default() },
        picture: None,
        ..on_shorts()
    };
    let in_state = |account: AccountState| Setup { account, ..at_home() };
    let no_window = "Jendela masuknya tidak bisa dibuka. Komponen Microsoft Edge WebView2 tidak ada di komputer ini.";
    let no_window = no_window.to_owned();
    let of_account = |route: Route, personal: Personal| {
        let checking = personal.is_waiting(Section::Latest);
        Setup { route, checking, library: used_library(), can_go_back: true, ..signed_in(personal) }
    };
    let offering = |setup: Setup| Setup { update: UpdateState::Newer("0.6.0".to_owned()), ..setup };
    let ringing = |mut setup: Setup| {
        setup.settings.set_notify(true);
        setup
    };
    let mut unreachable = arriving();
    unreachable.progress = bahan::SECTIONS.map(|section| (section, failed())).into();
    unreachable.lists.later = bahan::recommended()[2..7].to_vec();

    let scenes: Vec<(&str, Vec2, Setup)> = vec![
        ("01-beranda", WINDOW, at_home()),
        ("02-beranda-seluruhnya", TALL, Setup { library: used_library(), ..at_home() }),
        ("03-beranda-dimuat", WINDOW, Setup { topics: nothing, home: Home::default(), ..at_home() }),
        ("04-beranda-gagal", WINDOW, Setup { topics: broken, home: Home::default(), ..at_home() }),
        ("05-topik-berita", WINDOW, topic(Topic::News)),
        ("06-cari", WINDOW, searching(found())),
        ("07-cari-dimuat", WINDOW, searching(Search { page: Load::Loading, ..found() })),
        ("08-cari-kosong", WINDOW, searching(Search { page: Load::Ready(SearchPage::default()), ..found() })),
        ("09-kanal", WINDOW, channel(ChannelTab::Home)),
        ("10-kanal-video", WINDOW, channel(ChannelTab::Videos)),
        (
            "11-playlist",
            WINDOW,
            Setup { route: Route::Playlist("PLaaaaaaaa3".to_owned()), playlist: Some(playlist_view()), ..at_home() },
        ),
        ("12-langganan", WINDOW, Setup { route: Route::Subscriptions, library: used_library(), ..at_home() }),
        ("13-langganan-kosong", WINDOW, Setup { route: Route::Subscriptions, ..at_home() }),
        ("14-koleksi", WINDOW, Setup { route: Route::Library, library: used_library(), ..at_home() }),
        ("15-pengaturan-pemutaran", WINDOW, {
            let mut setup = settings(settings::Section::Playback);
            setup.settings.sound = Some("ja.10".to_owned());
            setup
        }),
        ("54-pengaturan-subtitle", WINDOW, looking(bold, settings(settings::Section::Captions))),
        ("91-pengaturan-data", WINDOW, settings(settings::Section::Data)),
        ("92-pengaturan-menu-start", WINDOW, settings(settings::Section::StartMenu)),
        ("93-pengaturan-pintasan", WINDOW, settings(settings::Section::Keys)),
        ("94-pengaturan-tentang", WINDOW, settings(settings::Section::About)),
        ("95-pengaturan-dicari", WINDOW, settings(settings::Section::Playback)),
        ("96-terkecil-pengaturan", SMALLEST, settings(settings::Section::Captions)),
        ("97-tonton-pengaturan", WINDOW, Setup { dialog: Some(settings::Section::Playback), ..on_watch_page() }),
        ("98-besar-pengaturan", vec2(1900.0, 1000.0), settings(settings::Section::About)),
        ("55-tonton-audio", WINDOW, captioned(on_watch_page())),
        ("56-tonton-tampilan", WINDOW, looking(bold, on_watch_page())),
        ("57-terkecil-tampilan", SMALLEST, looking(CaptionLook::default(), on_watch_page())),
        ("58-layar-penuh-atas", vec2(1536.0, 864.0), looking(high, Setup { fullscreen: true, ..on_watch_page() })),
        ("59-video-kecil-atas", WINDOW, looking(high, corner())),
        ("16-tonton", WINDOW, captioned(on_watch_page())),
        ("17-tonton-seluruhnya", vec2(1240.0, 1700.0), on_watch_page()),
        ("18-tonton-antrean", WINDOW, with_queue(on_watch_page())),
        ("19-tonton-membuka", WINDOW, opening),
        ("20-tonton-gagal", WINDOW, private),
        ("21-tonton-berikutnya", WINDOW, next),
        ("22-tonton-tegak", WINDOW, upright),
        ("23-tonton-lebar", WINDOW, {
            let mut setup = on_watch_page();
            setup.settings.wide = true;
            setup
        }),
        ("24-layar-penuh", vec2(1536.0, 864.0), captioned(Setup { fullscreen: true, ..on_watch_page() })),
        ("25-video-kecil", WINDOW, corner()),
        ("26-terkecil-tonton", SMALLEST, on_watch_page()),
        ("27-terkecil-beranda", SMALLEST, at_home()),
        ("28-besar-beranda", vec2(1900.0, 1000.0), at_home()),
        ("33-akun-menu-masuk", WINDOW, at_home()),
        ("34-akun-menu-menunggu", WINDOW, in_state(AccountState::SigningIn { checking: false })),
        ("35-akun-menu-gagal", WINDOW, in_state(AccountState::Failed(no_window))),
        ("36-akun-menu-habis", SMALLEST, in_state(AccountState::Expired)),
        ("37-akun-beranda", WINDOW, signed_in(bahan::personal())),
        ("38-akun-beranda-seluruhnya", TALL, Setup { library: used_library(), ..signed_in(bahan::personal()) }),
        ("39-akun-beranda-dimuat", WINDOW, signed_in(arriving())),
        ("40-akun-menu", WINDOW, signed_in(bahan::personal())),
        ("41-akun-langganan", vec2(1240.0, 1500.0), of_account(Route::Subscriptions, bahan::personal())),
        ("42-akun-langganan-dimuat", WINDOW, of_account(Route::Subscriptions, arriving())),
        ("43-akun-koleksi", TALL, of_account(Route::Library, bahan::personal())),
        ("44-akun-koleksi-dimuat", WINDOW, of_account(Route::Library, arriving())),
        ("45-akun-koleksi-gagal", vec2(1240.0, 1100.0), of_account(Route::Library, unreachable)),
        (
            "46-akun-pengaturan",
            WINDOW,
            Setup { dialog: Some(settings::Section::Account), ..signed_in(bahan::personal()) },
        ),
        ("47-terkecil-akun-beranda", SMALLEST, signed_in(bahan::personal())),
        ("48-terkecil-akun-koleksi", SMALLEST, of_account(Route::Library, bahan::personal())),
        ("49-koleksi-kosong", WINDOW, Setup { route: Route::Library, ..at_home() }),
        ("50-pengaturan-masuk", WINDOW, settings(settings::Section::Account)),
        ("51-tonton-gagal-anak", WINDOW, refused_for_kids()),
        ("52-terkecil-gagal-anak", SMALLEST, refused_for_kids()),
        ("53-video-kecil-gagal-anak", WINDOW, Setup { route: Route::Topic(Topic::Music), ..refused_for_kids() }),
        ("60-shorts", WINDOW, captioned(on_shorts())),
        ("61-shorts-komentar", WINDOW, on_shorts()),
        ("62-shorts-deskripsi", WINDOW, on_shorts()),
        ("63-shorts-terkecil", SMALLEST, on_shorts()),
        ("64-shorts-terkecil-komentar", SMALLEST, on_shorts()),
        ("65-shorts-penuh", vec2(1536.0, 864.0), captioned(Setup { fullscreen: true, ..on_shorts() })),
        ("66-shorts-gagal", WINDOW, refused),
        ("67-shorts-membuka", WINDOW, unopened),
        ("68-shorts-dicari", WINDOW, Setup { watching: None, reel: Some(empty_reel(Load::Loading)), ..on_shorts() }),
        ("69-shorts-persegi", WINDOW, Setup { picture: Some(frame([480, 480])), ..on_shorts() }),
        ("70-shorts-besar", vec2(1900.0, 1000.0), on_shorts()),
        ("71-shorts-kanal", WINDOW, shorts_tab()),
        ("74-tonton-timer", WINDOW, Setup { sleep: Some(RUNNING), ..on_watch_page() }),
        ("75-tonton-timer-menu", WINDOW, Setup { sleep: Some(RUNNING), ..on_watch_page() }),
        (
            "76-layar-penuh-timer",
            vec2(1536.0, 864.0),
            Setup {
                fullscreen: true,
                sleep: Some(sleep::Shown { choice: Choice::After(120), left: Some(7012) }),
                ..on_watch_page()
            },
        ),
        (
            "77-terkecil-timer",
            SMALLEST,
            Setup { sleep: Some(sleep::Shown { choice: Choice::After(120), left: Some(7012) }), ..on_watch_page() },
        ),
        ("78-shorts-timer", WINDOW, Setup { sleep: Some(RUNNING), ..on_shorts() }),
        ("79-shorts-terkecil-timer", SMALLEST, Setup { sleep: Some(RUNNING), ..on_shorts() }),
        (
            "80-tonton-timer-akhir",
            WINDOW,
            Setup { sleep: Some(sleep::Shown { choice: Choice::EndOfVideo, left: None }), ..on_watch_page() },
        ),
        ("81-versi-baru", WINDOW, offering(Setup { library: used_library(), ..at_home() })),
        ("82-terkecil-versi-baru", SMALLEST, offering(at_home())),
        ("83-pengaturan-versi-baru", WINDOW, offering(settings(settings::Section::About))),
        ("84-tonton-ulangi", WINDOW, Setup { repeat: true, ..on_watch_page() }),
        (
            "85-terkecil-ulangi-timer",
            SMALLEST,
            Setup {
                repeat: true,
                sleep: Some(sleep::Shown { choice: Choice::After(120), left: Some(7012) }),
                ..on_watch_page()
            },
        ),
        ("86-beranda-kabar", WINDOW, Setup { unseen: 3, library: used_library(), ..at_home() }),
        (
            "87-langganan-kabar",
            WINDOW,
            ringing(Setup { route: Route::Subscriptions, library: used_library(), ..at_home() }),
        ),
        ("88-kanal-lonceng", WINDOW, ringing(channel(ChannelTab::Videos))),
        ("89-terkecil-kanal-lonceng", SMALLEST, Setup { unseen: 12, ..channel(ChannelTab::Videos) }),
        ("90-pengaturan-kabar", WINDOW, ringing(settings(settings::Section::Notify))),
    ];
    // Misalnya "16,17" untuk menggambar dua saja.
    let only = std::env::var("BFTX_VIDEO_POTRET_HANYA").unwrap_or_default();
    let wanted = |name: &str| only.is_empty() || only.split(',').any(|start| name.starts_with(start));
    for (name, size, setup) in scenes.into_iter().filter(|(name, _, _)| wanted(name)) {
        let mut harness = build(painted(builder(size)), setup);
        if name.contains("cari") {
            harness.state_mut().state.query = "kereta".to_owned();
        }
        // Video besar yang ditunjuk tidak berganti selama gambarnya dimuat.
        harness.hover_at(pos2(size.x * 0.55, 200.0));
        settle(&mut harness);
        match name {
            "01-beranda" | "16-tonton" | "24-layar-penuh" | "26-terkecil-tonton" => wake_controls(&mut harness),
            "58-layar-penuh-atas" | "76-layar-penuh-timer" | "77-terkecil-timer" => wake_controls(&mut harness),
            "85-terkecil-ulangi-timer" => wake_controls(&mut harness),
            "74-tonton-timer" | "80-tonton-timer-akhir" | "84-tonton-ulangi" => {
                wake_controls(&mut harness);
                press(&mut harness, "Setelan video");
            }
            "75-tonton-timer-menu" => {
                wake_controls(&mut harness);
                press(&mut harness, "Timer tidur: video berhenti dalam 29:32");
            }
            "55-tonton-audio" => {
                wake_controls(&mut harness);
                press(&mut harness, "Setelan video");
                press(&mut harness, "Audio");
            }
            "56-tonton-tampilan" | "57-terkecil-tampilan" => {
                wake_controls(&mut harness);
                open_look_menu(&mut harness);
            }
            "60-shorts" | "65-shorts-penuh" | "78-shorts-timer" | "79-shorts-terkecil-timer" => {
                let center = size.to_pos2() * 0.5 + vec2(60.0, 40.0);
                harness.hover_at(center);
                harness.step();
                harness.hover_at(center + vec2(2.0, 2.0));
                harness.run_steps(4);
            }
            "61-shorts-komentar" | "64-shorts-terkecil-komentar" => {
                press(&mut harness, "Komentar, 5,2 rb");
                harness.remove_cursor();
                settle(&mut harness);
            }
            "62-shorts-deskripsi" => {
                press(&mut harness, "Deskripsi Ayam menyeberang");
                harness.remove_cursor();
                settle(&mut harness);
            }
            "95-pengaturan-dicari" => {
                harness.remove_cursor();
                harness.event(Event::Text("/".to_owned()));
                harness.run_steps(2);
                harness.event(Event::Text("versi".to_owned()));
                harness.run_steps(2);
                press(&mut harness, "Beri tahu kalau ada versi baru, Tentang");
                harness.remove_cursor();
            }
            _ if name.contains("akun-menu") => {
                harness.get_by_role_and_label(Role::Button, "Akun Google").click();
                harness.run_steps(6);
            }
            _ => harness.remove_cursor(),
        }
        harness.run_steps(3);
        save(&mut harness, name);
    }
}

/// Membuka menu tampilan subtitle dari kendali yang sedang tampil.
fn open_look_menu(harness: &mut Harness<'_, Scene>) {
    press(harness, "Setelan video");
    let rows = harness.get_all_by_role_and_label(Role::Button, "Subtitle");
    rows.filter(|row| row.rect().width() > 100.0).for_each(|row| row.click());
    harness.run_ok();
    press(harness, "Tampilan subtitle");
}

/// Gambar layar untuk situs unduhan di `web/`, dua kali lebih rapat dari
/// potret biasa. Isinya film terbuka Blender, dan potongan adegan, bab, dan
/// lembar pratinjaunya diambil dari YouTube saat itu juga:
///
/// ```text
/// BFTX_VIDEO_POTRET=/folder/tujuan cargo test -p bftx-video-app --test tampilan potret_situs -- --ignored
/// ```
#[test]
#[ignore = "butuh jaringan, penggambar wgpu, dan folder tujuan di BFTX_VIDEO_POTRET"]
fn potret_situs() {
    let engine = Arc::new(Engine::new());
    let films = film::all();
    let base = || Setup { library: film::library(), fetch: film::pictures(Arc::clone(&engine)), ..Setup::default() };
    let open = |setup: Setup| {
        let mut harness = build(painted(builder(WINDOW).with_pixels_per_point(2.0).with_render_cursor(false)), setup);
        // Yang ditunjuk video besarnya, supaya tidak berganti selama dimuat.
        harness.hover_at(pos2(WINDOW.x * 0.55, 200.0));
        settle(&mut harness);
        harness
    };
    let playing = |position: f64, video: &Video| Snapshot {
        position,
        buffered: position + 48.0,
        length: f64::from(video.seconds.unwrap_or_default()),
        quality: Some(1080),
        ..playing()
    };

    let mut home = open(Setup { home: film::home(), ..base() });
    home.remove_cursor();
    home.run_steps(3);
    save(&mut home, "beranda");

    // Bab dan pratinjaunya dari videonya sendiri.
    let watched = film::named("Sprite");
    let stream = engine.youtube.stream(&watched.id).expect("jalur filmnya bisa dibaca");
    let watching = Watching {
        details: Load::Ready(film::details(&engine, &watched)),
        storyboard: stream.storyboard,
        tracks: stream.captions,
        opening: false,
        ..Watching::started(watched.clone())
    };
    let mut watch = open(Setup {
        route: Route::Watch(watched.id.clone()),
        can_go_back: true,
        queue: Queue::playlist("Film terbuka Blender".to_owned(), films.clone(), 1),
        watching: Some(watching.clone()),
        player: playing(158.0, &watched),
        picture: Some(film::frame(&engine, &watched)),
        ..base()
    });
    wake_controls(&mut watch);
    let bar = watch.get_by_role_and_label(Role::Slider, "Posisi").rect();
    let at = pos2(bar.left() + bar.width() * 0.14, bar.center().y);
    watch.hover_at(at);
    settle(&mut watch);
    // Kendalinya sudah menghilang selama lembar pratinjaunya dimuat.
    watch.hover_at(at + vec2(1.0, 0.0));
    watch.run_steps(4);
    save(&mut watch, "tonton");

    let small = film::named("Big Buck");
    let results = ["Spring", "WING", "CHARGE", "Sprite", "SINGULARITY"].map(film::named).to_vec();
    let results = SearchPage { feed: bahan::feed(results), ..SearchPage::default() };
    let mut search = open(Setup {
        route: Route::Search,
        search: Some(Search {
            id: 1,
            query: "film blender".to_owned(),
            filter: Filter::All,
            page: Load::Ready(results),
            loading_more: false,
        }),
        can_go_back: true,
        queue: Queue { title: None, videos: vec![small.clone()], index: 0 },
        watching: Some(Watching { opening: false, ..Watching::started(small.clone()) }),
        player: playing(238.0, &small),
        picture: Some(film::frame(&engine, &small)),
        ..base()
    });
    search.state_mut().state.query = "film blender".to_owned();
    search.remove_cursor();
    search.run_steps(4);
    save(&mut search, "video-kecil");

    let mut library = open(Setup { route: Route::Library, ..base() });
    library.remove_cursor();
    library.run_steps(4);
    save(&mut library, "koleksi");
}

/// Bahan untuk gambar HP di situs yang sama. Gambarnya sendiri dibuat adegan
/// `situs` di `PotretTest`, yang tidak boleh ke internet:
///
/// ```text
/// BFTX_VIDEO_POTRET=/folder/bahan cargo test -p bftx-video-app --test tampilan bahan_potret_android -- --ignored
/// ```
#[test]
#[ignore = "butuh jaringan dan folder tujuan di BFTX_VIDEO_POTRET"]
fn bahan_potret_android() {
    let folder = PathBuf::from(std::env::var("BFTX_VIDEO_POTRET").unwrap());
    film::write(&Engine::new(), "WING", &folder);
}

/// Potret digambar kartu grafis. Penggambar bawaan alat ujinya memakai
/// prosesor dan jauh lebih lama.
fn painted(builder: HarnessBuilder<Scene>) -> HarnessBuilder<Scene> {
    let mut setup = eframe::egui_wgpu::WgpuSetupCreateNew::without_display_handle();
    setup.instance_descriptor.backends = eframe::wgpu::Backends::DX12;
    setup.power_preference = eframe::wgpu::PowerPreference::LowPower;
    builder.wgpu_setup(eframe::egui_wgpu::WgpuSetup::CreateNew(setup))
}

/// Mengeklik `at` dan berhenti tepat di bingkai saat tombolnya dilepas.
fn tap_at(harness: &mut Harness<'_, Scene>, at: Pos2) {
    harness.hover_at(at);
    harness.drag_at(at);
    harness.step();
    harness.event(Event::PointerButton {
        pos: at,
        button: PointerButton::Primary,
        pressed: false,
        modifiers: Modifiers::NONE,
    });
    harness.step();
}

/// Seperti `potret`, untuk gambar yang diambil di tengah animasinya.
#[test]
#[ignore = "butuh penggambar wgpu dan folder tujuan di BFTX_VIDEO_POTRET"]
fn potret_gerak() {
    let corner = || Setup { library: used_library(), ..in_the_corner() };
    let moving = |setup: Setup| {
        let mut harness = build(painted(builder(WINDOW).with_step_dt(1.0 / 60.0)), setup);
        harness.hover_at(pos2(WINDOW.x * 0.55, 200.0));
        settle(&mut harness);
        harness.run_steps(20);
        harness
    };
    let mut elsewhere = corner();
    elsewhere.settings.mini = [0.42, 0.55];
    let mut harness = moving(elsewhere);
    let card = small_player(&harness);
    harness.hover_at(card.left_bottom() + vec2(120.0, -20.0));
    harness.run_steps(20);
    save(&mut harness, "29-video-kecil-digeser");

    let mut harness = moving(Setup { route: Route::Watch(watching().video.id), ..corner() });
    harness.state_mut().setup.route = Route::Home;
    for name in ["30-berpindah-a", "30-berpindah-b", "30-berpindah-c", "30-berpindah-d"] {
        harness.run_steps(4);
        save(&mut harness, name);
    }

    let mut harness = moving(Setup { library: used_library(), ..at_home() });
    // Kartu pertama yang terlihat di bawah video besarnya.
    let videos = bahan::videos();
    let cards = harness.get_all_by_role(Role::Button).filter(|node| {
        let rect = node.rect();
        rect.width() > 200.0 && rect.height() > 160.0 && (460.0..700.0).contains(&rect.top())
    });
    let (card, video) = cards
        .filter_map(|node| {
            let name = node.accesskit_node().label()?;
            let video = videos.iter().find(|video| name.starts_with(&video.title))?;
            Some((node, video.clone()))
        })
        .next()
        .expect("ada kartu di layar");
    let at = card.rect().min + vec2(150.0, 60.0);
    tap_at(&mut harness, at);
    let scene = harness.state_mut();
    scene.state.deck.reset();
    scene.setup.route = Route::Watch(video.id.clone());
    scene.setup.watching = Some(Watching::started(video));
    for name in ["31-dibuka-a", "31-dibuka-b", "31-dibuka-c", "31-dibuka-d"] {
        harness.run_steps(4);
        save(&mut harness, name);
    }

    let mut harness = moving(Setup { route: Route::Topic(Topic::News), can_go_back: true, ..at_home() });
    harness.state_mut().setup.route = Route::Topic(Topic::Music);
    harness.run_steps(4);
    save(&mut harness, "32-halaman-berganti");

    // Shorts yang bergeser ke berikutnya.
    let shorts = bahan::shorts();
    let mut harness = moving(Setup { left: Some((shorts[1].id.clone(), frame([360, 640]))), ..on_shorts() });
    harness.remove_cursor();
    let scene = harness.state_mut();
    scene.setup.reel.as_mut().unwrap().index = 2;
    scene.setup.watching = Some(Watching::started(shorts[2].clone()));
    scene.texture = None;
    for name in ["72-shorts-bergeser-a", "72-shorts-bergeser-b", "72-shorts-bergeser-c"] {
        harness.run_steps(4);
        save(&mut harness, name);
    }

    // Kartu Shorts yang berpindah ke tempat videonya.
    let mut harness = moving(shorts_tab());
    let at = harness.get_by_role_and_label(Role::Button, &short_name(&shorts[1])).rect().center();
    tap_at(&mut harness, at);
    open_short(&mut harness, 1);
    for name in ["73-shorts-dibuka-a", "73-shorts-dibuka-b", "73-shorts-dibuka-c", "73-shorts-dibuka-d"] {
        harness.run_steps(4);
        save(&mut harness, name);
    }
}

fn save(harness: &mut Harness<'_, Scene>, name: &str) {
    let folder = PathBuf::from(std::env::var("BFTX_VIDEO_POTRET").unwrap());
    let image = harness.render().expect("bingkai bisa digambar");
    image.save(folder.join(format!("{name}.png"))).expect("PNG bisa disimpan");
}

/// Keterangan video tanpa isi tidak menyisakan kotak kosong yang aneh.
#[test]
fn a_video_without_details_still_shows_its_title() {
    let mut setup = on_watch_page();
    let title = "Video tanpa keterangan".to_owned();
    setup.watching.as_mut().unwrap().details = Load::Ready(Details { title: title.clone(), ..Details::default() });
    let mut harness = harness(setup);
    harness.run_ok();
    assert!(says(&harness, &title));
    assert!(!has_button(&harness, "Selengkapnya"));
}
