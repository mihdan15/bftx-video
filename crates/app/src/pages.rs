//! Isi tiap halaman: beranda, topik, hasil cari, kanal, playlist, Langganan,
//! Koleksi, dan Pengaturan. Halaman tonton ada di `watch`.

use std::time::Duration;

use bftx_video_core::language;
use bftx_video_core::model::{
    Channel, ChannelPage, ChannelTab, Feed, Filter, Item, LATER, LIKED, More, Playlist, Shelf, Topic, Video,
};
use bftx_video_core::{time, update};
use eframe::egui::{
    Align, Color32, CursorIcon, Frame, Id, Layout, Margin, Rect, RichText, Role, ScrollArea, Sense, Stroke, StrokeKind,
    Ui, UiBuilder, Vec2, WidgetInfo, pos2, vec2,
};

use crate::account::{self, AccountState, Personal, Section};
use crate::captions::{self, CaptionLook};
use crate::gerak;
use crate::paint::{self, Side};
use crate::parts::{self, Credit, Cx, INSET, LineLook};
use crate::view::{Action, Content, Load, Route, Search, TabView, UpdateState, ViewState, topic_icon};
use crate::widgets::{self, Icon, PillLook};
use crate::{shorts, theme, watch};

/// Jarak isi halaman dari tepi kiri dan kanan lembar isi.
const PAD: f32 = 22.0;
/// Jarak antarrak.
const SHELF_GAP: f32 = 26.0;
/// Lanjutan daftar diminta saat sisanya tinggal setinggi ini.
const AHEAD: f32 = 1200.0;
/// Video di satu rak beranda.
const SHELF_ITEMS: usize = 16;
/// Video dan playlist per bagian di Koleksi sebelum diminta tampil semua.
const LIBRARY_ITEMS: usize = 12;

/// Menggambar halaman yang sedang dibuka.
pub fn show(ui: &mut Ui, state: &mut ViewState, cx: &mut Cx<'_>, content: &Content<'_>) {
    match content.route {
        Route::Home => home(ui, state, cx, content),
        Route::Topic(topic) => topic_page(ui, cx, *topic, content.topics.get(topic)),
        Route::Search => search(ui, cx, content.search),
        Route::Subscriptions => subscriptions(ui, cx, content),
        Route::Library => library(ui, state, cx, content),
        Route::Settings => settings(ui, cx, content),
        Route::Channel(id) => channel(ui, cx, id, content),
        Route::Playlist(id) => playlist(ui, cx, id, content),
        Route::Shorts(number) => shorts::page(ui, *number, state, cx, content),
        Route::Watch(_) => watch::page(ui, state, cx, content),
    }
}

/// Isi halaman yang bisa digulung. Tiap halaman punya posisi gulungnya
/// sendiri, jadi kembali ke halaman sebelumnya kembali ke tempat yang sama.
/// Benar kalau gulungannya sudah dekat dengan ujung.
pub fn scrolled(ui: &mut Ui, salt: (&str, &str), add_contents: impl FnOnce(&mut Ui)) -> bool {
    let output = ScrollArea::vertical().id_salt(salt).auto_shrink([false, false]).show(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        add_contents(ui);
    });
    output.content_size.y - output.inner_rect.height() - output.state.clamped_offset().y < AHEAD
}

/// Isi yang berjarak dari tepi lembar isi.
fn padded(ui: &mut Ui, top: i8, add_contents: impl FnOnce(&mut Ui)) {
    let margin = Margin { left: PAD as i8, right: PAD as i8, top, bottom: 34 };
    Frame::new().inner_margin(margin).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.spacing_mut().item_spacing.y = 8.0;
        add_contents(ui);
    });
}

/// Jarak di atas tiap rak kecuali yang pertama.
#[derive(Default)]
struct Gap(bool);

impl Gap {
    fn before(&mut self, ui: &mut Ui) {
        if self.0 {
            ui.add_space(SHELF_GAP);
        }
        self.0 = true;
    }
}

/// Video yang ditinggalkan di tengah jalan, tanpa yang sedang diputar karena
/// sudah terlihat di pojok.
fn unfinished<'a>(cx: &Cx<'a>) -> Vec<&'a Video> {
    let videos = cx.library.unfinished().map(|watched| &watched.video);
    videos.filter(|video| cx.watching != Some(video.id.as_str())).take(SHELF_ITEMS).collect()
}

fn unfinished_strip(ui: &mut Ui, cx: &mut Cx<'_>, videos: &[&Video]) {
    let route = Some(Route::Library);
    parts::video_strip(ui, cx, "lanjutkan", "Lanjutkan menonton", route, videos, Credit::Channel);
}

fn latest_strip(ui: &mut Ui, cx: &mut Cx<'_>, videos: &[&Video]) {
    let route = Some(Route::Subscriptions);
    parts::video_strip(ui, cx, "langganan", "Terbaru dari langganan", route, videos, Credit::Channel);
}

/// Beranda dari rekomendasi akun: video besar, lalu kisi rekomendasi yang
/// diselingi rak lain dan berlanjut sampai habis.
fn account_home(ui: &mut Ui, state: &mut ViewState, cx: &mut Cx<'_>, content: &Content<'_>, personal: &Personal) {
    let (big, stream) = (&content.home.hero, &personal.home);
    let waiting = stream.videos.is_empty();
    let near_end = scrolled(ui, ("beranda-akun", ""), |ui| {
        let top = if !big.is_empty() {
            hero(ui, &mut state.hero, cx, big);
            16
        } else if waiting {
            hero_waiting(ui);
            16
        } else {
            18
        };
        padded(ui, top, |ui| {
            let mut gap = Gap::default();
            let unfinished = unfinished(cx);
            if !unfinished.is_empty() {
                gap.before(ui);
                unfinished_strip(ui, cx, &unfinished);
            }
            gap.before(ui);
            if waiting {
                return grid_waiting(ui);
            }
            parts::header(ui, "Rekomendasi", None, None, INSET);
            let videos: Vec<&Video> =
                stream.videos.iter().filter(|video| !big.iter().any(|shown| shown.id == video.id)).collect();
            let latest: Vec<&Video> = cx.lists.latest.iter().take(SHELF_ITEMS).collect();
            let shorts: Vec<&Video> = stream.shorts.iter().take(24).collect();
            broken_grid(ui, cx, &videos, "Rekomendasi lainnya", |ui, cx| {
                if !latest.is_empty() {
                    gap.before(ui);
                    latest_strip(ui, cx, &latest);
                }
                if shorts.len() >= 4 {
                    gap.before(ui);
                    parts::shorts_strip(ui, cx, "shorts", "Shorts", &shorts);
                }
                !latest.is_empty() || shorts.len() >= 4
            });
            if stream.loading_more {
                parts::loading_more(ui);
            }
        });
    });
    if near_end && stream.more.is_some() && !stream.loading_more {
        cx.actions.push(Action::More);
    }
}

/// Kisi video yang setelah dua baris pertamanya diselingi `between`. Sisanya
/// berjudul `rest` kalau `between` menggambar sesuatu, yaitu kalau hasilnya
/// benar.
fn broken_grid(
    ui: &mut Ui,
    cx: &mut Cx<'_>,
    videos: &[&Video],
    rest: &str,
    between: impl FnOnce(&mut Ui, &mut Cx<'_>) -> bool,
) {
    let (columns, _) = parts::spread(ui.available_width(), parts::VIDEO_SMALLEST, parts::VIDEO_GAP);
    let (first, others) = videos.split_at(videos.len().min(columns * 2));
    ui.push_id("kisi-awal", |ui| parts::grid(ui, cx, first.iter().copied(), Credit::Channel));
    let broken = between(ui, cx);
    if others.is_empty() {
        return;
    }
    if broken {
        ui.add_space(SHELF_GAP);
        parts::header(ui, rest, None, None, INSET);
    }
    ui.push_id("kisi-sisa", |ui| parts::grid(ui, cx, others.iter().copied(), Credit::Channel));
}

fn home(ui: &mut Ui, state: &mut ViewState, cx: &mut Cx<'_>, content: &Content<'_>) {
    if let Some(personal) = content.account.personal().filter(|personal| personal.has_home()) {
        return account_home(ui, state, cx, content, personal);
    }
    let topic = |topic: Topic| content.topics.get(&topic);
    let shelves = |wanted: Topic| topic(wanted).and_then(Load::ready).map_or(&[][..], Vec::as_slice);
    let loading = |wanted: Topic| topic(wanted).is_none_or(Load::is_loading);
    let waiting = Topic::ALL.into_iter().any(loading);
    let unfinished = unfinished(cx);
    let latest: Vec<&Video> = cx.lists.latest.iter().take(SHELF_ITEMS).collect();
    let suggested = unseen(content.home.suggested.iter().collect(), &content.home.hero);

    let bare = unfinished.is_empty() && latest.is_empty() && suggested.len() < 3;
    if !waiting && content.home.hero.is_empty() && bare {
        let (offline, detail) = Topic::ALL
            .into_iter()
            .find_map(|wanted| match topic(wanted) {
                Some(Load::Failed { offline, detail }) => Some((*offline, detail.as_str())),
                _ => None,
            })
            .unwrap_or((false, ""));
        return parts::failure(ui, cx, "Beranda tidak bisa dimuat.", offline, detail);
    }

    scrolled(ui, ("beranda", ""), |ui| {
        let top = if !content.home.hero.is_empty() {
            hero(ui, &mut state.hero, cx, &content.home.hero);
            16
        } else if waiting {
            hero_waiting(ui);
            16
        } else {
            18
        };
        padded(ui, top, |ui| {
            let mut gap = Gap::default();
            if !unfinished.is_empty() {
                gap.before(ui);
                unfinished_strip(ui, cx, &unfinished);
            }
            if !latest.is_empty() {
                gap.before(ui);
                latest_strip(ui, cx, &latest);
            }
            if suggested.len() >= 3 {
                gap.before(ui);
                let title = "Mirip dengan yang baru ditonton";
                parts::video_strip(ui, cx, "saran", title, None, &suggested, Credit::Channel);
            }

            let clips = unseen(videos_in(shelves(Topic::Music)), &content.home.hero);
            if clips.len() >= 3 {
                gap.before(ui);
                let route = Some(Route::Topic(Topic::Music));
                parts::video_strip(ui, cx, "klip", "Video klip terbaru", route, &clips, Credit::Channel);
            } else if loading(Topic::Music) {
                gap.before(ui);
                strip_waiting(ui);
            }

            let games = trending_in(shelves(Topic::Gaming));
            if games.len() >= 3 {
                gap.before(ui);
                let route = Some(Route::Topic(Topic::Gaming));
                parts::ranked_strip(ui, cx, "game", "Video game yang ramai ditonton", route, &games);
            } else if loading(Topic::Gaming) {
                gap.before(ui);
                strip_waiting(ui);
            }

            let news: Vec<&Video> = content.home.news.iter().collect();
            if news.len() >= 3 {
                gap.before(ui);
                parts::featured(ui, cx, "Berita", Some(Route::Topic(Topic::News)), &news);
            } else if loading(Topic::News) {
                gap.before(ui);
                strip_waiting(ui);
            }

            let shorts = shorts_in(shelves(Topic::Gaming));
            if shorts.len() >= 4 {
                gap.before(ui);
                parts::shorts_strip(ui, cx, "shorts", "Shorts", &shorts);
            }

            let live = videos_in(shelves(Topic::Live));
            if live.len() >= 3 {
                gap.before(ui);
                let route = Some(Route::Topic(Topic::Live));
                parts::video_strip(ui, cx, "live", "Sedang live", route, &live, Credit::Channel);
            } else if loading(Topic::Live) {
                gap.before(ui);
                strip_waiting(ui);
            }

            let sports = unseen(videos_in(shelves(Topic::Sports)), &content.home.hero);
            if sports.len() >= 3 {
                gap.before(ui);
                let route = Some(Route::Topic(Topic::Sports));
                parts::video_strip(ui, cx, "olahraga", "Olahraga", route, &sports, Credit::Channel);
            } else if loading(Topic::Sports) {
                gap.before(ui);
                strip_waiting(ui);
            }

            let playlists = playlists_in(shelves(Topic::Music));
            if playlists.len() >= 3 {
                gap.before(ui);
                let route = Some(Route::Topic(Topic::Music));
                parts::playlist_strip(ui, cx, "playlist", "Playlist musik", route, &playlists);
            }
        });
    });
}

fn plain_videos(shelf: &Shelf) -> impl Iterator<Item = &Video> {
    shelf.items.iter().filter_map(Item::as_video).filter(|video| !video.short)
}

/// Rak video pertama yang isinya cukup banyak.
fn videos_in(shelves: &[Shelf]) -> Vec<&Video> {
    let shelf = shelves.iter().find(|shelf| plain_videos(shelf).count() >= 3);
    shelf.map(|shelf| plain_videos(shelf).take(SHELF_ITEMS).collect()).unwrap_or_default()
}

/// Isi rak tanpa video yang sudah tampil besar di atas beranda, selama sisanya
/// masih cukup banyak.
fn unseen<'a>(videos: Vec<&'a Video>, hero: &[Video]) -> Vec<&'a Video> {
    let rest: Vec<&Video> =
        videos.iter().copied().filter(|video| !hero.iter().any(|shown| shown.id == video.id)).collect();
    if rest.len() >= 4 { rest } else { videos }
}

/// Rak yang disebut YouTube sedang ramai, atau rak video pertama.
fn trending_in(shelves: &[Shelf]) -> Vec<&Video> {
    let trending = shelves
        .iter()
        .find(|shelf| shelf.title.to_lowercase().contains("trending") && plain_videos(shelf).count() >= 3);
    match trending {
        Some(shelf) => plain_videos(shelf).take(SHELF_ITEMS).collect(),
        None => videos_in(shelves),
    }
}

fn shorts_in(shelves: &[Shelf]) -> Vec<&Video> {
    let shorts = shelves.iter().flat_map(|shelf| &shelf.items).filter_map(Item::as_video).filter(|video| video.short);
    let mut seen = std::collections::HashSet::new();
    shorts.filter(|video| seen.insert(video.id.as_str())).take(24).collect()
}

fn playlists_in(shelves: &[Shelf]) -> Vec<&Playlist> {
    let playlists = |shelf: &'_ Shelf| shelf.items.iter().filter(|item| matches!(item, Item::Playlist(_))).count();
    let Some(shelf) = shelves.iter().find(|shelf| playlists(shelf) >= 3) else { return Vec::new() };
    let found = shelf.items.iter().filter_map(|item| match item {
        Item::Playlist(playlist) => Some(playlist),
        _ => None,
    });
    found.take(SHELF_ITEMS).collect()
}

/// Tiap video di atas beranda tampil selama ini sebelum berganti, dalam detik.
const HERO_TURN: f64 = 9.0;
/// Lama pergantiannya, dalam detik.
const HERO_FADE: f64 = 0.5;

/// Keadaan video besar di atas beranda yang bertahan antar bingkai.
#[derive(Default)]
pub struct Hero {
    /// Yang sedang tampil.
    index: usize,
    /// Yang sebelumnya, selama masih memudar keluar.
    previous: Option<usize>,
    /// Kapan yang sekarang mulai tampil. Kosong sebelum pertama kali digambar.
    since: Option<f64>,
}

impl Hero {
    fn show(&mut self, index: usize, now: f64) {
        if index != self.index {
            self.previous = Some(self.index);
            self.index = index;
        }
        self.since = Some(now);
    }
}

/// Ruang untuk video besar di atas halaman, dari tepi ke tepi.
fn hero_space(ui: &mut Ui) -> Rect {
    let width = ui.available_width();
    let height = (width * 0.43).clamp(290.0, 470.0).min((ui.clip_rect().height() * 0.64).max(260.0));
    ui.allocate_exact_size(vec2(width, height), Sense::hover()).0
}

/// Video besar di atas beranda, memenuhi lebar halaman. Berganti sendiri tiap
/// beberapa detik, kecuali sedang ditunjuk, dan bisa dipilih lewat gambar kecil
/// di sisi kanannya.
fn hero(ui: &mut Ui, hero: &mut Hero, cx: &mut Cx<'_>, videos: &[Video]) {
    let rect = hero_space(ui);
    if !ui.is_rect_visible(rect) {
        return;
    }
    let now = ui.input(|input| input.time);
    if hero.index >= videos.len() {
        *hero = Hero::default();
    }
    let since = *hero.since.get_or_insert(now);
    let elapsed = now - since;
    if videos.len() > 1 {
        if ui.rect_contains_pointer(rect) {
            // Setelah tidak ditunjuk lagi, masih tampil paling tidak tiga
            // detik.
            if elapsed > HERO_TURN - 3.0 {
                hero.since = Some(now - (HERO_TURN - 3.0));
            }
        } else if elapsed >= HERO_TURN {
            hero.show((hero.index + 1) % videos.len(), now);
        } else {
            ui.ctx().request_repaint_after(Duration::from_secs_f64(HERO_TURN - elapsed));
        }
    }
    let shown = gerak::linear(ui.ctx(), hero.since.unwrap_or(now), HERO_FADE);
    if shown >= 1.0 {
        hero.previous = None;
    }

    let opacity = match hero.previous.and_then(|index| videos.get(index)) {
        Some(previous) => {
            hero_art(ui, cx, rect, previous, 1.0);
            shown
        }
        None => 1.0,
    };
    let video = &videos[hero.index];
    let (picture, url) = hero_art(ui, cx, rect, video, opacity);

    // Mengeklik gambarnya sama dengan menekan Tonton.
    let art = ui.interact(rect, Id::unique("video-besar"), Sense::click());
    let mut watch = art.on_hover_cursor(CursorIcon::PointingHand).clicked();

    // Gambar kecil di kanan untuk memilih.
    let mut right = rect.right() - 30.0;
    if videos.len() > 1 {
        let gap = 8.0;
        let count = videos.len() as f32;
        let height = ((rect.height() - 52.0 - (count - 1.0) * gap) / count).clamp(30.0, 62.0);
        let size = vec2(height * 16.0 / 9.0, height);
        let left = rect.right() - 24.0 - size.x;
        let mut top = rect.center().y - (count * size.y + (count - 1.0) * gap) / 2.0;
        for (index, video) in videos.iter().enumerate() {
            let area = Rect::from_min_size(pos2(left, top), size);
            top += size.y + gap;
            let response = ui.interact(area, Id::unique(("video-besar-pilih", index)), Sense::click());
            response.widget_info(|| WidgetInfo::labeled(Role::Button, true, format!("Tampilkan {}", video.title)));
            let url = widgets::thumbnail(ui, video, size.x);
            paint::glow(ui.painter(), area, 8, Color32::from_black_alpha(120), 14);
            widgets::picture(ui, cx.images, area, Some(&url), 8.0);
            let active = index == hero.index;
            let lit = response.hovered() || response.has_focus();
            if !active && !lit {
                ui.painter().rect_filled(area, 8, theme::PANEL.gamma_multiply(0.45));
            }
            if active || lit {
                let color = if active { theme::PINK } else { theme::WHITE.gamma_multiply(0.7) };
                ui.painter().rect_stroke(area, 8, Stroke::new(2.0, color), StrokeKind::Outside);
            }
            if response.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                hero.show(index, now);
            }
        }
        right = left - 26.0;
    }

    // Judul, kanal, dan tombolnya di kiri bawah.
    let left = rect.left() + PAD + INSET;
    let texts = Rect::from_min_max(
        pos2(left, rect.top() + 20.0),
        pos2((left + rect.width() * 0.56).min(right), rect.bottom() - 22.0),
    );
    let mut lines = ui.new_child(UiBuilder::new().max_rect(texts).layout(Layout::bottom_up(Align::Min)));
    lines.multiply_opacity(shown.max(0.35));
    lines.spacing_mut().item_spacing = vec2(12.0, 6.0);
    // ID tombolnya mengikuti videonya, supaya yang sudah disimpan tidak tampak
    // baru dinyalakan tiap kali gilirannya datang.
    lines.push_id(&video.id, |ui| {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 12.0;
            let name = format!("Tonton {}", video.title);
            watch |= widgets::pill_button(ui, Some(Icon::Play), "Tonton", &name, PillLook::Primary).clicked();
            let later = cx.lists.is_later(&video.id);
            let (icon, look) = if later { (Icon::Check, PillLook::On) } else { (Icon::Clock, PillLook::Outline) };
            if widgets::pill_button(ui, Some(icon), "Tonton nanti", "Tonton nanti", look).clicked() {
                cx.actions.push(Action::ToggleLater(video.clone()));
            }
        });
    });
    lines.add_space(12.0);
    let mut facts = video.facts();
    if !video.owner.name.is_empty() {
        facts = if facts.is_empty() { video.owner.name.clone() } else { format!("{} · {facts}", video.owner.name) };
    }
    let soft = theme::WHITE.gamma_multiply(0.8);
    lines.add(parts::plain_label(RichText::new(facts).font(theme::regular(14.5)).color(soft)));
    let size = if rect.width() > 1000.0 { 36.0 } else { 31.0 };
    lines.add(parts::clamped_label(&video.title, theme::bold(size), theme::WHITE, 2));
    if watch {
        cx.open(video, picture, 0.0, url);
    }
}

/// Gambar satu video di atas beranda: di sisi kanan, memudar ke warna lembar
/// isi di kiri dan bawahnya supaya tulisannya terbaca. Mengembalikan bidang dan
/// alamat gambarnya.
fn hero_art(ui: &mut Ui, cx: &mut Cx<'_>, rect: Rect, video: &Video, opacity: f32) -> (Rect, String) {
    let mut layer = ui.new_child(UiBuilder::new().max_rect(rect));
    layer.multiply_opacity(opacity);
    layer.painter().rect_filled(rect, 0, theme::PANEL);
    let width = (rect.height() * 16.0 / 9.0 * 1.12).max(rect.width() * 0.72).min(rect.width());
    let picture = Rect::from_min_max(pos2(rect.right() - width, rect.top()), rect.max);
    let url = widgets::thumbnail(&layer, video, width);
    widgets::picture(&layer, cx.images, picture, Some(&url), 0.0);
    let painter = layer.painter();
    let side = Rect::from_min_max(picture.min, pos2(picture.left() + picture.width() * 0.7, picture.bottom()));
    paint::fade(painter, side, 0, theme::PANEL, Side::Left);
    let lower = Rect::from_min_max(pos2(picture.left(), picture.top() + picture.height() * 0.42), picture.max);
    paint::fade(painter, lower, 0, theme::PANEL, Side::Bottom);
    // Sela setipis rambut antara gambar dan bidang di kirinya ditutup.
    let seam = Rect::from_min_max(pos2(picture.left() - 1.0, rect.top()), pos2(picture.left() + 1.0, rect.bottom()));
    painter.rect_filled(seam, 0, theme::PANEL);
    (picture, url)
}

/// Bidang kosong selama video besarnya belum ada.
fn hero_waiting(ui: &mut Ui) {
    let rect = hero_space(ui);
    let painter = ui.painter();
    let left = rect.left() + PAD + INSET;
    for (width, height, up) in [(360.0, 26.0, 150.0), (220.0, 14.0, 104.0), (128.0, 42.0, 64.0)] {
        let block = Rect::from_min_size(pos2(left, rect.bottom() - up), vec2(width, height));
        painter.rect_filled(block, height / 2.4, theme::SURFACE);
    }
}

/// Bentuk sebuah rak selama isinya belum ada.
fn strip_waiting(ui: &mut Ui) {
    let (title, _) = ui.allocate_exact_size(vec2(ui.available_width(), 40.0), Sense::hover());
    let block = Rect::from_min_size(title.left_center() + vec2(INSET, -9.0), vec2(200.0, 18.0));
    ui.painter().rect_filled(block, 7, theme::SURFACE);
    row_waiting(ui);
}

fn card_waiting(ui: &mut Ui, width: f32) {
    let picture = vec2(width - 2.0 * INSET, (width - 2.0 * INSET) * 9.0 / 16.0);
    let (rect, _) = ui.allocate_exact_size(vec2(width, picture.y + INSET + 76.0), Sense::hover());
    let painter = ui.painter();
    let picture = Rect::from_min_size(rect.min + Vec2::splat(INSET), picture);
    painter.rect_filled(picture, widgets::PICTURE_RADIUS, theme::SURFACE);
    let photo = picture.left_bottom() + vec2(17.0, 29.0);
    painter.circle_filled(photo, 17.0, theme::SURFACE);
    for (row, share) in [0.72, 0.44].into_iter().enumerate() {
        let left = picture.left() + 45.0;
        let at = pos2(left, picture.bottom() + 16.0 + 20.0 * row as f32);
        painter.rect_filled(Rect::from_min_size(at, vec2((picture.right() - left) * share, 12.0)), 5, theme::SURFACE);
    }
}

fn grid_waiting(ui: &mut Ui) {
    row_waiting(ui);
    row_waiting(ui);
}

fn row_waiting(ui: &mut Ui) {
    let (fits, width) = parts::spread(ui.available_width(), parts::VIDEO_SMALLEST, parts::VIDEO_GAP);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = parts::VIDEO_GAP;
        for _ in 0..fits {
            card_waiting(ui, width);
        }
    });
}

/// Bentuk deretan kanal selama isinya belum ada.
fn channels_waiting(ui: &mut Ui) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 198.0), Sense::hover());
    let title = Rect::from_min_size(rect.min + vec2(INSET, 11.0), vec2(180.0, 18.0));
    ui.painter().rect_filled(title, 7, theme::SURFACE);
    let (fits, width) = parts::spread(rect.width(), 124.0, 2.0);
    for place in 0..fits {
        let center = pos2(rect.left() + (width + 2.0) * place as f32 + width / 2.0, rect.top() + 102.0);
        ui.painter().circle_filled(center, 44.0, theme::SURFACE);
        let name = Rect::from_center_size(center + vec2(0.0, 60.0), vec2(72.0, 12.0));
        ui.painter().rect_filled(name, 5, theme::SURFACE);
    }
}

fn lines_waiting(ui: &mut Ui) {
    for _ in 0..4 {
        let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 184.0), Sense::hover());
        let painter = ui.painter();
        let picture = Rect::from_min_size(rect.min + Vec2::splat(INSET), vec2(292.0, 164.0));
        painter.rect_filled(picture, 14, theme::SURFACE);
        for (row, width) in [360.0, 170.0, 130.0].into_iter().enumerate() {
            let at = picture.right_top() + vec2(18.0, 8.0 + 28.0 * row as f32);
            painter.rect_filled(Rect::from_min_size(at, vec2(width, 14.0)), 6, theme::SURFACE);
        }
    }
}

/// Halaman topik: judul di atas deretan gambarnya, lalu rak-raknya.
fn topic_page(ui: &mut Ui, cx: &mut Cx<'_>, topic: Topic, shelves: Option<&Load<Vec<Shelf>>>) {
    let ready = shelves.is_some_and(|shelves| !shelves.is_loading());
    let shown = gerak::arrival(ui.ctx(), Id::unique("isi-topik"), (topic, ready));
    let shelves = match shelves {
        Some(Load::Ready(shelves)) if shelves.is_empty() => {
            return parts::failure(ui, cx, "YouTube tidak mengirim isi topik ini.", false, "");
        }
        Some(Load::Ready(shelves)) => shelves.as_slice(),
        Some(Load::Failed { offline, detail }) => {
            return parts::failure(ui, cx, "Topik ini tidak bisa dimuat.", *offline, detail);
        }
        Some(Load::Loading) | None => {
            scrolled(ui, ("topik-dimuat", topic.name()), |ui| {
                topic_header(ui, cx, topic, &[]);
                padded(ui, 8, |ui| {
                    strip_waiting(ui);
                    ui.add_space(SHELF_GAP);
                    strip_waiting(ui);
                });
            });
            return;
        }
    };
    scrolled(ui, ("topik", topic.name()), |ui| {
        let mut seen = std::collections::HashSet::new();
        let pictures: Vec<&Video> =
            shelves.iter().flat_map(plain_videos).filter(|video| seen.insert(video.id.as_str())).take(4).collect();
        topic_header(ui, cx, topic, &pictures);
        padded(ui, 8, |ui| {
            ui.multiply_opacity(shown);
            let mut gap = Gap::default();
            for (index, shelf) in shelves.iter().enumerate() {
                if shelf.items.is_empty() {
                    continue;
                }
                gap.before(ui);
                // Setiap rak keempat memakai satu kartu besar, supaya halaman
                // yang panjang tidak seragam.
                let big = index % 4 == 0 && topic != Topic::Live;
                shelf_of(ui, cx, (topic.name(), index), shelf, big, Credit::Channel);
            }
        });
    });
}

/// Judul topik di atas deretan gambar videonya.
fn topic_header(ui: &mut Ui, cx: &mut Cx<'_>, topic: Topic, pictures: &[&Video]) {
    const HEIGHT: f32 = 158.0;
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), HEIGHT), Sense::hover());
    if !ui.is_rect_visible(rect) {
        return;
    }
    let tile = vec2(HEIGHT * 16.0 / 9.0, HEIGHT);
    let shown = pictures.len().min(((rect.width() * 0.8) / tile.x).ceil().max(1.0) as usize);
    let mut left = rect.right();
    for video in pictures.iter().take(shown) {
        left -= tile.x;
        let area = Rect::from_min_size(pos2(left, rect.top()), tile);
        let url = widgets::thumbnail(ui, video, tile.x);
        widgets::picture(ui, cx.images, area, Some(&url), 0.0);
        left -= 2.0;
    }
    let left = left.max(rect.left());
    if shown > 0 {
        let art = Rect::from_min_max(pos2(left, rect.top()), rect.max);
        let painter = ui.painter();
        painter.rect_filled(art, 0, theme::PANEL.gamma_multiply(0.25));
        let side = Rect::from_min_max(pos2(left - 1.0, art.top()), pos2(art.left() + art.width() * 0.8, art.bottom()));
        paint::fade(painter, side, 0, theme::PANEL, Side::Left);
        let lower = Rect::from_min_max(pos2(left, rect.top() + HEIGHT * 0.35), rect.max);
        paint::fade(painter, lower, 0, theme::PANEL, Side::Bottom);
    }
    let icon = Rect::from_min_size(pos2(rect.left() + PAD + INSET, rect.bottom() - 62.0), Vec2::splat(40.0));
    widgets::paint_icon(ui.painter(), icon, topic_icon(topic), theme::PINK);
    let title =
        Rect::from_min_max(pos2(icon.right() + 14.0, icon.top() - 6.0), pos2(rect.right(), icon.bottom() + 6.0));
    parts::text_in(ui, title, Align::Min, RichText::new(topic.name()).font(theme::bold(38.0)).color(theme::TEXT));
}

/// Satu rak dengan bentuk yang cocok untuk isinya.
fn shelf_of(ui: &mut Ui, cx: &mut Cx<'_>, salt: (&str, usize), shelf: &Shelf, big: bool, credit: Credit) {
    let videos: Vec<&Video> = plain_videos(shelf).collect();
    let shorts: Vec<&Video> = shelf.items.iter().filter_map(Item::as_video).filter(|video| video.short).collect();
    let playlists: Vec<&Playlist> = shelf
        .items
        .iter()
        .filter_map(|item| match item {
            Item::Playlist(playlist) => Some(playlist),
            _ => None,
        })
        .collect();
    let channels: Vec<&Channel> = shelf
        .items
        .iter()
        .filter_map(|item| match item {
            Item::Channel(channel) => Some(channel),
            _ => None,
        })
        .collect();
    let most = videos.len().max(shorts.len()).max(playlists.len()).max(channels.len());
    let title = shelf.title.as_str();
    if videos.len() == most {
        if title.to_lowercase().contains("trending") && videos.len() >= 4 {
            parts::ranked_strip(ui, cx, salt, title, None, &videos);
        } else if big && videos.len() >= 4 {
            let shown = parts::featured(ui, cx, title, None, &videos);
            parts::leftover(ui, cx, salt, &videos[shown..], credit);
        } else {
            parts::video_strip(ui, cx, salt, title, None, &videos, credit);
        }
    } else if shorts.len() == most {
        parts::shorts_strip(ui, cx, salt, title, &shorts);
    } else if playlists.len() == most {
        parts::playlist_strip(ui, cx, salt, title, None, &playlists);
    } else {
        parts::channel_strip(ui, cx, salt, title, &channels);
    }
}

fn search(ui: &mut Ui, cx: &mut Cx<'_>, search: Option<&Search>) {
    let Some(search) = search else {
        let text = "Ketik judul video, nama kanal, atau tempel tautan YouTube di kolom cari, lalu tekan Enter.";
        parts::empty(ui, Icon::Search, "Cari video", text, None);
        return;
    };
    let salt = search.id.to_string();
    let near_end = scrolled(ui, ("cari", &salt), |ui| {
        padded(ui, 18, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
                ui.add_space(INSET);
                for filter in Filter::ALL {
                    if widgets::chip(ui, filter.name(), filter == search.filter).clicked() && filter != search.filter {
                        cx.actions.push(Action::SetFilter(filter));
                    }
                }
            });
            ui.add_space(4.0);
            let shown = gerak::arrival(ui.ctx(), Id::unique("hasil-cari"), (search.id, search.page.is_loading()));
            parts::arriving(ui, shown, 10.0, |ui| found(ui, cx, search));
        });
    });
    let more = search.page.ready().is_some_and(|page| page.feed.more.is_some());
    if near_end && more && !search.loading_more {
        cx.actions.push(Action::More);
    }
}

/// Isi hasil pencarian di bawah penyaringnya.
fn found(ui: &mut Ui, cx: &mut Cx<'_>, search: &Search) {
    let page = match &search.page {
        Load::Loading => return lines_waiting(ui),
        Load::Failed { offline, detail } => {
            return parts::failure(ui, cx, "Pencarian tidak berhasil.", *offline, detail);
        }
        Load::Ready(page) => page,
    };
    if let Some(corrected) = &page.corrected {
        parts::section_note(ui, &format!("Yang ditampilkan hasil untuk \"{corrected}\"."), false);
    }
    if page.feed.items.is_empty() && page.shorts.is_empty() {
        let text = if search.filter == Filter::All {
            format!("Tidak ada hasil untuk \"{}\".", search.query)
        } else {
            format!("Tidak ada hasil untuk \"{}\" di pilihan {}.", search.query, search.filter.name())
        };
        return parts::notice(ui, &text, None, false);
    }
    ui.spacing_mut().item_spacing.y = 2.0;
    let shorts: Vec<&Video> = page.shorts.iter().collect();
    let place = page.feed.items.len().min(4);
    for (index, item) in page.feed.items.iter().enumerate() {
        if index == place && !shorts.is_empty() {
            ui.add_space(12.0);
            parts::shorts_strip(ui, cx, ("cari-shorts", search.id), "Shorts", &shorts);
            ui.add_space(12.0);
        }
        line_of(ui, cx, item);
    }
    if place == page.feed.items.len() && !shorts.is_empty() {
        ui.add_space(12.0);
        parts::shorts_strip(ui, cx, ("cari-shorts", search.id), "Shorts", &shorts);
    }
    if search.loading_more {
        parts::loading_more(ui);
    }
}

fn line_of(ui: &mut Ui, cx: &mut Cx<'_>, item: &Item) {
    match item {
        Item::Video(video) => {
            parts::video_line(ui, cx, video, LineLook::Large, None, || Action::Watch {
                video: video.clone(),
                from: None,
            });
        }
        Item::Playlist(playlist) => parts::playlist_line(ui, cx, playlist),
        Item::Channel(channel) => parts::channel_line(ui, cx, channel),
    }
}

fn channel(ui: &mut Ui, cx: &mut Cx<'_>, id: &str, content: &Content<'_>) {
    let Some(view) = content.channel else { return parts::notice(ui, "Memuat kanal", None, true) };
    let page = match &view.page {
        Load::Loading => return parts::notice(ui, "Memuat kanal", None, true),
        Load::Failed { offline, detail } => {
            return parts::failure(ui, cx, "Kanal ini tidak bisa dimuat.", *offline, detail);
        }
        Load::Ready(page) => page,
    };
    let tab = view.tabs.get(&view.tab);
    let near_end = scrolled(ui, ("kanal", id), |ui| {
        channel_header(ui, cx, page, content.settings.rings(&page.channel.id));
        padded(ui, 14, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
                ui.add_space(INSET);
                for (tab, _) in &page.tabs {
                    if widgets::chip(ui, tab.name(), *tab == view.tab).clicked() && *tab != view.tab {
                        cx.actions.push(Action::OpenTab(*tab));
                    }
                }
            });
            ui.add_space(8.0);
            let ready = tab.is_some_and(|tab| !tab.feed.is_loading());
            let shown = gerak::arrival(ui.ctx(), Id::unique("isi-tab"), (id, view.tab, ready));
            parts::arriving(ui, shown, 10.0, |ui| match view.tab {
                ChannelTab::Home => channel_home(ui, cx, id, page),
                other => channel_tab(ui, cx, other, tab),
            });
        });
    });
    let more =
        tab.is_some_and(|tab| !tab.loading_more && tab.feed.ready().is_some_and(|feed| feed.feed.more.is_some()));
    if near_end && more && view.tab != ChannelTab::Home {
        cx.actions.push(Action::More);
    }
}

/// Spanduk kanal, fotonya, nama, dan tombol berlangganan. Kanal yang
/// dilanggani punya lonceng, yang menyala kalau `rings`.
fn channel_header(ui: &mut Ui, cx: &mut Cx<'_>, page: &ChannelPage, rings: bool) {
    const PHOTO: f32 = 112.0;
    let channel = &page.channel;
    let width = ui.available_width();
    let banner_height = if page.banner.is_some() { (width / 6.2).clamp(118.0, 210.0) } else { 76.0 };
    let (rect, _) = ui.allocate_exact_size(vec2(width, banner_height + 88.0), Sense::hover());
    if !ui.is_rect_visible(rect) {
        return;
    }
    let banner = Rect::from_min_size(rect.min, vec2(width, banner_height));
    let color = channel.avatar.as_deref().and_then(|url| cx.images.color(url)).unwrap_or(theme::PINK);
    if let Some(url) = &page.banner {
        widgets::picture(ui, cx.images, banner, Some(url), 0.0);
        let lower = Rect::from_min_max(pos2(banner.left(), banner.center().y), banner.max);
        paint::fade(ui.painter(), lower, 0, theme::PANEL, Side::Bottom);
    } else {
        ui.painter().rect_filled(banner, 0, theme::mix(theme::PANEL, color, 0.32));
        paint::fade(ui.painter(), banner, 0, theme::PANEL, Side::Bottom);
    }

    let photo = Rect::from_min_size(pos2(rect.left() + PAD + INSET, rect.bottom() - PHOTO - 4.0), Vec2::splat(PHOTO));
    paint::glow(ui.painter(), photo, PHOTO / 2.0, color.gamma_multiply(0.35), 34);
    ui.painter().circle_filled(photo.center(), PHOTO / 2.0 + 4.0, theme::PANEL);
    widgets::avatar(ui, cx.images, photo, channel.avatar.as_deref(), &channel.name);

    let following = cx.lists.is_following(&channel.id);
    let room = if following { 216.0 } else { 170.0 };
    let end = Rect::from_min_max(
        pos2(rect.right() - PAD - INSET - room, rect.bottom() - 74.0),
        rect.max - vec2(PAD + INSET, 12.0),
    );
    let mut buttons = ui.new_child(UiBuilder::new().max_rect(end).layout(Layout::right_to_left(Align::Center)));
    buttons.spacing_mut().item_spacing.x = 10.0;
    parts::follow_button(&mut buttons, cx, channel);
    if following {
        parts::bell_button(&mut buttons, cx, channel, rings);
    }

    let texts =
        Rect::from_min_max(pos2(photo.right() + 20.0, rect.bottom() - 82.0), pos2(end.left() - 12.0, rect.bottom()));
    let mut lines = parts::column(ui, texts, Align::Min);
    lines.spacing_mut().item_spacing.y = 3.0;
    lines.add(parts::plain_label(RichText::new(&channel.name).font(theme::bold(28.0)).color(theme::TEXT)));
    let facts = [channel.handle.as_deref(), channel.subscribers.as_deref(), page.videos.as_deref()];
    let facts: Vec<&str> = facts.into_iter().flatten().collect();
    lines.add(parts::plain_label(RichText::new(facts.join(" · ")).font(theme::regular(13.5)).color(theme::MUTED)));
    if let Some(about) = channel.about.as_deref().and_then(|about| about.lines().find(|line| !line.trim().is_empty())) {
        lines.add(parts::plain_label(RichText::new(about.trim()).font(theme::regular(13.0)).color(theme::FAINT)));
    }
}

fn channel_home(ui: &mut Ui, cx: &mut Cx<'_>, id: &str, page: &ChannelPage) {
    if page.shelves.iter().all(|shelf| shelf.items.is_empty()) {
        return parts::notice(ui, "Beranda kanal ini kosong. Pilih tab lain di atas.", None, false);
    }
    let mut gap = Gap::default();
    for (index, shelf) in page.shelves.iter().enumerate().filter(|(_, shelf)| !shelf.items.is_empty()) {
        gap.before(ui);
        shelf_of(ui, cx, (id, index), shelf, false, Credit::None);
    }
}

fn channel_tab(ui: &mut Ui, cx: &mut Cx<'_>, tab: ChannelTab, view: Option<&TabView>) {
    let waiting = |ui: &mut Ui| if tab == ChannelTab::Shorts { parts::loading_more(ui) } else { grid_waiting(ui) };
    let Some(view) = view else { return waiting(ui) };
    let feed = match &view.feed {
        Load::Loading => return waiting(ui),
        Load::Failed { offline, detail } => {
            return parts::failure(ui, cx, "Isi tab ini tidak bisa dimuat.", *offline, detail);
        }
        Load::Ready(feed) => feed,
    };
    if feed.sorts.len() > 1 {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
            ui.add_space(INSET);
            for (index, (name, _)) in feed.sorts.iter().enumerate() {
                if widgets::chip(ui, name, index == view.sort).clicked() && index != view.sort {
                    cx.actions.push(Action::SortTab(index));
                }
            }
        });
        ui.add_space(4.0);
    }
    if feed.feed.items.is_empty() {
        return parts::notice(ui, "Belum ada isinya.", None, false);
    }
    match tab {
        ChannelTab::Shorts => {
            let videos: Vec<&Video> = feed.feed.videos().collect();
            let more = feed.feed.more.clone().map(|token| (More::Channel, token));
            parts::shorts_grid(ui, cx, &videos, more);
        }
        ChannelTab::Playlists => parts::playlist_grid(ui, cx, playlists_of(&feed.feed)),
        _ => parts::grid(ui, cx, feed.feed.videos(), Credit::None),
    }
    if view.loading_more {
        parts::loading_more(ui);
    }
}

fn playlists_of(feed: &Feed) -> impl Iterator<Item = &Playlist> {
    feed.items.iter().filter_map(|item| match item {
        Item::Playlist(playlist) => Some(playlist),
        _ => None,
    })
}

fn playlist(ui: &mut Ui, cx: &mut Cx<'_>, id: &str, content: &Content<'_>) {
    let Some(view) = content.playlist else { return parts::notice(ui, "Memuat playlist", None, true) };
    let page = match &view.page {
        Load::Loading => return parts::notice(ui, "Memuat playlist", None, true),
        Load::Failed { offline, detail } => {
            return parts::failure(ui, cx, "Playlist ini tidak bisa dibuka.", *offline, detail);
        }
        Load::Ready(page) => page,
    };
    let videos: Vec<&Video> = page.feed.videos().collect();
    let from = |index: usize| Action::WatchPlaylist {
        title: page.playlist.title.clone(),
        videos: videos.iter().map(|video| (*video).clone()).collect(),
        index,
    };
    let near_end = scrolled(ui, ("playlist", id), |ui| {
        let own = [LATER, LIKED].contains(&id)
            || content.account.personal().is_some_and(|personal| personal.owns(&page.playlist));
        playlist_header(ui, cx, page, &videos, own);
        padded(ui, 12, |ui| {
            if videos.is_empty() {
                return parts::notice(ui, "Playlist ini kosong.", None, false);
            }
            ui.spacing_mut().item_spacing.y = 2.0;
            for (index, video) in videos.iter().enumerate() {
                parts::video_line(ui, cx, video, LineLook::Medium, Some(index + 1), || from(index));
            }
            if view.loading_more {
                parts::loading_more(ui);
            }
        });
    });
    if near_end && page.feed.more.is_some() && !view.loading_more {
        cx.actions.push(Action::More);
    }
}

/// Bagian atas halaman playlist: gambarnya, judul, dan tombol putar, di atas
/// warna gambarnya. Playlist milik akun sendiri (`own`) tidak punya tombol
/// simpan.
fn playlist_header(
    ui: &mut Ui,
    cx: &mut Cx<'_>,
    page: &bftx_video_core::model::PlaylistPage,
    videos: &[&Video],
    own: bool,
) {
    let playlist = &page.playlist;
    let size = vec2(300.0, 168.75);
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), size.y + 62.0), Sense::hover());
    if !ui.is_rect_visible(rect) {
        return;
    }
    let url = playlist.thumbnail.as_deref();
    if let Some(shown) = url.and_then(|url| cx.images.blurred(url)) {
        let uv = paint::covering_uv(vec2(1.0, 1.0), rect.size());
        let tint = Color32::WHITE.gamma_multiply(0.55 * shown.opacity);
        paint::texture(ui.painter(), rect, 0, shown.id, uv, tint);
        let lower = Rect::from_min_max(pos2(rect.left(), rect.top() + rect.height() * 0.2), rect.max);
        paint::fade(ui.painter(), lower, 0, theme::PANEL, Side::Bottom);
    }
    let picture = Rect::from_min_size(pos2(rect.left() + PAD + INSET, rect.top() + 34.0), size);
    let color = url.and_then(|url| cx.images.color(url)).unwrap_or(theme::PINK);
    paint::glow(ui.painter(), picture, 14, color.gamma_multiply(0.45), 40);
    widgets::picture(ui, cx.images, picture, url, 14.0);

    let texts = Rect::from_min_max(
        pos2(picture.right() + 26.0, picture.top()),
        pos2(rect.right() - PAD - INSET, picture.bottom()),
    );
    let mut lines = ui.new_child(UiBuilder::new().max_rect(texts).layout(Layout::bottom_up(Align::Min)));
    lines.spacing_mut().item_spacing = vec2(10.0, 4.0);
    lines.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 10.0;
        let title = &playlist.title;
        let play = |shuffled: bool| {
            let mut queue: Vec<Video> = videos.iter().map(|video| (*video).clone()).collect();
            if shuffled {
                shuffle(&mut queue, time::now());
            }
            Action::WatchPlaylist { title: title.clone(), videos: queue, index: 0 }
        };
        let name = format!("Putar semua {title}");
        if widgets::pill_button(ui, Some(Icon::Play), "Putar semua", &name, PillLook::Primary).clicked()
            && !videos.is_empty()
        {
            cx.actions.push(play(false));
        }
        let name = format!("Acak {title}");
        if widgets::pill_button(ui, Some(Icon::Shuffle), "Acak", &name, PillLook::Quiet).clicked() && !videos.is_empty()
        {
            cx.actions.push(play(true));
        }
        if own {
            return;
        }
        let saved = cx.lists.is_saved(&playlist.id);
        let (icon, label, look) =
            if saved { (Icon::Check, "Tersimpan", PillLook::On) } else { (Icon::Plus, "Simpan", PillLook::Quiet) };
        if widgets::pill_button(ui, Some(icon), label, label, look).clicked() {
            cx.actions.push(Action::ToggleSave(playlist.clone()));
        }
    });
    lines.add_space(12.0);
    if let Some(about) = &page.description {
        lines.add(parts::clamped_label(about, theme::regular(13.0), theme::MUTED, 2));
    }
    let facts: Vec<&str> = [Some(playlist.owner.name.as_str()), playlist.size.as_deref()]
        .into_iter()
        .flatten()
        .filter(|fact| !fact.is_empty())
        .collect();
    lines.add(parts::plain_label(RichText::new(facts.join(" · ")).font(theme::regular(14.0)).color(theme::TEXT)));
    lines.add(parts::clamped_label(&playlist.title, theme::bold(28.0), theme::TEXT, 2));
}

/// Mengacak urutan, dengan `seed` yang berbeda tiap kali.
pub fn shuffle<T>(items: &mut [T], seed: u64) {
    let mut state = seed | 1;
    for last in (1..items.len()).rev() {
        // xorshift: cukup acak untuk urutan putar.
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        items.swap(last, (state % (last as u64 + 1)) as usize);
    }
}

/// Halaman yang masih kosong. Selama belum masuk, `with_account` ikut ditulis
/// dan ada tombol untuk masuk.
fn empty_page(
    ui: &mut Ui,
    cx: &mut Cx<'_>,
    content: &Content<'_>,
    icon: Icon,
    [title, about, with_account]: [&str; 3],
) {
    let invites = !matches!(content.account, AccountState::SignedIn(_) | AccountState::SigningIn { .. });
    let text = if invites { format!("{about} {with_account}") } else { about.to_owned() };
    if parts::empty(ui, icon, title, &text, invites.then_some("Masuk dengan akun Google")) {
        cx.actions.push(Action::SignIn);
    }
}

fn subscriptions(ui: &mut Ui, cx: &mut Cx<'_>, content: &Content<'_>) {
    let lists = cx.lists;
    let personal = content.account.personal();
    let stream = personal.map(|personal| &personal.latest);
    let videos: Vec<&Video> = stream.map_or(&lists.latest, |stream| &stream.videos).iter().collect();
    let waiting = |section: Section| personal.is_some_and(|personal| personal.is_waiting(section));

    if lists.channels.is_empty() && videos.is_empty() && !waiting(Section::Channels) && !waiting(Section::Latest) {
        let failure = |section: Section| personal.and_then(|personal| personal.failure(section));
        if let Some((offline, detail)) = failure(Section::Latest).or_else(|| failure(Section::Channels)) {
            return parts::failure(ui, cx, "Langganan akun ini tidak bisa dimuat.", offline, detail);
        }
        let texts = [
            "Belum ada langganan",
            "Tekan Langganan di halaman sebuah kanal atau di bawah videonya. Unggahan terbaru dari kanal itu dikumpulkan di sini.",
            "Langganan dari akun YouTube tampil setelah masuk.",
        ];
        return empty_page(ui, cx, content, Icon::Subscriptions, texts);
    }
    let near_end = scrolled(ui, ("langganan", ""), |ui| {
        padded(ui, 20, |ui| {
            if !lists.channels.is_empty() {
                let channels: Vec<&Channel> = lists.channels.iter().collect();
                parts::channel_strip(ui, cx, "langganan-kanal", "Kanal langganan", &channels);
            } else if waiting(Section::Channels) {
                channels_waiting(ui);
            }
            ui.add_space(18.0);
            ui.horizontal(|ui| {
                ui.add_space(INSET);
                ui.label(RichText::new("Unggahan terbaru").font(theme::bold(22.0)).color(theme::TEXT));
                ui.add_space(8.0);
                if content.checking {
                    parts::section_note(ui, "Sedang diperiksa", true);
                } else if parts::text_button(ui, "Periksa lagi", theme::ACCENT).clicked() {
                    cx.actions.push(Action::CheckSubscriptions);
                }
                if !lists.channels.is_empty() {
                    notify_pill(ui, cx, content.settings.notify);
                }
            });
            if videos.is_empty() {
                if content.checking {
                    grid_waiting(ui);
                } else {
                    parts::section_note(ui, "Belum ada unggahan yang terbaca dari kanal-kanal ini.", false);
                }
                return;
            }
            let shorts: Vec<&Video> = stream.map_or(&[][..], |stream| &stream.shorts).iter().take(24).collect();
            broken_grid(ui, cx, &videos, "Unggahan sebelumnya", |ui, cx| {
                if shorts.len() < 4 {
                    return false;
                }
                ui.add_space(SHELF_GAP);
                parts::shorts_strip(ui, cx, "langganan-shorts", "Shorts", &shorts);
                true
            });
            if stream.is_some_and(|stream| stream.loading_more) {
                parts::loading_more(ui);
            }
        });
    });
    if near_end && stream.is_some_and(|stream| stream.more.is_some() && !stream.loading_more) {
        cx.actions.push(Action::More);
    }
}

/// Pilihan memberi tahu video baru dari semua kanal, di ujung kanan baris.
fn notify_pill(ui: &mut Ui, cx: &mut Cx<'_>, on: bool) {
    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
        ui.add_space(INSET);
        let (icon, look) = if on { (Icon::BellFilled, PillLook::On) } else { (Icon::Bell, PillLook::Quiet) };
        let (label, name) = if on {
            ("Video baru diberitahukan", "Video baru diberitahukan, klik untuk berhenti")
        } else {
            ("Beri tahu video baru", "Beri tahu video baru")
        };
        if widgets::small_pill(ui, Some(icon), label, name, look).clicked() {
            cx.actions.push(Action::SetNotify(!on));
        }
    });
}

/// Judul sebuah bagian Koleksi dengan jumlah isinya, kalau diketahui, dan
/// sebuah tombol di sampingnya. Benar kalau tombolnya diklik.
fn list_title(ui: &mut Ui, title: &str, total: Option<usize>, button: Option<&str>) -> bool {
    let mut clicked = false;
    ui.horizontal(|ui| {
        ui.add_space(INSET);
        ui.label(RichText::new(title).font(theme::bold(22.0)).color(theme::TEXT));
        if let Some(total) = total {
            ui.label(RichText::new(total.to_string()).font(theme::regular(15.0)).color(theme::FAINT));
        }
        if let Some(button) = button {
            ui.add_space(6.0);
            clicked = parts::text_button(ui, button, theme::ACCENT).clicked();
        }
    });
    clicked
}

/// Judul bagian yang diringkas sampai `kept` isi selama belum dibuka
/// seluruhnya. Mengembalikan banyaknya isi yang ditampilkan.
fn folding_title(
    ui: &mut Ui,
    whole: &mut std::collections::HashSet<&'static str>,
    title: &'static str,
    count: usize,
    total: Option<usize>,
    kept: usize,
) -> usize {
    let open = whole.contains(title);
    let label = if open { "Ringkas" } else { "Tampilkan semua" };
    if list_title(ui, title, total, (count > kept).then_some(label)) {
        if open {
            whole.remove(title);
        } else {
            whole.insert(title);
        }
    }
    if open { count } else { count.min(kept) }
}

fn library(ui: &mut Ui, state: &mut ViewState, cx: &mut Cx<'_>, content: &Content<'_>) {
    if let Some(personal) = content.account.personal() {
        return account_library(ui, state, cx, personal);
    }
    let (library, lists) = (cx.library, cx.lists);
    let nothing =
        library.history.is_empty() && lists.later.is_empty() && lists.liked.is_empty() && lists.playlists.is_empty();
    if nothing {
        let texts = [
            "Koleksi masih kosong",
            "Video yang ditonton, disimpan untuk nanti, atau disukai muncul di halaman ini. Begitu juga playlist yang disimpan.",
            "Koleksi dari akun YouTube tampil setelah masuk.",
        ];
        return empty_page(ui, cx, content, Icon::Library, texts);
    }
    let whole = &mut state.whole_lists;
    scrolled(ui, ("koleksi", ""), |ui| {
        padded(ui, 20, |ui| {
            let mut gap = Gap::default();
            let history: Vec<&Video> = library.history.iter().map(|watched| &watched.video).collect();
            let later: Vec<&Video> = lists.later.iter().collect();
            let liked: Vec<&Video> = lists.liked.iter().collect();
            for (title, videos) in [("Riwayat", history), ("Tonton nanti", later), ("Disukai", liked)] {
                if videos.is_empty() {
                    continue;
                }
                gap.before(ui);
                let shown = folding_title(ui, whole, title, videos.len(), Some(videos.len()), LIBRARY_ITEMS);
                parts::grid(ui, cx, videos.iter().take(shown).copied(), Credit::Channel);
            }
            if !lists.playlists.is_empty() {
                gap.before(ui);
                let count = lists.playlists.len();
                let shown = folding_title(ui, whole, "Playlist tersimpan", count, Some(count), LIBRARY_ITEMS);
                parts::playlist_grid(ui, cx, lists.playlists.iter().take(shown));
            }
        });
    });
}

/// Koleksi milik akun. Tiap bagiannya satu baris, dan yang lengkap dibuka
/// lewat tombol di samping judulnya.
fn account_library(ui: &mut Ui, state: &mut ViewState, cx: &mut Cx<'_>, personal: &Personal) {
    let whole = &mut state.whole_lists;
    let lists = cx.lists;
    scrolled(ui, ("koleksi-akun", ""), |ui| {
        padded(ui, 26, |ui| {
            account::header(ui, cx, &personal.account);
            let (columns, _) = parts::spread(ui.available_width(), parts::VIDEO_SMALLEST, parts::VIDEO_GAP);

            let watched: Vec<&Video> = cx.library.history.iter().map(|watched| &watched.video).collect();
            if !watched.is_empty() {
                ui.add_space(SHELF_GAP);
                let count = watched.len();
                let shown = folding_title(ui, whole, "Riwayat di komputer ini", count, Some(count), columns);
                ui.push_id("riwayat-di-sini", |ui| {
                    parts::grid(ui, cx, watched.iter().take(shown).copied(), Credit::Channel);
                });
            }

            ui.add_space(SHELF_GAP);
            let history = &personal.history;
            let shown = folding_title(ui, whole, "Riwayat YouTube", history.videos.len(), None, columns);
            if history.videos.is_empty() {
                missing(ui, cx, personal, Section::History, row_waiting);
            } else {
                ui.push_id("riwayat-youtube", |ui| {
                    parts::grid(ui, cx, history.videos.iter().take(shown), Credit::Channel);
                });
                if history.loading_more {
                    parts::loading_more(ui);
                } else if shown > columns && history.more.is_some() {
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        ui.add_space(INSET);
                        let label = "Tampilkan yang lebih lama";
                        if widgets::small_pill(ui, Some(Icon::Down), label, label, PillLook::Quiet).clicked() {
                            cx.actions.push(Action::More);
                        }
                    });
                }
            }

            let own = [
                ("Tonton nanti", Section::Later, &lists.later, LATER),
                ("Disukai", Section::Liked, &lists.liked, LIKED),
            ];
            for (title, section, videos, id) in own {
                ui.add_space(SHELF_GAP);
                if list_title(ui, title, None, (!videos.is_empty()).then_some("Tampilkan semua")) {
                    cx.actions.push(Action::Go(Route::Playlist(id.to_owned())));
                }
                if videos.is_empty() {
                    missing(ui, cx, personal, section, row_waiting);
                } else {
                    ui.push_id(id, |ui| parts::grid(ui, cx, videos.iter().take(columns), Credit::Channel));
                }
            }

            ui.add_space(SHELF_GAP);
            let (columns, _) = parts::spread(ui.available_width(), parts::PLAYLIST_SMALLEST, parts::PLAYLIST_GAP);
            let shown = folding_title(ui, whole, "Playlist", lists.playlists.len(), None, columns * 2);
            if lists.playlists.is_empty() {
                missing(ui, cx, personal, Section::Playlists, row_waiting);
            } else {
                parts::playlist_grid(ui, cx, lists.playlists.iter().take(shown));
            }
        });
    });
}

/// Pengganti isi sebuah bagian akun yang kosong: bentuknya selama ditunggu,
/// atau kenapa kosong.
fn missing(ui: &mut Ui, cx: &mut Cx<'_>, personal: &Personal, section: Section, waiting: fn(&mut Ui)) {
    if let Some((offline, _)) = personal.failure(section) {
        ui.horizontal(|ui| {
            ui.add_space(INSET);
            let text = if offline { "Tidak bisa terhubung ke YouTube." } else { "Bagian ini tidak bisa dimuat." };
            ui.label(RichText::new(text).font(theme::regular(13.5)).color(theme::MUTED));
            ui.add_space(4.0);
            if parts::text_button(ui, "Coba lagi", theme::ACCENT).clicked() {
                cx.actions.push(Action::Retry);
            }
        });
    } else if personal.is_waiting(section) {
        waiting(ui);
    } else {
        parts::section_note(ui, "Belum ada isinya.", false);
    }
}

/// Kualitas yang bisa dikunci di Pengaturan. Kosong berarti otomatis.
const QUALITIES: [Option<u32>; 6] = [None, Some(1080), Some(720), Some(480), Some(360), Some(240)];

/// Bahasa audio yang selalu ditawarkan di Pengaturan, selain suara asli.
const SOUNDS: [&str; 2] = ["id", "en"];

const KEYS: [(&str, &str); 14] = [
    ("Spasi atau K", "Putar dan jeda"),
    ("J dan L", "Mundur dan maju 10 detik"),
    ("Panah kiri dan kanan", "Mundur dan maju 5 detik"),
    ("Panah atas dan bawah", "Volume"),
    ("M", "Bisukan"),
    ("F", "Layar penuh"),
    ("T", "Video selebar jendela"),
    ("I", "Kecilkan video ke pojok"),
    ("C", "Subtitle"),
    ("N", "Video berikutnya"),
    ("0 sampai 9", "Lompat ke bagian video"),
    ("Shift + , dan .", "Kecepatan putar"),
    ("/ atau Ctrl + F", "Kolom cari"),
    ("Alt + panah", "Kembali dan maju"),
];

fn settings(ui: &mut Ui, cx: &mut Cx<'_>, content: &Content<'_>) {
    let settings = content.settings;
    scrolled(ui, ("pengaturan", ""), |ui| {
        padded(ui, 26, |ui| {
            let side = ((ui.available_width() - 720.0) / 2.0).max(0.0);
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                ui.add_space(side);
                ui.vertical(|ui| {
                    ui.set_width(ui.available_width().min(720.0));
                    ui.spacing_mut().item_spacing.y = 8.0;
                    ui.label(RichText::new("Pengaturan").font(theme::bold(30.0)).color(theme::TEXT));
                    ui.add_space(14.0);
                    group_title(ui, "Akun Google");
                    account::settings_card(ui, cx, content.account);

                    ui.add_space(SHELF_GAP);
                    group_title(ui, "Memutar video");
                    quality_row(ui, cx, settings.quality);
                    sound_row(ui, cx, settings.sound.as_deref());
                    let about = "Setelah video selesai, video berikutnya di antrean atau video terkait diputar.";
                    if widgets::switch_row(ui, "Lanjut ke video berikutnya", about, settings.autoplay).clicked() {
                        cx.actions.push(Action::SetAutoplay(!settings.autoplay));
                    }

                    ui.add_space(SHELF_GAP);
                    group_title(ui, "Subtitle");
                    let about = "Dipakai kalau videonya punya subtitle. Bahasanya bisa dipilih saat menonton.";
                    if widgets::switch_row(ui, "Tampilkan subtitle", about, settings.captions).clicked() {
                        cx.actions.push(Action::ToggleCaptions);
                    }
                    look_card(ui, cx, settings.caption_look);

                    ui.add_space(SHELF_GAP);
                    group_title(ui, "Langganan");
                    if widgets::switch_row(ui, "Beri tahu video baru", &notify_about(content), settings.notify).clicked() {
                        cx.actions.push(Action::SetNotify(!settings.notify));
                    }

                    ui.add_space(SHELF_GAP);
                    group_title(ui, "Riwayat");
                    let about = "Dipakai untuk melanjutkan video yang belum selesai dan untuk saran di beranda. Hanya disimpan di komputer ini.";
                    if widgets::switch_row(ui, "Catat video yang ditonton", about, settings.keep_history).clicked() {
                        cx.actions.push(Action::SetKeepHistory(!settings.keep_history));
                    }
                    if !cx.library.history.is_empty() {
                        ui.add_space(4.0);
                        let label = format!("Hapus {} video dari riwayat", cx.library.history.len());
                        if widgets::small_pill(ui, Some(Icon::Trash), &label, &label, PillLook::Quiet).clicked() {
                            cx.actions.push(Action::ClearHistory);
                        }
                    }

                    ui.add_space(SHELF_GAP);
                    group_title(ui, "Aplikasi");
                    version_row(ui, cx, content.update, settings.update_checked);
                    let about = "Sekali sehari aplikasi melihat nomor versi terbaru di GitHub.";
                    if widgets::switch_row(ui, "Beri tahu kalau ada versi baru", about, settings.check_updates).clicked() {
                        cx.actions.push(Action::SetCheckUpdates(!settings.check_updates));
                    }
                    let about = "Pintasannya dibuat di menu Start dan mengikuti letak program ini.";
                    if widgets::switch_row(ui, "Tampilkan di menu Start", about, content.start_menu).clicked() {
                        cx.actions.push(Action::SetStartMenu(!content.start_menu));
                    }
                    folder_row(ui, cx, content);

                    ui.add_space(SHELF_GAP);
                    group_title(ui, "Pintasan papan ketik");
                    keys_table(ui);

                    ui.add_space(SHELF_GAP);
                    group_title(ui, "Tentang");
                    about_app(ui, cx);
                });
            });
        });
    });
}

/// Keterangan sakelar "Beri tahu video baru", dengan jumlah kanal yang diatur
/// sendiri.
fn notify_about(content: &Content<'_>) -> String {
    let settings = content.settings;
    let own = |channel: &&Channel| settings.rings(&channel.id) != settings.notify;
    let own = content.lists.channels.iter().filter(own).count();
    let mut about =
        "Kanal langganan diperiksa setiap setengah jam selama aplikasi ini terbuka, juga saat jendelanya diperkecil. "
            .to_owned();
    about += &match (own, settings.notify) {
        (0, _) => "Satu kanal bisa diatur sendiri dengan lonceng di halamannya.".to_owned(),
        (own, true) => format!("{own} kanal dikecualikan dengan lonceng di halamannya."),
        (own, false) => format!("Sekarang hanya {own} kanal yang loncengnya dinyalakan."),
    };
    if !content.start_menu {
        about += " Tanpa pintasan di menu Start, Windows tidak menampilkan notifikasinya.";
    }
    about
}

/// Judul kelompok pengaturan, sejajar dengan tepi kotak-kotaknya.
fn group_title(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(text).font(theme::bold(20.0)).color(theme::TEXT));
    ui.add_space(4.0);
}

/// Kotak tempat sebuah pengaturan yang isinya lebih dari satu baris.
fn card() -> Frame {
    Frame::new().fill(Color32::from_white_alpha(8)).corner_radius(14).inner_margin(Margin::symmetric(20, 16))
}

/// Judul, keterangan, dan deretan pilihannya. Mengembalikan pilihan yang baru.
fn chips_row<T: PartialEq + Clone>(
    ui: &mut Ui,
    title: &str,
    about: &str,
    options: &[(String, T)],
    chosen: &T,
) -> Option<T> {
    let mut picked = None;
    card().show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.spacing_mut().item_spacing.y = 4.0;
        ui.label(RichText::new(title).font(theme::semibold(15.0)).color(theme::WHITE));
        ui.label(RichText::new(about).font(theme::regular(13.0)).color(theme::MUTED));
        ui.add_space(8.0);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
            for (label, value) in options {
                if widgets::chip(ui, label, value == chosen).clicked() && value != chosen {
                    picked = Some(value.clone());
                }
            }
        });
    });
    picked
}

fn quality_row(ui: &mut Ui, cx: &mut Cx<'_>, chosen: Option<u32>) {
    let about = "Otomatis menyesuaikan dengan kecepatan internet dan besar gambarnya di layar. Paling tinggi 1080p.";
    let name = |quality: u32| format!("{quality}p");
    let options = QUALITIES.map(|quality| (quality.map_or_else(|| "Otomatis".to_owned(), name), quality));
    if let Some(quality) = chips_row(ui, "Kualitas video", about, &options, &chosen) {
        cx.actions.push(Action::SetQuality(quality));
    }
}

/// Bahasa suara. `chosen` seperti di [`Settings::sound`], jadi bisa juga
/// bahasa lain yang pernah dipilih saat menonton.
///
/// [`Settings::sound`]: crate::store::Settings::sound
fn sound_row(ui: &mut Ui, cx: &mut Cx<'_>, chosen: Option<&str>) {
    let about = "Dub dalam bahasa ini diputar kalau videonya punya. Video lain tetap memakai suara asli.";
    let chosen = chosen.map(|chosen| language::base(chosen.split('.').next().unwrap_or_default()));
    let mut options = vec![("Asli".to_owned(), None)];
    let own = chosen.as_deref().filter(|code| !SOUNDS.contains(code));
    for code in SOUNDS.into_iter().chain(own) {
        options.push((language::name(code).unwrap_or(code).to_owned(), Some(code.to_owned())));
    }
    if let Some(sound) = chips_row(ui, "Bahasa audio", about, &options, &chosen) {
        cx.actions.push(Action::SetSound(sound));
    }
}

/// Contoh subtitle dan pilihan tampilannya.
fn look_card(ui: &mut Ui, cx: &mut Cx<'_>, look: CaptionLook) {
    card().show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.spacing_mut().item_spacing.y = 12.0;
        ui.label(RichText::new("Tampilan subtitle").font(theme::semibold(15.0)).color(theme::WHITE));
        captions::preview(ui, look);
        ui.add_space(2.0);
        if let Some(look) = captions::options(ui, look, 40.0, true) {
            cx.actions.push(Action::SetCaptionLook(look));
        }
        if look != CaptionLook::default() {
            let label = "Kembalikan seperti semula";
            if widgets::small_pill(ui, Some(Icon::Replay), label, label, PillLook::Quiet).clicked() {
                cx.actions.push(Action::SetCaptionLook(CaptionLook::default()));
            }
        }
    });
}

/// Kotak dengan judul dan satu baris keterangan di kiri, dan sebuah tombol di
/// kanan. Benar kalau tombolnya diklik.
fn button_row(ui: &mut Ui, title: &str, about: &str, button: &str, look: PillLook) -> bool {
    let mut clicked = false;
    card().show(ui, |ui| {
        ui.horizontal(|ui| {
            let room = (ui.available_width() - widgets::small_pill_width(ui, false, button) - 20.0).max(120.0);
            ui.allocate_ui_with_layout(vec2(room, 42.0), Layout::top_down(Align::Min), |ui| {
                ui.set_min_width(room);
                ui.spacing_mut().item_spacing.y = 4.0;
                ui.label(RichText::new(title).font(theme::semibold(15.0)).color(theme::WHITE));
                ui.add(parts::plain_label(RichText::new(about).font(theme::regular(13.0)).color(theme::MUTED)))
                    .on_hover_text(about);
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                clicked = widgets::small_pill(ui, None, button, button, look).clicked();
            });
        });
    });
    clicked
}

fn folder_row(ui: &mut Ui, cx: &mut Cx<'_>, content: &Content<'_>) {
    let Some(folder) = content.data_folder else { return };
    if button_row(ui, "Folder data", &folder.display().to_string(), "Buka folder", PillLook::Quiet) {
        cx.actions.push(Action::OpenDataFolder);
    }
}

/// Versi yang sedang berjalan, dan apakah ada yang lebih baru. `checked`
/// seperti di [`Settings::update_checked`].
///
/// [`Settings::update_checked`]: crate::store::Settings::update_checked
fn version_row(ui: &mut Ui, cx: &mut Cx<'_>, state: &UpdateState, checked: u64) {
    let title = format!("Versi {}", update::RUNNING);
    let (about, button) = match state {
        UpdateState::Unknown if checked == 0 => ("Versi baru belum pernah dicek.".to_owned(), "Cek versi baru"),
        UpdateState::Unknown => {
            let when = time::relative(checked, time::now()).to_lowercase();
            (format!("Versi baru terakhir dicek {when}."), "Cek versi baru")
        }
        UpdateState::Checking => ("Mencari versi baru di GitHub.".to_owned(), "Cek versi baru"),
        UpdateState::Latest => ("Ini versi terbaru.".to_owned(), "Cek lagi"),
        UpdateState::Failed => ("Versi baru tidak bisa dicek. Periksa sambungan internet.".to_owned(), "Cek lagi"),
        UpdateState::Newer(version) => {
            let about = format!("Versi {version} sudah bisa diunduh.");
            if button_row(ui, &title, &about, "Buka halaman unduhan", PillLook::Primary) {
                cx.actions.push(Action::OpenOutside(update::WEBSITE.to_owned()));
            }
            return;
        }
    };
    if button_row(ui, &title, &about, button, PillLook::Quiet) && *state != UpdateState::Checking {
        cx.actions.push(Action::CheckUpdate);
    }
}

fn keys_table(ui: &mut Ui) {
    let columns = if ui.available_width() > 560.0 { 2 } else { 1 };
    let width = (ui.available_width() - 20.0 * (columns as f32 - 1.0)) / columns as f32;
    let rows = KEYS.len().div_ceil(columns);
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        for column in KEYS.chunks(rows) {
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                for (key, what) in column {
                    let (rect, _) = ui.allocate_exact_size(vec2(width, 34.0), Sense::hover());
                    let half = rect.left() + width * 0.44;
                    let left = Rect::from_min_max(rect.min, pos2(half - 6.0, rect.bottom()));
                    let right = Rect::from_min_max(pos2(half, rect.top()), rect.max);
                    parts::text_in(
                        ui,
                        left,
                        Align::Min,
                        RichText::new(*key).font(theme::semibold(13.0)).color(theme::TEXT),
                    );
                    parts::text_in(
                        ui,
                        right,
                        Align::Min,
                        RichText::new(*what).font(theme::regular(13.0)).color(theme::MUTED),
                    );
                }
            });
            ui.add_space(20.0);
        }
    });
}

const HOME_PAGE: &str = "https://bftx.site";

fn about_app(ui: &mut Ui, cx: &mut Cx<'_>) {
    ui.horizontal_top(|ui| {
        let (logo, _) = ui.allocate_exact_size(Vec2::splat(52.0), Sense::hover());
        paint::logo(ui.painter(), logo);
        ui.add_space(6.0);
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 5.0;
            let version = format!("BFTX Video {}", env!("CARGO_PKG_VERSION"));
            ui.label(RichText::new(version).font(theme::semibold(16.0)).color(theme::TEXT));
            let texts = [
                "Program ini membaca YouTube seperti peramban, dengan atau tanpa akun. Program ini bukan buatan YouTube atau Google, dan tidak didukung oleh keduanya.",
                "Riwayat, koleksi, dan sesi akunnya hanya disimpan di folder data di atas. Sesinya terenkripsi untuk pengguna Windows ini. Tidak ada yang dikirim ke BFTX.",
                "Kode programnya berlisensi GPL-3.0-or-later.",
            ];
            for text in texts {
                ui.label(RichText::new(text).font(theme::regular(13.5)).color(theme::MUTED));
            }
            if parts::text_button(ui, "bftx.site", theme::ACCENT).clicked() {
                cx.actions.push(Action::OpenOutside(HOME_PAGE.to_owned()));
            }
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn video(id: &str) -> Video {
        Video { id: id.to_owned(), title: id.to_owned(), ..Video::default() }
    }

    fn shelf(title: &str, items: Vec<Item>) -> Shelf {
        Shelf { title: title.to_owned(), items }
    }

    #[test]
    fn home_picks_the_shelf_that_fits() {
        let short = |id: &str| Item::Video(Video { short: true, ..video(id) });
        let playlist = |id: &str| Item::Playlist(Playlist { id: id.to_owned(), ..Playlist::default() });
        let plain = |id: &str| Item::Video(video(id));
        let shelves = [
            shelf("Mix", vec![playlist("a"), playlist("b"), playlist("c")]),
            shelf("Shorts", vec![short("s1"), short("s2"), short("s1")]),
            shelf("Klip", vec![plain("k1"), plain("k2"), plain("k3")]),
            shelf("Video Trending", vec![plain("t1"), plain("t2"), plain("t3")]),
        ];
        let ids = |videos: Vec<&Video>| videos.iter().map(|video| video.id.clone()).collect::<Vec<_>>().join(" ");
        assert_eq!(ids(videos_in(&shelves)), "k1 k2 k3");
        assert_eq!(ids(trending_in(&shelves)), "t1 t2 t3");
        assert_eq!(ids(trending_in(&shelves[..3])), "k1 k2 k3", "tanpa rak ramai, rak video pertama");
        assert_eq!(ids(shorts_in(&shelves)), "s1 s2", "yang sama hanya sekali");
        assert_eq!(playlists_in(&shelves).len(), 3);
        assert!(videos_in(&shelves[..2]).is_empty());
    }

    #[test]
    fn shuffling_keeps_everything() {
        let mut numbers: Vec<u32> = (0..50).collect();
        shuffle(&mut numbers, 1234);
        assert_ne!(numbers, (0..50).collect::<Vec<_>>());
        numbers.sort_unstable();
        assert_eq!(numbers, (0..50).collect::<Vec<_>>());
        let mut nothing: [u32; 0] = [];
        shuffle(&mut nothing, 1);
    }
}
