//! Halaman tonton: gambar video dengan kendalinya, keterangan, komentar,
//! antrean, dan video terkait. Juga video kecil yang tetap tampil saat halaman
//! lain dibuka, dan yang bisa digeser ke mana saja di lembar isi.

use bftx_video_core::hls::{Sound, SoundKind};
use bftx_video_core::model::{Chapter, Comment, Comments, Details, Video, clock};
use bftx_video_core::youtube::{Storyboard, showing};
use eframe::egui::{
    self, Align, Area, Color32, Context, CornerRadius, CursorIcon, Frame, Id, Key, LayerId, Layout, Margin, Modifiers,
    Order, Popup, PopupCloseBehavior, Pos2, Rect, RectAlign, RichText, Role, ScrollArea, Sense, Stroke, StrokeKind, Ui,
    UiBuilder, Vec2, WidgetInfo, lerp, pos2, vec2,
};

use crate::captions;
use crate::gerak;
use crate::images::Images;
use crate::paint::{self, Side};
use crate::parts::{self, Cx, Lane, Launch, LineLook, Spot};
use crate::player::{LIVE_EDGE, Picture, State};
use crate::sleep::{self, Choice};
use crate::theme;
use crate::view::{
    Action, Content, Failure, Load, Replies, Route, SHEET_RADIUS, ViewState, Watching, is_active, menu_frame,
};
use crate::widgets::{self, Bar, ButtonLook, Icon, PillLook};

/// Kecepatan putar yang ditawarkan.
pub const RATES: [f64; 8] = [0.25, 0.5, 0.75, 1.0, 1.25, 1.5, 1.75, 2.0];
/// Kendali menghilang setelah penunjuk diam selama ini, dalam detik.
pub(crate) const IDLE: f64 = 2.6;
/// Lama tanda di tengah video tampil, dalam detik.
const FLASH: f64 = 0.7;
/// Selama ini batang posisi memakai tujuan lompatan terakhir, karena
/// pemutarnya baru sampai di sana setelah mengunduh.
const SEEKING: f64 = 1.6;
/// Lanjutan komentar dan video terkait diminta saat sisanya tinggal setinggi
/// ini.
const AHEAD: f32 = 900.0;
const PAD: f32 = 20.0;
/// Lembar isi yang lebih sempit dari ini memakai satu lajur.
const TWO_COLUMNS: f32 = 860.0;

/// Ukuran gambar video kecil, tinggi bagian judul di bawahnya, dan jaraknya
/// dari tepi lembar isi.
const MINI_PICTURE: Vec2 = vec2(336.0, 189.0);
const MINI_FOOT: f32 = 58.0;
const MINI_MARGIN: f32 = 18.0;
/// Video kecil yang dilepas sedekat ini dari batasnya menempel ke sana.
const MINI_SNAP: f32 = 40.0;
/// Setelah dilepas, video kecil masih terbawa gerakan penunjuk selama ini,
/// dalam detik.
const MINI_THROW: f32 = 0.1;

/// Tempat gambar videonya.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Place {
    /// Di lajur kiri halaman tonton.
    Page,
    /// Selebar lembar isi.
    Wide,
    /// Seluruh layar.
    Full,
    /// Kecil di atas halaman lain.
    Mini,
}

impl Place {
    fn corners(self) -> CornerRadius {
        match self {
            Place::Page => CornerRadius::same(16),
            // Bagian bawahnya menyambung dengan judul videonya.
            Place::Mini => CornerRadius { nw: 14, ne: 14, sw: 0, se: 0 },
            Place::Wide | Place::Full => CornerRadius::ZERO,
        }
    }
}

/// Gambar video yang digambar di sebuah tempat.
#[derive(Clone, Copy)]
struct Seen {
    place: Place,
    rect: Rect,
    corners: CornerRadius,
    /// Bingkai saat digambar, dan nomor urut videonya di [`Deck::turn`].
    frame: u64,
    turn: u64,
}

impl Seen {
    /// Digambar di bingkai `frame` atau sebelumnya persis, untuk video yang
    /// sama.
    fn is_fresh(&self, frame: u64, turn: u64) -> bool {
        self.frame + 1 >= frame && self.turn == turn
    }
}

/// Gambar video yang sedang berpindah tempat.
struct Flight {
    from: Rect,
    corners: CornerRadius,
    to: Place,
    since: f64,
    /// Bidang jendela yang boleh dilewatinya.
    clip: Rect,
}

/// Video kecil yang sedang digeser atau meluncur ke tempatnya.
#[derive(Default)]
struct Mini {
    /// Jarak dari sudut kiri atasnya ke tempat penunjuk memegangnya.
    grip: Option<Vec2>,
    /// Dari mana dan sejak kapan meluncurnya.
    glide: Option<(Pos2, f64)>,
    /// Sejak kapan tampil, untuk memudar masuk.
    since: f64,
}

/// Halaman di menu roda gigi.
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
enum Menu {
    #[default]
    Main,
    Quality,
    Speed,
    /// Suara asli dan dub.
    Sound,
    Captions,
    /// Tampilan subtitle.
    Look,
    /// Timer tidur.
    Sleep,
}

/// Tanda singkat di tengah video sesudah sebuah tombol ditekan.
struct Flash {
    icon: Option<Icon>,
    text: String,
    at: f64,
}

/// Keadaan kendali video yang bertahan antar bingkai.
#[derive(Default)]
pub struct Deck {
    /// Gambar video cukup terlihat di halamannya pada bingkai ini.
    pub on_page: bool,
    /// Halaman tontonnya cukup lebar untuk memilih antara dua ukuran video.
    pub can_widen: bool,
    /// Tinggi gambar video di layar dalam piksel, untuk kualitas otomatis.
    pub height: u32,
    /// Kapan penunjuk terakhir bergerak di atas video.
    pub(crate) moved: f64,
    /// Tujuan lompatan terakhir dan kapan dimintanya.
    sought: Option<(f64, f64)>,
    flash: Option<Flash>,
    menu: Menu,
    /// Halaman tonton digulung ke atas pada bingkai berikutnya.
    pub to_top: bool,
    /// Video kecil di pojok halaman tonton disembunyikan pengguna, sampai
    /// videonya terlihat lagi di halamannya.
    pub put_away: bool,
    /// Video di antrean yang terakhir digulung ke tempat terlihat.
    queue_at: Option<usize>,
    /// Bertambah tiap kali video lain dibuka.
    turn: u64,
    /// Gambarnya di halaman tonton dan di video kecil, terakhir kali digambar.
    page_seen: Option<Seen>,
    mini_seen: Option<Seen>,
    flight: Option<Flight>,
    /// Gambar yang diklik untuk membuka videonya, dan bingkai saat diklik.
    launch: Option<(Launch, u64)>,
    /// Gambar itu, dipakai selama gambar sampul yang besar belum dimuat.
    cover: Option<Launch>,
    mini: Mini,
}

impl Deck {
    /// Dipanggil saat video lain dibuka.
    pub fn reset(&mut self) {
        self.sought = None;
        self.flash = None;
        self.menu = Menu::Main;
        self.to_top = true;
        self.queue_at = None;
        self.turn += 1;
        self.flight = None;
        self.cover = None;
    }

    /// Mencatat gambar yang diklik di bingkai ini untuk membuka videonya.
    pub(crate) fn launched(&mut self, ctx: &Context, launch: Launch) {
        self.launch = Some((launch, ctx.cumulative_frame_nr()));
    }

    /// Letak gambar videonya di bingkai terakhir, termasuk selagi berpindah.
    pub fn picture_rect(&self) -> Option<Rect> {
        let seen = [self.page_seen, self.mini_seen].into_iter().flatten().max_by_key(|seen| seen.frame);
        seen.map(|seen| seen.rect)
    }

    /// Gambar yang diklik di bingkai lalu untuk membuka videonya.
    pub(crate) fn take_launch(&mut self, ctx: &Context) -> Option<Launch> {
        let frame = ctx.cumulative_frame_nr();
        self.launch.take().filter(|(_, at)| at + 1 >= frame).map(|(launch, _)| launch)
    }

    /// Tampilan subtitle sedang diatur di menu roda gigi.
    pub(crate) fn is_styling(&self) -> bool {
        self.menu == Menu::Look
    }

    /// Memulai perpindahan gambar ke halaman tonton, kalau di bingkai lalu
    /// gambarnya masih di tempat lain atau baru saja diklik di sebuah kartu.
    fn enter_page(&mut self, ctx: &Context, place: Place, clip: Rect) {
        let frame = ctx.cumulative_frame_nr();
        let launch = self.take_launch(ctx);
        let page = self.page_seen.filter(|seen| seen.is_fresh(frame, self.turn));
        if page.is_some_and(|seen| seen.place == place) {
            return;
        }
        let mini = self.mini_seen.filter(|seen| seen.is_fresh(frame, self.turn));
        let from = match (page.or(mini), launch) {
            (Some(seen), _) => Some((seen.rect, seen.corners)),
            (None, Some(launch)) => {
                let from = (covering(launch.rect), CornerRadius::same(launch.radius));
                self.cover = Some(launch);
                Some(from)
            }
            (None, None) => None,
        };
        self.flight = from.map(|(from, corners)| Flight { from, corners, to: place, since: gerak::now(ctx), clip });
    }

    /// Memulai munculnya video kecil. Gambarnya berpindah dari halaman tonton
    /// yang baru saja ditinggalkan. Kalau halamannya hanya tergulung
    /// (`reading`), video kecilnya memudar masuk.
    fn enter_mini(&mut self, ctx: &Context, reading: bool, clip: Rect) {
        let (frame, now) = (ctx.cumulative_frame_nr(), gerak::now(ctx));
        if self.mini_seen.is_some_and(|seen| seen.frame + 1 >= frame) {
            return;
        }
        let page = self.page_seen.filter(|seen| !reading && seen.is_fresh(frame, self.turn));
        self.mini = Mini { since: now, ..Mini::default() };
        self.flight =
            page.map(|seen| Flight { from: seen.rect, corners: seen.corners, to: Place::Mini, since: now, clip });
    }

    /// Letak, lengkung sudut, dan kemajuan gambar yang sedang berpindah ke
    /// `rect`. Kosong kalau gambarnya sudah di tempatnya.
    fn flying(&mut self, ctx: &Context, place: Place, rect: Rect) -> Option<(Rect, CornerRadius, f32)> {
        let flight = self.flight.as_ref().filter(|flight| flight.to == place)?;
        let t = gerak::linear(ctx, flight.since, gerak::FLIGHT);
        if t >= 1.0 {
            self.flight = None;
            return None;
        }
        let t = gerak::ease_in_out(t);
        // Sudut atas gambar selebar lembar isi ikut lengkung lembarnya.
        let corners = match place {
            Place::Wide => CornerRadius { nw: SHEET_RADIUS, ne: SHEET_RADIUS, sw: 0, se: 0 },
            _ => place.corners(),
        };
        Some((flight.from.lerp_towards(&rect, t), mix_corners(flight.corners, corners, t), t))
    }

    pub(crate) fn signal(&mut self, icon: Option<Icon>, text: impl Into<String>, now: f64) {
        self.flash = Some(Flash { icon, text: text.into(), at: now });
    }

    /// Posisi untuk ditampilkan: tujuan lompatan selama pemutarnya belum
    /// sampai, lalu posisi pemutarnya.
    pub(crate) fn position(&mut self, player: f64, now: f64) -> f64 {
        match self.sought {
            Some((to, at)) if now - at < SEEKING && (player - to).abs() > 1.0 => to,
            Some(_) => {
                self.sought = None;
                player
            }
            None => player,
        }
    }

    fn seek(&mut self, to: f64, now: f64, actions: &mut Vec<Action>) {
        self.sought = Some((to, now));
        actions.push(Action::Seek(to));
    }
}

/// Lengkung sudut di antara `from` dan `to`.
fn mix_corners(from: CornerRadius, to: CornerRadius, t: f32) -> CornerRadius {
    let mix = |from: u8, to: u8| lerp(f32::from(from)..=f32::from(to), t).round() as u8;
    CornerRadius { nw: mix(from.nw, to.nw), ne: mix(from.ne, to.ne), sw: mix(from.sw, to.sw), se: mix(from.se, to.se) }
}

/// Bidang 16:9 terkecil yang menutupi `rect`, untuk gambar yang di kartunya
/// terpotong.
fn covering(rect: Rect) -> Rect {
    let scale = (rect.width() / 16.0).max(rect.height() / 9.0);
    Rect::from_center_size(rect.center(), vec2(16.0, 9.0) * scale)
}

/// Bidang yang boleh ditempati sudut kiri atas video kecil berukuran `size`.
fn mini_room(sheet: Rect, size: Vec2) -> Rect {
    let min = sheet.min + Vec2::splat(MINI_MARGIN);
    Rect::from_min_max(min, (sheet.max - size - Vec2::splat(MINI_MARGIN)).max(min))
}

/// Letak video kecil menurut pengaturannya.
fn mini_rest(room: Rect, place: [f32; 2]) -> Pos2 {
    let at = |from: f32, to: f32, share: f32| lerp(from..=to, share.clamp(0.0, 1.0));
    pos2(at(room.left(), room.right(), place[0]), at(room.top(), room.bottom(), place[1]))
}

/// Pengaturan untuk video kecil yang dilepas di `at`. Yang dekat dengan
/// batasnya menempel ke sana, supaya mudah ditaruh rapi di tepi atau pojok.
fn mini_share(room: Rect, at: Pos2) -> [f32; 2] {
    let share = |at: f32, from: f32, to: f32| {
        if at - from < MINI_SNAP.min((to - from) / 2.0) {
            0.0
        } else if to - at < MINI_SNAP {
            1.0
        } else {
            (at - from) / (to - from)
        }
    };
    [share(at.x, room.left(), room.right()), share(at.y, room.top(), room.bottom())]
}

/// Bidang terbesar berbandingan `size` yang muat di tengah `rect`.
pub(crate) fn fitted(rect: Rect, size: Vec2) -> Rect {
    if size.x <= 0.0 || size.y <= 0.0 {
        return rect;
    }
    let scale = (rect.width() / size.x).min(rect.height() / size.y);
    let shown = size * scale;
    // Selisih sampai seperseratus, misalnya video 1918 x 1080 atau 846 x 480,
    // dianggap pas. Tarikannya tidak terlihat, garis hitam tipis di tepi
    // terlihat.
    let snap = |inner: f32, outer: f32| if outer - inner < (outer * 0.01).max(1.5) { outer } else { inner };
    let shown = vec2(snap(shown.x, rect.width()), snap(shown.y, rect.height()));
    // Yang pas dikembalikan apa adanya. Dihitung ulang dari tengahnya, angkanya
    // bisa bergeser sedikit dan gambarnya dikira tidak memenuhi bidangnya.
    if shown == rect.size() { rect } else { Rect::from_center_size(rect.center(), shown) }
}

/// Gambar videonya, atau gambar sampulnya selama videonya belum datang.
struct Art<'a> {
    video: &'a Video,
    picture: Option<Picture>,
    /// Gambar kecil yang sudah dimuat, pengganti sampul besar yang belum.
    cover: Option<&'a Launch>,
    /// Ukuran gambarnya setelah sampai di tempatnya. Gambar sampul dimuat
    /// untuk ukuran ini, juga selagi berpindah.
    size: Vec2,
    /// Seberapa redup sampulnya, 0 sampai 1.
    dim: f32,
    /// Sisi yang tidak terisi gambar diberi latar kabur.
    backdrop: bool,
}

impl Art<'_> {
    fn paint(&self, ui: &Ui, images: &mut Images, rect: Rect, radius: CornerRadius) {
        let painter = ui.painter();
        painter.rect_filled(rect, radius, Color32::BLACK);
        let inside = fitted(rect, self.picture.map_or(vec2(16.0, 9.0), |picture| picture.size));
        let corners = if inside == rect { radius } else { CornerRadius::ZERO };
        if self.backdrop && inside.width() < rect.width() - 24.0 {
            backdrop(ui, images, rect, self.video, radius, 1.0);
        }
        if let Some(picture) = self.picture {
            paint::texture(painter, inside, corners, picture.id, paint::WHOLE, Color32::WHITE);
            return;
        }
        let url = widgets::thumbnail(ui, self.video, self.size.x);
        let large = images.whole(&url, self.size.x * 9.0 / 16.0);
        if large.is_none_or(|large| large.opacity < 1.0) {
            let small = self.cover.and_then(|cover| images.whole(&cover.url, cover.points()));
            match small {
                Some(small) => widgets::paint_picture(painter, inside, small, corners, 0.0),
                None => {
                    painter.rect_filled(inside, corners, theme::SURFACE);
                }
            }
        }
        if let Some(large) = large {
            widgets::paint_picture(painter, inside, large, corners, 0.0);
        }
        painter.rect_filled(inside, corners, Color32::from_black_alpha((120.0 * self.dim) as u8));
    }
}

/// Menggambar video dan kendalinya di `rect`.
pub fn screen(ui: &mut Ui, rect: Rect, state: &mut ViewState, cx: &mut Cx<'_>, content: &Content<'_>, place: Place) {
    let Some(watching) = content.watching else { return };
    let ctx = ui.ctx().clone();
    let now = gerak::now(&ctx);
    let radius = place.corners();
    let shown = fitted(rect, content.picture.map_or(vec2(16.0, 9.0), |picture| picture.size));
    // Kualitas dinamai menurut sisi pendeknya, juga untuk video tegak.
    state.deck.height = (shown.size().min_elem() * ctx.pixels_per_point()).round() as u32;

    // Gambar yang sedang berpindah digambar di lapis atas, melewati isi
    // halamannya. Kendalinya baru muncul setelah gambarnya sampai.
    let clip = state.deck.flight.as_ref().map_or(Rect::EVERYTHING, |flight| flight.clip);
    let flying = state.deck.flying(&ctx, place, rect).filter(|_| watching.failure.is_none());
    let art = Art {
        video: &watching.video,
        picture: content.picture,
        cover: state.deck.cover.as_ref(),
        size: shown.size(),
        dim: flying.map_or(1.0, |(_, _, t)| t),
        backdrop: place != Place::Full,
    };
    let (at, corners) = match flying {
        Some((at, corners, t)) => {
            art.paint(&lifted(ui, at, corners, clip, t), cx.images, at, corners);
            (at, corners)
        }
        None => {
            art.paint(ui, cx.images, rect, radius);
            (rect, radius)
        }
    };
    let seen = Some(Seen { place, rect: at, corners, frame: ctx.cumulative_frame_nr(), turn: state.deck.turn });
    match place {
        Place::Page | Place::Wide => state.deck.page_seen = seen,
        Place::Mini => state.deck.mini_seen = seen,
        Place::Full => {}
    }

    // Klik pada video kecil diurus kartunya, yang juga bisa digeser.
    let id = Id::unique(("layar-video", place));
    let small = place == Place::Mini;
    let response = ui.interact(rect, id, if small { Sense::hover() } else { Sense::click() });
    if response.contains_pointer() && ui.input(|input| input.pointer.delta() != Vec2::ZERO || input.pointer.any_down())
    {
        state.deck.moved = now;
    }
    if let Some(failure) = &watching.failure {
        return failed(ui, rect, radius, cx, watching, failure, place);
    }

    let gear = id.with("setelan");
    let menu_open = is_gear_open(&ctx, gear);
    let resting = content.player.state != State::Playing;
    let idle = now - state.deck.moved;
    let awake = resting || menu_open || idle < IDLE;
    let opacity = gerak::toward(&ctx, id.with("kendali"), awake && flying.is_none(), 0.18);
    if flying.is_some() {
        return;
    }
    // Bayangan di belakang kendali digambar sebelum subtitlenya, supaya warna
    // hurufnya tidak ikut gelap.
    if opacity > 0.01 && !small && content.countdown.is_none() {
        shades(ui, rect, place, opacity);
    }
    let lines = said(&mut state.deck, content, now, menu_open);
    spoken(ui, rect, &lines, content, place, opacity);
    if small {
        return;
    }

    if response.double_clicked() {
        cx.actions.push(Action::SetFullscreen(!content.fullscreen));
    }
    if response.clicked() && is_active(content.player) {
        let paused = content.player.state != State::Playing;
        state.deck.signal(Some(if paused { Icon::Play } else { Icon::Pause }), "", now);
        cx.actions.push(Action::TogglePause);
    }

    if awake && !resting && !menu_open {
        ctx.request_repaint_after(std::time::Duration::from_secs_f64((IDLE - idle).max(0.01)));
    }
    if !awake && place == Place::Full {
        ctx.set_cursor_icon(CursorIcon::None);
    }

    if let Some((next, left)) = content.countdown {
        return up_next(ui, rect, radius, cx, next, left);
    }
    if content.player.state == State::Ended {
        ended(ui, rect, radius, cx, id);
    } else if watching.opening || content.player.state == State::Waiting {
        let turn = now as f32 * 0.9;
        ui.painter().circle_filled(rect.center(), 34.0, Color32::from_black_alpha(130));
        widgets::paint_spinner(ui.painter(), rect.center(), 18.0, turn, theme::WHITE);
        ctx.request_repaint();
    }
    flash(ui, rect, &mut state.deck, now);
    if opacity > 0.01 {
        let mut layer = ui.new_child(UiBuilder::new().max_rect(rect).id_salt(id.with("lapis")));
        layer.multiply_opacity(opacity);
        controls(&mut layer, rect, state, cx, content, watching, place, id, now);
    }
}

/// Lapis di atas isi halamannya untuk gambar yang sedang berpindah, dengan
/// bayangan di bawahnya. `at` letak gambarnya setelah sejauh `t`, dari 0
/// sampai 1.
pub(crate) fn lifted(ui: &mut Ui, at: Rect, corners: CornerRadius, clip: Rect, t: f32) -> Ui {
    let layer = LayerId::new(Order::Middle, Id::unique("video-berpindah"));
    let mut above = ui.new_child(UiBuilder::new().max_rect(at).layer_id(layer));
    above.set_opacity(1.0);
    above.set_clip_rect(clip.intersect(ui.ctx().content_rect()));
    let shade = Color32::from_black_alpha((150.0 * (std::f32::consts::PI * t).sin()) as u8);
    paint::glow(above.painter(), at, corners, shade, 36);
    above
}

/// Latar video yang tidak selebar bidangnya, misalnya Shorts: gambarnya
/// sendiri, dikaburkan. `share` kepekatannya, dari 0 sampai 1.
pub(crate) fn backdrop(ui: &Ui, images: &mut Images, rect: Rect, video: &Video, radius: CornerRadius, share: f32) {
    let url = widgets::thumbnail(ui, video, 160.0);
    if let Some(shown) = images.blurred(&url) {
        let uv = paint::covering_uv(vec2(1.0, 1.0), rect.size());
        let tint = Color32::WHITE.gamma_multiply(0.42 * share * shown.opacity);
        paint::texture(ui.painter(), rect, radius, shown.id, uv, tint);
    }
}

/// Tanda di tengah video yang membesar lalu memudar.
pub(crate) fn flash(ui: &Ui, rect: Rect, deck: &mut Deck, now: f64) {
    let Some(flash) = &deck.flash else { return };
    let age = now - flash.at;
    if age >= FLASH {
        deck.flash = None;
        return;
    }
    ui.ctx().request_repaint();
    let share = (age / FLASH) as f32;
    let opacity = (1.0 - share).powf(0.7);
    let ink = theme::WHITE.gamma_multiply(opacity);
    let back = Color32::from_black_alpha((150.0 * opacity) as u8);
    let painter = ui.painter();
    if let Some(icon) = flash.icon {
        let radius = 30.0 + 10.0 * share;
        painter.circle_filled(rect.center(), radius, back);
        widgets::paint_icon(painter, Rect::from_center_size(rect.center(), Vec2::splat(radius)), icon, ink);
    }
    if !flash.text.is_empty() {
        let galley = painter.layout_no_wrap(flash.text.clone(), theme::semibold(17.0), ink);
        let size = galley.size() + vec2(32.0, 18.0);
        let center = pos2(rect.center().x, rect.top() + rect.height() * 0.16);
        let area = Rect::from_center_size(center, size);
        painter.rect_filled(area, size.y / 2.0, back);
        painter.galley(area.min + vec2(16.0, 9.0), galley, ink);
    }
}

/// Baris subtitle yang sedang diucapkan. Selama tampilannya diatur di menu
/// yang terbuka, contohnya yang ditulis selagi tidak ada yang diucapkan.
pub(crate) fn said<'a>(deck: &mut Deck, content: &Content<'a>, now: f64, menu_open: bool) -> Vec<&'a str> {
    let Some(watching) = content.watching else { return Vec::new() };
    let mut lines: Vec<&str> = match &watching.cues {
        Load::Ready(cues) if content.settings.captions && watching.track.is_some() => {
            let position = deck.position(content.player.position, now);
            showing(cues, position).into_iter().flat_map(|cue| cue.text.lines()).collect()
        }
        _ => Vec::new(),
    };
    if lines.is_empty() && menu_open && deck.is_styling() {
        lines.push(captions::SAMPLE);
    }
    lines
}

/// Menulis subtitle di atas video. Menjauh dari tepi gambar selama kendalinya
/// tampil, sejauh `raised` dari 0 sampai 1.
fn spoken(ui: &Ui, rect: Rect, lines: &[&str], content: &Content<'_>, place: Place, raised: f32) {
    if lines.is_empty() {
        return;
    }
    let below = if rect.width() < 420.0 { 12.0 } else { 26.0 + 62.0 * raised };
    let above = match place {
        // Di bawah pegangan kartunya.
        Place::Mini => 20.0,
        // Di bawah judul videonya.
        Place::Full => 26.0 + 74.0 * raised,
        Place::Page | Place::Wide => 22.0,
    };
    let room = Rect::from_min_max(rect.min + vec2(0.0, above), rect.max - vec2(0.0, below));
    let size = (rect.height() * 0.041).clamp(12.0, 36.0);
    captions::paint(ui.painter(), room, lines, content.settings.caption_look, size);
}

/// YouTube menolak memutarnya karena ini video anak. Keterangan videonya bisa
/// datang belakangan, jadi dilihat saat digambar.
fn is_for_kids(watching: &Watching, failure: &Failure) -> bool {
    failure.unexplained && watching.details.ready().is_some_and(|details| details.for_kids)
}

/// Judul dan alasan kenapa videonya tidak bisa diputar.
pub(crate) fn explained<'a>(watching: &Watching, failure: &'a Failure) -> (&'static str, &'a str) {
    if is_for_kids(watching, failure) {
        (
            "Video khusus anak-anak tidak bisa diputar di sini",
            "YouTube hanya memutarnya di situs dan aplikasinya sendiri.",
        )
    } else {
        ("Video ini tidak bisa diputar di sini", failure.reason.as_str())
    }
}

/// Video tidak bisa diputar: alasannya dan yang bisa dilakukan.
fn failed(
    ui: &mut Ui,
    rect: Rect,
    radius: CornerRadius,
    cx: &mut Cx<'_>,
    watching: &Watching,
    failure: &Failure,
    place: Place,
) {
    let (title, reason) = explained(watching, failure);
    ui.painter().rect_filled(rect, radius, Color32::from_black_alpha(200));
    if place == Place::Mini {
        let short = if is_for_kids(watching, failure) { title } else { reason };
        let mut area = parts::column(ui, rect.shrink2(vec2(36.0, 16.0)), Align::Center);
        area.add_space(rect.height() * 0.28);
        area.add(parts::clamped_label(short, theme::semibold(13.5), theme::TEXT, 3));
        return;
    }
    let mut area = parts::column(ui, rect.shrink(24.0), Align::Center);
    area.spacing_mut().item_spacing.y = 6.0;
    area.add_space((rect.height() * 0.5 - 90.0).max(8.0));
    area.label(RichText::new(title).font(theme::bold(20.0)).color(theme::TEXT));
    area.scope(|ui| {
        ui.set_max_width(520.0);
        ui.label(RichText::new(reason).font(theme::regular(14.5)).color(theme::MUTED));
    });
    area.add_space(12.0);
    // Dua tombol berdampingan di tengah.
    let row = Rect::from_center_size(pos2(rect.center().x, area.cursor().top() + 21.0), vec2(330.0, 42.0));
    let mut buttons = area.new_child(UiBuilder::new().max_rect(row).layout(Layout::left_to_right(Align::Center)));
    buttons.spacing_mut().item_spacing.x = 10.0;
    if widgets::pill_button(&mut buttons, Some(Icon::Replay), "Coba lagi", "Coba lagi", PillLook::Primary).clicked() {
        cx.actions.push(Action::RetryVideo);
    }
    let label = "Buka di YouTube";
    if widgets::pill_button(&mut buttons, Some(Icon::Outside), label, label, PillLook::Quiet).clicked() {
        cx.actions.push(Action::OpenOutside(watching.video.address()));
    }
}

/// Video selesai dan tidak ada yang menyusul.
fn ended(ui: &mut Ui, rect: Rect, radius: CornerRadius, cx: &mut Cx<'_>, id: Id) {
    ui.painter().rect_filled(rect, radius, Color32::from_black_alpha(140));
    let button = Rect::from_center_size(rect.center(), Vec2::splat(76.0));
    if widgets::icon_button(ui, button, id.with("ulang"), Icon::Replay, "Putar lagi", ButtonLook::Primary, true)
        .clicked()
    {
        cx.actions.push(Action::TogglePause);
    }
}

/// Hitungan mundur ke video berikutnya.
fn up_next(ui: &mut Ui, rect: Rect, radius: CornerRadius, cx: &mut Cx<'_>, next: &Video, left: f64) {
    ui.painter().rect_filled(rect, radius, Color32::from_black_alpha(205));
    ui.ctx().request_repaint_after(std::time::Duration::from_millis(100));
    let picture = vec2(272.0, 153.0);
    let height = picture.y + 150.0;
    let small = rect.height() < height + 20.0;
    let area = Rect::from_center_size(rect.center(), vec2(rect.width().min(460.0), height.min(rect.height() - 12.0)));
    let mut lines = parts::column(ui, area, Align::Center);
    lines.spacing_mut().item_spacing.y = 6.0;
    let text = format!("Video berikutnya dalam {} detik", left.ceil().max(1.0) as u32);
    lines.label(RichText::new(text).font(theme::regular(14.5)).color(theme::MUTED));
    if !small {
        lines.add_space(4.0);
        let (at, _) = lines.allocate_exact_size(picture, Sense::hover());
        let url = widgets::thumbnail(&lines, next, picture.x);
        widgets::picture(&lines, cx.images, at, Some(&url), widgets::PICTURE_RADIUS);
        lines.add_space(4.0);
    }
    lines.add(parts::clamped_label(&next.title, theme::semibold(17.0), theme::TEXT, 1));
    lines.add_space(8.0);
    let row = Rect::from_center_size(pos2(rect.center().x, lines.cursor().top() + 21.0), vec2(276.0, 42.0));
    let mut buttons = lines.new_child(UiBuilder::new().max_rect(row).layout(Layout::left_to_right(Align::Center)));
    buttons.spacing_mut().item_spacing.x = 10.0;
    let label = "Putar sekarang";
    if widgets::pill_button(&mut buttons, Some(Icon::Play), label, label, PillLook::Primary).clicked() {
        cx.actions.push(Action::Next);
    }
    if widgets::pill_button(&mut buttons, None, "Batal", "Batal", PillLook::Quiet).clicked() {
        cx.actions.push(Action::StopCountdown);
    }
}

/// Bayangan di tepi video, supaya kendali di atasnya terbaca.
fn shades(ui: &Ui, rect: Rect, place: Place, opacity: f32) {
    let corners = if place == Place::Page { CornerRadius { nw: 0, ne: 0, sw: 16, se: 16 } } else { CornerRadius::ZERO };
    let shade = |alpha: f32| Color32::from_black_alpha((alpha * opacity) as u8);
    let lower = Rect::from_min_max(pos2(rect.left(), rect.bottom() - 150.0_f32.min(rect.height())), rect.max);
    paint::fade(ui.painter(), lower, corners, shade(215.0), Side::Bottom);
    if place == Place::Full {
        let upper = Rect::from_min_max(rect.min, pos2(rect.right(), rect.top() + 120.0));
        paint::fade(ui.painter(), upper, 0, shade(190.0), Side::Top);
    }
}

/// Batang posisi dan tombol-tombol di dasar video.
#[expect(clippy::too_many_arguments, reason = "semuanya milik satu gambar yang sama")]
fn controls(
    ui: &mut Ui,
    rect: Rect,
    state: &mut ViewState,
    cx: &mut Cx<'_>,
    content: &Content<'_>,
    watching: &Watching,
    place: Place,
    id: Id,
    now: f64,
) {
    let full = place == Place::Full;
    if full {
        let texts = Rect::from_min_max(rect.min + vec2(28.0, 22.0), pos2(rect.right() - 28.0, rect.top() + 90.0));
        let mut lines = parts::column(ui, texts, Align::Min);
        lines.spacing_mut().item_spacing.y = 3.0;
        lines.add(parts::plain_label(RichText::new(&watching.video.title).font(theme::bold(21.0)).color(theme::WHITE)));
        let owner = RichText::new(&watching.video.owner.name).font(theme::regular(14.5));
        lines.add(parts::plain_label(owner.color(theme::WHITE.gamma_multiply(0.8))));
    }

    let player = content.player;
    let active = is_active(player);
    let side = if full { 26.0 } else { 14.0 };
    let button = if full { 44.0 } else { 38.0 };
    let center = rect.bottom() - 10.0 - button / 2.0;
    let chapters = watching.details.ready().map_or(&[][..], |details| details.chapters.as_slice());
    let position = state.deck.position(player.position, now);

    let bar = Rect::from_min_max(
        pos2(rect.left() + side, center - button / 2.0 - 20.0),
        pos2(rect.right() - side, center - button / 2.0),
    );
    let shown = timeline(ui, bar, rect, state, cx, content, watching, chapters, position, id, now);

    // Sisi kiri: putar, lanjut, suara, waktu, dan bab.
    let mut left = rect.left() + side - 6.0;
    let mut place_button = |ui: &mut Ui, salt: &str, icon: Icon, label: &str, enabled: bool| {
        let area = Rect::from_center_size(pos2(left + button / 2.0, center), Vec2::splat(button));
        left += button + 2.0;
        widgets::icon_button(ui, area, id.with(salt), icon, label, ButtonLook::Ghost, enabled).clicked()
    };
    let (icon, label) = toggle_face(&player.state);
    if place_button(ui, "putar", icon, label, active) {
        cx.actions.push(Action::TogglePause);
    }
    if content.queue.previous().is_some() && place_button(ui, "sebelumnya", Icon::Previous, "Video sebelumnya", true) {
        cx.actions.push(Action::Previous);
    }
    if place_button(ui, "berikutnya", Icon::Next, "Video berikutnya", true) {
        cx.actions.push(Action::Next);
    }
    left += 2.0;
    left = volume(ui, pos2(left, center), button, true, cx, content, id);
    left += 12.0;

    let painter = ui.painter().clone();
    let ink = theme::WHITE;
    let time_font = theme::regular(if full { 15.0 } else { 14.0 });
    if player.live {
        // Di ujung siaran titiknya menyala. Kalau tertinggal, mengekliknya
        // kembali ke ujung.
        let edge = player.length - position < LIVE_EDGE;
        let galley = painter.layout_no_wrap("LIVE".to_owned(), theme::semibold(13.0), ink);
        let area = Rect::from_min_size(pos2(left, center - 14.0), vec2(galley.size().x + 30.0, 28.0));
        let response = ui.interact(area, id.with("ujung"), Sense::click());
        let label = if edge { "Siaran langsung" } else { "Kembali ke siaran terkini" };
        response.widget_info(|| WidgetInfo::labeled(Role::Button, !edge, label));
        painter.circle_filled(pos2(area.left() + 10.0, center), 4.5, if edge { theme::PINK } else { theme::FAINT });
        painter.galley(pos2(area.left() + 20.0, center - galley.size().y / 2.0), galley, ink);
        if !edge && response.on_hover_cursor(CursorIcon::PointingHand).on_hover_text(label).clicked() {
            state.deck.seek(player.length, now, cx.actions);
        }
        left = area.right() + 6.0;
        if !edge {
            let behind = format!("-{}", clock((player.length - shown).max(0.0) as u64));
            left = paint::time(&painter, pos2(left, center), &behind, &time_font, ink.gamma_multiply(0.75)) + 8.0;
        }
    } else if player.length > 0.0 {
        let at = clock(shown.max(0.0) as u64);
        left = paint::time(&painter, pos2(left, center), &at, &time_font, ink) + 4.0;
        let color = ink.gamma_multiply(0.7);
        let galley = painter.layout_no_wrap(format!("/ {}", clock(player.length as u64)), time_font, color);
        let size = galley.size();
        painter.galley(pos2(left, center - size.y / 2.0), galley, color);
        left += size.x + 10.0;
    }

    // Sisi kanan, dari pojok ke tengah.
    let mut right = rect.right() - side + 6.0;
    let mut next_area = || {
        right -= button;
        Rect::from_center_size(pos2(right + button / 2.0, center), Vec2::splat(button))
    };
    let (icon, label) =
        if full { (Icon::Shrink, "Keluar dari layar penuh") } else { (Icon::Fullscreen, "Layar penuh") };
    if widgets::icon_button(ui, next_area(), id.with("penuh"), icon, label, ButtonLook::Ghost, true).clicked() {
        cx.actions.push(Action::SetFullscreen(!full));
    }
    if !full {
        let wide = content.settings.wide;
        if state.deck.can_widen {
            let label = if wide { "Ukuran biasa" } else { "Selebar jendela" };
            let look = ButtonLook::Ghost;
            if widgets::icon_button(ui, next_area(), id.with("lebar"), Icon::Wide, label, look, true).clicked() {
                cx.actions.push(Action::SetWide(!wide));
            }
        }
        let label = "Kecilkan ke pojok";
        if widgets::icon_button(ui, next_area(), id.with("pojok"), Icon::Mini, label, ButtonLook::Ghost, true).clicked()
        {
            cx.actions.push(Action::Shrink);
        }
    }
    let menu = id.with("setelan");
    let choosing = is_choosing_sleep(ui.ctx(), menu, &state.deck);
    gear(ui, next_area(), menu, RectAlign::TOP_END, state, cx, content, watching);
    if !watching.tracks.is_empty() {
        captions_button(ui, next_area(), id.with("subtitle"), cx, content, watching);
    }
    if content.repeat {
        let (id, look) = (id.with("ulangi"), ButtonLook::Switch(true));
        if widgets::icon_button(ui, next_area(), id, Icon::Repeat, "Berhenti mengulang", look, true).clicked() {
            cx.actions.push(Action::SetRepeat(false));
        }
    }
    if let Some(timer) = content.sleep {
        let room = Rect::from_min_max(pos2(left, center - button / 2.0), pos2(right, center + button / 2.0));
        right = sleep_button(ui, room, menu, choosing, state, timer);
    }

    // Nama bab yang sedang diputar, di sela kedua sisinya.
    if let Some(chapter) = chapter_at(chapters, shown).filter(|_| right - left > 90.0) {
        let area = Rect::from_min_max(pos2(left + 2.0, center - 14.0), pos2(right - 12.0, center + 14.0));
        let text = RichText::new(format!("· {}", chapter.title)).font(theme::regular(13.0));
        parts::text_in(ui, area, Align::Min, text.color(ink.gamma_multiply(0.75)));
    }
}

/// Ikon dan nama tombol putar.
pub(crate) fn toggle_face(player: &State) -> (Icon, &'static str) {
    match player {
        State::Playing => (Icon::Pause, "Jeda"),
        State::Ended => (Icon::Replay, "Putar lagi"),
        _ => (Icon::Play, "Putar"),
    }
}

/// Tombol untuk menyalakan dan mematikan subtitle.
pub(crate) fn captions_button(
    ui: &mut Ui,
    rect: Rect,
    id: Id,
    cx: &mut Cx<'_>,
    content: &Content<'_>,
    watching: &Watching,
) {
    let on = content.settings.captions && watching.track.is_some();
    let look = if on { ButtonLook::Switch(true) } else { ButtonLook::Ghost };
    if widgets::icon_button(ui, rect, id, Icon::Captions, "Subtitle", look, true).clicked() {
        cx.actions.push(Action::ToggleCaptions);
    }
}

/// Tombol suara, dan batangnya kalau `slider`. Mengembalikan tepi kanannya.
pub(crate) fn volume(
    ui: &mut Ui,
    at: Pos2,
    button: f32,
    slider: bool,
    cx: &mut Cx<'_>,
    content: &Content<'_>,
    id: Id,
) -> f32 {
    const WIDTH: f32 = 78.0;
    let settings = content.settings;
    let speaker = Rect::from_center_size(pos2(at.x + button / 2.0, at.y), Vec2::splat(button));
    let response = ui.interact(speaker, id.with("bisu"), Sense::click());
    let label = if settings.muted { "Bunyikan" } else { "Bisukan" };
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, label));
    let halo = Color32::from_white_alpha((18.0 * widgets::lit(ui, &response)) as u8);
    ui.painter().circle_filled(speaker.center(), button / 2.0, halo);
    let level = if settings.muted { 0.0 } else { settings.volume };
    widgets::paint_speaker(ui.painter(), speaker.shrink(button * 0.23), level, theme::WHITE);
    if response.on_hover_cursor(CursorIcon::PointingHand).on_hover_text(label).clicked() {
        cx.actions.push(Action::ToggleMute);
    }
    if !slider {
        return speaker.right();
    }
    let bar = Rect::from_min_size(pos2(speaker.right() + 2.0, at.y - 12.0), vec2(WIDTH, 24.0));
    let slider =
        Bar { id: id.with("volume"), label: "Volume", value: level, buffered: None, step: 0.05, enabled: true };
    let output = slider.show(ui, bar);
    if let Some(value) = output.held.or(output.chosen)
        && (value - level).abs() > 0.004
    {
        cx.actions.push(Action::SetVolume(value));
    }
    bar.right()
}

/// Bab di detik `at`.
fn chapter_at(chapters: &[Chapter], at: f64) -> Option<&Chapter> {
    let started = chapters.partition_point(|chapter| f64::from(chapter.start) <= at + 0.05);
    chapters.get(started.checked_sub(1)?)
}

/// Batang posisi dengan sela di tiap pergantian bab, dan pratinjau di atasnya
/// saat ditunjuk. Mengembalikan detik yang sedang ditampilkan.
#[expect(clippy::too_many_arguments, reason = "semuanya milik satu gambar yang sama")]
pub(crate) fn timeline(
    ui: &mut Ui,
    bar: Rect,
    screen: Rect,
    state: &mut ViewState,
    cx: &mut Cx<'_>,
    content: &Content<'_>,
    watching: &Watching,
    chapters: &[Chapter],
    position: f64,
    id: Id,
    now: f64,
) -> f64 {
    let player = content.player;
    let span = player.length - player.start;
    let enabled = is_active(player) && span > 1.0;
    let sense = if enabled { Sense::click_and_drag() } else { Sense::hover() };
    let response = ui.interact(bar, id.with("posisi"), sense);
    let share_of = |at: f64| if span > 0.0 { ((at - player.start) / span).clamp(0.0, 1.0) as f32 } else { 0.0 };
    response.widget_info(|| WidgetInfo::slider(enabled, f64::from(share_of(position)), "Posisi"));
    let at_pointer = |at: Pos2| player.start + f64::from(((at.x - bar.left()) / bar.width()).clamp(0.0, 1.0)) * span;

    let held =
        response.interact_pointer_pos().filter(|_| enabled && response.is_pointer_button_down_on()).map(at_pointer);
    if enabled
        && (response.drag_stopped() || response.clicked())
        && let Some(at) = response.interact_pointer_pos()
    {
        state.deck.seek(at_pointer(at), now, cx.actions);
    }
    if held.is_some() {
        state.deck.moved = now;
    }
    let shown = held.unwrap_or(position);
    let lit = held.is_some() || response.hovered() || response.has_focus();
    let grown = gerak::toward(ui.ctx(), id.with("posisi-tebal"), lit, 0.1);
    let thickness = 3.5 + 2.5 * grown;
    let track = Rect::from_center_size(bar.center(), vec2(bar.width(), thickness));
    let painter = ui.painter();
    let x_at = |share: f32| track.left() + share * track.width();

    // Satu potong per bab, dengan sela tipis di antaranya.
    let mut edges: Vec<f32> = chapters.iter().skip(1).map(|chapter| share_of(f64::from(chapter.start))).collect();
    edges.retain(|edge| (0.004..0.996).contains(edge));
    edges.push(1.0);
    let (loaded, played) = (share_of(player.buffered), share_of(shown));
    let mut from = 0.0;
    for edge in edges {
        let (left, right) = (x_at(from), if edge < 1.0 { x_at(edge) - 2.5 } else { x_at(1.0) });
        from = edge;
        if right <= left {
            continue;
        }
        let piece = |upto: f32| {
            Rect::from_min_max(pos2(left, track.top()), pos2(x_at(upto).clamp(left, right), track.bottom()))
        };
        let round = thickness / 2.0;
        painter.rect_filled(piece(1.0), round, Color32::from_white_alpha(62));
        for (upto, color) in [(loaded, Color32::from_white_alpha(70)), (played, theme::PINK)] {
            let part = piece(upto);
            if part.width() > 0.5 {
                painter.rect_filled(part, round, color);
            }
        }
    }
    if enabled && grown > 0.01 {
        painter.circle_filled(pos2(x_at(played), track.center().y), 7.0 * grown, theme::WHITE);
    }

    let pointed = held.or_else(|| response.hover_pos().filter(|_| enabled).map(at_pointer));
    if let Some(at) = pointed {
        preview(ui, x_at(share_of(at)), bar.top() - 8.0, screen, cx, content, watching, chapters, at);
    }
    if enabled {
        response.on_hover_cursor(CursorIcon::PointingHand);
    }
    shown
}

/// Gambar kecil, waktu, dan nama bab di atas batang posisi.
#[expect(clippy::too_many_arguments, reason = "semuanya milik satu gambar yang sama")]
fn preview(
    ui: &Ui,
    x: f32,
    bottom: f32,
    screen: Rect,
    cx: &mut Cx<'_>,
    content: &Content<'_>,
    watching: &Watching,
    chapters: &[Chapter],
    at: f64,
) {
    let player = content.player;
    let time = if player.live {
        format!("-{}", clock((player.length - at).max(0.0) as u64))
    } else {
        clock(at.max(0.0) as u64)
    };
    let text = match chapter_at(chapters, at) {
        Some(chapter) => format!("{}  {time}", chapter.title),
        None => time,
    };
    let painter = ui.painter();
    let mut job = egui::text::LayoutJob::simple(text, theme::semibold(12.5), theme::WHITE, 260.0);
    job.wrap.max_rows = 1;
    let galley = painter.layout_job(job);
    let label = galley.size() + vec2(16.0, 8.0);
    let picture = watching.storyboard.as_ref().filter(|_| !player.live && screen.height() > 260.0).map(|storyboard| {
        let ratio = storyboard.width as f32 / storyboard.height.max(1) as f32;
        let height = (screen.height() * 0.2).clamp(74.0, 124.0);
        (storyboard, vec2(height * ratio, height))
    });
    let width = picture.as_ref().map_or(0.0, |(_, size)| size.x).max(label.x);
    let center = x.clamp(screen.left() + width / 2.0 + 10.0, screen.right() - width / 2.0 - 10.0);
    let tag = Rect::from_min_size(pos2(center - label.x / 2.0, bottom - label.y), label);
    painter.rect_filled(tag, 6, Color32::from_black_alpha(215));
    painter.galley(tag.min + vec2(8.0, 4.0), galley, theme::WHITE);
    if let Some((storyboard, size)) = picture {
        let area = Rect::from_min_size(pos2(center - size.x / 2.0, tag.top() - 6.0 - size.y), size);
        painter.rect_filled(area.expand(2.0), 9, theme::WHITE.gamma_multiply(0.85));
        tile(ui, cx.images, area, storyboard, at, player.length, 7);
    }
}

/// Potongan lembar pratinjau untuk detik ke-`at`.
fn tile(ui: &Ui, images: &mut Images, rect: Rect, storyboard: &Storyboard, at: f64, length: f64, radius: u8) {
    ui.painter().rect_filled(rect, radius, theme::SURFACE);
    let tile = storyboard.tile(at, length);
    let shorter = (storyboard.columns * storyboard.width).min(storyboard.rows * storyboard.height);
    let points = shorter as f32 / ui.ctx().pixels_per_point();
    if let Some(shown) = images.whole(&tile.url, points) {
        let cell = vec2(1.0 / storyboard.columns.max(1) as f32, 1.0 / storyboard.rows.max(1) as f32);
        let corner = pos2(tile.column as f32 * cell.x, tile.row as f32 * cell.y);
        // Sedikit ke dalam, supaya tepi gambar tetangganya tidak ikut.
        let uv = Rect::from_min_size(corner, cell).shrink2(cell * 0.012);
        paint::texture(ui.painter(), rect, radius, shown.id, uv, Color32::WHITE.gamma_multiply(shown.opacity));
    }
}

fn rate_name(rate: f64) -> String {
    if (rate - 1.0).abs() < 0.001 { "Normal".to_owned() } else { format!("{rate}x").replace('.', ",") }
}

/// Suara di menu: bahasanya, dengan tanda untuk yang asli.
fn sound_name(sound: &Sound) -> String {
    match sound.kind {
        SoundKind::Original => format!("{} (asli)", sound.name),
        _ => sound.name.clone(),
    }
}

/// Keterangan sebuah suara di daftarnya.
fn sound_kind(kind: SoundKind) -> Option<&'static str> {
    match kind {
        SoundKind::Original => Some("asli"),
        SoundKind::Dub => Some("dub"),
        SoundKind::AutoDub => Some("dub otomatis"),
        SoundKind::Described => Some("deskripsi audio"),
        SoundKind::Other => None,
    }
}

/// Menu tombol roda gigi ber-ID `id` sedang terbuka.
pub(crate) fn is_gear_open(ctx: &Context, id: Id) -> bool {
    Popup::is_id_open(ctx, id.with("menu"))
}

/// Pilihan timer tidurnya sedang terbuka di menu tombol roda gigi ber-ID `gear`.
pub(crate) fn is_choosing_sleep(ctx: &Context, gear: Id, deck: &Deck) -> bool {
    is_gear_open(ctx, gear) && deck.menu == Menu::Sleep
}

/// Bulan yang tampil selama timer tidur berjalan, di ujung kanan `room`. Sisa
/// waktunya ditulis di sebelahnya kalau muat. Mengekliknya membuka pilihannya
/// di menu tombol roda gigi ber-ID `gear`, atau menutupnya kalau `choosing`.
/// Digambar sesudah roda giginya, karena klik di luar menu menutup menu itu.
/// Mengembalikan tepi kirinya.
pub(crate) fn sleep_button(
    ui: &mut Ui,
    room: Rect,
    gear: Id,
    choosing: bool,
    state: &mut ViewState,
    timer: sleep::Shown,
) -> f32 {
    let button = room.height();
    let left = timer.left.map(clock);
    let label = match &left {
        Some(left) => format!("Timer tidur: video berhenti dalam {left}"),
        None => "Timer tidur: berhenti di akhir video ini".to_owned(),
    };
    let painter = ui.painter().clone();
    let font = theme::semibold(13.5);
    // Selebar angka yang paling lebar, supaya bulannya diam di tempat.
    let time = left.and_then(|left| {
        let widest = left.replace(|digit: char| digit.is_ascii_digit(), "0");
        let width = painter.layout_no_wrap(widest, font.clone(), theme::ACCENT).size().x + 10.0;
        (button + width + 8.0 <= room.width()).then_some((left, width))
    });
    let width = button + time.as_ref().map_or(0.0, |(_, width)| *width);
    let area = Rect::from_min_max(pos2(room.right() - width, room.top()), room.max);
    let response = ui.interact(area, gear.with("tidur"), Sense::click());
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, &label));
    let halo = Color32::from_white_alpha((18.0 * widgets::lit(ui, &response)) as u8);
    painter.rect_filled(area, button / 2.0, halo);
    let moon = Rect::from_center_size(pos2(area.left() + button / 2.0, area.center().y), Vec2::splat(button * 0.5));
    widgets::paint_icon(&painter, moon, Icon::Moon, theme::PINK);
    if let Some((left, _)) = &time {
        paint::time(&painter, pos2(area.left() + button - 3.0, area.center().y), left, &font, theme::ACCENT);
    }
    if response.on_hover_cursor(CursorIcon::PointingHand).on_hover_text(label).clicked() && !choosing {
        state.deck.menu = Menu::Sleep;
        Popup::open_id(ui.ctx(), gear.with("menu"));
    }
    area.left()
}

/// Tombol roda gigi dengan menunya: kualitas, kecepatan, suara, subtitle, dan
/// timer tidur. `align` letak menunya terhadap tombolnya.
#[expect(clippy::too_many_arguments, reason = "semuanya milik satu gambar yang sama")]
pub(crate) fn gear(
    ui: &mut Ui,
    rect: Rect,
    id: Id,
    align: RectAlign,
    state: &mut ViewState,
    cx: &mut Cx<'_>,
    content: &Content<'_>,
    watching: &Watching,
) {
    let button = widgets::icon_button(ui, rect, id, Icon::Settings, "Setelan video", ButtonLook::Ghost, true);
    if button.clicked() {
        state.deck.menu = Menu::Main;
    }
    let settings = content.settings;
    let popup = Popup::menu(&button)
        .id(id.with("menu"))
        .align(align)
        .gap(10.0)
        .frame(menu_frame())
        .width(312.0)
        .close_behavior(PopupCloseBehavior::CloseOnClickOutside);
    popup.show(|ui| {
        ui.spacing_mut().item_spacing.y = 2.0;
        let line = |ui: &mut Ui| {
            ui.add_space(3.0);
            let line = Rect::from_min_size(ui.cursor().min, vec2(ui.available_width(), 1.0));
            ui.painter().rect_filled(line, 0, theme::LINE);
            ui.add_space(5.0);
        };
        let title = |ui: &mut Ui, text: &str, menu: &mut Menu, back: Menu| {
            if widgets::menu_row(ui, Some(Icon::Left), text, None, false).clicked() {
                *menu = back;
            }
            line(ui);
        };
        // Tanpa tinggi terkecil, daftarnya terpotong setinggi halaman menu
        // sebelumnya.
        let list = || ScrollArea::vertical().max_height(280.0).min_scrolled_height(280.0);
        let playing = content.player.quality.map(|quality| format!("{quality}p"));
        match state.deck.menu {
            Menu::Main => {
                let quality = match (settings.quality, &playing) {
                    (None, Some(now)) => format!("Otomatis ({now})"),
                    (None, None) => "Otomatis".to_owned(),
                    (Some(quality), _) => playing.clone().unwrap_or_else(|| format!("{quality}p")),
                };
                if widgets::menu_row(ui, Some(Icon::Settings), "Kualitas", Some(&quality), false).clicked() {
                    state.deck.menu = Menu::Quality;
                }
                if !content.player.live {
                    let rate = rate_name(settings.rate);
                    if widgets::menu_row(ui, Some(Icon::Clock), "Kecepatan", Some(&rate), false).clicked() {
                        state.deck.menu = Menu::Speed;
                    }
                }
                if let Some(sound) = watching.sounds.get(watching.sound).filter(|_| watching.sounds.len() > 1) {
                    let name = sound_name(sound);
                    if widgets::menu_row(ui, Some(Icon::Sound), "Audio", Some(&name), false).clicked() {
                        state.deck.menu = Menu::Sound;
                    }
                }
                if !watching.tracks.is_empty() {
                    let track =
                        watching.track.filter(|_| settings.captions).and_then(|track| watching.tracks.get(track));
                    let name = track.map_or("Mati", |track| track.name.as_str());
                    if widgets::menu_row(ui, Some(Icon::Captions), "Subtitle", Some(name), false).clicked() {
                        state.deck.menu = Menu::Captions;
                    }
                }
                // Siaran langsung tidak punya akhir, dan Shorts selalu diulang.
                if !content.player.live && content.reel.is_none() {
                    let on = content.repeat;
                    let state = if on { "Menyala" } else { "Mati" };
                    if widgets::menu_row(ui, Some(Icon::Repeat), "Ulangi video", Some(state), on).clicked() {
                        cx.actions.push(Action::SetRepeat(!on));
                    }
                }
                let timer = match content.sleep {
                    None => "Mati".to_owned(),
                    Some(timer) => timer.left.map_or_else(|| "Akhir video".to_owned(), clock),
                };
                if widgets::menu_row(ui, Some(Icon::Moon), "Timer tidur", Some(&timer), false).clicked() {
                    state.deck.menu = Menu::Sleep;
                }
            }
            Menu::Quality => {
                title(ui, "Kualitas", &mut state.deck.menu, Menu::Main);
                let detail = playing.filter(|_| settings.quality.is_none());
                let auto = settings.quality.is_none();
                if widgets::option_row(ui, "Otomatis", detail.as_deref(), auto).clicked() {
                    cx.actions.push(Action::SetQuality(None));
                    state.deck.menu = Menu::Main;
                }
                for quality in content.qualities {
                    let on = settings.quality == Some(*quality);
                    if widgets::option_row(ui, &format!("{quality}p"), None, on).clicked() {
                        cx.actions.push(Action::SetQuality(Some(*quality)));
                        state.deck.menu = Menu::Main;
                    }
                }
            }
            Menu::Speed => {
                title(ui, "Kecepatan", &mut state.deck.menu, Menu::Main);
                for rate in RATES {
                    let on = (settings.rate - rate).abs() < 0.001;
                    if widgets::option_row(ui, &rate_name(rate), None, on).clicked() {
                        cx.actions.push(Action::SetRate(rate));
                        state.deck.menu = Menu::Main;
                    }
                }
            }
            Menu::Sound => {
                title(ui, "Audio", &mut state.deck.menu, Menu::Main);
                list().show(ui, |ui| {
                    for (index, sound) in watching.sounds.iter().enumerate() {
                        let on = watching.sound == index;
                        if widgets::option_row(ui, &sound.name, sound_kind(sound.kind), on).clicked() {
                            // Yang asli berlaku untuk semua video, apa pun
                            // bahasanya.
                            let dub = sound.kind != SoundKind::Original;
                            cx.actions.push(Action::SetSound(dub.then(|| sound.id.clone())));
                            state.deck.menu = Menu::Main;
                        }
                    }
                });
            }
            Menu::Captions => {
                title(ui, "Subtitle", &mut state.deck.menu, Menu::Main);
                let on =
                    |track: Option<usize>| if settings.captions { watching.track == track } else { track.is_none() };
                list().show(ui, |ui| {
                    if widgets::option_row(ui, "Mati", None, on(None)).clicked() {
                        cx.actions.push(Action::SetTrack(None));
                        state.deck.menu = Menu::Main;
                    }
                    for (index, track) in watching.tracks.iter().enumerate() {
                        let on = on(Some(index));
                        if widgets::option_row(ui, &track.name, None, on).clicked() {
                            cx.actions.push(Action::SetTrack(Some(index)));
                            state.deck.menu = Menu::Main;
                        }
                    }
                });
                line(ui);
                if widgets::menu_row(ui, Some(Icon::Letter), "Tampilan subtitle", None, false).clicked() {
                    state.deck.menu = Menu::Look;
                }
            }
            Menu::Look => {
                title(ui, "Tampilan subtitle", &mut state.deck.menu, Menu::Captions);
                Frame::new().inner_margin(Margin::symmetric(12, 4)).show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 8.0;
                    if let Some(look) = captions::options(ui, settings.caption_look, 30.0, false) {
                        cx.actions.push(Action::SetCaptionLook(look));
                    }
                });
            }
            Menu::Sleep => {
                title(ui, "Timer tidur", &mut state.deck.menu, Menu::Main);
                let chosen = content.sleep.map(|timer| timer.choice);
                let mut option = |ui: &mut Ui, label: &str, choice: Option<Choice>| {
                    let on = chosen == choice;
                    let left = content.sleep.and_then(|timer| timer.left).filter(|_| on).map(clock);
                    if widgets::option_row(ui, label, left.as_deref(), on).clicked() {
                        cx.actions.push(Action::SetSleep(choice));
                        state.deck.menu = Menu::Main;
                    }
                };
                option(ui, "Mati", None);
                for minutes in sleep::MINUTES {
                    option(ui, &sleep::minutes_name(minutes), Some(Choice::After(minutes)));
                }
                // Siaran langsung tidak punya akhir yang ditunggu, dan Shorts
                // diulang terus.
                if !content.player.live && content.reel.is_none() {
                    option(ui, "Akhir video ini", Some(Choice::EndOfVideo));
                }
            }
        }
    });
}

/// Halaman tonton.
pub fn page(ui: &mut Ui, state: &mut ViewState, cx: &mut Cx<'_>, content: &Content<'_>) {
    let Some(watching) = content.watching else { return parts::notice(ui, "Memuat video", None, true) };
    let sheet = ui.max_rect();
    let mut area = ScrollArea::vertical().id_salt(("tonton", &watching.video.id)).auto_shrink([false, false]);
    if std::mem::take(&mut state.deck.to_top) {
        area = area.vertical_scroll_offset(0.0);
    }
    area.show(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        let width = ui.available_width();
        let two = sheet.width() >= TWO_COLUMNS;
        state.deck.can_widen = two;
        let wide = content.settings.wide || !two;
        let side = (sheet.width() * 0.32).clamp(322.0, 430.0);
        let main = if two { width - 2.0 * PAD - 24.0 - side } else { width - 2.0 * PAD };
        if wide {
            let height = (width * 9.0 / 16.0).min(sheet.height() - 150.0).max(230.0);
            let (rect, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
            on_page(ui, rect, state, cx, content, Place::Wide);
        } else {
            ui.add_space(PAD);
        }
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            ui.add_space(PAD);
            ui.vertical(|ui| {
                ui.set_width(main);
                if !wide {
                    let height = (main * 9.0 / 16.0).min(sheet.height() - 132.0).max(200.0);
                    let (rect, _) = ui.allocate_exact_size(vec2(main, height), Sense::hover());
                    on_page(ui, rect, state, cx, content, Place::Page);
                }
                ui.spacing_mut().item_spacing.y = 8.0;
                about(ui, state, cx, content, watching);
                if !two {
                    ui.add_space(20.0);
                    beside(ui, state, cx, content, watching, false);
                }
                ui.add_space(24.0);
                comments(ui, state, cx, watching, content.player.live, true);
                ui.add_space(30.0);
            });
            if two {
                ui.add_space(24.0);
                ui.vertical(|ui| {
                    ui.set_width(side);
                    ui.spacing_mut().item_spacing.y = 8.0;
                    if wide {
                        ui.add_space(16.0);
                    }
                    beside(ui, state, cx, content, watching, true);
                    ui.add_space(30.0);
                });
            }
        });
    });
}

/// Menggambar video di halamannya, dan mencatat apakah cukup banyak darinya
/// yang terlihat.
fn on_page(ui: &mut Ui, rect: Rect, state: &mut ViewState, cx: &mut Cx<'_>, content: &Content<'_>, place: Place) {
    // Kendalinya datang dan pergi. Di lapis sendiri, supaya ID tombol-tombol
    // di bawah video tidak ikut bergeser dan kliknya tidak hilang.
    let ui = &mut ui.new_child(UiBuilder::new().max_rect(rect).id_salt("layar"));
    let visible = rect.intersect(ui.clip_rect());
    if !visible.is_positive() {
        return;
    }
    let enough = visible.height() > rect.height() * 0.3;
    let height = state.deck.height;
    if enough {
        state.deck.enter_page(ui.ctx(), place, ui.clip_rect());
    }
    screen(ui, rect, state, cx, content, place);
    state.deck.on_page = enough;
    if !enough {
        // Yang dilihat pengguna sekarang video kecil di pojok.
        state.deck.height = height;
    }
}

/// Judul, kanal, tombol, keterangan, dan bab.
fn about(ui: &mut Ui, state: &mut ViewState, cx: &mut Cx<'_>, content: &Content<'_>, watching: &Watching) {
    let video = &watching.video;
    let details = watching.details.ready();
    ui.add_space(14.0);
    let title = details.map_or(video.title.as_str(), |details| details.title.as_str());
    ui.add(parts::clamped_label(title, theme::bold(21.0), theme::TEXT, 3));
    ui.add_space(4.0);
    channel_row(ui, cx, watching, details);
    ui.add_space(8.0);
    let key = (&video.id, watching.details.is_loading());
    let shown = gerak::arrival(ui.ctx(), Id::unique("keterangan-video"), key);
    match &watching.details {
        Load::Loading => {
            let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 96.0), Sense::hover());
            ui.painter().rect_filled(rect, 14, Color32::from_white_alpha(8));
        }
        Load::Failed { offline, .. } => {
            let text = if *offline {
                "Keterangannya tidak bisa dimuat karena internet terputus."
            } else {
                "Keterangan video ini tidak bisa dimuat."
            };
            parts::section_note(ui, text, false);
        }
        Load::Ready(details) => {
            description(ui, state, cx, content, watching, details, shown);
            if !details.chapters.is_empty() {
                ui.add_space(14.0);
                parts::arriving(ui, shown, 0.0, |ui| {
                    chapter_strip(ui, state, cx, content, watching, &details.chapters);
                });
            }
        }
    }
}

/// Foto dan nama kanal dengan tombol berlangganan di kiri, tombol untuk
/// videonya di kanan. Kalau tidak muat, tombolnya turun ke baris berikutnya.
fn channel_row(ui: &mut Ui, cx: &mut Cx<'_>, watching: &Watching, details: Option<&Details>) {
    const LATER: &str = "Tonton nanti";
    const COPY: &str = "Salin tautan";
    /// Jarak antara dua tombol video, dan antara bagian-bagian barisnya.
    const BETWEEN: f32 = 8.0;
    const APART: f32 = 16.0;
    /// Ruang tersempit untuk foto dan nama kanalnya.
    const NAME: f32 = 150.0;
    let video = &watching.video;
    let owner = &video.owner;
    let channel = details.map(|details| &details.channel).filter(|channel| !channel.id.is_empty());
    let name = channel.map_or(owner.name.as_str(), |channel| channel.name.as_str());
    let avatar = channel.and_then(|channel| channel.avatar.as_deref()).or(owner.avatar.as_deref());
    let id = channel.map(|channel| channel.id.as_str()).or(owner.id.as_deref());
    let likes = details.and_then(|details| details.likes.as_deref()).unwrap_or("Suka");

    // Tombol-tombolnya diukur dulu, lalu nama kanal mengambil sisanya. Tombol
    // berlangganan ikut dihitung sebelum tampil.
    let buttons: f32 = [likes, LATER, COPY].iter().map(|label| widgets::small_pill_width(ui, true, label)).sum::<f32>()
        + 2.0 * BETWEEN;
    let below = ui.available_width() - APART - parts::follow_width(ui, cx, id.unwrap_or_default());
    let beside = below - APART - buttons;
    let one_row = beside >= NAME;
    let room = if one_row { beside } else { below.max(NAME) };

    let like = |ui: &mut Ui, cx: &mut Cx<'_>| {
        let liked = watching.liked.unwrap_or_else(|| cx.lists.is_liked(&video.id));
        let (icon, look) = if liked { (Icon::HeartFilled, PillLook::On) } else { (Icon::Heart, PillLook::Quiet) };
        let label = if liked { "Batal suka" } else { "Suka" };
        if widgets::small_pill(ui, Some(icon), likes, &format!("{label}, {likes}"), look).clicked() {
            cx.actions.push(Action::ToggleLike(video.clone()));
        }
    };
    let later = |ui: &mut Ui, cx: &mut Cx<'_>| {
        let later = cx.lists.is_later(&video.id);
        let (icon, look) = if later { (Icon::Check, PillLook::On) } else { (Icon::Clock, PillLook::Quiet) };
        if widgets::small_pill(ui, Some(icon), LATER, LATER, look).clicked() {
            cx.actions.push(Action::ToggleLater(video.clone()));
        }
    };
    let copy = |ui: &mut Ui, cx: &mut Cx<'_>| {
        if widgets::small_pill(ui, Some(Icon::Copy), COPY, COPY, PillLook::Quiet).clicked() {
            cx.actions.push(Action::Copy { text: video.address(), note: "Tautan disalin" });
        }
    };

    let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), 46.0), Sense::hover());
    let mut left = ui.new_child(UiBuilder::new().max_rect(row).layout(Layout::left_to_right(Align::Center)));
    left.spacing_mut().item_spacing.x = 0.0;
    let texts = {
        let painter = left.painter();
        let width = |text: &str, font| painter.layout_no_wrap(text.to_owned(), font, theme::TEXT).size().x;
        let subscribers = channel.and_then(|channel| channel.subscribers.as_deref()).unwrap_or("");
        width(name, theme::semibold(15.0)).max(width(subscribers, theme::regular(12.5)))
    };
    let (area, response) = left.allocate_exact_size(vec2((55.0 + texts).min(room), 46.0), Sense::click());
    response.widget_info(|| WidgetInfo::labeled(Role::Button, id.is_some(), format!("Buka kanal {name}")));
    let photo = Rect::from_min_size(area.min + vec2(0.0, 1.0), Vec2::splat(44.0));
    widgets::avatar(&left, cx.images, photo, avatar, name);
    let mut lines = parts::column(
        &mut left,
        Rect::from_min_max(pos2(photo.right() + 11.0, area.top() + 3.0), area.max),
        Align::Min,
    );
    lines.spacing_mut().item_spacing.y = 1.0;
    let color = if response.hovered() { theme::ACCENT } else { theme::TEXT };
    lines.add(parts::plain_label(RichText::new(name).font(theme::semibold(15.0)).color(color)));
    if let Some(subscribers) = channel.and_then(|channel| channel.subscribers.as_deref()) {
        lines.add(parts::plain_label(RichText::new(subscribers).font(theme::regular(12.5)).color(theme::MUTED)));
    }
    if let Some(id) = id
        && response.on_hover_cursor(CursorIcon::PointingHand).clicked()
    {
        cx.actions.push(Action::Go(Route::Channel(id.to_owned())));
    }
    if let Some(channel) = channel {
        left.add_space(APART);
        parts::follow_button(&mut left, cx, channel);
    }
    if one_row {
        let mut right = ui.new_child(UiBuilder::new().max_rect(row).layout(Layout::right_to_left(Align::Center)));
        right.spacing_mut().item_spacing.x = BETWEEN;
        // Disusun dari kanan.
        copy(&mut right, cx);
        later(&mut right, cx);
        like(&mut right, cx);
    } else {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = BETWEEN;
            like(ui, cx);
            later(ui, cx);
            copy(ui, cx);
        });
    }
}

/// Kotak keterangan video. Yang panjang dilipat sampai diminta. `shown` naik
/// dari 0 ke 1 setelah keterangannya datang.
fn description(
    ui: &mut Ui,
    state: &mut ViewState,
    cx: &mut Cx<'_>,
    content: &Content<'_>,
    watching: &Watching,
    details: &Details,
    shown: f32,
) {
    let open = state.description.as_deref() == Some(watching.video.id.as_str());
    Frame::new().fill(Color32::from_white_alpha(10)).corner_radius(14).inner_margin(Margin::symmetric(18, 14)).show(
        ui,
        |ui| {
            ui.multiply_opacity(shown);
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 6.0;
            let when = if open { details.date.as_deref() } else { details.age.as_deref().or(details.date.as_deref()) };
            let facts: Vec<&str> = [details.views.as_deref(), when].into_iter().flatten().collect();
            if !facts.is_empty() {
                ui.label(RichText::new(facts.join(" · ")).font(theme::semibold(14.0)).color(theme::TEXT));
            }
            let text = details.description.trim();
            if text.is_empty() {
                return;
            }
            let (spot, cut) = if open {
                parts::rich_text(ui, text, theme::regular(14.0), theme::MUTED, None)
            } else {
                // Tanpa baris kosong, supaya tiga barisnya terisi.
                let lines: Vec<&str> =
                    text.lines().map(str::trim_end).filter(|line| !line.is_empty()).take(4).collect();
                parts::rich_text(ui, &lines.join("\n"), theme::regular(14.0), theme::MUTED, Some(3))
            };
            if let Some(spot) = spot {
                follow(ui, state, cx, content, spot);
            }
            if (cut || open)
                && parts::text_button(ui, if open { "Ringkas" } else { "Selengkapnya" }, theme::ACCENT).clicked()
            {
                state.description = (!open).then(|| watching.video.id.clone());
            }
        },
    );
}

/// Bagian tulisan yang diklik: waktu melompat ke sana, tagar dicari, alamat
/// dibuka.
pub(crate) fn follow(ui: &Ui, state: &mut ViewState, cx: &mut Cx<'_>, content: &Content<'_>, spot: Spot) {
    match spot {
        Spot::Address(address) => cx.actions.push(Action::OpenLink(address)),
        Spot::Tag(tag) => cx.actions.push(Action::Search(tag)),
        Spot::Time(at) if is_active(content.player) => {
            let now = ui.input(|input| input.time);
            state.deck.seek(f64::from(at), now, cx.actions);
            state.deck.to_top = true;
        }
        Spot::Time(_) => {}
    }
}

/// Bab-bab video, masing-masing dengan gambar di waktunya.
fn chapter_strip(
    ui: &mut Ui,
    state: &mut ViewState,
    cx: &mut Cx<'_>,
    content: &Content<'_>,
    watching: &Watching,
    chapters: &[Chapter],
) {
    let now = ui.input(|input| input.time);
    let position = state.deck.position(content.player.position, now);
    let current = chapter_at(chapters, position).map(|chapter| chapter.start);
    let length = content.player.length.max(watching.video.seconds.map_or(0.0, f64::from));
    let mut chosen = None;
    let lane = Lane { smallest: 164.0, gap: 10.0, inset: 0.0 };
    parts::strip(ui, ("bab", &watching.video.id), "Bab", None, lane, chapters.len(), |ui, index, width| {
        let chapter = &chapters[index];
        let picture = vec2(width, width * 9.0 / 16.0);
        let (rect, response) = ui.allocate_exact_size(vec2(width, picture.y + 46.0), Sense::click());
        let time = clock(u64::from(chapter.start));
        response.widget_info(|| WidgetInfo::labeled(Role::Button, true, format!("Bab {}, {time}", chapter.title)));
        if !ui.is_rect_visible(rect) {
            return;
        }
        let area = Rect::from_min_size(rect.min, picture);
        match &watching.storyboard {
            // Gambar pertama sebuah bab sering masih gelap.
            Some(storyboard) => tile(ui, cx.images, area, storyboard, f64::from(chapter.start) + 2.0, length, 10),
            None => {
                let url = widgets::thumbnail(ui, &watching.video, width);
                widgets::picture(ui, cx.images, area, Some(&url), 10.0);
            }
        }
        let active = current == Some(chapter.start);
        if active || response.hovered() || response.has_focus() {
            let color = if active { theme::PINK } else { theme::WHITE.gamma_multiply(0.6) };
            ui.painter().rect_stroke(area, 10, Stroke::new(2.0, color), StrokeKind::Inside);
        }
        widgets::tag(ui.painter(), area.right_bottom() - vec2(6.0, 6.0), &time, Color32::from_black_alpha(200));
        let texts = Rect::from_min_max(pos2(rect.left() + 2.0, area.bottom() + 6.0), rect.max);
        let color = if active { theme::ACCENT } else { theme::TEXT };
        parts::column(ui, texts, Align::Min).add(parts::clamped_label(&chapter.title, theme::semibold(12.5), color, 2));
        if response.on_hover_cursor(CursorIcon::PointingHand).clicked() {
            chosen = Some(chapter.start);
        }
    });
    if let Some(start) = chosen.filter(|_| is_active(content.player)) {
        state.deck.seek(f64::from(start), now, cx.actions);
    }
}

/// Benar kalau isi berikutnya sudah hampir terlihat.
fn nearly_visible(ui: &Ui) -> bool {
    ui.cursor().top() < ui.clip_rect().bottom() + AHEAD
}

/// Judul bagian komentar, dengan jumlahnya kalau sudah diketahui.
pub(crate) fn comments_title(watching: &Watching) -> String {
    let total = watching.comments.as_ref().and_then(Load::ready).and_then(|comments| comments.total.as_deref());
    // Dari YouTube totalnya sudah berupa "5.284 Komentar".
    total.map_or_else(|| "Komentar".to_owned(), str::to_lowercase)
}

/// Komentar video yang sedang ditonton. `titled` menulis judul bagiannya.
pub(crate) fn comments(
    ui: &mut Ui,
    state: &mut ViewState,
    cx: &mut Cx<'_>,
    watching: &Watching,
    live: bool,
    titled: bool,
) {
    let ready = matches!(watching.comments, Some(Load::Ready(_)));
    let key = (&watching.video.id, watching.comment_sort, ready);
    let arrived = gerak::arrival(ui.ctx(), Id::unique("isi-komentar"), key);
    let Some(details) = watching.details.ready() else { return };
    if details.comments.is_none() && live {
        ui.label(RichText::new("Chat").font(theme::bold(20.0)).color(theme::TEXT));
        let text = "Chat siaran langsung hanya bisa dibaca di YouTube.";
        ui.label(RichText::new(text).font(theme::regular(14.0)).color(theme::MUTED));
        if parts::text_button(ui, "Buka di YouTube", theme::ACCENT).clicked() {
            cx.actions.push(Action::OpenOutside(watching.video.address()));
        }
        return;
    }
    if titled {
        ui.label(RichText::new(comments_title(watching)).font(theme::bold(20.0)).color(theme::TEXT));
    }
    if details.comments.is_none() {
        ui.label(RichText::new("Komentar video ini dimatikan.").font(theme::regular(14.0)).color(theme::MUTED));
        return;
    }
    let shown = match &watching.comments {
        None => {
            // Diminta setelah bagian ini hampir terlihat saja.
            if nearly_visible(ui) {
                cx.actions.push(Action::Comments);
            }
            return parts::loading_more(ui);
        }
        Some(Load::Loading) => return parts::loading_more(ui),
        Some(Load::Failed { .. }) => {
            ui.label(RichText::new("Komentar tidak bisa dimuat.").font(theme::regular(14.0)).color(theme::MUTED));
            if parts::text_button(ui, "Coba lagi", theme::ACCENT).clicked() {
                cx.actions.push(Action::Comments);
            }
            return;
        }
        Some(Load::Ready(comments)) => comments,
    };
    if shown.sorts.len() > 1 {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
            for (index, (name, _)) in shown.sorts.iter().enumerate() {
                let active = index == watching.comment_sort;
                if widgets::chip(ui, name, active).clicked() && !active {
                    cx.actions.push(Action::SortComments(index));
                }
            }
        });
    }
    ui.add_space(8.0);
    if shown.list.is_empty() && !watching.loading_comments {
        ui.label(RichText::new("Belum ada komentar.").font(theme::regular(14.0)).color(theme::MUTED));
        return;
    }
    parts::arriving(ui, arrived, 10.0, |ui| comment_list(ui, state, cx, watching, shown, "komentar"));
    if watching.loading_comments {
        parts::loading_more(ui);
    } else if shown.more.is_some() && nearly_visible(ui) {
        cx.actions.push(Action::MoreComments);
    }
}

fn comment_list(
    ui: &mut Ui,
    state: &mut ViewState,
    cx: &mut Cx<'_>,
    watching: &Watching,
    comments: &Comments,
    salt: &str,
) {
    for (index, comment) in comments.list.iter().enumerate() {
        let id = Id::unique((salt, index, &watching.video.id, &comment.author));
        one_comment(ui, state, cx, comment, id, if salt == "komentar" { 38.0 } else { 26.0 });
        let Some(key) = &comment.replies else {
            ui.add_space(10.0);
            continue;
        };
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            ui.add_space(50.0);
            ui.vertical(|ui| {
                ui.set_width(ui.available_width());
                replies(ui, state, cx, watching, comment, key);
            });
        });
        ui.add_space(10.0);
    }
}

fn replies(ui: &mut Ui, state: &mut ViewState, cx: &mut Cx<'_>, watching: &Watching, comment: &Comment, key: &str) {
    let view: Option<&Replies> = watching.replies.get(key);
    let open = view.is_some_and(|view| view.open);
    let count = comment.reply_count.as_deref().unwrap_or("");
    let label = match (open, count.is_empty()) {
        (true, _) => "Sembunyikan balasan".to_owned(),
        (false, true) => "Lihat balasan".to_owned(),
        // Sebagian video menuliskannya "3 balasan", sebagian hanya "3".
        (false, false) if count.contains(char::is_alphabetic) && !count.ends_with("rb") => count.to_owned(),
        (false, false) => format!("{count} balasan"),
    };
    if parts::text_button(ui, &label, theme::ACCENT).clicked() {
        cx.actions.push(Action::Replies(key.to_owned()));
    }
    let Some(view) = view.filter(|view| view.open) else { return };
    match &view.list {
        Load::Loading => parts::loading_more(ui),
        Load::Failed { .. } => {
            ui.label(RichText::new("Balasannya tidak bisa dimuat.").font(theme::regular(13.0)).color(theme::MUTED));
        }
        Load::Ready(list) => {
            ui.add_space(4.0);
            comment_list(ui, state, cx, watching, list, key);
            if view.loading_more {
                parts::loading_more(ui);
            } else if list.more.is_some() && parts::text_button(ui, "Balasan lainnya", theme::ACCENT).clicked() {
                cx.actions.push(Action::MoreReplies(key.to_owned()));
            }
        }
    }
}

fn one_comment(ui: &mut Ui, state: &mut ViewState, cx: &mut Cx<'_>, comment: &Comment, id: Id, photo: f32) {
    // Komentar yang sudah lewat dari layar tidak disusun ulang tiap bingkai.
    let width = ui.available_width();
    let known = id.with(("tinggi", width as u32, state.long_comments.contains(&id)));
    let top = ui.cursor().min;
    if let Some(height) = ui.data(|data| data.get_temp::<f32>(known)) {
        let area = Rect::from_min_size(top, vec2(width, height));
        if !ui.is_rect_visible(area) {
            ui.allocate_space(vec2(width, height));
            return;
        }
    }
    let output = ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        let (area, response) = ui.allocate_exact_size(Vec2::splat(photo), Sense::click());
        let name = format!("Buka kanal {}", comment.author);
        response.widget_info(|| WidgetInfo::labeled(Role::Button, comment.author_id.is_some(), &name));
        widgets::avatar(ui, cx.images, area, comment.avatar.as_deref(), &comment.author);
        let mut opened = comment.author_id.is_some() && response.on_hover_cursor(CursorIcon::PointingHand).clicked();
        ui.add_space(12.0);
        ui.vertical(|ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 4.0;
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                let author = RichText::new(&comment.author).font(theme::semibold(13.0));
                if comment.by_owner {
                    // Pemilik kanalnya diberi latar.
                    let galley =
                        ui.painter().layout_no_wrap(comment.author.clone(), theme::semibold(13.0), theme::WHITE);
                    let (area, _) = ui.allocate_exact_size(galley.size() + vec2(16.0, 6.0), Sense::hover());
                    ui.painter().rect_filled(area, 9, theme::SURFACE_HIGH);
                    ui.painter().galley(area.min + vec2(8.0, 3.0), galley, theme::WHITE);
                } else {
                    let label = ui.add(parts::plain_label(author.color(theme::TEXT)).sense(Sense::click()));
                    opened |= comment.author_id.is_some() && label.on_hover_cursor(CursorIcon::PointingHand).clicked();
                }
                ui.label(RichText::new(&comment.published).font(theme::regular(12.5)).color(theme::FAINT));
                if comment.pinned {
                    ui.label(RichText::new("Disematkan").font(theme::regular(12.5)).color(theme::ACCENT));
                }
            });
            let long = state.long_comments.contains(&id);
            let rows = if long { None } else { Some(5) };
            let color = theme::TEXT.gamma_multiply(0.92);
            let (spot, cut) = parts::rich_text(ui, comment.text.trim(), theme::regular(14.0), color, rows);
            match spot {
                Some(Spot::Address(address)) => cx.actions.push(Action::OpenLink(address)),
                Some(Spot::Tag(tag)) => cx.actions.push(Action::Search(tag)),
                Some(Spot::Time(at)) => {
                    let now = ui.input(|input| input.time);
                    state.deck.seek(f64::from(at), now, cx.actions);
                    state.deck.to_top = true;
                }
                None => {}
            }
            if (cut || long)
                && parts::text_button(ui, if long { "Ringkas" } else { "Selengkapnya" }, theme::MUTED).clicked()
            {
                if long {
                    state.long_comments.remove(&id);
                } else {
                    state.long_comments.insert(id);
                }
            }
            if let Some(likes) = &comment.likes {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    let (area, _) = ui.allocate_exact_size(vec2(14.0, 18.0), Sense::hover());
                    let glyph = Rect::from_center_size(area.center(), Vec2::splat(14.0));
                    widgets::paint_icon(ui.painter(), glyph, Icon::Heart, theme::FAINT);
                    ui.label(RichText::new(likes).font(theme::regular(12.5)).color(theme::MUTED));
                });
            }
        });
        opened
    });
    if output.inner
        && let Some(channel) = &comment.author_id
    {
        cx.actions.push(Action::Go(Route::Channel(channel.clone())));
    }
    let height = output.response.rect.height();
    ui.data_mut(|data| data.insert_temp(known, height));
}

/// Yang ada di samping video: antrean, lalu video terkait.
fn beside(
    ui: &mut Ui,
    state: &mut ViewState,
    cx: &mut Cx<'_>,
    content: &Content<'_>,
    watching: &Watching,
    endless: bool,
) {
    if content.queue.videos.len() > 1 {
        queue(ui, state, cx, content);
        ui.add_space(14.0);
    }
    let on = content.settings.autoplay;
    if widgets::switch(ui, "Lanjut otomatis", on).clicked() {
        cx.actions.push(Action::SetAutoplay(!on));
    }
    ui.add_space(2.0);
    let key = (&watching.video.id, watching.details.is_loading());
    let arrived = gerak::arrival(ui.ctx(), Id::unique("video-terkait"), key);
    let Some(details) = watching.details.ready() else {
        if watching.details.is_loading() {
            parts::loading_more(ui);
        }
        return;
    };
    ui.spacing_mut().item_spacing.y = 0.0;
    let shown = if endless { details.related.len() } else { details.related.len().min(6) };
    parts::arriving(ui, arrived, 10.0, |ui| {
        for video in details.related.iter().take(shown) {
            parts::video_line(ui, cx, video, LineLook::Medium, None, || Action::Watch {
                video: video.clone(),
                from: None,
            });
        }
    });
    if endless {
        if watching.loading_related {
            parts::loading_more(ui);
        } else if details.more_related.is_some() && nearly_visible(ui) {
            cx.actions.push(Action::MoreRelated);
        }
    }
}

/// Antrean putar: isi playlist, atau video yang dipilih untuk diputar
/// berikutnya.
fn queue(ui: &mut Ui, state: &mut ViewState, cx: &mut Cx<'_>, content: &Content<'_>) {
    let queue = content.queue;
    Frame::new()
        .fill(Color32::from_white_alpha(9))
        .corner_radius(16)
        .inner_margin(Margin { left: 6, right: 6, top: 12, bottom: 8 })
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 0.0;
            let (head, _) = ui.allocate_exact_size(vec2(ui.available_width(), 34.0), Sense::hover());
            let clear = Rect::from_center_size(pos2(head.right() - 18.0, head.center().y), Vec2::splat(30.0));
            let place = format!("{} / {}", queue.index + 1, queue.videos.len());
            let count =
                Rect::from_min_max(pos2(clear.left() - 74.0, head.top()), pos2(clear.left() - 4.0, head.bottom()));
            parts::text_in(ui, count, Align::Max, RichText::new(place).font(theme::regular(13.0)).color(theme::MUTED));
            let name = Rect::from_min_max(head.min + vec2(10.0, 0.0), pos2(count.left() - 6.0, head.bottom()));
            let title = queue.title.as_deref().unwrap_or("Antrean");
            parts::text_in(ui, name, Align::Min, RichText::new(title).font(theme::bold(15.5)).color(theme::TEXT));
            let look = ButtonLook::Clear;
            if widgets::icon_button(
                ui,
                clear,
                Id::unique("kosongkan-antrean"),
                Icon::Close,
                "Kosongkan antrean",
                look,
                true,
            )
            .clicked()
            {
                cx.actions.push(Action::ClearQueue);
            }
            ui.add_space(4.0);

            // Yang sedang diputar digulung ke tempat terlihat saat berganti.
            let row = LineLook::Small.height();
            let room = (row * 5.4).min(row * queue.videos.len() as f32);
            let mut list = ScrollArea::vertical().id_salt("isi-antrean").max_height(room).auto_shrink([false, true]);
            if state.deck.queue_at != Some(queue.index) {
                state.deck.queue_at = Some(queue.index);
                list = list.vertical_scroll_offset((queue.index as f32 - 1.0).max(0.0) * row);
            }
            list.show_rows(ui, row, queue.videos.len(), |ui, rows| {
                for index in rows {
                    let video = &queue.videos[index];
                    parts::video_line(ui, cx, video, LineLook::Small, Some(index + 1), || Action::JumpTo(index));
                }
            });
        });
}

/// Letak sudut kiri atas video kecil di bingkai ini: di bawah penunjuk yang
/// sedang menggesernya, di perjalanan ke tempatnya setelah dilepas, atau diam
/// di tempatnya. `card` ID kartunya.
fn mini_corner(ctx: &Context, card: Id, room: Rect, deck: &mut Deck, cx: &mut Cx<'_>, place: [f32; 2]) -> Pos2 {
    let rest = mini_rest(room, place);
    // Dibaca sebelum kartunya digambar, supaya kartunya tidak tertinggal satu
    // bingkai dari penunjuk.
    let touch = ctx.read_response(card);
    let (dragged, dropped) = touch.as_ref().map_or((false, false), |touch| (touch.dragged(), touch.drag_stopped()));
    let (pointer, pressed_at, velocity) =
        ctx.input(|input| (input.pointer.interact_pos(), input.pointer.press_origin(), input.pointer.velocity()));
    if !dragged && !dropped {
        deck.mini.grip = None;
    } else if deck.mini.grip.is_none()
        && let (Some(touch), Some(at)) = (&touch, pressed_at)
    {
        deck.mini.grip = Some(at - touch.rect.min);
        deck.mini.glide = None;
        deck.mini.since = f64::NEG_INFINITY;
        deck.flight = None;
    }

    if let (Some(grip), Some(pointer)) = (deck.mini.grip, pointer) {
        let at = room.clamp(pointer - grip);
        if dropped {
            let place = mini_share(room, room.clamp(at + velocity * MINI_THROW));
            cx.actions.push(Action::PlaceMini(place));
            deck.mini.grip = None;
            deck.mini.glide = Some((at, gerak::now(ctx)));
        }
        return at;
    }
    let Some((from, since)) = deck.mini.glide else { return rest };
    let t = gerak::progress(ctx, since, gerak::GLIDE);
    if t >= 1.0 {
        deck.mini.glide = None;
    }
    from.lerp(rest, t)
}

/// Video kecil di atas halaman lain, atau di halaman tonton yang videonya sudah
/// tergulung ke atas. Awalnya di pojok kanan bawah, dan bisa digeser ke mana
/// saja di lembar isi.
pub fn mini(ui: &mut Ui, sheet: Rect, state: &mut ViewState, cx: &mut Cx<'_>, content: &Content<'_>) {
    let Some(watching) = content.watching else { return };
    let ctx = ui.ctx().clone();
    let id = Id::unique("video-kecil");
    let card_id = id.with("kartu");
    // Di halaman tonton videonya tetap jalan, hanya yang kecil ini yang bisa
    // disembunyikan.
    let reading = matches!(content.route, Route::Watch(_));
    state.deck.enter_mini(&ctx, reading, Rect::everything_below(sheet.top()));

    let size = MINI_PICTURE + vec2(0.0, MINI_FOOT);
    let room = mini_room(sheet, size);
    let mut corner = mini_corner(&ctx, card_id, room, &mut state.deck, cx, content.settings.mini);
    let held = state.deck.mini.grip.is_some();
    // Kartunya memudar masuk selagi gambarnya datang dari halaman tonton, atau
    // sambil naik sedikit.
    let opacity = match &state.deck.flight {
        Some(flight) if flight.to == Place::Mini => {
            gerak::ease_in_out(gerak::linear(&ctx, flight.since, gerak::FLIGHT))
        }
        _ => {
            let shown = gerak::progress(&ctx, state.deck.mini.since, gerak::PAGE);
            corner.y += 16.0 * (1.0 - shown);
            shown
        }
    };

    Area::new(id).order(Order::Middle).fixed_pos(corner).fade_in(false).show(&ctx, |ui| {
        ui.multiply_opacity(opacity);
        let (whole, _) = ui.allocate_exact_size(size, Sense::hover());
        let card = ui.interact(whole, card_id, Sense::click_and_drag());
        card.widget_info(|| WidgetInfo::labeled(Role::Button, true, format!("Kembali ke {}", watching.video.title)));
        paint::glow(ui.painter(), whole, 16, Color32::from_black_alpha(170), 36);
        ui.painter().rect_filled(whole, 14, theme::SURFACE);
        let top = Rect::from_min_size(whole.min, MINI_PICTURE);
        screen(ui, top, state, cx, content, Place::Mini);

        let player = content.player;
        let foot = Rect::from_min_max(pos2(whole.left(), top.bottom()), whole.max);
        let now = gerak::now(&ctx);
        let position = state.deck.position(player.position, now);
        let span = player.length - player.start;
        let share = if span > 0.0 { ((position - player.start) / span).clamp(0.0, 1.0) as f32 } else { 0.0 };
        let line = Rect::from_min_size(foot.min, vec2(whole.width(), 3.0));
        ui.painter().rect_filled(line, 0, Color32::from_white_alpha(40));
        ui.painter().rect_filled(Rect::from_min_size(line.min, vec2(line.width() * share, 3.0)), 0, theme::PINK);

        // Dibuka lagi dengan mengeklik gambarnya, dan digeser dari mana saja.
        let settled = !held && opacity >= 1.0;
        let hovered = settled && ui.rect_contains_pointer(whole);
        let lit = gerak::toward(&ctx, id.with("terang"), hovered, gerak::HOVER);
        if held {
            ctx.set_cursor_icon(CursorIcon::Grabbing);
        } else if hovered {
            let on_picture = ui.rect_contains_pointer(top);
            ctx.set_cursor_icon(if on_picture { CursorIcon::PointingHand } else { CursorIcon::Grab });
        }
        if lit > 0.01 && watching.failure.is_none() {
            let mut layer = ui.new_child(UiBuilder::new().max_rect(top).id_salt("lapis"));
            layer.multiply_opacity(lit);
            let painter = layer.painter();
            painter.rect_filled(top, Place::Mini.corners(), Color32::from_black_alpha(110));
            let glyph = Rect::from_center_size(top.center(), Vec2::splat(30.0));
            widgets::paint_icon(painter, glyph, Icon::Fullscreen, theme::WHITE);
            // Garis pegangan di tepi atas, tanda kartunya bisa digeser.
            let grip = Rect::from_center_size(top.center_top() + vec2(0.0, 11.0), vec2(38.0, 4.0));
            painter.rect_filled(grip, 2, theme::WHITE.gamma_multiply(0.75));
        }

        let button = |x: f32| Rect::from_center_size(pos2(x, foot.center().y + 1.0), Vec2::splat(36.0));
        let close = button(whole.right() - 26.0);
        let label = if reading { "Sembunyikan video kecil" } else { "Tutup video" };
        if widgets::icon_button(ui, close, id.with("tutup"), Icon::Close, label, ButtonLook::Clear, true).clicked() {
            if reading {
                state.deck.put_away = true;
            } else {
                cx.actions.push(Action::CloseVideo);
            }
        }
        let (icon, label) = match player.state {
            State::Playing => (Icon::Pause, "Jeda"),
            State::Ended => (Icon::Replay, "Putar lagi"),
            _ if watching.opening || player.state == State::Waiting => (Icon::Loading, "Memuat"),
            _ => (Icon::Play, "Putar"),
        };
        let toggle = button(whole.right() - 66.0);
        let active = is_active(player) && icon != Icon::Loading;
        if widgets::icon_button(ui, toggle, id.with("putar"), icon, label, ButtonLook::Ghost, active).clicked() {
            cx.actions.push(Action::TogglePause);
        }
        let texts = Rect::from_min_max(foot.min + vec2(14.0, 12.0), pos2(toggle.left() - 8.0, foot.bottom()));
        let mut lines = parts::column(ui, texts, Align::Min);
        lines.spacing_mut().item_spacing.y = 1.0;
        lines.add(parts::plain_label(
            RichText::new(&watching.video.title).font(theme::semibold(13.5)).color(theme::TEXT),
        ));
        let owner = &watching.video.owner.name;
        lines.add(parts::plain_label(RichText::new(owner).font(theme::regular(12.0)).color(theme::MUTED)));
        widgets::focus_ring(ui, &card, whole, 14.0);

        if card.clicked() {
            let route = Route::Watch(watching.video.id.clone());
            if *content.route == route {
                state.deck.to_top = true;
            } else {
                cx.actions.push(Action::Go(route));
            }
        }
    });
}

/// Tombol papan ketik selama ada video.
pub fn key(
    ui: &Ui,
    state: &mut ViewState,
    content: &Content<'_>,
    key: Key,
    modifiers: Modifiers,
    repeat: bool,
    actions: &mut Vec<Action>,
) {
    let now = ui.input(|input| input.time);
    let player = content.player;
    let active = is_active(player);
    let deck = &mut state.deck;
    let settings = content.settings;
    match key {
        Key::Space | Key::K if !repeat && active => {
            let paused = player.state != State::Playing;
            deck.signal(Some(if paused { Icon::Play } else { Icon::Pause }), "", now);
            actions.push(Action::TogglePause);
        }
        Key::J | Key::L | Key::ArrowLeft | Key::ArrowRight if active => {
            let step = match key {
                Key::J => -10.0,
                Key::L => 10.0,
                Key::ArrowLeft => -5.0,
                _ => 5.0,
            };
            let from = deck.position(player.position, now);
            let to = (from + step).clamp(player.start, player.length.max(player.start));
            deck.seek(to, now, actions);
            deck.moved = now;
            deck.signal(None, format!("{}{} detik", if step > 0.0 { "+" } else { "-" }, step.abs()), now);
        }
        Key::ArrowUp | Key::ArrowDown => {
            let from = if settings.muted { 0.0 } else { settings.volume };
            let step = if key == Key::ArrowUp { 0.05 } else { -0.05 };
            let to = ((from + step) * 20.0).round() / 20.0;
            let to = to.clamp(0.0, 1.0);
            deck.signal(None, format!("Volume {}%", (to * 100.0).round() as u32), now);
            actions.push(Action::SetVolume(to));
        }
        Key::M if !repeat => {
            deck.signal(None, if settings.muted { "Suara menyala" } else { "Dibisukan" }, now);
            actions.push(Action::ToggleMute);
        }
        Key::F if !repeat => actions.push(Action::SetFullscreen(!content.fullscreen)),
        Key::T if !repeat && deck.can_widen && !content.fullscreen => actions.push(Action::SetWide(!settings.wide)),
        Key::C if !repeat && content.watching.is_some_and(|watching| !watching.tracks.is_empty()) => {
            deck.signal(None, if settings.captions { "Subtitle mati" } else { "Subtitle menyala" }, now);
            actions.push(Action::ToggleCaptions);
        }
        Key::N if !repeat => actions.push(Action::Next),
        Key::P if !repeat && content.queue.previous().is_some() => actions.push(Action::Previous),
        Key::I if !repeat => match (content.route, content.watching) {
            (Route::Watch(_), _) => actions.push(Action::Shrink),
            (_, Some(watching)) => actions.push(Action::Go(Route::Watch(watching.video.id.clone()))),
            _ => {}
        },
        Key::Escape if content.fullscreen => actions.push(Action::SetFullscreen(false)),
        Key::Comma | Key::Period if modifiers.shift && !player.live => {
            let place = RATES.iter().position(|rate| *rate >= settings.rate - 0.001).unwrap_or(3);
            let place = if key == Key::Period { (place + 1).min(RATES.len() - 1) } else { place.saturating_sub(1) };
            deck.signal(None, format!("Kecepatan {}", rate_name(RATES[place])), now);
            actions.push(Action::SetRate(RATES[place]));
        }
        _ => {
            let digits = [
                Key::Num0,
                Key::Num1,
                Key::Num2,
                Key::Num3,
                Key::Num4,
                Key::Num5,
                Key::Num6,
                Key::Num7,
                Key::Num8,
                Key::Num9,
            ];
            if let Some(digit) = digits.iter().position(|digit| *digit == key).filter(|_| active && !repeat) {
                let to = player.start + (player.length - player.start) * digit as f64 / 10.0;
                deck.seek(to, now, actions);
                deck.moved = now;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pictures_keep_their_shape() {
        let rect = Rect::from_min_size(pos2(0.0, 0.0), vec2(1600.0, 900.0));
        assert_eq!(fitted(rect, vec2(1920.0, 1080.0)), rect);
        for near in [vec2(1918.0, 1080.0), vec2(426.0, 240.0), vec2(846.0, 480.0)] {
            assert_eq!(fitted(rect, near), rect, "{near} tidak memberi garis di tepi");
        }
        let cinema = fitted(rect, vec2(1998.0, 1080.0));
        assert!((cinema.width() - 1600.0).abs() < 0.01 && (cinema.height() - 864.86).abs() < 0.01, "{cinema}");
        let upright = fitted(rect, vec2(1080.0, 1920.0));
        assert!((upright.height() - 900.0).abs() < 0.01 && (upright.width() - 506.25).abs() < 0.01);
        assert_eq!(upright.center(), rect.center());
        assert_eq!(fitted(rect, Vec2::ZERO), rect);
        // Juga di letak pecahan, seperti saat gambarnya berpindah tempat.
        for step in 0..50 {
            let away = Rect::from_min_size(pos2(878.3, 527.7), vec2(336.0, 189.0));
            let between = rect.lerp_towards(&away, step as f32 / 49.0);
            assert_eq!(fitted(between, vec2(1280.0, 720.0)), between);
        }
    }

    #[test]
    fn the_small_player_rests_where_it_was_dropped() {
        let sheet = Rect::from_min_max(pos2(232.0, 56.0), pos2(1232.0, 792.0));
        let size = MINI_PICTURE + vec2(0.0, MINI_FOOT);
        let room = mini_room(sheet, size);
        assert_eq!(room.max + size + Vec2::splat(MINI_MARGIN), sheet.max);
        assert_eq!(mini_rest(room, [1.0, 1.0]), room.max, "awalnya di pojok kanan bawah");

        // Dekat dengan batasnya menempel, selebihnya tetap di tempat.
        let near = room.left_top() + vec2(MINI_SNAP - 1.0, 0.0);
        assert_eq!(mini_share(room, near), [0.0, 0.0]);
        assert_eq!(mini_share(room, room.right_bottom() - vec2(3.0, MINI_SNAP - 1.0)), [1.0, 1.0]);
        let free = room.center() + vec2(30.0, -60.0);
        let back = mini_rest(room, mini_share(room, free));
        assert!((back - free).length() < 0.01, "{back:?} seharusnya {free:?}");

        // Pengaturan yang rusak dan lembar yang terlalu sempit tetap memberi
        // tempat di dalam lembarnya.
        assert_eq!(mini_rest(room, [7.0, -3.0]), room.right_top());
        let tight = mini_room(Rect::from_min_size(pos2(68.0, 56.0), vec2(300.0, 200.0)), size);
        assert_eq!(tight.min, tight.max);
        assert_eq!(mini_rest(tight, mini_share(tight, tight.min)), tight.min);
    }

    #[test]
    fn cropped_pictures_take_off_whole() {
        let hero = Rect::from_min_size(pos2(100.0, 50.0), vec2(1600.0, 400.0));
        let whole = covering(hero);
        assert_eq!((whole.center(), whole.width(), whole.height()), (hero.center(), 1600.0, 900.0));
        let card = Rect::from_min_size(pos2(10.0, 10.0), vec2(320.0, 180.0));
        assert_eq!(covering(card), card);
    }

    #[test]
    fn chapters_are_found_by_time() {
        let chapter = |start: u32| Chapter { title: start.to_string(), start };
        let chapters = [chapter(0), chapter(30), chapter(90)];
        let at = |seconds: f64| chapter_at(&chapters, seconds).map(|chapter| chapter.start);
        assert_eq!([at(0.0), at(29.0), at(30.0), at(500.0)], [Some(0), Some(0), Some(30), Some(90)]);
        assert_eq!(chapter_at(&[], 3.0), None);
        assert_eq!(chapter_at(&chapters[1..], 3.0), None, "sebelum bab pertama");
    }

    #[test]
    fn the_bar_stays_where_it_was_sent() {
        let mut deck = Deck::default();
        let mut actions = Vec::new();
        deck.seek(60.0, 10.0, &mut actions);
        assert_eq!(actions, [Action::Seek(60.0)]);
        assert_eq!(deck.position(5.0, 10.1), 60.0, "pemutarnya belum sampai");
        assert_eq!(deck.position(60.4, 10.6), 60.4, "sudah sampai");
        assert_eq!(deck.position(5.0, 10.7), 5.0);
        deck.seek(60.0, 20.0, &mut actions);
        assert_eq!(deck.position(5.0, 22.0), 5.0, "tidak menunggu selamanya");
    }

    #[test]
    fn speeds_are_written_the_indonesian_way() {
        assert_eq!([rate_name(1.0), rate_name(1.25), rate_name(2.0)], ["Normal", "1,25x", "2x"]);
    }
}
