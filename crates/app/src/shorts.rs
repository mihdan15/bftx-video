//! Halaman Shorts: satu video tegak setinggi halamannya, dengan yang lain di
//! atas dan di bawahnya. Pindahnya dengan roda tetikus, touchpad, tombol panah,
//! atau dua tombol di kanan.
//!
//! Tombol suka, komentar, simpan, dan salin ada di samping videonya. Komentar
//! dan deskripsinya dibuka di lembar di kanan, yang tetap terbuka selama pindah
//! ke Shorts lain.

use std::time::Duration;

use bftx_video_core::model::{Channel, Details, Video};
use eframe::egui::text::LayoutJob;
use eframe::egui::{
    Align, Align2, Color32, Context, CornerRadius, CursorIcon, Event, Id, Key, Layout, MouseWheelUnit, Popup, Pos2,
    Rect, RectAlign, Response, RichText, Role, ScrollArea, Sense, Stroke, StrokeKind, Ui, UiBuilder, Vec2, WidgetInfo,
    lerp, pos2, vec2,
};

use crate::images::{Images, Shown};
use crate::paint::{self, Side};
use crate::parts::{self, Cx, Launch};
use crate::player::{Picture, State};
use crate::reel::Reel;
use crate::view::{Action, Content, Load, Route, ViewState, Watching, is_active};
use crate::widgets::{self, ButtonLook, Icon, PillLook};
use crate::{captions, gerak, theme, watch};

/// Lama halamannya bergeser ke Shorts lain.
const SLIDE: f64 = 0.28;
/// Lama lembar di kanan membuka dan menutup.
const SHEET: f32 = 0.22;
/// Lingkaran berputar baru tampil setelah menunggu selama ini, dalam detik.
const SLOW: f64 = 0.4;
/// Jarak video dari tepi halamannya.
const MARGIN: f32 = 16.0;
/// Lebar lajur tombol di kanan video, jaraknya dari video, dan sisi tombolnya.
const COLUMN: f32 = 72.0;
const GAP: f32 = 14.0;
const ROUND: f32 = 48.0;
/// Tinggi satu tombol dengan tulisan di bawahnya.
const TAP: f32 = ROUND + 21.0;
const CORNERS: CornerRadius = CornerRadius::same(16);
/// Jarak tulisan di atas video dari tepi video.
const INSET: f32 = 14.0;
/// Tinggi tempat garis waktu di dasar video.
const LINE: f32 = 30.0;

/// Lembar di kanan video.
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug, Hash)]
enum Sheet {
    #[default]
    Comments,
    About,
}

/// Keadaan halaman Shorts yang bertahan antar bingkai.
#[derive(Default)]
pub(crate) struct Stage {
    glide: Glide,
    wheel: Wheel,
    sheet: Option<Sheet>,
    /// Lembar yang terakhir dibuka, yang isinya tetap digambar selagi menutup.
    last: Sheet,
    cover: Option<Cover>,
    /// ID Shorts yang ditunggu, dan sejak kapan.
    waiting: Option<(String, f64)>,
}

/// Kartu yang diklik untuk sampai ke sini. Gambarnya berpindah ke tempat
/// videonya, dan tetap di sana sampai videonya datang.
struct Cover {
    /// ID videonya.
    id: String,
    card: Launch,
    since: f64,
}

impl Stage {
    /// Membuka lembar itu, atau menutupnya kalau sedang terbuka.
    fn toggle(&mut self, sheet: Sheet) {
        self.sheet = (self.sheet != Some(sheet)).then_some(sheet);
        self.last = sheet;
    }

    /// Sejauh mana gambar kartunya sudah berpindah, dari 0 sampai 1. Kosong
    /// kalau tidak ada yang berpindah.
    fn flying(&self, ctx: &Context, video: &str) -> Option<(Rect, f32)> {
        let cover = self.cover.as_ref().filter(|cover| cover.id == video)?;
        let t = gerak::linear(ctx, cover.since, gerak::FLIGHT);
        (t < 1.0).then(|| (cover.card.rect, gerak::ease_in_out(t)))
    }

    /// Benar kalau `video` sudah ditunggu cukup lama untuk diberi tanda.
    fn is_slow(&mut self, ctx: &Context, video: &str, busy: bool, now: f64) -> bool {
        if !busy {
            self.waiting = None;
            return false;
        }
        let since = match &self.waiting {
            Some((id, since)) if id == video => *since,
            _ => {
                self.waiting = Some((video.to_owned(), now));
                now
            }
        };
        let left = SLOW - (now - since);
        if left > 0.0 {
            ctx.request_repaint_after(Duration::from_secs_f64(left));
        }
        left <= 0.0
    }
}

/// Geseran halamannya, dalam satuan Shorts. Nilai 2,5 berarti yang ketiga
/// sedang digantikan yang keempat.
#[derive(Default)]
struct Glide {
    reel: u64,
    from: f32,
    to: usize,
    since: f64,
    /// Bingkai terakhir saat halamannya digambar.
    frame: u64,
}

impl Glide {
    /// Mencatat bahwa halaman deretan `reel` digambar. Benar kalau baru dibuka,
    /// dan geserannya langsung di Shorts ke-`index`.
    fn enter(&mut self, ctx: &Context, reel: u64, index: usize) -> bool {
        let frame = ctx.cumulative_frame_nr();
        let opened = self.reel != reel || self.frame + 1 < frame;
        if opened {
            *self = Glide { reel, from: index as f32, to: index, since: f64::NEG_INFINITY, frame };
        }
        self.frame = frame;
        opened
    }

    /// Tempatnya sekarang, di perjalanan ke Shorts ke-`index`.
    fn place(&mut self, ctx: &Context, index: usize) -> f32 {
        let at = lerp(self.from..=self.to as f32, gerak::progress(ctx, self.since, SLIDE));
        if self.to == index {
            return at;
        }
        (self.from, self.to, self.since) = (at, index, gerak::now(ctx));
        lerp(at..=index as f32, gerak::progress(ctx, self.since, SLIDE))
    }
}

/// Roda tetikus dan touchpad. Satu takik, atau satu usapan, pindah satu Shorts.
struct Wheel {
    /// Geseran usapan ini, dalam takik roda.
    sum: f32,
    /// Usapan ini sudah pindah satu Shorts, jadi sisanya dilewati.
    spent: bool,
    /// Kapan gerakan terakhir datang, dan kapan terakhir pindah.
    turned: f64,
    stepped: f64,
}

impl Default for Wheel {
    fn default() -> Wheel {
        Wheel { sum: 0.0, spent: false, turned: f64::NEG_INFINITY, stepped: f64::NEG_INFINITY }
    }
}

impl Wheel {
    /// Setelah diam selama ini gerakan berikutnya dianggap usapan baru.
    const PAUSE: f64 = 0.15;
    /// Jarak dua takik roda yang masing-masing pindah satu Shorts.
    const REPEAT: f64 = 0.22;
    /// Usapan touchpad sejauh ini sudah cukup untuk pindah.
    const ENOUGH: f32 = 0.6;

    /// Gerakan sejauh `by` takik, positif ke Shorts berikutnya. Mengembalikan
    /// benar atau salah untuk pindah maju atau mundur.
    fn turn(&mut self, by: f32, now: f64) -> Option<bool> {
        if now - self.turned > Self::PAUSE || by * self.sum < 0.0 {
            (self.sum, self.spent) = (0.0, false);
        }
        self.turned = now;
        self.sum += by;
        // Roda tetikus melapor per takik, touchpad sedikit demi sedikit.
        let ready = if by.abs() > 0.99 {
            now - self.stepped >= Self::REPEAT
        } else {
            !self.spent && self.sum.abs() >= Self::ENOUGH
        };
        if !ready {
            return None;
        }
        (self.spent, self.stepped) = (true, now);
        Some(by > 0.0)
    }

    /// Membaca gerakan di bingkai ini.
    fn read(&mut self, ui: &Ui, now: f64) -> Option<bool> {
        let moves: Vec<f32> = ui.input(|input| {
            let moves = input.events.iter().filter_map(|event| match event {
                Event::MouseWheel { unit, delta, modifiers, .. } if !modifiers.ctrl && delta.y != 0.0 => {
                    Some(-delta.y / if *unit == MouseWheelUnit::Point { 50.0 } else { 1.0 })
                }
                _ => None,
            });
            moves.collect()
        });
        moves.into_iter().filter_map(|by| self.turn(by, now)).next_back()
    }
}

/// Letak bagian-bagian halamannya.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Plan {
    video: Rect,
    /// Lajur tombol di kanan videonya.
    column: Rect,
    /// Dua tombol panah.
    arrows: Rect,
    /// Lembar komentar dan deskripsi.
    sheet: Rect,
}

impl Plan {
    /// `margin` jarak video dari tepi atas dan bawah, dan `open` sejauh mana
    /// lembarnya terbuka, dari 0 sampai 1.
    fn new(area: Rect, margin: f32, open: f32) -> Plan {
        const ARROWS: Vec2 = vec2(ROUND, 2.0 * ROUND + 10.0);
        let sheet = (area.width() * 0.38).clamp(340.0, 420.0);
        // Di lebar `room`: videonya, lajurnya, tempat panahnya di ujung kanan,
        // dan apakah panahnya muat di sana.
        let place = |room: f32| {
            let widest = (room - 2.0 * MARGIN - GAP - COLUMN).max(90.0);
            let height = (area.height() - 2.0 * margin).min(widest * 16.0 / 9.0).max(160.0);
            let size = vec2(height * 9.0 / 16.0, height);
            // Di tengah, selama lajurnya masih muat di kanannya.
            let center = (room / 2.0).min(room - MARGIN - COLUMN - GAP - size.x / 2.0);
            let video = Rect::from_center_size(pos2(area.left() + center, area.center().y), size);
            // Selayar penuh videonya sampai ke tepi layar, lajurnya tidak.
            let (inner, left) = (area.shrink(MARGIN), video.right() + GAP);
            let rows = video.top().max(inner.top())..=video.bottom().min(inner.bottom());
            let column = Rect::from_x_y_ranges(left..=left + COLUMN, rows);
            let end = pos2(area.left() + room - MARGIN - ROUND / 2.0, area.center().y);
            (video, column, end, end.x - ROUND / 2.0 >= column.right() + GAP)
        };
        let (video, column, end, _) = place(area.width() - sheet * open);
        // Kalau tidak muat, panahnya pindah ke atas lajurnya.
        let (closed, opened) = (place(area.width()).3, place(area.width() - sheet).3);
        let up = if !closed {
            1.0
        } else if opened {
            0.0
        } else {
            open
        };
        let top = pos2(column.center().x, column.top() + ARROWS.y / 2.0);
        let arrows = Rect::from_center_size(end.lerp(top, up), ARROWS);
        let corner = pos2(area.right() - sheet * open, area.top());
        Plan { video, column, arrows, sheet: Rect::from_min_size(corner, vec2(sheet, area.height())) }
    }
}

/// Letak gambar berukuran `size` di bidang tegak `rect`, dan bagian gambarnya
/// yang dipakai. Yang hampir setegak bidangnya memenuhinya dan terpotong
/// sedikit. Selebihnya utuh di tengah.
fn placed(rect: Rect, size: Vec2) -> (Rect, Rect) {
    let shape = size.x * rect.height() / (size.y * rect.width()).max(0.001);
    if (0.88..1.14).contains(&shape) {
        (rect, paint::covering_uv(size, rect.size()))
    } else {
        (watch::fitted(rect, size), paint::WHOLE)
    }
}

/// Gambar sebuah Shorts: videonya, atau gambar diamnya selama videonya belum
/// datang.
struct Art<'a> {
    video: &'a Video,
    picture: Option<Picture>,
    /// Gambar kartunya, kalau dibuka dari sebuah kartu.
    card: Option<&'a Launch>,
    /// Lebar gambarnya di tempatnya.
    width: f32,
}

impl Art<'_> {
    fn paint(&self, ui: &Ui, images: &mut Images, rect: Rect, corners: CornerRadius) {
        let painter = ui.painter();
        painter.rect_filled(rect, corners, Color32::BLACK);
        let draw = |id, size: Vec2, opacity: f32| {
            let (inside, uv) = placed(rect, size);
            let corners = if inside == rect { corners } else { CornerRadius::ZERO };
            paint::texture(painter, inside, corners, id, uv, Color32::WHITE.gamma_multiply(opacity));
        };
        if let Some(picture) = self.picture {
            if placed(rect, picture.size).0 != rect {
                watch::backdrop(ui, images, rect, self.video, corners, 1.0);
            }
            return draw(picture.id, picture.size, 1.0);
        }
        let url = self.card.map_or_else(|| self.video.first_frame(), |card| card.url.clone());
        let large = images.whole(&url, self.width);
        let whole = |shown: Option<Shown>| shown.is_some_and(|shown| shown.opacity >= 1.0);
        let small = self.card.filter(|_| !whole(large)).and_then(|card| images.whole(&card.url, card.points()));
        for shown in [small, large].into_iter().flatten() {
            draw(shown.id, shown.size, shown.opacity);
        }
    }
}

/// Halaman Shorts di lembar isi. `number` nomor deretannya.
pub fn page(ui: &mut Ui, number: u64, state: &mut ViewState, cx: &mut Cx<'_>, content: &Content<'_>) {
    show(ui, number, false, state, cx, content);
}

/// Shorts selayar penuh.
pub fn full(ui: &mut Ui, number: u64, state: &mut ViewState, cx: &mut Cx<'_>, content: &Content<'_>) {
    show(ui, number, true, state, cx, content);
}

fn show(ui: &mut Ui, number: u64, full: bool, state: &mut ViewState, cx: &mut Cx<'_>, content: &Content<'_>) {
    // Videonya berhenti saat halamannya ditinggalkan, jadi tidak pernah
    // mengecil ke pojok.
    state.deck.on_page = true;
    let Some((reel, video)) = content.reel.and_then(|reel| Some((reel, reel.current()?))) else {
        return missing(ui, cx, content.reel);
    };
    let ctx = ui.ctx().clone();
    let (area, now, id) = (ui.max_rect(), gerak::now(&ctx), Id::unique("halaman-shorts"));
    if state.shorts.glide.enter(&ctx, number, reel.index) {
        state.shorts.sheet = None;
        // Hanya gambar yang sama tegaknya yang bisa berpindah dengan rapi.
        let card = state.deck.take_launch(&ctx).filter(|card| card.url == video.upright());
        state.shorts.cover = card.map(|card| Cover { id: video.id.clone(), card, since: now });
    }
    let open = gerak::ease_in_out(gerak::toward(&ctx, id.with("lembar"), state.shorts.sheet.is_some(), SHEET));
    let plan = Plan::new(area, if full { 0.0 } else { MARGIN }, open);
    let place = state.shorts.glide.place(&ctx, reel.index);
    let settled = place == reel.index as f32;
    let watching = content.watching.filter(|watching| watching.video.id == video.id);

    let reading = open > 0.0 && ui.rect_contains_pointer(plan.sheet);
    if ui.rect_contains_pointer(area)
        && !reading
        && !Popup::is_any_open(&ctx)
        && let Some(forward) = state.shorts.wheel.read(ui, now)
    {
        cx.actions.push(if forward { Action::Next } else { Action::Previous });
    }

    // Kendali tampil selama penunjuknya bergerak di atas video, atau di mana
    // saja kalau layarnya penuh.
    let gear = id.with("setelan");
    if ui.rect_contains_pointer(if full { area } else { plan.video })
        && ui.input(|input| input.pointer.delta() != Vec2::ZERO || input.pointer.any_down())
    {
        state.deck.moved = now;
    }
    let held = matches!(content.player.state, State::Paused | State::Ended) || watch::is_gear_open(&ctx, gear);
    let idle = now - state.deck.moved;
    let awake = watching.is_some() && (held || idle < watch::IDLE);
    let controls = gerak::toward(&ctx, id.with("kendali"), awake, 0.18);
    if awake && !held {
        ctx.request_repaint_after(Duration::from_secs_f64((watch::IDLE - idle).max(0.01)));
    }
    if full && !awake && content.player.state == State::Playing {
        ctx.set_cursor_icon(CursorIcon::None);
    }

    let visible = place.floor() as usize..=(place.ceil() as usize).min(reel.videos.len() - 1);
    let ground = ui.clip_rect();
    if full {
        ui.painter().rect_filled(ground, 0, Color32::BLACK);
    }
    for index in visible.clone() {
        let share = 1.0 - (index as f32 - place).abs();
        watch::backdrop(ui, cx.images, ground, &reel.videos[index], CornerRadius::ZERO, share);
    }
    let corners = if full { CornerRadius::ZERO } else { CORNERS };
    for index in visible {
        let at = plan.video.translate(vec2(0.0, (index as f32 - place) * area.height()));
        let shown = &reel.videos[index];
        if index == reel.index {
            let screen = Screen { at, corners, full, id, gear, controls, now };
            screen.show(ui, state, cx, content, shown, watching);
        } else {
            let left = content.left.filter(|(id, _)| *id == shown.id).map(|(_, picture)| picture);
            Art { video: shown, picture: left, card: None, width: at.width() }.paint(ui, cx.images, at, corners);
            facts(ui, at, corners, state, cx, shown, None);
        }
    }
    if settled && let Some(next) = reel.next() {
        // Gambar berikutnya dimuat sebelum digeser ke sana.
        let _ = cx.images.whole(&next.first_frame(), plan.video.width());
        let _ = cx.images.blurred(&widgets::thumbnail(ui, next, 160.0));
    }

    let opacity = if full { controls } else { 1.0 };
    if opacity > 0.01 {
        let mut side = ui.new_child(UiBuilder::new().max_rect(area).id_salt("samping-shorts"));
        side.multiply_opacity(opacity);
        arrows(&mut side, plan.arrows, cx, reel);
        if let Some(watching) = watching {
            taps(&mut side, plan.column, state, cx, watching);
        }
    }
    if open > 0.0 {
        let mut side = ui.new_child(UiBuilder::new().max_rect(plan.sheet).id_salt("lembar-shorts"));
        sheet(&mut side, plan.sheet, state, cx, content, watching);
    }
}

/// Shorts pertamanya masih dicari, atau tidak bisa dimuat.
fn missing(ui: &mut Ui, cx: &mut Cx<'_>, reel: Option<&Reel>) {
    let (offline, detail) = match reel.map(|reel| &reel.search) {
        None | Some(Load::Loading) => return parts::notice(ui, "Mencari Shorts", None, true),
        Some(Load::Failed { offline, detail }) => (*offline, detail.as_str()),
        Some(Load::Ready(())) => (false, ""),
    };
    parts::failure(ui, cx, "Shorts tidak bisa dimuat.", offline, detail);
}

/// Shorts yang sedang ditonton, di tempatnya pada bingkai ini.
struct Screen {
    at: Rect,
    corners: CornerRadius,
    full: bool,
    id: Id,
    /// ID tombol roda giginya.
    gear: Id,
    /// Kepekatan kendalinya, dari 0 sampai 1.
    controls: f32,
    now: f64,
}

impl Screen {
    fn show(
        &self,
        ui: &mut Ui,
        state: &mut ViewState,
        cx: &mut Cx<'_>,
        content: &Content<'_>,
        video: &Video,
        watching: Option<&Watching>,
    ) {
        let Screen { at, corners, now, .. } = *self;
        let ctx = ui.ctx().clone();
        let picture = content.picture.filter(|_| watching.is_some());
        let shown = picture.map_or(at, |picture| placed(at, picture.size).0);
        state.deck.height = (shown.size().min_elem() * ctx.pixels_per_point()).round() as u32;
        let flying = state.shorts.flying(&ctx, &video.id);
        let card = state.shorts.cover.as_ref().filter(|cover| cover.id == video.id).map(|cover| &cover.card);
        let art = Art { video, picture, card, width: at.width() };
        if let Some((from, t)) = flying {
            let between = from.lerp_towards(&at, t);
            let clip = ui.clip_rect();
            return art.paint(&watch::lifted(ui, between, corners, clip, t), cx.images, between, corners);
        }
        art.paint(ui, cx.images, at, corners);
        let Some(watching) = watching else {
            facts(ui, at, corners, state, cx, video, None);
            return;
        };

        // Di bawah semua tombol dan tulisannya.
        let response = ui.interact(at, self.id.with("layar"), Sense::click());
        if let Some(failure) = &watching.failure {
            ui.painter().rect_filled(at, corners, Color32::from_black_alpha(190));
            facts(ui, at, corners, state, cx, video, watching.details.ready());
            let (title, reason) = watch::explained(watching, failure);
            return failed(ui, at, cx, video, title, reason);
        }
        if response.double_clicked() {
            cx.actions.push(Action::SetFullscreen(!self.full));
        }
        if response.clicked() && is_active(content.player) {
            let paused = content.player.state != State::Playing;
            state.deck.signal(Some(if paused { Icon::Play } else { Icon::Pause }), "", now);
            cx.actions.push(Action::TogglePause);
        }

        let top = facts(ui, at, corners, state, cx, video, watching.details.ready());
        let lines = watch::said(&mut state.deck, content, now, watch::is_gear_open(&ctx, self.gear));
        if !lines.is_empty() {
            let room = Rect::from_min_max(pos2(at.left(), at.top() + 58.0), pos2(at.right(), top - 12.0));
            let size = (at.width() * 0.052).clamp(12.0, 28.0);
            captions::paint(ui.painter(), room, &lines, content.settings.caption_look, size);
        }
        let position = state.deck.position(content.player.position, now);
        let bar = Rect::from_min_max(pos2(at.left() + INSET, at.bottom() - LINE), at.max - vec2(INSET, 4.0));
        watch::timeline(ui, bar, at, state, cx, content, watching, &[], position, self.id, now);

        let busy = watching.opening || content.player.state == State::Waiting;
        if state.shorts.is_slow(&ctx, &video.id, busy, now) {
            ui.painter().circle_filled(at.center(), 34.0, Color32::from_black_alpha(130));
            widgets::paint_spinner(ui.painter(), at.center(), 18.0, now as f32 * 0.9, theme::WHITE);
            ctx.request_repaint();
        }
        watch::flash(ui, at, &mut state.deck, now);
        if self.controls > 0.01 {
            let mut layer = ui.new_child(UiBuilder::new().max_rect(at).id_salt("kendali-shorts"));
            layer.multiply_opacity(self.controls);
            self.controls(&mut layer, state, cx, content, watching);
        }
    }

    /// Tombol di tepi atas video: putar dan suara di kiri, lalu subtitle,
    /// setelan, dan layar penuh di kanan.
    fn controls(
        &self,
        ui: &mut Ui,
        state: &mut ViewState,
        cx: &mut Cx<'_>,
        content: &Content<'_>,
        watching: &Watching,
    ) {
        const BUTTON: f32 = 38.0;
        let Screen { at, corners, full, id, .. } = *self;
        let upper = Rect::from_min_max(at.min, pos2(at.right(), at.top() + 110.0));
        let corners = CornerRadius { sw: 0, se: 0, ..corners };
        paint::fade(ui.painter(), upper, corners, Color32::from_black_alpha(170), Side::Top);
        let middle = at.top() + 10.0 + BUTTON / 2.0;
        let button = |left: f32| Rect::from_min_size(pos2(left, middle - BUTTON / 2.0), Vec2::splat(BUTTON));

        let left = at.left() + 8.0;
        let (icon, label) = watch::toggle_face(&content.player.state);
        let active = is_active(content.player);
        let look = ButtonLook::Ghost;
        if widgets::icon_button(ui, button(left), id.with("putar"), icon, label, look, active).clicked() {
            cx.actions.push(Action::TogglePause);
        }
        // Batang suaranya hanya kalau tidak berdesakan dengan tombol di kanan.
        let slider = at.width() >= if content.sleep.is_some() { 340.0 } else { 320.0 };
        let left = watch::volume(ui, pos2(left + BUTTON + 2.0, middle), BUTTON, slider, cx, content, id);

        let mut right = at.right() - 8.0;
        let mut next = || {
            right -= BUTTON;
            button(right)
        };
        let (icon, label) =
            if full { (Icon::Shrink, "Keluar dari layar penuh") } else { (Icon::Fullscreen, "Layar penuh") };
        if widgets::icon_button(ui, next(), id.with("penuh"), icon, label, look, true).clicked() {
            cx.actions.push(Action::SetFullscreen(!full));
        }
        // Menunya di samping video, supaya subtitlenya terlihat selama diatur.
        let choosing = watch::is_choosing_sleep(ui.ctx(), self.gear, &state.deck);
        watch::gear(ui, next(), self.gear, RectAlign::RIGHT_START, state, cx, content, watching);
        if !watching.tracks.is_empty() {
            watch::captions_button(ui, next(), id.with("subtitle"), cx, content, watching);
        }
        if let Some(timer) = content.sleep {
            let room = Rect::from_min_max(pos2(left, middle - BUTTON / 2.0), pos2(right, middle + BUTTON / 2.0));
            watch::sleep_button(ui, room, self.gear, choosing, state, timer);
        }
    }
}

/// Shorts yang tidak bisa diputar: alasannya dan yang bisa dilakukan. Yang lain
/// tetap bisa digeser.
fn failed(ui: &mut Ui, at: Rect, cx: &mut Cx<'_>, video: &Video, title: &str, reason: &str) {
    let mut lines = parts::column(ui, at.shrink2(vec2(24.0, 0.0)), Align::Center);
    lines.spacing_mut().item_spacing.y = 8.0;
    lines.add_space(at.height() * 0.27);
    lines.add(parts::clamped_label(title, theme::bold(18.0), theme::TEXT, 4));
    lines.add(parts::clamped_label(reason, theme::regular(14.0), theme::MUTED, 5));
    lines.add_space(10.0);
    if widgets::pill_button(&mut lines, Some(Icon::Replay), "Coba lagi", "Coba lagi", PillLook::Primary).clicked() {
        cx.actions.push(Action::RetryVideo);
    }
    let label = "Buka di YouTube";
    if widgets::pill_button(&mut lines, Some(Icon::Outside), label, label, PillLook::Quiet).clicked() {
        cx.actions.push(Action::OpenOutside(video.address()));
    }
}

/// Kanal sebuah Shorts: dari keterangannya, atau dari daftar tempatnya
/// ditemukan.
fn channel_of(video: &Video, details: Option<&Details>) -> Option<Channel> {
    let known = details.map(|details| &details.channel).filter(|channel| !channel.id.is_empty());
    known.cloned().or_else(|| {
        let owner = &video.owner;
        let id = owner.id.clone()?;
        Some(Channel { id, name: owner.name.clone(), avatar: owner.avatar.clone(), ..Channel::default() })
    })
}

/// Kanal dan judul di dasar video, di atas garis waktunya. Judulnya membuka
/// deskripsi. Mengembalikan tepi atas tulisannya.
fn facts(
    ui: &mut Ui,
    at: Rect,
    corners: CornerRadius,
    state: &mut ViewState,
    cx: &mut Cx<'_>,
    video: &Video,
    details: Option<&Details>,
) -> f32 {
    const PHOTO: f32 = 36.0;
    let shade = Rect::from_min_max(pos2(at.left(), at.bottom() - (at.height() * 0.42).min(280.0)), at.max);
    let corners = CornerRadius { nw: 0, ne: 0, ..corners };
    paint::fade(ui.painter(), shade, corners, Color32::from_black_alpha(205), Side::Bottom);
    let id = Id::unique(("keterangan-shorts", &video.id));
    let (left, right) = (at.left() + INSET, at.right() - INSET);
    let mut bottom = at.bottom() - LINE - 6.0;
    if !video.title.is_empty() {
        let mut job = LayoutJob::simple(video.title.clone(), theme::semibold(14.5), theme::WHITE, right - left);
        job.wrap.max_rows = 2;
        job.wrap.overflow_character = Some('\u{2026}');
        let galley = ui.painter().layout_job(job);
        let area = Rect::from_min_size(pos2(left, bottom - galley.size().y), galley.size());
        let response = ui.interact(area.expand2(vec2(4.0, 3.0)), id.with("judul"), Sense::click());
        response.widget_info(|| WidgetInfo::labeled(Role::Button, true, format!("Deskripsi {}", video.title)));
        ui.painter().galley(area.min, galley, theme::WHITE);
        widgets::focus_ring(ui, &response, area.expand(4.0), 6.0);
        if response.on_hover_cursor(CursorIcon::PointingHand).on_hover_text("Deskripsi").clicked() {
            state.shorts.toggle(Sheet::About);
        }
        bottom = area.top() - 11.0;
    }

    let channel = channel_of(video, details);
    let owner = &video.owner;
    let name = channel.as_ref().map_or(owner.name.as_str(), |channel| channel.name.as_str());
    if name.is_empty() {
        return bottom;
    }
    let row = Rect::from_min_max(pos2(left, bottom - PHOTO), pos2(right, bottom));
    let galley = ui.painter().layout_no_wrap(name.to_owned(), theme::semibold(14.5), theme::WHITE);
    let follow = channel.as_ref().map_or(0.0, |channel| parts::follow_width(ui, cx, &channel.id));
    let room = row.width() - PHOTO - 10.0 - 12.0;
    // Di video yang sempit tombol berlangganannya tinggal ikonnya.
    let brief = room - follow < 80.0;
    let button = if channel.is_none() {
        0.0
    } else if brief {
        30.0
    } else {
        follow
    };
    let texts = galley.size().x.min(room - button).max(0.0);
    let area = Rect::from_min_size(row.min, vec2(PHOTO + 10.0 + texts, PHOTO));
    let response = ui.interact(area, id.with("kanal"), Sense::click());
    response.widget_info(|| WidgetInfo::labeled(Role::Button, channel.is_some(), format!("Buka kanal {name}")));
    let photo = Rect::from_min_size(row.min, Vec2::splat(PHOTO));
    let avatar = channel.as_ref().and_then(|channel| channel.avatar.as_deref()).or(owner.avatar.as_deref());
    widgets::avatar(ui, cx.images, photo, avatar, name);
    let color = if response.hovered() && channel.is_some() { theme::ACCENT } else { theme::WHITE };
    let label = Rect::from_min_max(pos2(photo.right() + 10.0, row.top()), pos2(area.right() + 2.0, row.bottom()));
    parts::text_in(ui, label, Align::Min, RichText::new(name).font(theme::semibold(14.5)).color(color));
    widgets::focus_ring(ui, &response, area.expand(2.0), PHOTO / 2.0);
    if let Some(channel) = channel {
        let spot = Rect::from_min_size(pos2(area.right() + 12.0, row.top()), vec2(button, PHOTO));
        if brief {
            let spot = Rect::from_center_size(spot.center(), Vec2::splat(button));
            parts::follow_round(ui, cx, spot, id.with("langganan"), &channel);
        } else {
            let layout = Layout::left_to_right(Align::Center);
            let mut end = ui.new_child(UiBuilder::new().max_rect(spot).id_salt(id).layout(layout));
            parts::follow_button(&mut end, cx, &channel);
        }
        if response.on_hover_cursor(CursorIcon::PointingHand).clicked() {
            cx.actions.push(Action::Go(Route::Channel(channel.id)));
        }
    }
    row.top()
}

/// Tombol ke Shorts sebelum dan sesudahnya.
fn arrows(ui: &mut Ui, rect: Rect, cx: &mut Cx<'_>, reel: &Reel) {
    let button = |top: f32| Rect::from_min_size(pos2(rect.left(), top), Vec2::splat(ROUND));
    let turns = [
        (Icon::Up, "Shorts sebelumnya", rect.top(), reel.index > 0, Action::Previous),
        (Icon::Down, "Shorts berikutnya", rect.bottom() - ROUND, true, Action::Next),
    ];
    for (icon, label, top, enabled, action) in turns {
        let id = Id::unique(("geser-shorts", label));
        if widgets::icon_button(ui, button(top), id, icon, label, ButtonLook::Soft, enabled).clicked() {
            cx.actions.push(action);
        }
    }
}

/// Tombol suka, komentar, simpan, dan salin, disusun dari dasar lajurnya.
fn taps(ui: &mut Ui, column: Rect, state: &mut ViewState, cx: &mut Cx<'_>, watching: &Watching) {
    let video = &watching.video;
    let details = watching.details.ready();
    let id = Id::unique(("tombol-shorts", &video.id));
    let mut bottom = column.bottom();
    let mut next = || {
        let center = pos2(column.center().x, bottom - TAP + ROUND / 2.0);
        bottom -= TAP + 13.0;
        center
    };

    if tap(ui, next(), id.with("salin"), Icon::Copy, "Salin", "Salin tautan", false).clicked() {
        cx.actions.push(Action::Copy { text: video.address(), note: "Tautan disalin" });
    }

    let later = cx.lists.is_later(&video.id);
    let (icon, label, name) = if later {
        (Icon::Check, "Tersimpan", "Hapus dari Tonton nanti")
    } else {
        (Icon::Clock, "Nanti", "Tonton nanti")
    };
    if tap(ui, next(), id.with("nanti"), icon, label, name, later).clicked() {
        cx.actions.push(Action::ToggleLater(video.clone()));
    }

    let named = |name: &str, count: Option<&str>| match count {
        Some(count) => format!("{name}, {count}"),
        None => name.to_owned(),
    };
    let count = details.and_then(|details| details.comment_count.as_deref());
    let label = count.unwrap_or("Komentar");
    let open = state.shorts.sheet == Some(Sheet::Comments);
    if tap(ui, next(), id.with("komentar"), Icon::Comments, label, &named("Komentar", count), open).clicked() {
        state.shorts.toggle(Sheet::Comments);
    }

    let liked = watching.liked.unwrap_or_else(|| cx.lists.is_liked(&video.id));
    let likes = details.and_then(|details| details.likes.as_deref());
    let icon = if liked { Icon::HeartFilled } else { Icon::Heart };
    let name = named(if liked { "Batal suka" } else { "Suka" }, likes);
    if tap(ui, next(), id.with("suka"), icon, likes.unwrap_or("Suka"), &name, liked).clicked() {
        cx.actions.push(Action::ToggleLike(video.clone()));
    }
}

/// Tombol bulat dengan tulisan di bawahnya. `center` tengah lingkarannya.
fn tap(ui: &mut Ui, center: Pos2, id: Id, icon: Icon, label: &str, name: &str, on: bool) -> Response {
    let circle = Rect::from_center_size(center, Vec2::splat(ROUND));
    let whole = Rect::from_center_size(pos2(center.x, circle.top() + TAP / 2.0), vec2(COLUMN, TAP));
    let response = ui.interact(whole, id, Sense::click());
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, name));
    let lit = widgets::lit(ui, &response);
    let swell = gerak::pop(ui.ctx(), id.with("nyala"), on);
    let painter = ui.painter();
    painter.circle_filled(center, ROUND / 2.0, Color32::from_white_alpha((26.0 + 26.0 * lit) as u8));
    let glyph = Rect::from_center_size(center, Vec2::splat(ROUND * 0.46 * swell));
    widgets::paint_icon(painter, glyph, icon, if on { theme::PINK } else { theme::WHITE });
    let under = pos2(center.x, circle.bottom() + 5.0);
    painter.text(under, Align2::CENTER_TOP, label, theme::semibold(12.0), theme::TEXT);
    widgets::focus_ring(ui, &response, circle, ROUND / 2.0);
    response.on_hover_cursor(CursorIcon::PointingHand).on_hover_text(name)
}

/// Lembar komentar atau deskripsi di kanan video.
fn sheet(
    ui: &mut Ui,
    rect: Rect,
    state: &mut ViewState,
    cx: &mut Cx<'_>,
    content: &Content<'_>,
    watching: Option<&Watching>,
) {
    let kind = state.shorts.last;
    let card = Rect::from_min_max(rect.min + vec2(0.0, 12.0), rect.max - Vec2::splat(12.0));
    // Menahan klik supaya tidak sampai ke yang tertutup lembarnya.
    ui.interact(card, Id::unique("alas-lembar-shorts"), Sense::click());
    paint::glow(ui.painter(), card, CORNERS, Color32::from_black_alpha(120), 30);
    ui.painter().rect_filled(card, CORNERS, theme::PANEL);
    ui.painter().rect_stroke(card, CORNERS, Stroke::new(1.0, theme::LINE), StrokeKind::Inside);

    let head = Rect::from_min_size(card.min, vec2(card.width(), 58.0));
    let close = Rect::from_center_size(pos2(head.right() - 30.0, head.center().y), Vec2::splat(34.0));
    let (title, closing) = match kind {
        Sheet::Comments => (watching.map_or_else(|| "Komentar".to_owned(), watch::comments_title), "Tutup komentar"),
        Sheet::About => ("Deskripsi".to_owned(), "Tutup deskripsi"),
    };
    let label = Rect::from_min_max(pos2(head.left() + 20.0, head.top()), pos2(close.left() - 8.0, head.bottom()));
    parts::text_in(ui, label, Align::Min, RichText::new(title).font(theme::bold(18.0)).color(theme::TEXT));
    let id = Id::unique("tutup-lembar-shorts");
    if widgets::icon_button(ui, close, id, Icon::Close, closing, ButtonLook::Clear, true).clicked() {
        state.shorts.sheet = None;
    }

    let Some(watching) = watching else { return };
    let body = Rect::from_min_max(pos2(card.left() + 20.0, head.bottom()), card.max - vec2(5.0, 2.0));
    let mut inner = ui.new_child(UiBuilder::new().max_rect(body).id_salt("isi-lembar"));
    inner.set_clip_rect(body.intersect(ui.clip_rect()));
    let list = ScrollArea::vertical().id_salt((kind, &watching.video.id)).auto_shrink([false, false]);
    list.show(&mut inner, |ui| {
        ui.set_width(body.width() - 15.0);
        ui.spacing_mut().item_spacing.y = 8.0;
        match (kind, &watching.details) {
            (_, Load::Loading) => parts::loading_more(ui),
            (Sheet::Comments, Load::Failed { .. }) => unread(ui, cx, "Komentar tidak bisa dimuat."),
            (Sheet::About, Load::Failed { .. }) => unread(ui, cx, "Deskripsinya tidak bisa dimuat."),
            (Sheet::Comments, Load::Ready(_)) => watch::comments(ui, state, cx, watching, false, false),
            (Sheet::About, Load::Ready(details)) => about(ui, state, cx, content, &watching.video, details),
        }
        ui.add_space(20.0);
    });
}

/// Isi lembarnya gagal dimuat.
fn unread(ui: &mut Ui, cx: &mut Cx<'_>, text: &str) {
    ui.label(RichText::new(text).font(theme::regular(14.0)).color(theme::MUTED));
    if parts::text_button(ui, "Coba lagi", theme::ACCENT).clicked() {
        cx.actions.push(Action::Retry);
    }
}

/// Judul lengkap, jumlah tontonan, tanggal, dan deskripsi.
fn about(ui: &mut Ui, state: &mut ViewState, cx: &mut Cx<'_>, content: &Content<'_>, video: &Video, details: &Details) {
    let title = if video.title.is_empty() { &details.title } else { &video.title };
    ui.label(RichText::new(title).font(theme::bold(16.5)).color(theme::TEXT));
    let numbers: Vec<&str> = [details.views.as_deref(), details.date.as_deref()].into_iter().flatten().collect();
    if !numbers.is_empty() {
        ui.label(RichText::new(numbers.join(" · ")).font(theme::semibold(13.5)).color(theme::MUTED));
    }
    ui.add_space(4.0);
    let text = details.description.trim();
    if text.is_empty() {
        ui.label(RichText::new("Shorts ini tanpa deskripsi.").font(theme::regular(14.0)).color(theme::MUTED));
    } else if let (Some(spot), _) = parts::rich_text(ui, text, theme::regular(14.0), theme::TEXT, None) {
        watch::follow(ui, state, cx, content, spot);
    }
}

/// Tombol papan ketik di halaman Shorts. Benar kalau tombolnya punya arti
/// sendiri di sini. Yang lain sama seperti di halaman tonton.
pub(crate) fn key(stage: &mut Stage, route: &Route, key: Key, repeat: bool, actions: &mut Vec<Action>) -> bool {
    if !matches!(route, Route::Shorts(_)) {
        return false;
    }
    match key {
        Key::ArrowDown | Key::PageDown | Key::N if repeat => {}
        Key::ArrowUp | Key::PageUp | Key::P if repeat => {}
        Key::ArrowDown | Key::PageDown | Key::N => actions.push(Action::Next),
        Key::ArrowUp | Key::PageUp | Key::P => actions.push(Action::Previous),
        Key::Escape if stage.sheet.is_some() => stage.sheet = None,
        // Shorts tidak mengecil ke pojok, dan ukurannya hanya satu.
        Key::I | Key::T => {}
        _ => return false,
    }
    true
}

#[cfg(test)]
mod tests {
    use eframe::egui::RawInput;

    use super::*;

    /// Menjalankan satu bingkai pada detik `time`.
    fn frame<T>(ctx: &Context, time: f64, mut draw: impl FnMut(&Context) -> T) -> T {
        let mut out = None;
        let input = RawInput { time: Some(time), ..RawInput::default() };
        let mut output = ctx.run_ui(input, |ui| out = Some(draw(ui.ctx())));
        output.textures_delta.clear();
        out.expect("bingkainya digambar")
    }

    #[test]
    fn one_notch_or_one_swipe_moves_one_short() {
        let mut wheel = Wheel::default();
        assert_eq!(wheel.turn(1.0, 0.0), Some(true), "satu takik");
        assert_eq!(wheel.turn(1.0, 0.1), None, "takik yang terlalu cepat");
        assert_eq!(wheel.turn(1.0, 0.25), Some(true));
        assert_eq!(wheel.turn(-1.0, 0.5), Some(false), "berbalik arah");

        // Usapan touchpad: banyak gerakan kecil, lalu sisa luncurannya.
        let mut wheel = Wheel::default();
        let steps: Vec<Option<bool>> = (0..60).map(|step| wheel.turn(0.12, step as f64 * 0.016)).collect();
        assert_eq!(steps.iter().flatten().count(), 1, "satu usapan satu Shorts");
        assert_eq!(steps[..4], [None; 4], "sentuhan ringan belum pindah");
        assert_eq!(wheel.turn(0.3, 2.0), None);
        assert_eq!(wheel.turn(0.35, 2.02), Some(true), "usapan berikutnya");
        // Berbalik arah tidak perlu menunggu luncurannya selesai.
        assert_eq!(wheel.turn(-0.4, 2.04), None);
        assert_eq!(wheel.turn(-0.4, 2.06), Some(false));
    }

    #[test]
    fn pages_glide_to_the_next_short() {
        let (ctx, mut glide) = (Context::default(), Glide::default());
        assert!(frame(&ctx, 1.0, |ctx| glide.enter(ctx, 3, 5)), "baru dibuka");
        let mut at = |time: f64, index: usize| {
            frame(&ctx, time, |ctx| {
                let opened = glide.enter(ctx, 3, index);
                assert!(!opened, "halamannya tetap terbuka");
                glide.place(ctx, index)
            })
        };
        assert_eq!(at(1.1, 5), 5.0, "langsung di tempatnya");
        assert_eq!(at(1.2, 6), 5.0, "mulai bergeser");
        let half = at(1.3, 6);
        assert!(half > 5.5 && half < 6.0, "{half}");
        // Digeser lagi di tengah jalan: disambung dari tempatnya sekarang.
        assert!((at(1.3, 7) - half).abs() < 1e-6);
        let on = at(1.35, 7);
        assert!(on > half && on < 7.0, "{on}");
        assert_eq!(at(1.7, 7), 7.0);
        assert!(frame(&ctx, 1.8, |ctx| glide.enter(ctx, 4, 0)), "deretan lain");
        assert_eq!(frame(&ctx, 1.9, |ctx| glide.place(ctx, 0)), 0.0);
    }

    #[test]
    fn everything_fits_beside_the_video() {
        let windows = [vec2(824.0, 536.0), vec2(1000.0, 736.0), vec2(1312.0, 700.0), vec2(1680.0, 1016.0)];
        for (size, margin) in windows.into_iter().flat_map(|size| [(size, 0.0), (size, MARGIN)]) {
            for open in [0.0, 0.5, 1.0] {
                let area = Rect::from_min_size(pos2(68.0, 56.0), size);
                let plan = Plan::new(area, margin, open);
                let context = format!("{size} jarak {margin} terbuka {open}: {plan:?}");
                assert!((plan.video.aspect_ratio() - 9.0 / 16.0).abs() < 1e-3, "{context}");
                assert!((plan.video.height() - size.y + 2.0 * margin).abs() < 0.01, "setinggi halamannya, {context}");
                assert!(area.contains_rect(plan.video), "{context}");
                assert!(area.shrink(MARGIN - 0.01).contains_rect(plan.column), "{context}");
                assert!(area.contains_rect(plan.arrows), "{context}");
                assert!(plan.column.right() <= plan.sheet.left() + 0.01, "{context}");
                assert!(plan.arrows.right() <= plan.sheet.left() + 0.01, "{context}");
                assert!(!plan.arrows.intersects(plan.video), "{context}");
                if open == 0.5 {
                    continue;
                }
                // Lajurnya: panah di atas kalau tidak muat di ujung kanan, dan
                // empat tombol di dasarnya.
                let taps = plan.column.bottom() - 4.0 * TAP - 3.0 * 13.0;
                assert!(!plan.arrows.intersects(plan.column) || plan.arrows.bottom() + 8.0 < taps, "{context}");
            }
        }
        let area = Rect::from_min_size(pos2(68.0, 56.0), vec2(1000.0, 736.0));
        let plan = Plan::new(area, MARGIN, 0.0);
        assert_eq!(plan.video.center(), area.center());
        assert_eq!(plan.arrows.center().y, area.center().y, "panahnya di ujung kanan");
        // Bidang yang tidak masuk akal tidak membuatnya gagal.
        Plan::new(Rect::from_min_size(pos2(0.0, 0.0), vec2(120.0, 60.0)), MARGIN, 1.0);
    }

    #[test]
    fn nearly_upright_videos_fill_the_frame() {
        let rect = Rect::from_min_size(pos2(0.0, 0.0), vec2(396.0, 704.0));
        assert_eq!(placed(rect, vec2(1080.0, 1920.0)).0, rect);
        let (at, uv) = placed(rect, vec2(1080.0, 1800.0));
        assert_eq!(at, rect);
        assert!(uv.width() < 1.0 && uv.height() == 1.0, "tepinya terpotong sedikit, {uv}");
        let (at, uv) = placed(rect, vec2(1080.0, 1080.0));
        assert_eq!((at.width(), at.height(), uv), (396.0, 396.0, paint::WHOLE), "yang persegi tetap utuh");
        assert_eq!(placed(rect, Vec2::ZERO).0, rect);
    }

    #[test]
    fn keys_move_between_shorts() {
        let (mut stage, mut actions) = (Stage::default(), Vec::new());
        let route = Route::Shorts(1);
        let mut press = |stage: &mut Stage, route: &Route, pressed: Key, repeat: bool| {
            let used = key(stage, route, pressed, repeat, &mut actions);
            (used, std::mem::take(&mut actions))
        };
        for next in [Key::ArrowDown, Key::PageDown, Key::N] {
            assert_eq!(press(&mut stage, &route, next, false), (true, vec![Action::Next]));
            assert_eq!(press(&mut stage, &route, next, true), (true, vec![]), "ditahan tidak berlari");
        }
        assert_eq!(press(&mut stage, &route, Key::ArrowUp, false), (true, vec![Action::Previous]));
        assert_eq!(press(&mut stage, &route, Key::Space, false), (false, vec![]), "sama seperti di halaman tonton");
        assert_eq!(press(&mut stage, &Route::Home, Key::ArrowDown, false), (false, vec![]));
        assert_eq!(press(&mut stage, &route, Key::Escape, false), (false, vec![]), "keluar dari layar penuh");
        stage.toggle(Sheet::Comments);
        assert_eq!(press(&mut stage, &route, Key::Escape, false), (true, vec![]));
        assert_eq!(stage.sheet, None, "lembarnya yang ditutup lebih dulu");
    }
}
