//! Isi jendela. Menggambar dari keadaan yang diberikan dan mengembalikan apa
//! yang diminta pengguna. Tidak menyentuh jaringan, pemutar, atau jendela,
//! jadi bisa digambar dan diuji tanpa ketiganya.
//!
//! Jendelanya tanpa bilah judul Windows. Susunannya: bilah atas dengan nama
//! aplikasi, tombol kembali dan maju, kolom cari, dan tombol jendela; sisi kiri
//! untuk berpindah halaman; dan lembar isi. Video yang masih diputar saat
//! halaman lain dibuka mengecil, dan bisa digeser ke mana saja di lembar isi.

use std::collections::{HashMap, HashSet};
use std::path::Path;

use bftx_video_core::hls::Sound;
use bftx_video_core::model::{
    Channel, ChannelFeed, ChannelPage, ChannelTab, Comments, Details, Filter, Playlist, PlaylistPage, SearchPage,
    Shelf, Topic, Video,
};
use bftx_video_core::update;
use bftx_video_core::youtube::{CaptionTrack, Cue, Storyboard};
use eframe::egui::text::{LayoutJob, TextFormat};
use eframe::egui::{
    self, Align, Area, Color32, CursorIcon, Event, Frame, Id, Key, Label, Layout, Margin, Modifiers, Order,
    PointerButton, Popup, Rect, ResizeDirection, Response, RichText, Role, Sense, Shape, Stroke, StrokeKind, TextEdit,
    Ui, UiBuilder, Vec2, WidgetInfo, layers::ShapeIdx, pos2, vec2,
};

use crate::account::{self, AccountState};
use crate::captions::CaptionLook;
use crate::images::Images;
use crate::parts::{self, Cx};
use crate::player::{Picture, Snapshot, State};
use crate::queue::Queue;
use crate::reel::{Onward, Reel};
use crate::sleep;
use crate::store::{Library, Lists, Settings};
use crate::widgets::{self, ButtonLook, Icon};
use crate::{gerak, pages, paint, settings, shorts, theme, watch};

/// Halaman yang bisa dibuka.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Route {
    Home,
    Topic(Topic),
    Search,
    /// Unggahan terbaru dari kanal langganan.
    Subscriptions,
    /// Riwayat, Tonton nanti, video yang disukai, dan playlist tersimpan.
    Library,
    Channel(String),
    Playlist(String),
    /// Shorts, satu per satu. Tiap deretan punya nomornya sendiri, jadi kembali
    /// ke sini melanjutkan deretan yang sama.
    Shorts(u64),
    /// Halaman tonton sebuah video.
    Watch(String),
}

/// Keadaan sesuatu yang diambil dari jaringan.
#[derive(Debug, Clone, PartialEq)]
pub enum Load<T> {
    Loading,
    Ready(T),
    /// `offline` benar kalau gagalnya karena tidak bisa terhubung.
    Failed {
        offline: bool,
        detail: String,
    },
}

impl<T> Load<T> {
    pub fn ready(&self) -> Option<&T> {
        match self {
            Load::Ready(value) => Some(value),
            _ => None,
        }
    }

    pub fn ready_mut(&mut self) -> Option<&mut T> {
        match self {
            Load::Ready(value) => Some(value),
            _ => None,
        }
    }

    pub fn is_loading(&self) -> bool {
        matches!(self, Load::Loading)
    }
}

/// Bahan beranda yang disusun aplikasi dari beberapa topik dan dari riwayat.
/// Dihitung hanya saat bahannya berubah.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Home {
    /// Video yang bergantian tampil besar di atas beranda.
    pub hero: Vec<Video>,
    /// Video yang mirip dengan yang terakhir ditonton.
    pub suggested: Vec<Video>,
    /// Berita teratas dari tiap peristiwa.
    pub news: Vec<Video>,
}

/// Hasil satu pencarian.
#[derive(Debug, Clone, PartialEq)]
pub struct Search {
    /// Nomor urut pencarian. Berganti tiap pencarian atau penyaring baru.
    pub id: u64,
    pub query: String,
    pub filter: Filter,
    pub page: Load<SearchPage>,
    /// Lanjutannya sedang dimuat.
    pub loading_more: bool,
}

/// Halaman kanal yang sedang dibuka.
#[derive(Debug, Clone, PartialEq)]
pub struct ChannelView {
    pub page: Load<ChannelPage>,
    pub tab: ChannelTab,
    pub tabs: HashMap<ChannelTab, TabView>,
}

/// Isi satu tab kanal.
#[derive(Debug, Clone, PartialEq)]
pub struct TabView {
    pub feed: Load<ChannelFeed>,
    /// Urutan yang dipilih, menunjuk [`ChannelFeed::sorts`].
    pub sort: usize,
    pub loading_more: bool,
}

/// Halaman playlist yang sedang dibuka.
#[derive(Debug, Clone, PartialEq)]
pub struct PlaylistView {
    pub page: Load<PlaylistPage>,
    pub loading_more: bool,
}

/// Balasan sebuah komentar.
#[derive(Debug, Clone, PartialEq)]
pub struct Replies {
    pub open: bool,
    pub list: Load<Comments>,
    pub loading_more: bool,
}

/// Kenapa sebuah video tidak bisa diputar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Failure {
    pub reason: String,
    /// YouTube menolak tanpa menyebut sebabnya, seperti yang dilakukannya pada
    /// video anak.
    pub unexplained: bool,
}

impl From<String> for Failure {
    fn from(reason: String) -> Failure {
        Failure { reason, unexplained: false }
    }
}

/// Video yang sedang ditonton, di halaman tonton maupun di pojok jendela.
#[derive(Debug, Clone, PartialEq)]
pub struct Watching {
    pub video: Video,
    pub details: Load<Details>,
    /// Sudah disukai akun yang masuk, menurut YouTube. Kosong kalau tidak
    /// diketahui, dan yang dipakai daftarnya.
    pub liked: Option<bool>,
    /// Video terkait berikutnya sedang dimuat.
    pub loading_related: bool,
    /// Kosong selama belum diminta, atau kalau komentarnya dimatikan.
    pub comments: Option<Load<Comments>>,
    pub comment_sort: usize,
    pub loading_comments: bool,
    /// Balasan yang pernah dibuka, menurut kunci balasannya.
    pub replies: HashMap<String, Replies>,
    pub storyboard: Option<Storyboard>,
    pub tracks: Vec<CaptionTrack>,
    /// Subtitle yang dipilih, menunjuk `tracks`.
    pub track: Option<usize>,
    pub cues: Load<Vec<Cue>>,
    /// Suara yang bisa dipilih: yang asli, lalu dubnya. Kosong selama
    /// videonya belum terbuka, dan untuk siaran langsung.
    pub sounds: Vec<Sound>,
    /// Suara yang dipasang, menunjuk `sounds`.
    pub sound: usize,
    /// Alamat videonya masih dicari.
    pub opening: bool,
    pub failure: Option<Failure>,
}

impl Watching {
    /// Video yang baru dibuka: belum ada yang selesai dimuat.
    pub fn started(video: Video) -> Watching {
        Watching {
            video,
            details: Load::Loading,
            liked: None,
            loading_related: false,
            comments: None,
            comment_sort: 0,
            loading_comments: false,
            replies: HashMap::new(),
            storyboard: None,
            tracks: Vec::new(),
            track: None,
            cues: Load::Ready(Vec::new()),
            sounds: Vec::new(),
            sound: 0,
            opening: true,
            failure: None,
        }
    }
}

/// Hasil pencarian versi baru aplikasi.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum UpdateState {
    /// Belum dicari sejak aplikasi dibuka.
    #[default]
    Unknown,
    Checking,
    /// Yang sedang berjalan sudah yang terbaru.
    Latest,
    /// Nomor versi yang lebih baru.
    Newer(String),
    Failed,
}

/// Semua yang dibaca tampilan pada satu bingkai.
pub struct Content<'a> {
    pub route: &'a Route,
    pub can_go_back: bool,
    pub can_go_forward: bool,
    pub home: &'a Home,
    pub topics: &'a HashMap<Topic, Load<Vec<Shelf>>>,
    /// Pencarian terakhir. Kosong sebelum ada pencarian.
    pub search: Option<&'a Search>,
    /// Saran untuk kata yang sedang diketik.
    pub suggestions: &'a [String],
    pub channel: Option<&'a ChannelView>,
    pub playlist: Option<&'a PlaylistView>,
    /// Unggahan kanal langganan sedang diperiksa.
    pub checking: bool,
    /// Banyaknya video baru yang belum dilihat.
    pub unseen: usize,
    pub account: &'a AccountState,
    /// Daftar yang sedang dipakai: milik akun selama masuk, atau yang di
    /// komputer ini.
    pub lists: &'a Lists,
    pub library: &'a Library,
    pub settings: &'a Settings,
    /// Pintasan menu Start sedang dipakai.
    pub start_menu: bool,
    /// Folder tempat pengaturan dan koleksi disimpan, kalau ada.
    pub data_folder: Option<&'a Path>,
    pub update: &'a UpdateState,
    pub watching: Option<&'a Watching>,
    pub queue: &'a Queue,
    /// Deretan Shorts di halaman ini.
    pub reel: Option<&'a Reel>,
    /// Video yang akan diputar sesudah ini, dan sisa hitungan mundurnya dalam
    /// detik.
    pub countdown: Option<(&'a Video, f64)>,
    /// Video yang sedang ditonton diulang terus.
    pub repeat: bool,
    /// Timer tidur yang sedang berjalan.
    pub sleep: Option<sleep::Shown>,
    pub player: &'a Snapshot,
    /// Gambar video yang terakhir datang.
    pub picture: Option<Picture>,
    /// Shorts yang baru ditinggalkan dan gambar terakhirnya, selama halamannya
    /// bergeser.
    pub left: Option<(&'a str, Picture)>,
    /// Pilihan kualitas video ini, dari yang terbesar.
    pub qualities: &'a [u32],
    pub fullscreen: bool,
}

/// Yang diminta pengguna pada satu bingkai.
#[derive(Debug, Clone, PartialEq)]
pub enum Action {
    Go(Route),
    Back,
    Forward,
    /// Tulisan di kolom cari berubah.
    Typed(String),
    Search(String),
    SetFilter(Filter),
    ForgetSearches,
    /// Buka halaman tonton. `from` detik mulainya. Kalau kosong, dilanjutkan
    /// dari tempat terakhir ditonton.
    Watch {
        video: Video,
        from: Option<u32>,
    },
    /// Putar playlist dari video ke-`index`.
    WatchPlaylist {
        title: String,
        videos: Vec<Video>,
        index: usize,
    },
    /// Buka playlist lalu putar dari awal.
    PlayPlaylist(Playlist),
    /// Tonton Shorts ke-`index` dari sebuah daftar. Yang lain di daftar itu
    /// menyusul saat digeser, lalu lanjutannya, `more`.
    WatchShorts {
        videos: Vec<Video>,
        index: usize,
        more: Option<Onward>,
    },
    /// Tonton Shorts pilihan YouTube.
    BrowseShorts,
    PlayNext(Video),
    /// Putar video ke-`index` di antrean.
    JumpTo(usize),
    Dequeue(usize),
    ClearQueue,
    OpenTab(ChannelTab),
    SortTab(usize),
    /// Minta lanjutan daftar di halaman ini.
    More,
    MoreRelated,
    /// Minta komentar, dari potongan pertama.
    Comments,
    MoreComments,
    SortComments(usize),
    /// Buka atau tutup balasan sebuah komentar.
    Replies(String),
    MoreReplies(String),
    TogglePause,
    /// Lompat ke detik ini.
    Seek(f64),
    /// Maju atau mundur sekian detik.
    SeekBy(f64),
    SetVolume(f32),
    ToggleMute,
    SetRate(f64),
    SetQuality(Option<u32>),
    ToggleCaptions,
    SetTrack(Option<usize>),
    SetCaptionLook(CaptionLook),
    /// Pakai suara ini untuk video ini dan seterusnya, seperti di
    /// [`Settings::sound`].
    SetSound(Option<String>),
    Next,
    Previous,
    /// Batalkan hitungan mundur ke video berikutnya.
    StopCountdown,
    /// Ulangi video yang sedang ditonton begitu selesai, sampai video lain
    /// dibuka.
    SetRepeat(bool),
    /// Pasang timer tidur, atau matikan kalau kosong.
    SetSleep(Option<sleep::Choice>),
    SetWide(bool),
    SetFullscreen(bool),
    /// Tinggalkan halaman tonton, videonya mengecil ke pojok.
    Shrink,
    /// Ingat letak baru video kecil, dengan ukuran seperti di
    /// [`Settings::mini`].
    PlaceMini([f32; 2]),
    /// Hentikan dan tutup video.
    CloseVideo,
    RetryVideo,
    ToggleLater(Video),
    ToggleLike(Video),
    ToggleFollow(Channel),
    ToggleSave(Playlist),
    Forget(String),
    ClearHistory,
    /// Periksa unggahan terbaru kanal langganan.
    CheckSubscriptions,
    /// Beri tahu video baru dari semua kanal langganan, atau tidak.
    SetNotify(bool),
    /// Beri tahu video baru dari satu kanal, atau tidak.
    SetBell {
        channel: Channel,
        on: bool,
    },
    Copy {
        text: String,
        note: &'static str,
    },
    OpenOutside(String),
    /// Buka alamat dari keterangan video. Alamat YouTube dibuka di aplikasi.
    OpenLink(String),
    SetAutoplay(bool),
    SetKeepHistory(bool),
    /// Buka Pengaturan di bagian ini, atau di bagian yang terakhir dibuka.
    OpenSettings(Option<settings::Section>),
    SetStartMenu(bool),
    OpenDataFolder,
    /// Cari versi baru aplikasi sekarang.
    CheckUpdate,
    SetCheckUpdates(bool),
    /// Buka halaman masuk Google.
    SignIn,
    CancelSignIn,
    SignOut,
    /// Muat ulang isi halaman yang sedang dibuka.
    Retry,
    Window(WindowAction),
}

/// Yang diminta dari jendela. Bilah judul Windows tidak dipakai, jadi
/// tombol, geser, dan ubah ukuran jendela dikerjakan aplikasi.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WindowAction {
    Minimize,
    ToggleMaximize,
    Close,
    /// Mulai menggeser jendela dengan tetikus.
    Drag,
    /// Mulai mengubah ukuran jendela dari tepi atau sudutnya.
    Resize(ResizeDirection),
}

/// Keadaan tampilan yang bertahan antar bingkai.
#[derive(Default)]
pub struct ViewState {
    /// Isi kolom pencarian.
    pub query: String,
    /// Kolom pencarian minta fokus pada bingkai berikutnya.
    focus_search: bool,
    suggest: Suggest,
    /// Letak kolom cari, tempat daftar sarannya menempel.
    search_rect: Option<Rect>,
    highlight: Highlight,
    pub(crate) hero: pages::Hero,
    /// Kendali di atas gambar video.
    pub deck: watch::Deck,
    pub(crate) shorts: shorts::Stage,
    /// Video yang keterangannya sedang dibuka seluruhnya.
    pub(crate) description: Option<String>,
    /// Komentar panjang yang dibuka seluruhnya.
    pub(crate) long_comments: HashSet<Id>,
    /// Bagian yang dibuka seluruhnya di halaman Koleksi.
    pub(crate) whole_lists: HashSet<&'static str>,
    /// Pemberitahuan singkat di bawah jendela, dan kapan mulai tampil.
    toast: Option<(String, f64)>,
    /// Menu akun minta dibuka pada bingkai berikutnya.
    open_account: bool,
    /// Jendela Pengaturan, selama terbuka, dan bagian yang terakhir dibuka di
    /// sana.
    pub(crate) settings: Option<settings::Dialog>,
    pub(crate) last_section: settings::Section,
}

impl ViewState {
    /// Membuka menu akun di bilah atas, untuk menjelaskan yang baru terjadi.
    pub fn show_account(&mut self, ctx: &egui::Context) {
        self.open_account = true;
        ctx.request_repaint();
    }

    /// Membuka Pengaturan di `section`, atau di bagian yang terakhir dibuka.
    pub fn open_settings(&mut self, ctx: &egui::Context, section: Option<settings::Section>) {
        match (&mut self.settings, section) {
            (Some(dialog), Some(section)) => dialog.turn(section, gerak::now(ctx)),
            (Some(_), None) => {}
            (None, section) => self.settings = Some(settings::Dialog::new(section.unwrap_or(self.last_section))),
        }
        ctx.request_repaint();
    }

    /// Menutup Pengaturan kalau sedang terbuka.
    pub fn close_settings(&mut self) {
        if let Some(dialog) = self.settings.take() {
            self.last_section = dialog.section();
        }
    }

    /// Bagian Pengaturan yang sedang terbuka.
    pub fn settings_section(&self) -> Option<settings::Section> {
        self.settings.as_ref().map(settings::Dialog::section)
    }

    /// Menampilkan pemberitahuan singkat di bawah jendela.
    pub fn say(&mut self, ctx: &egui::Context, text: impl Into<String>) {
        self.toast = Some((text.into(), ctx.input(|input| input.time)));
        ctx.request_repaint();
    }
}

/// Sorotan di sisi kiri, yang bergeser ke tujuan yang sedang dibuka.
#[derive(Default)]
struct Highlight {
    /// Tujuan yang disorot dan kapan mulai disorot.
    item: Option<(Id, f64)>,
    /// Tempat sorotannya saat tujuannya berganti, dan tempatnya di bingkai
    /// lalu.
    from: Option<Rect>,
    at: Option<Rect>,
}

impl Highlight {
    /// Memindahkan sorotannya ke `active` dan menggambarnya di `slot`, di bawah
    /// ikon dan namanya. Kalau tidak ada tujuan yang sedang dibuka, misalnya di
    /// halaman tonton, sorotannya memudar di tempat terakhirnya.
    fn show(&mut self, ui: &Ui, slot: ShapeIdx, column: Rect, active: Option<(Id, Rect)>) {
        let ctx = ui.ctx();
        let shown = gerak::toward(ctx, Id::unique("sorotan-sisi"), active.is_some(), gerak::SHIFT);
        if let Some((item, target)) = active {
            let since = match self.item {
                Some((current, since)) if current == item => since,
                _ => {
                    self.from = self.at;
                    let now = gerak::now(ctx);
                    self.item = Some((item, now));
                    now
                }
            };
            let t = gerak::progress(ctx, since, f64::from(gerak::SHIFT));
            self.at = Some(self.from.map_or(target, |from| from.lerp_towards(&target, t)));
        } else {
            self.item = None;
        }
        let Some(at) = self.at else { return };
        if shown <= 0.0 {
            // Berikutnya langsung muncul di tujuannya.
            self.at = None;
            return;
        }
        let rect = Rect::from_x_y_ranges(column.x_range(), at.y_range());
        let mark = Rect::from_center_size(pos2(rect.left() + 1.5, rect.center().y), vec2(3.0, 20.0));
        let pink = |opacity: f32| theme::PINK.gamma_multiply(opacity * shown);
        let shapes = vec![Shape::rect_filled(rect, 12, pink(0.2)), Shape::rect_filled(mark, 1.5, pink(1.0))];
        ui.painter().set(slot, Shape::Vec(shapes));
    }
}

/// Daftar saran di bawah kolom cari.
#[derive(Default)]
struct Suggest {
    /// Kapan daftarnya mulai tampil.
    since: Option<f64>,
    /// Baris yang dipilih dengan tombol panah.
    chosen: Option<usize>,
    /// Letak daftarnya di bingkai lalu, supaya klik padanya tidak dianggap
    /// meninggalkan kolom cari.
    area: Option<Rect>,
    /// Ditutup dengan Esc sampai tulisannya berubah.
    dismissed: bool,
}

const SEARCH_HINT: &str = "Cari video, kanal, atau tempel tautan YouTube";
const SEARCH_ID: &str = "kolom-cari";

pub const TOP_HEIGHT: f32 = 56.0;
const SIDE_WIDTH: f32 = 232.0;
/// Lebar sisi kiri yang hanya berisi ikon.
const RAIL_WIDTH: f32 = 68.0;
/// Di jendela yang lebih sempit dari ini sisi kirinya hanya berisi ikon.
const RAIL_BELOW: f32 = 1040.0;
/// Jarak lembar isi dari tepi kanan dan bawah jendela.
const SHEET_MARGIN: i8 = 8;
pub const SHEET_RADIUS: u8 = 18;
/// Tebal tepi jendela yang bisa ditarik untuk mengubah ukuran.
const EDGE: f32 = 5.0;
/// Ukuran tiap tombol jendela di pojok kanan atas.
const WINDOW_BUTTON: Vec2 = vec2(46.0, 40.0);
/// Lama pemberitahuan singkat tampil, dalam detik.
const TOAST: f64 = 2.6;

pub fn topic_icon(topic: Topic) -> Icon {
    match topic {
        Topic::Music => Icon::Note,
        Topic::Gaming => Icon::Gamepad,
        Topic::News => Icon::Newspaper,
        Topic::Sports => Icon::Ball,
        Topic::Live => Icon::Live,
    }
}

/// Menggambar seluruh jendela.
pub fn draw(ui: &mut Ui, state: &mut ViewState, images: &mut Images, content: &Content<'_>) -> Vec<Action> {
    let mut actions = Vec::new();
    let window = ui.max_rect();
    let maximized = ui.input(|input| input.viewport().maximized.unwrap_or(false));
    shortcuts(ui, state, content, &mut actions);
    // Halaman yang baru dibuka, atau yang isinya baru datang, memudar masuk
    // sambil naik sedikit.
    let ready = match content.route {
        Route::Channel(_) => content.channel.is_some_and(|channel| !channel.page.is_loading()),
        Route::Playlist(_) => content.playlist.is_some_and(|playlist| !playlist.page.is_loading()),
        _ => true,
    };
    let shown = gerak::arrival(ui.ctx(), Id::unique("halaman"), (content.route, ready));

    if content.fullscreen && content.watching.is_some() {
        let mut cx = Cx::new(images, content, &mut actions);
        match content.route {
            Route::Shorts(number) => shorts::full(ui, *number, state, &mut cx, content),
            _ => watch::screen(ui, window, state, &mut cx, content, watch::Place::Full),
        }
        toast(ui, state, window);
        return actions;
    }

    egui::Panel::top("atas")
        .resizable(false)
        .show_separator_line(false)
        .exact_size(TOP_HEIGHT)
        .frame(Frame::new().fill(theme::BG))
        .show(ui, |ui| {
            let mut cx = Cx::new(images, content, &mut actions);
            top_bar(ui, state, &mut cx, content, maximized);
        });

    // Halaman tonton butuh lebar, jadi sisi kirinya diringkas.
    let rail = window.width() < RAIL_BELOW || matches!(content.route, Route::Watch(_));
    let margin = if rail {
        Margin { left: 10, right: 10, top: 4, bottom: 12 }
    } else {
        Margin { left: 12, right: 14, top: 4, bottom: 12 }
    };
    egui::Panel::left("sisi")
        .resizable(false)
        .show_separator_line(false)
        .exact_size(if rail { RAIL_WIDTH } else { SIDE_WIDTH })
        .frame(Frame::new().fill(theme::BG).inner_margin(margin))
        .show(ui, |ui| sidebar(ui, &mut state.highlight, images, content, rail, &mut actions));

    let margin = Margin { left: 0, right: SHEET_MARGIN, top: 0, bottom: SHEET_MARGIN };
    let sheet = egui::CentralPanel::default()
        .frame(Frame::new().fill(theme::BG).inner_margin(margin))
        .show(ui, |ui| {
            let sheet = ui.max_rect();
            ui.painter().rect_filled(sheet, SHEET_RADIUS, theme::PANEL);
            let rising = sheet.translate(vec2(0.0, 14.0 * (1.0 - shown)));
            let mut page = ui.new_child(UiBuilder::new().max_rect(rising).layout(Layout::top_down(Align::Min)));
            page.set_clip_rect(sheet);
            page.multiply_opacity(shown);
            state.deck.on_page = false;
            state.deck.can_widen = false;
            let mut cx = Cx::new(images, content, &mut actions);
            pages::show(&mut page, state, &mut cx, content);
            if let Some(launch) = cx.launch.take() {
                state.deck.launched(page.ctx(), launch);
            }
            // Gambar yang digambar sampai ke tepi ikut membulat di sudutnya.
            paint::round_off(ui.painter(), sheet, SHEET_RADIUS, theme::BG);
            sheet
        })
        .inner;

    // Video yang tidak terlihat di halamannya sendiri tampil kecil di pojok.
    if state.deck.on_page || !matches!(content.route, Route::Watch(_)) {
        state.deck.put_away = false;
    }
    if content.watching.is_some() && !state.deck.on_page && !state.deck.put_away {
        let mut cx = Cx::new(images, content, &mut actions);
        watch::mini(ui, sheet, state, &mut cx, content);
    }
    suggestions(ui, state, content, &mut actions);
    let mut cx = Cx::new(images, content, &mut actions);
    settings::show(ui.ctx(), window, state, &mut cx, content);
    toast(ui, state, window);
    if !maximized {
        resize_edges(ui, window, &mut actions);
    }
    actions
}

/// Tombol papan ketik dan tetikus yang berlaku di seluruh jendela, kecuali
/// selama Pengaturan menutupinya.
fn shortcuts(ui: &Ui, state: &mut ViewState, content: &Content<'_>, actions: &mut Vec<Action>) {
    if state.settings.is_some() {
        return;
    }
    let (back, forward, find, settings) = ui.input_mut(|input| {
        let back =
            input.pointer.button_pressed(PointerButton::Extra1) | input.consume_key(Modifiers::ALT, Key::ArrowLeft);
        let forward =
            input.pointer.button_pressed(PointerButton::Extra2) | input.consume_key(Modifiers::ALT, Key::ArrowRight);
        let find = input.consume_key(Modifiers::COMMAND, Key::F);
        (back, forward, find, input.consume_key(Modifiers::COMMAND, Key::Comma))
    });
    if back && content.can_go_back {
        actions.push(Action::Back);
    }
    if forward && content.can_go_forward {
        actions.push(Action::Forward);
    }
    if settings && !content.fullscreen {
        actions.push(Action::OpenSettings(None));
    }

    // Tombol tanpa Ctrl atau Alt berlaku selama tidak ada kendali yang sedang
    // memakai papan ketik (misalnya kolom cari) dan tidak ada menu terbuka.
    let free = ui.memory(|memory| memory.focused().is_none()) && !Popup::is_any_open(ui.ctx());
    let pressed: Vec<(Key, Modifiers, bool)> = ui.input(|input| {
        let keys = input.events.iter().filter_map(|event| match event {
            Event::Key { key, pressed: true, repeat, modifiers, .. } if free && !modifiers.ctrl && !modifiers.alt => {
                Some((*key, *modifiers, *repeat))
            }
            _ => None,
        });
        keys.collect()
    });
    let slash = pressed.iter().any(|(key, _, _)| *key == Key::Slash);
    if find || (slash && !content.fullscreen) {
        state.focus_search = !content.fullscreen;
        if content.fullscreen {
            actions.push(Action::SetFullscreen(false));
        }
    }
    if content.watching.is_some() {
        for (key, modifiers, repeat) in pressed {
            if !shorts::key(&mut state.shorts, content.route, key, repeat, actions) {
                watch::key(ui, state, content, key, modifiers, repeat, actions);
            }
        }
    }
}

/// Bilah atas: nama aplikasi, kembali dan maju, kolom cari, akun, dan tombol
/// jendela. Bidang kosongnya menggeser jendela, dan klik dua kali padanya
/// membesarkan atau memulihkan jendela.
fn top_bar(ui: &mut Ui, state: &mut ViewState, cx: &mut Cx<'_>, content: &Content<'_>, maximized: bool) {
    let rect = ui.max_rect();
    let grip = ui.interact(rect, Id::unique("pegangan-jendela"), Sense::click_and_drag());
    if grip.double_clicked() {
        cx.actions.push(Action::Window(WindowAction::ToggleMaximize));
    } else if grip.drag_started_by(PointerButton::Primary) {
        cx.actions.push(Action::Window(WindowAction::Drag));
    }

    // Nama aplikasi, di atas sisi kiri.
    let logo = Rect::from_min_size(pos2(rect.left() + 19.0, rect.center().y - 15.0), Vec2::splat(30.0));
    paint::glow(ui.painter(), logo, 8, theme::PINK.gamma_multiply(0.45), 18);
    paint::logo(ui.painter(), logo);
    let mut name = LayoutJob::default();
    name.append("BFTX", 0.0, TextFormat::simple(theme::bold(19.0), theme::TEXT));
    name.append(" Video", 0.0, TextFormat::simple(theme::bold(19.0), theme::ACCENT));
    let name_area =
        Rect::from_min_max(pos2(logo.right() + 11.0, rect.top()), pos2(rect.left() + SIDE_WIDTH, rect.bottom()));
    ui.new_child(UiBuilder::new().max_rect(name_area).layout(Layout::left_to_right(Align::Center)))
        .add(Label::new(name).selectable(false));

    let button = |left: f32| Rect::from_min_size(pos2(left, rect.center().y - 18.0), Vec2::splat(36.0));
    let mut left = rect.left() + SIDE_WIDTH + 6.0;
    let id = |salt: &str| Id::unique(("bilah-atas", salt));
    let turns = [
        (Icon::Left, "Kembali", "kembali", content.can_go_back, Action::Back),
        (Icon::Right, "Maju", "maju", content.can_go_forward, Action::Forward),
    ];
    for (icon, label, salt, enabled, action) in turns {
        if widgets::icon_button(ui, button(left), id(salt), icon, label, ButtonLook::Soft, enabled).clicked() {
            cx.actions.push(action);
        }
        left += 44.0;
    }
    left += 8.0;

    // Tombol jendela di pojok kanan atas.
    let (resize_icon, resize_label) =
        if maximized { (Icon::Restore, "Pulihkan") } else { (Icon::Maximize, "Besarkan") };
    let controls = [
        (Icon::Close, "Tutup", "tutup", WindowAction::Close, ButtonLook::Close),
        (resize_icon, resize_label, "besarkan", WindowAction::ToggleMaximize, ButtonLook::Window),
        (Icon::Minimize, "Kecilkan", "kecilkan", WindowAction::Minimize, ButtonLook::Window),
    ];
    let mut right = rect.right();
    for (icon, label, salt, action, look) in controls {
        let area =
            Rect::from_min_max(pos2(right - WINDOW_BUTTON.x, rect.top()), pos2(right, rect.top() + WINDOW_BUTTON.y));
        right -= WINDOW_BUTTON.x;
        if widgets::icon_button(ui, area, id(salt), icon, label, look, true).clicked() {
            cx.actions.push(Action::Window(action));
        }
    }

    let room = Rect::from_min_max(pos2(left + 160.0, rect.top()), pos2(right - 16.0, rect.bottom()));
    let open = std::mem::take(&mut state.open_account);
    let account = account::top_button(ui, room, cx, content.account, open);

    let width = (account.left() - 16.0 - left).clamp(160.0, 560.0);
    let field = Rect::from_min_size(pos2(left, rect.center().y - 20.0), vec2(width, 40.0));
    search_field(ui, field, state, content, cx.actions);
}

/// Saran yang tampil: untuk kata yang sedang diketik, atau pencarian terakhir
/// selama kolomnya kosong.
fn offered<'a>(state: &ViewState, content: &Content<'a>) -> &'a [String] {
    if state.query.trim().is_empty() { &content.library.searches } else { content.suggestions }
}

/// Kolom cari: lonjong, dengan ikon kaca pembesar di kirinya.
fn search_field(ui: &mut Ui, rect: Rect, state: &mut ViewState, content: &Content<'_>, actions: &mut Vec<Action>) {
    let id = Id::unique(SEARCH_ID);
    let focused = ui.memory(|memory| memory.has_focus(id));
    let offers = offered(state, content);

    // Panah memilih saran, dan Esc menutup daftarnya. Diambil sebelum kolomnya
    // digambar, supaya tidak ikut menggerakkan kursor.
    if focused && !offers.is_empty() && !state.suggest.dismissed {
        let (up, down, escape) = ui.input_mut(|input| {
            let mut take = |key| input.consume_key(Modifiers::NONE, key);
            (take(Key::ArrowUp), take(Key::ArrowDown), take(Key::Escape))
        });
        let last = offers.len() - 1;
        state.suggest.chosen = match (state.suggest.chosen, up, down) {
            (None, false, true) => Some(0),
            (Some(place), false, true) => Some(if place == last { 0 } else { place + 1 }),
            (None | Some(0), true, false) => Some(last),
            (Some(place), true, false) => Some(place - 1),
            (chosen, _, _) => chosen.filter(|place| *place <= last),
        };
        state.suggest.dismissed |= escape;
    }

    let warm = gerak::toward(ui.ctx(), id.with("dipakai"), focused, gerak::SHIFT);
    if warm > 0.0 {
        paint::glow(ui.painter(), rect, 20, theme::PINK.gamma_multiply(0.45 * warm), 18);
    }
    let mut area = ui.new_child(UiBuilder::new().max_rect(rect).layout(Layout::left_to_right(Align::Center)));
    let fill = theme::mix(theme::SURFACE, theme::SURFACE_HIGH, warm);
    let frame =
        Frame::new().fill(fill).corner_radius(20).inner_margin(Margin { left: 44, right: 40, top: 10, bottom: 10 });
    let field = area.add(
        TextEdit::singleline(&mut state.query)
            .id(id)
            .hint_text(RichText::new(SEARCH_HINT).color(theme::FAINT))
            .desired_width(rect.width())
            .frame(frame),
    );
    let painter = ui.painter();
    if warm > 0.0 {
        let edge = Stroke::new(1.5, theme::ACCENT.gamma_multiply(0.8 * warm));
        painter.rect_stroke(field.rect, 20, edge, StrokeKind::Inside);
    }
    let glass = Rect::from_center_size(pos2(field.rect.left() + 24.0, field.rect.center().y), Vec2::splat(16.0));
    widgets::paint_icon(painter, glass, Icon::Search, theme::mix(theme::MUTED, theme::TEXT, warm));

    let mut changed = field.changed();
    if !state.query.is_empty() {
        let clear = Rect::from_center_size(pos2(field.rect.right() - 22.0, field.rect.center().y), Vec2::splat(26.0));
        let look = ButtonLook::Clear;
        if widgets::icon_button(ui, clear, id.with("hapus"), Icon::Close, "Hapus tulisan", look, true).clicked() {
            state.query.clear();
            state.focus_search = true;
            changed = true;
        }
    }
    if changed {
        state.suggest.chosen = None;
        state.suggest.dismissed = false;
        actions.push(Action::Typed(state.query.clone()));
    }
    if state.focus_search {
        field.request_focus();
        state.focus_search = false;
        state.suggest.dismissed = false;
    }

    let entered = field.lost_focus() && ui.input(|input| input.key_pressed(Key::Enter));
    if entered {
        if let Some(chosen) = state.suggest.chosen.and_then(|place| offers.get(place)) {
            state.query.clone_from(chosen);
        }
        let query = state.query.trim();
        if !query.is_empty() {
            actions.push(Action::Search(query.to_owned()));
        }
        state.suggest.dismissed = true;
        state.suggest.chosen = None;
    }
    state.suggest.area = state
        .suggest
        .area
        .filter(|_| focused || ui.input(|input| input.pointer.any_down() || input.pointer.any_released()));
    state.search_rect = Some(field.rect);
}

/// Daftar saran di bawah kolom cari, selama kolomnya dipakai.
fn suggestions(ui: &mut Ui, state: &mut ViewState, content: &Content<'_>, actions: &mut Vec<Action>) {
    const ROW: f32 = 38.0;
    const MOST: usize = 10;
    let id = Id::unique(SEARCH_ID);
    let focused = ui.memory(|memory| memory.has_focus(id));
    // Menekan tetikus di daftar ini melepas fokus kolom cari, tetapi kliknya
    // baru jadi saat tetikusnya dilepas.
    let pressed_here = state.suggest.area.is_some_and(|area| {
        ui.input(|input| {
            input.pointer.press_origin().or(input.pointer.interact_pos()).is_some_and(|at| area.contains(at))
        })
    });
    let offers = offered(state, content);
    if offers.is_empty() || state.suggest.dismissed || !(focused || pressed_here) {
        state.suggest.area = None;
        state.suggest.since = None;
        return;
    }
    let recent = state.query.trim().is_empty();
    let Some(field) = state.search_rect else { return };
    let since = *state.suggest.since.get_or_insert_with(|| gerak::now(ui.ctx()));
    let opened = gerak::progress(ui.ctx(), since, f64::from(gerak::SHIFT));
    let mut picked = None;
    let shown = Area::new(id.with("saran"))
        .order(Order::Foreground)
        .fixed_pos(pos2(field.left(), field.bottom() + 8.0 - 6.0 * (1.0 - opened)))
        .fade_in(false)
        .show(ui.ctx(), |ui| {
            ui.multiply_opacity(opened);
            menu_frame().show(ui, |ui| {
                ui.set_width(field.width() - 12.0);
                ui.spacing_mut().item_spacing.y = 0.0;
                for (place, offer) in offers.iter().take(MOST).enumerate() {
                    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), ROW), Sense::click());
                    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, offer));
                    if response.hovered() || state.suggest.chosen == Some(place) {
                        ui.painter().rect_filled(rect, 8, Color32::from_white_alpha(22));
                    }
                    let glyph = Rect::from_center_size(pos2(rect.left() + 20.0, rect.center().y), Vec2::splat(15.0));
                    widgets::paint_icon(
                        ui.painter(),
                        glyph,
                        if recent { Icon::History } else { Icon::Search },
                        theme::MUTED,
                    );
                    let texts = Rect::from_min_max(pos2(rect.left() + 42.0, rect.top()), rect.max - vec2(12.0, 0.0));
                    parts::text_in(
                        ui,
                        texts,
                        Align::Min,
                        RichText::new(offer).font(theme::regular(14.5)).color(theme::TEXT),
                    );
                    if response.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                        picked = Some(offer.clone());
                    }
                }
                if recent {
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        ui.add_space(12.0);
                        if parts::text_button(ui, "Hapus riwayat pencarian", theme::MUTED).clicked() {
                            actions.push(Action::ForgetSearches);
                        }
                    });
                    ui.add_space(4.0);
                }
            });
        });
    state.suggest.area = Some(shown.response.rect);
    if let Some(offer) = picked {
        state.query.clone_from(&offer);
        state.suggest.dismissed = true;
        actions.push(Action::Search(offer));
    }
}

/// Bingkai menu dan daftar yang melayang.
pub fn menu_frame() -> Frame {
    Frame::new()
        .fill(theme::SURFACE)
        .stroke(Stroke::new(1.0, theme::LINE))
        .corner_radius(14)
        .inner_margin(6)
        .shadow(egui::Shadow { offset: [0, 8], blur: 24, spread: 0, color: Color32::from_black_alpha(120) })
}

/// Sisi kiri: tempat tujuan, topik, dan kanal langganan. `rail` hanya
/// menampilkan ikonnya.
fn sidebar(
    ui: &mut Ui,
    highlight: &mut Highlight,
    images: &mut Images,
    content: &Content<'_>,
    rail: bool,
    actions: &mut Vec<Action>,
) {
    const ROW: f32 = 42.0;
    ui.spacing_mut().item_spacing.y = 4.0;
    let whole = ui.max_rect();
    let slot = ui.painter().add(Shape::Noop);
    let mut active: Option<(Id, Rect)> = None;
    let mut item = |ui: &mut Ui, icon: Icon, label: &str, action: Action| {
        let current = match &action {
            Action::Go(route) => content.route == route,
            Action::BrowseShorts => matches!(content.route, Route::Shorts(_)),
            _ => false,
        };
        let news = if icon == Icon::Subscriptions { content.unseen } else { 0 };
        let response = widgets::nav_item(ui, icon, label, current, rail, news);
        if current {
            active = Some((Id::unique(label), response.rect));
        }
        if response.clicked() {
            actions.push(action);
        }
    };
    item(ui, Icon::Home, "Beranda", Action::Go(Route::Home));
    item(ui, Icon::Shorts, "Shorts", Action::BrowseShorts);
    item(ui, Icon::Subscriptions, "Langganan", Action::Go(Route::Subscriptions));
    item(ui, Icon::Library, "Koleksi", Action::Go(Route::Library));
    ui.add_space(10.0);
    let line = Rect::from_min_size(
        ui.cursor().min + vec2(if rail { 12.0 } else { 16.0 }, 0.0),
        vec2(whole.width() - if rail { 24.0 } else { 32.0 }, 1.0),
    );
    ui.painter().rect_filled(line, 0, theme::LINE);
    ui.add_space(12.0);
    for topic in Topic::ALL {
        item(ui, topic_icon(topic), topic.name(), Action::Go(Route::Topic(topic)));
    }

    // Pengaturan menempati dasar sisi kiri, dengan versi baru di atasnya.
    let newer = match content.update {
        UpdateState::Newer(version) if content.settings.check_updates => Some(version),
        _ => None,
    };
    let height = if newer.is_some() { 2.0 * ROW + 4.0 } else { ROW };
    let bottom = Rect::from_min_max(pos2(whole.left(), whole.bottom() - height), whole.max);
    let mut foot = ui.new_child(UiBuilder::new().max_rect(bottom).layout(Layout::top_down(Align::Min)));
    let download = newer.is_some_and(|version| update_item(&mut foot, version, rail).clicked());
    item(&mut foot, Icon::Settings, "Pengaturan", Action::OpenSettings(None));
    if download {
        actions.push(Action::OpenOutside(update::WEBSITE.to_owned()));
    }

    // Kanal langganan mengisi sisanya, sebanyak yang muat.
    const CHANNEL: f32 = 40.0;
    let room = bottom.top() - ui.cursor().top() - if rail { 24.0 } else { 52.0 };
    let rows = (room / (CHANNEL + 2.0)).floor().max(0.0) as usize;
    if content.lists.channels.is_empty() || rows == 0 {
        return highlight.show(ui, slot, whole, active);
    }
    ui.add_space(12.0);
    if !rail {
        ui.horizontal(|ui| {
            ui.add_space(16.0);
            ui.add(parts::plain_label(
                RichText::new("Kanal langganan").font(theme::semibold(12.5)).color(theme::FAINT),
            ));
        });
    }
    ui.spacing_mut().item_spacing.y = 2.0;
    for channel in content.lists.channels.iter().take(rows) {
        let route = Route::Channel(channel.id.clone());
        let current = *content.route == route;
        let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), CHANNEL), Sense::click());
        response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &channel.name));
        if current {
            active = Some((Id::unique(&channel.id), rect));
        } else {
            let lit = widgets::lit(ui, &response);
            ui.painter().rect_filled(rect, 12, Color32::from_white_alpha((12.0 * lit) as u8));
        }
        let center = if rail { rect.center().x } else { rect.left() + 25.0 };
        let photo = Rect::from_center_size(pos2(center, rect.center().y), Vec2::splat(26.0));
        widgets::avatar(ui, images, photo, channel.avatar.as_deref(), &channel.name);
        if !rail {
            let name = Rect::from_min_max(pos2(photo.right() + 12.0, rect.top()), rect.max - vec2(8.0, 0.0));
            let color = if current { theme::WHITE } else { theme::TEXT };
            parts::text_in(ui, name, Align::Min, RichText::new(&channel.name).font(theme::regular(14.0)).color(color));
        }
        let response = response.on_hover_cursor(CursorIcon::PointingHand);
        let response = if rail { response.on_hover_text(&channel.name) } else { response };
        if response.clicked() {
            actions.push(Action::Go(route));
        }
    }
    highlight.show(ui, slot, whole, active);
}

/// Baris versi baru di sisi kiri. `rail` hanya menampilkan ikonnya.
fn update_item(ui: &mut Ui, version: &str, rail: bool) -> Response {
    const ROW: f32 = 42.0;
    const ICON: f32 = 18.0;
    let label = format!("Versi {version} tersedia");
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), ROW), Sense::click());
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, &label));
    let painter = ui.painter();
    painter.rect_filled(rect, 12, theme::PINK.gamma_multiply(0.18 + 0.14 * widgets::lit(ui, &response)));
    let left = if rail { rect.center().x - ICON / 2.0 } else { rect.left() + 16.0 };
    let icon = Rect::from_min_size(pos2(left, rect.center().y - ICON / 2.0), Vec2::splat(ICON));
    widgets::paint_icon(painter, icon, Icon::Download, theme::ACCENT);
    widgets::focus_ring(ui, &response, rect, 12.0);
    let hint = if rail { label.as_str() } else { "Buka halaman unduhan" };
    if !rail {
        let name = Rect::from_min_max(pos2(icon.right() + 14.0, rect.top()), rect.max - vec2(8.0, 0.0));
        parts::text_in(ui, name, Align::Min, RichText::new(&label).font(theme::semibold(14.0)).color(theme::TEXT));
    }
    response.on_hover_cursor(CursorIcon::PointingHand).on_hover_text(hint)
}

/// Pemberitahuan singkat di bawah jendela, misalnya "Tautan disalin".
fn toast(ui: &Ui, state: &mut ViewState, window: Rect) {
    let Some((text, since)) = &state.toast else { return };
    let age = ui.input(|input| input.time) - since;
    if age >= TOAST {
        state.toast = None;
        return;
    }
    let opacity = ((age / 0.14).min((TOAST - age) / 0.25)).clamp(0.0, 1.0) as f32;
    let opacity = if gerak::enabled() { opacity } else { 1.0 };
    if opacity < 1.0 {
        ui.ctx().request_repaint();
    } else {
        ui.ctx().request_repaint_after(std::time::Duration::from_secs_f64(TOAST - 0.25 - age));
    }
    let painter = ui.ctx().layer_painter(egui::LayerId::new(Order::Tooltip, Id::unique("pemberitahuan")));
    let galley = painter.layout_no_wrap(text.clone(), theme::semibold(14.0), theme::BG);
    let size = galley.size() + vec2(40.0, 24.0);
    let center = pos2(window.center().x, window.bottom() - 52.0 + 10.0 * (1.0 - opacity));
    let rect = Rect::from_center_size(center, size);
    paint::glow(&painter, rect, size.y / 2.0, Color32::from_black_alpha(140).gamma_multiply(opacity), 20);
    painter.rect_filled(rect, size.y / 2.0, theme::TEXT.gamma_multiply(opacity));
    painter.galley_with_override_text_color(rect.min + vec2(20.0, 12.0), galley, theme::BG.gamma_multiply(opacity));
}

/// Tepi dan sudut jendela yang bisa ditarik untuk mengubah ukurannya.
fn resize_edges(ui: &mut Ui, window: Rect, actions: &mut Vec<Action>) {
    use ResizeDirection::{East, North, NorthEast, NorthWest, South, SouthEast, SouthWest, West};
    let (left, right, top, bottom) = (window.left(), window.right(), window.top(), window.bottom());
    let corner = EDGE * 2.0;
    let zone = |x0: f32, y0: f32, x1: f32, y1: f32| Rect::from_min_max(pos2(x0, y0), pos2(x1, y1));
    let zones = [
        (NorthWest, zone(left, top, left + corner, top + corner), CursorIcon::ResizeNwSe),
        (NorthEast, zone(right - corner, top, right, top + corner), CursorIcon::ResizeNeSw),
        (SouthWest, zone(left, bottom - corner, left + corner, bottom), CursorIcon::ResizeNeSw),
        (SouthEast, zone(right - corner, bottom - corner, right, bottom), CursorIcon::ResizeNwSe),
        (North, zone(left + corner, top, right - corner, top + EDGE - 1.0), CursorIcon::ResizeVertical),
        (South, zone(left + corner, bottom - EDGE, right - corner, bottom), CursorIcon::ResizeVertical),
        (West, zone(left, top + corner, left + EDGE, bottom - corner), CursorIcon::ResizeHorizontal),
        (East, zone(right - EDGE, top + corner, right, bottom - corner), CursorIcon::ResizeHorizontal),
    ];
    let pressed = ui.input(|input| input.pointer.primary_pressed());
    for (number, (direction, rect, cursor)) in zones.into_iter().enumerate() {
        let response = ui.interact(rect, Id::unique(("tepi-jendela", number)), Sense::drag());
        if response.hovered() || response.dragged() {
            ui.ctx().set_cursor_icon(cursor);
        }
        if pressed && response.is_pointer_button_down_on() {
            actions.push(Action::Window(WindowAction::Resize(direction)));
        }
    }
}

/// Videonya sedang berjalan atau dijeda, jadi posisinya bisa diubah.
pub fn is_active(player: &Snapshot) -> bool {
    matches!(player.state, State::Playing | State::Paused | State::Waiting | State::Ended)
}
