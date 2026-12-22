//! Akun Google di aplikasi: keadaannya, isinya yang dimuat sebagian-sebagian,
//! dan tombolnya di bilah atas dan di Pengaturan.
//!
//! Selama masuk, daftar akunlah yang tampil dan diubah tombol-tombolnya. Daftar
//! di komputer ini tidak disentuh, dan tampil lagi setelah keluar.

use std::collections::{HashMap, HashSet};

use bftx_video_core::error::Result;
use bftx_video_core::model::{Account, Channel, Feed, Item, Playlist, Video};
use bftx_video_core::youtube::Client;
use eframe::egui::{
    Align, Color32, CursorIcon, Frame, Id, Layout, Margin, Popup, PopupCloseBehavior, Rect, RectAlign, Response,
    RichText, Role, Sense, Stroke, Ui, UiBuilder, Vec2, WidgetInfo, pos2, vec2,
};

use crate::paint;
use crate::parts::{self, Cx};
use crate::store::Lists;
use crate::theme;
use crate::view::{Action, Load, Route, menu_frame};
use crate::widgets::{self, Icon, PillLook};

/// Akun Google di aplikasi ini.
#[derive(Debug, Clone, Default, PartialEq)]
pub enum AccountState {
    #[default]
    SignedOut,
    /// Jendela Google sedang terbuka. `checking` benar setelah jendelanya
    /// selesai, selama sesinya dicoba ke YouTube.
    SigningIn {
        checking: bool,
    },
    SignedIn(Box<Personal>),
    /// YouTube tidak mengenali lagi sesi yang tersimpan.
    Expired,
    /// Masuknya tidak berhasil, dengan keterangan untuk pengguna.
    Failed(String),
}

impl AccountState {
    /// Isi akunnya, selama masuk.
    pub fn personal(&self) -> Option<&Personal> {
        match self {
            AccountState::SignedIn(personal) => Some(personal),
            _ => None,
        }
    }

    pub fn personal_mut(&mut self) -> Option<&mut Personal> {
        match self {
            AccountState::SignedIn(personal) => Some(personal),
            _ => None,
        }
    }
}

/// Bagian akun yang dimuat sendiri-sendiri.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Section {
    /// Nama dan foto akunnya.
    Identity,
    /// Rekomendasi di beranda.
    Home,
    /// Unggahan terbaru dari kanal langganan.
    Latest,
    /// Kanal langganan.
    Channels,
    Later,
    Liked,
    Playlists,
    /// Riwayat YouTube.
    History,
}

/// Isi sebuah [`Section`].
#[derive(Debug, Clone, PartialEq)]
pub enum Portion {
    Identity(Account),
    Feed(Feed),
    Videos(Vec<Video>),
    Channels(Vec<Channel>),
    Playlists(Vec<Playlist>),
}

/// Deretan video yang bisa dilanjutkan. Shorts dipisahkan karena gambarnya
/// tegak.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Stream {
    pub videos: Vec<Video>,
    pub shorts: Vec<Video>,
    /// Kunci untuk meminta potongan berikutnya.
    pub more: Option<String>,
    pub loading_more: bool,
}

impl From<Feed> for Stream {
    fn from(feed: Feed) -> Stream {
        let mut stream = Stream::default();
        stream.extend(feed);
        stream
    }
}

impl Stream {
    /// Menyambung potongan berikutnya, tanpa mengulang yang sudah ada.
    /// Potongan tanpa video baru menutup deretannya, supaya lanjutannya tidak
    /// diminta terus.
    pub fn extend(&mut self, feed: Feed) {
        let before = self.videos.len();
        let mut seen: HashSet<String> = self.videos.iter().chain(&self.shorts).map(|video| video.id.clone()).collect();
        for item in feed.items {
            let Item::Video(video) = item else { continue };
            if seen.insert(video.id.clone()) {
                if video.short { self.shorts.push(video) } else { self.videos.push(video) }
            }
        }
        self.more = feed.more.filter(|_| self.videos.len() > before);
        self.loading_more = false;
    }
}

/// Isi akun yang sedang dipakai.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Personal {
    pub account: Account,
    pub lists: Lists,
    /// Rekomendasi di beranda.
    pub home: Stream,
    /// Unggahan terbaru dari kanal langganan.
    pub latest: Stream,
    /// Riwayat YouTube.
    pub history: Stream,
    /// Sampai mana tiap bagian dimuat. Yang belum pernah diminta tidak ada di
    /// sini.
    pub progress: HashMap<Section, Load<()>>,
}

impl Personal {
    /// Akun dengan daftar dari terakhir kali aplikasi dipakai.
    pub fn known(account: Account, lists: Lists) -> Personal {
        let latest = Stream { videos: lists.latest.clone(), ..Stream::default() };
        Personal { account, lists, latest, ..Personal::default() }
    }

    /// Bagian ini belum datang, dan belum gagal.
    pub fn is_waiting(&self, section: Section) -> bool {
        self.progress.get(&section).is_none_or(Load::is_loading)
    }

    /// Ada bagian yang sedang dimuat.
    pub fn is_loading(&self) -> bool {
        self.progress.values().any(Load::is_loading)
    }

    /// Kenapa bagian ini tidak bisa dimuat: benar kalau karena tidak bisa
    /// terhubung, dan keterangannya.
    pub fn failure(&self, section: Section) -> Option<(bool, &str)> {
        match self.progress.get(&section) {
            Some(Load::Failed { offline, detail }) => Some((*offline, detail)),
            _ => None,
        }
    }

    /// Deretan yang bisa dilanjutkan di sebuah bagian.
    pub fn stream_mut(&mut self, section: Section) -> Option<&mut Stream> {
        match section {
            Section::Home => Some(&mut self.home),
            Section::Latest => Some(&mut self.latest),
            Section::History => Some(&mut self.history),
            _ => None,
        }
    }

    /// Memasang isi sebuah bagian yang baru datang. `now` detik sejak 1970.
    pub fn put(&mut self, section: Section, portion: Portion, now: u64) {
        match (section, portion) {
            (Section::Identity, Portion::Identity(account)) => self.account = account,
            (Section::Home, Portion::Feed(feed)) => self.home = feed.into(),
            (Section::History, Portion::Feed(feed)) => self.history = feed.into(),
            (Section::Latest, Portion::Feed(feed)) => {
                self.latest = feed.into();
                self.lists.set_latest(self.latest.videos.clone(), now);
            }
            (Section::Channels, Portion::Channels(channels)) => self.lists.channels = channels,
            (Section::Later, Portion::Videos(videos)) => self.lists.later = videos,
            (Section::Liked, Portion::Videos(videos)) => self.lists.liked = videos,
            (Section::Playlists, Portion::Playlists(playlists)) => self.lists.playlists = playlists,
            _ => {}
        }
    }

    /// Memasang keadaan baru sebuah tombol. Unggahan kanal yang tidak
    /// dilanggani lagi ikut hilang.
    pub fn set(&mut self, mark: &Mark, on: bool) {
        mark.set(&mut self.lists, on);
        if let (Mark::Following(channel), false) = (mark, on) {
            self.latest.videos.retain(|video| video.owner.id.as_deref() != Some(channel.id.as_str()));
        }
    }

    /// Berandanya disusun dari rekomendasi akun. Tidak kalau YouTube tidak
    /// memberi rekomendasi, misalnya karena riwayat tontonannya dimatikan.
    pub fn has_home(&self) -> bool {
        !self.home.videos.is_empty() || self.is_waiting(Section::Home)
    }

    /// Rekomendasi yang cocok tampil besar di atas beranda.
    pub fn top(&self, most: usize) -> Vec<Video> {
        let fit = self.home.videos.iter().filter(|video| !video.is_live() && video.seconds.is_some());
        fit.take(most).cloned().collect()
    }

    /// Playlist milik akun ini sendiri, yang tidak bisa disimpan atau
    /// dilepas. Halaman playlist hanya menyebut nama pemiliknya.
    pub fn owns(&self, playlist: &Playlist) -> bool {
        !playlist.owner.name.is_empty() && playlist.owner.name == self.account.name
    }
}

/// Sesuatu yang dimasukkan ke daftar, atau dikeluarkan, dengan tombol di
/// aplikasi.
#[derive(Debug, Clone, PartialEq)]
pub enum Mark {
    Later(Video),
    Liked(Video),
    Following(Channel),
    Saved(Playlist),
}

impl Mark {
    /// Pembeda tombol yang satu dari yang lain.
    pub fn key(&self) -> String {
        match self {
            Mark::Later(video) => format!("nanti {}", video.id),
            Mark::Liked(video) => format!("suka {}", video.id),
            Mark::Following(channel) => format!("kanal {}", channel.id),
            Mark::Saved(playlist) => format!("playlist {}", playlist.id),
        }
    }

    pub fn is_on(&self, lists: &Lists) -> bool {
        match self {
            Mark::Later(video) => lists.is_later(&video.id),
            Mark::Liked(video) => lists.is_liked(&video.id),
            Mark::Following(channel) => lists.is_following(&channel.id),
            Mark::Saved(playlist) => lists.is_saved(&playlist.id),
        }
    }

    pub fn set(&self, lists: &mut Lists, on: bool) {
        match self {
            Mark::Later(video) => lists.set_later(video, on),
            Mark::Liked(video) => lists.set_liked(video, on),
            Mark::Following(channel) => lists.set_following(channel, on),
            Mark::Saved(playlist) => lists.set_saved(playlist, on),
        }
    }

    /// Meneruskannya ke akun YouTube. Boleh menunggu jaringan.
    pub fn send(&self, youtube: &Client, on: bool) -> Result<()> {
        match self {
            Mark::Later(video) => youtube.set_later(&video.id, on),
            Mark::Liked(video) => youtube.set_liked(&video.id, on),
            Mark::Following(channel) => youtube.set_subscribed(&channel.id, on),
            Mark::Saved(playlist) => youtube.set_saved(&playlist.id, on),
        }
    }
}

/// Tombol yang baru ditekan selama masuk. Isi akun yang diminta sebelum
/// YouTube mencatatnya belum menghitung tombol itu, jadi keadaan yang dipilih
/// pengguna dipasang lagi di atasnya.
#[derive(Debug, Default)]
pub struct Pressed {
    /// Yang belum dijawab YouTube, menurut [`Mark::key`].
    waiting: HashMap<String, (Mark, bool)>,
    /// Yang sudah dijawab selama masih ada isi akun yang ditunggu.
    settled: HashMap<String, (Mark, bool)>,
}

impl Pressed {
    /// Mencatat pilihan baru. Benar kalau perlu dikirim sekarang. Selama yang
    /// sebelumnya belum dijawab, pilihan ini menunggu gilirannya.
    pub fn press(&mut self, mark: &Mark, on: bool) -> bool {
        self.waiting.insert(mark.key(), (mark.clone(), on)).is_none()
    }

    /// Mengambil pilihan terakhir untuk tombol yang baru dijawab. Kosong kalau
    /// tombol itu tidak sedang ditunggu.
    pub fn answered(&mut self, mark: &Mark) -> Option<bool> {
        self.waiting.remove(&mark.key()).map(|(_, on)| on)
    }

    /// Mengingat tombol yang sudah dicatat YouTube.
    pub fn settle(&mut self, mark: Mark, on: bool) {
        self.settled.insert(mark.key(), (mark, on));
    }

    /// Tidak ada lagi isi akun yang diminta sebelum tombolnya dicatat.
    pub fn caught_up(&mut self) {
        self.settled.clear();
    }

    pub fn clear(&mut self) {
        self.waiting.clear();
        self.settled.clear();
    }

    /// Yang terakhir dipilih untuk `mark`, kalau baru saja ditekan.
    pub fn chosen(&self, mark: &Mark) -> Option<bool> {
        let key = mark.key();
        self.waiting.get(&key).or_else(|| self.settled.get(&key)).map(|(_, on)| *on)
    }

    /// Memasang lagi semua yang baru ditekan di atas isi akun yang baru
    /// datang.
    pub fn apply(&self, personal: &mut Personal) {
        for (mark, on) in self.settled.values().chain(self.waiting.values()) {
            personal.set(mark, *on);
        }
    }
}

/// Penjelasan keadaan akun selama belum masuk, dengan tombolnya.
struct Message<'a> {
    title: &'static str,
    text: &'a str,
    button: &'static str,
    action: Action,
}

fn message(state: &AccountState) -> Option<Message<'_>> {
    let (title, text, button) = match state {
        AccountState::SignedIn(_) => return None,
        AccountState::SignedOut => (
            "Masuk dengan akun Google",
            "Rekomendasi, langganan, Tonton nanti, dan playlist dari akun YouTube tampil di aplikasi ini. Masuknya di halaman Google sendiri, jadi aplikasi ini tidak melihat kata sandinya.",
            "Buka halaman Google",
        ),
        AccountState::SigningIn { checking: false } => (
            "Menunggu halaman Google",
            "Selesaikan masuknya di jendela Google yang terbuka. Jendela itu menutup sendiri setelah selesai.",
            "Batalkan",
        ),
        AccountState::SigningIn { checking: true } => {
            ("Memeriksa akun", "Sesi dari Google sedang dicoba ke YouTube.", "Batalkan")
        }
        AccountState::Expired => (
            "Sesi akunnya sudah habis",
            "YouTube tidak mengenali lagi sesi yang tersimpan. Yang tampil sekarang daftar di komputer ini.",
            "Masuk lagi",
        ),
        AccountState::Failed(detail) => ("Masuk belum berhasil", detail.as_str(), "Coba lagi"),
    };
    let action = if matches!(state, AccountState::SigningIn { .. }) { Action::CancelSignIn } else { Action::SignIn };
    Some(Message { title, text, button, action })
}

/// Lebar menu akun di bilah atas.
const MENU_WIDTH: f32 = 316.0;

/// Tombol akun di bilah atas, rata kanan di dalam `room`: tombol Masuk, atau
/// foto akunnya. Penjelasan dan pilihannya di menu yang terbuka saat tombolnya
/// diklik, atau yang dibuka aplikasi lewat `open`. Mengembalikan letaknya.
pub fn top_button(ui: &mut Ui, room: Rect, cx: &mut Cx<'_>, state: &AccountState, open: bool) -> Rect {
    let layout = Layout::right_to_left(Align::Center);
    let mut area = ui.new_child(UiBuilder::new().id_salt("akun").max_rect(room).layout(layout));
    let response = match state {
        AccountState::SignedIn(personal) => photo_button(&mut area, cx, &personal.account),
        AccountState::SignedOut => enter_button(&mut area, Icon::Person, "Masuk", PillLook::Quiet),
        AccountState::SigningIn { .. } => enter_button(&mut area, Icon::Loading, "Masuk", PillLook::Quiet),
        AccountState::Expired => enter_button(&mut area, Icon::Person, "Masuk lagi", PillLook::On),
        AccountState::Failed(_) => enter_button(&mut area, Icon::Person, "Masuk", PillLook::On),
    };
    let id = Id::unique("menu-akun");
    if open {
        Popup::open_id(ui.ctx(), id);
    }
    Popup::menu(&response)
        .id(id)
        .frame(menu_frame())
        .width(MENU_WIDTH)
        .align(RectAlign::BOTTOM_END)
        .gap(10.0)
        .close_behavior(PopupCloseBehavior::CloseOnClick)
        .show(|ui| match state {
            AccountState::SignedIn(personal) => account_menu(ui, cx, &personal.account),
            // Isi menu biasanya rata kiri dan kanan, yang merenggangkan
            // kata-katanya.
            _ => {
                ui.with_layout(Layout::top_down(Align::Min), |ui| explanation(ui, cx, state));
            }
        });
    response.rect
}

fn enter_button(ui: &mut Ui, icon: Icon, label: &str, look: PillLook) -> Response {
    widgets::small_pill(ui, Some(icon), label, "Akun Google", look)
}

fn photo_button(ui: &mut Ui, cx: &mut Cx<'_>, account: &Account) -> Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(36.0), Sense::click());
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, "Akun Google"));
    widgets::avatar(ui, cx.images, rect.shrink(1.0), account.photo.as_deref(), &account.name);
    let lit = widgets::lit(ui, &response);
    let ring = Stroke::new(2.0, theme::ACCENT.gamma_multiply(lit));
    ui.painter().circle_stroke(rect.center(), rect.width() / 2.0 + 1.0, ring);
    response.on_hover_cursor(CursorIcon::PointingHand).on_hover_text(&account.name)
}

/// Isi menu akun sebelum masuk.
fn explanation(ui: &mut Ui, cx: &mut Cx<'_>, state: &AccountState) {
    let Some(message) = message(state) else { return };
    Frame::new().inner_margin(Margin::symmetric(12, 10)).show(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 6.0;
        ui.label(RichText::new(message.title).font(theme::bold(16.0)).color(theme::TEXT));
        ui.label(RichText::new(message.text).font(theme::regular(13.5)).color(theme::MUTED));
        ui.add_space(6.0);
        if widgets::small_pill(ui, None, message.button, message.button, button_look(state)).clicked() {
            cx.actions.push(message.action);
        }
    });
}

fn button_look(state: &AccountState) -> PillLook {
    if matches!(state, AccountState::SigningIn { .. }) { PillLook::Quiet } else { PillLook::Primary }
}

/// Isi menu akun selama masuk.
fn account_menu(ui: &mut Ui, cx: &mut Cx<'_>, account: &Account) {
    ui.spacing_mut().item_spacing.y = 2.0;
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 64.0), Sense::hover());
    let photo = Rect::from_min_size(rect.min + vec2(12.0, 10.0), Vec2::splat(44.0));
    widgets::avatar(ui, cx.images, photo, account.photo.as_deref(), &account.name);
    let texts = Rect::from_min_max(pos2(photo.right() + 14.0, rect.top()), rect.max - vec2(12.0, 0.0));
    names(ui, texts, account);
    ui.add_space(4.0);
    let (line, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.0), Sense::hover());
    ui.painter().rect_filled(line, 0, theme::LINE);
    ui.add_space(4.0);
    if widgets::menu_row(ui, Some(Icon::Settings), "Akun dan pengaturan", None, false).clicked() {
        cx.actions.push(Action::Go(Route::Settings));
    }
    if widgets::menu_row(ui, Some(Icon::Leave), "Keluar", None, false).clicked() {
        cx.actions.push(Action::SignOut);
    }
}

/// Nama akun dan nama pengenalnya, di tengah tinggi `rect`.
fn names(ui: &mut Ui, rect: Rect, account: &Account) {
    let height = if account.handle.is_some() { 40.0 } else { 20.0 };
    let middle = Rect::from_center_size(rect.center(), vec2(rect.width(), height));
    let mut lines = parts::column(ui, middle, Align::Min);
    lines.spacing_mut().item_spacing.y = 1.0;
    lines.add(parts::plain_label(RichText::new(&account.name).font(theme::semibold(15.0)).color(theme::WHITE)));
    if let Some(handle) = &account.handle {
        lines.add(parts::plain_label(RichText::new(handle).font(theme::regular(13.0)).color(theme::MUTED)));
    }
}

/// Foto dan nama akun di atas halaman Koleksi.
pub fn header(ui: &mut Ui, cx: &mut Cx<'_>, account: &Account) {
    const PHOTO: f32 = 76.0;
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), PHOTO), Sense::hover());
    let photo = Rect::from_min_size(rect.min + vec2(parts::INSET, 0.0), Vec2::splat(PHOTO));
    let color = account.photo.as_deref().and_then(|url| cx.images.color(url)).unwrap_or(theme::PINK);
    paint::glow(ui.painter(), photo, PHOTO / 2.0, color.gamma_multiply(0.35), 28);
    widgets::avatar(ui, cx.images, photo, account.photo.as_deref(), &account.name);
    let height = if account.handle.is_some() { 58.0 } else { 36.0 };
    let left = photo.right() + 20.0;
    let middle = Rect::from_center_size(rect.center(), vec2(rect.width(), height));
    let mut lines = parts::column(ui, Rect::from_min_max(pos2(left, middle.top()), middle.max), Align::Min);
    lines.spacing_mut().item_spacing.y = 2.0;
    lines.add(parts::plain_label(RichText::new(&account.name).font(theme::bold(28.0)).color(theme::TEXT)));
    if let Some(handle) = &account.handle {
        lines.add(parts::plain_label(RichText::new(handle).font(theme::regular(14.0)).color(theme::MUTED)));
    }
}

/// Akun di Pengaturan: siapa yang masuk atau cara masuknya, dan tombolnya.
pub fn settings_card(ui: &mut Ui, cx: &mut Cx<'_>, state: &AccountState) {
    const PHOTO: f32 = 52.0;
    let card = Frame::new().fill(Color32::from_white_alpha(8)).corner_radius(14);
    card.inner_margin(Margin::symmetric(20, 16)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.spacing_mut().item_spacing.y = 6.0;
        if let AccountState::SignedIn(personal) = state {
            let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), PHOTO), Sense::hover());
            let photo = Rect::from_min_size(rect.min, Vec2::splat(PHOTO));
            let account = &personal.account;
            widgets::avatar(ui, cx.images, photo, account.photo.as_deref(), &account.name);
            let layout = Layout::right_to_left(Align::Center);
            let mut end = ui.new_child(UiBuilder::new().max_rect(rect).layout(layout));
            let leave = widgets::small_pill(&mut end, None, "Keluar", "Keluar dari akun Google", PillLook::Quiet);
            if leave.clicked() {
                cx.actions.push(Action::SignOut);
            }
            let right = leave.rect.left() - 16.0;
            names(ui, Rect::from_min_max(pos2(photo.right() + 16.0, rect.top()), pos2(right, rect.bottom())), account);
            ui.add_space(6.0);
            for text in [
                "Beranda, Langganan, Koleksi, dan tombol suka memakai akun ini. Pencarian dan pemutaran video tetap tanpa akun, jadi tidak tercatat di riwayat akunnya.",
                "Daftar yang dibuat sebelum masuk tetap ada di komputer ini, dan tampil lagi setelah keluar.",
            ] {
                ui.label(RichText::new(text).font(theme::regular(13.0)).color(theme::MUTED));
            }
            return;
        }
        let Some(message) = message(state) else { return };
        ui.label(RichText::new(message.title).font(theme::semibold(15.0)).color(theme::WHITE));
        ui.label(RichText::new(message.text).font(theme::regular(13.0)).color(theme::MUTED));
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            let icon = matches!(state, AccountState::SigningIn { .. }).then_some(Icon::Loading);
            if widgets::small_pill(ui, icon, message.button, message.button, button_look(state)).clicked() {
                cx.actions.push(message.action);
            }
        });
    });
}

#[cfg(test)]
mod tests {
    use bftx_video_core::model::{Broadcast, Owner};

    use super::*;

    fn video(id: &str) -> Video {
        Video { id: id.to_owned(), title: id.to_owned(), seconds: Some(60), ..Video::default() }
    }

    fn feed(ids: &[&str], more: Option<&str>) -> Feed {
        let items = ids.iter().map(|id| Item::Video(Video { short: id.starts_with('s'), ..video(id) }));
        Feed { items: items.collect(), more: more.map(str::to_owned) }
    }

    fn ids(videos: &[Video]) -> String {
        videos.iter().map(|video| video.id.as_str()).collect::<Vec<_>>().join(" ")
    }

    #[test]
    fn streams_end_when_nothing_new_comes() {
        let mut stream = Stream::from(feed(&["a", "s1", "b", "a"], Some("1")));
        assert_eq!((ids(&stream.videos), ids(&stream.shorts)), ("a b".to_owned(), "s1".to_owned()));
        assert_eq!(stream.more.as_deref(), Some("1"));
        stream.loading_more = true;
        stream.extend(feed(&["b", "c", "s1", "s2"], Some("2")));
        assert_eq!((ids(&stream.videos), ids(&stream.shorts)), ("a b c".to_owned(), "s1 s2".to_owned()));
        assert_eq!((stream.more.as_deref(), stream.loading_more), (Some("2"), false));
        stream.extend(feed(&["a", "s3"], Some("3")));
        assert_eq!(stream.more, None, "potongan tanpa video baru menutup deretannya");
        // Lanjutan yang gagal diminta datang sebagai potongan kosong.
        assert_eq!(Stream::from(Feed::default()), Stream::default());
    }

    #[test]
    fn home_waits_for_the_recommendations_then_settles() {
        let mut personal = Personal::known(Account::default(), Lists { latest: vec![video("l")], ..Lists::default() });
        assert_eq!(ids(&personal.latest.videos), "l", "yang tersimpan langsung tampil");
        assert!(personal.has_home() && personal.is_waiting(Section::Home));
        let failed = Load::Failed { offline: true, detail: "putus".to_owned() };
        personal.progress.insert(Section::Home, failed);
        assert!(!personal.has_home(), "beranda umum dipakai sebagai gantinya");
        assert_eq!(personal.failure(Section::Home), Some((true, "putus")));

        personal.progress.insert(Section::Home, Load::Ready(()));
        let mut live = video("langsung");
        live.broadcast = Broadcast::Live;
        let mut items = feed(&["a", "s1", "b", "c"], None);
        items.items.insert(0, Item::Video(live));
        personal.put(Section::Home, Portion::Feed(items), 0);
        assert!(personal.has_home());
        assert_eq!(ids(&personal.top(2)), "a b", "siaran langsung tidak tampil besar");
        // Isi yang salah alamat dilewati.
        personal.put(Section::Home, Portion::Videos(vec![video("x")]), 0);
        assert_eq!(ids(&personal.home.videos), "langsung a b c");
    }

    #[test]
    fn marks_belong_to_the_list_they_name() {
        let (video, channel) = (video("a"), Channel { id: "UCa".to_owned(), ..Channel::default() });
        let playlist = Playlist { id: "PLa".to_owned(), ..Playlist::default() };
        let marks = [Mark::Later(video.clone()), Mark::Liked(video), Mark::Following(channel), Mark::Saved(playlist)];
        let keys: HashSet<String> = marks.iter().map(Mark::key).collect();
        assert_eq!(keys.len(), 4, "video yang sama di dua daftar berbeda tombol");
        let mut lists = Lists::default();
        for mark in &marks {
            assert!(!mark.is_on(&lists));
            mark.set(&mut lists, true);
            assert!(mark.is_on(&lists));
        }
        assert_eq!((lists.later.len(), lists.liked.len(), lists.channels.len(), lists.playlists.len()), (1, 1, 1, 1));
    }

    #[test]
    fn a_pressed_button_outlives_older_answers() {
        let (first, second) = (Mark::Later(video("a")), Mark::Later(video("b")));
        let mut pressed = Pressed::default();
        assert!(pressed.press(&first, true), "langsung dikirim");
        assert!(!pressed.press(&first, false), "yang kedua menunggu jawaban yang pertama");
        assert_eq!(pressed.chosen(&first), Some(false));
        assert_eq!(pressed.answered(&first), Some(false), "yang terakhir dipilih");
        assert_eq!((pressed.answered(&first), pressed.chosen(&first)), (None, None));

        // Daftar yang diminta sebelum tombolnya dicatat datang belakangan.
        pressed.settle(first.clone(), true);
        assert!(pressed.press(&second, true));
        let mut personal = Personal::default();
        personal.put(Section::Later, Portion::Videos(vec![video("c")]), 0);
        pressed.apply(&mut personal);
        assert!(first.is_on(&personal.lists) && second.is_on(&personal.lists));
        pressed.press(&first, false);
        pressed.apply(&mut personal);
        assert!(!first.is_on(&personal.lists), "yang belum dijawab lebih baru daripada yang sudah");
        pressed.clear();
        pressed.settle(second.clone(), true);
        pressed.caught_up();
        assert_eq!(pressed.chosen(&second), None);
    }

    #[test]
    fn own_playlists_are_recognised_by_name() {
        let account = Account { name: "Sari Contoh".to_owned(), ..Account::default() };
        let personal = Personal { account, ..Personal::default() };
        let by =
            |name: &str| Playlist { owner: Owner { name: name.to_owned(), ..Owner::default() }, ..Playlist::default() };
        assert!(personal.owns(&by("Sari Contoh")));
        assert!(!personal.owns(&by("Senja Kala")) && !personal.owns(&by("")));
    }
}
