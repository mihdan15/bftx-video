//! Potongan tampilan yang dipakai lebih dari satu halaman: kartu video,
//! deretan yang digeser ke samping, dan keterangan di tengah halaman.
//!
//! Rak tidak semuanya sama. Selain deretan kartu biasa ada deretan bernomor,
//! satu kartu besar dengan beberapa baris di sampingnya, Shorts yang tegak,
//! dan playlist yang tampak bertumpuk.

use bftx_video_core::model::{Broadcast, Channel, Playlist, Video, clock};
use eframe::egui::text::{LayoutJob, TextFormat};
use eframe::egui::{
    Align, Align2, Color32, CornerRadius, CursorIcon, FontId, Id, Label, Layout, Popup, PopupCloseBehavior, Rect,
    Response, RichText, Role, ScrollArea, Sense, Shape, Spinner, Stroke, StrokeKind, Ui, UiBuilder, Vec2, WidgetInfo,
    layers::ShapeIdx, pos2, scroll_area::ScrollBarVisibility, vec2,
};

use crate::gerak;
use crate::images::Images;
use crate::paint::{self, Side};
use crate::player::State;
use crate::reel::Onward;
use crate::store::{Library, Lists};
use crate::theme;
use crate::view::{Action, Content, Route, menu_frame};
use crate::widgets::{self, ButtonLook, Icon, PillLook};

/// Yang dibawa tiap potongan tampilan selagi menggambar.
pub struct Cx<'a> {
    pub images: &'a mut Images,
    /// Untuk menandai yang disimpan dan yang dilanggani.
    pub lists: &'a Lists,
    /// Untuk menandai sejauh mana sebuah video sudah ditonton.
    pub library: &'a Library,
    /// ID video yang sedang ditonton.
    pub watching: Option<&'a str>,
    /// Video itu sedang berjalan, bukan dijeda.
    pub moving: bool,
    pub actions: &'a mut Vec<Action>,
    /// Gambar yang baru saja diklik untuk membuka videonya.
    pub launch: Option<Launch>,
}

/// Gambar sebuah video yang diklik. Dari tempatnya gambar itu berpindah ke
/// halaman tonton.
#[derive(Debug, Clone)]
pub struct Launch {
    pub rect: Rect,
    pub radius: u8,
    /// Alamat gambarnya, yang sudah dimuat karena sedang tampil.
    pub url: String,
}

impl Launch {
    /// Ukuran gambar yang diminta kartunya.
    pub fn points(&self) -> f32 {
        widgets::picture_points(self.rect.size())
    }
}

impl<'a> Cx<'a> {
    pub fn new(images: &'a mut Images, content: &Content<'a>, actions: &'a mut Vec<Action>) -> Cx<'a> {
        Cx {
            images,
            lists: content.lists,
            library: content.library,
            watching: content.watching.map(|watching| watching.video.id.as_str()),
            moving: content.player.state == State::Playing,
            actions,
            launch: None,
        }
    }

    /// Membuka `video` dari kartunya, yang gambarnya ada di `picture`.
    pub fn open(&mut self, video: &Video, picture: Rect, radius: f32, url: String) {
        self.launch = Some(Launch { rect: picture, radius: radius as u8, url });
        self.actions.push(Action::Watch { video: video.clone(), from: None });
    }
}

/// Isi yang sedang memudar masuk sambil naik `rise` titik. `shown` dari 0
/// sampai 1.
pub fn arriving<R>(ui: &mut Ui, shown: f32, rise: f32, add_contents: impl FnOnce(&mut Ui) -> R) -> R {
    let area = ui.available_rect_before_wrap().translate(vec2(0.0, rise * (1.0 - shown)));
    let contents = |ui: &mut Ui| {
        ui.multiply_opacity(shown);
        add_contents(ui)
    };
    ui.scope_builder(UiBuilder::new().max_rect(area), contents).inner
}

/// Jarak dari tepi latar kartu ke isinya. Judul bagian dimasukkan sejauh ini
/// juga, supaya sejajar dengan gambar.
pub const INSET: f32 = 10.0;

const OFFLINE: &str = "Tidak bisa terhubung ke YouTube. Periksa sambungan internet, lalu coba lagi.";

/// Ruang gambar di dalam `rect` yang menyusun isinya dari atas ke bawah.
pub fn column(ui: &mut Ui, rect: Rect, align: Align) -> Ui {
    ui.new_child(UiBuilder::new().max_rect(rect).layout(Layout::top_down(align)))
}

/// Teks satu baris yang dipotong kalau tidak muat. Tidak bisa diblok, supaya
/// klik padanya sampai ke kendali di bawahnya.
pub fn plain_label(text: RichText) -> Label {
    Label::new(text).truncate().selectable(false)
}

/// Teks yang boleh turun baris sampai `rows` baris, lalu dipotong.
pub fn clamped_label(text: &str, font: FontId, color: Color32, rows: usize) -> Label {
    let mut job = LayoutJob::simple(text.to_owned(), font, color, f32::INFINITY);
    job.wrap.max_rows = rows;
    job.wrap.overflow_character = Some('\u{2026}');
    Label::new(job).wrap().selectable(false)
}

/// Satu baris teks di dalam `rect`, rata kiri atau kanan, di tengah tingginya.
pub fn text_in(ui: &mut Ui, rect: Rect, side: Align, text: RichText) -> Response {
    let layout =
        if side == Align::Max { Layout::right_to_left(Align::Center) } else { Layout::left_to_right(Align::Center) };
    ui.new_child(UiBuilder::new().max_rect(rect).layout(layout)).add(plain_label(text))
}

/// Tulisan yang bisa diklik, tanpa latar.
pub fn text_button(ui: &mut Ui, text: &str, color: Color32) -> Response {
    let galley = ui.painter().layout_no_wrap(text.to_owned(), theme::semibold(13.5), color);
    let (rect, response) = ui.allocate_exact_size(galley.size() + vec2(0.0, 8.0), Sense::click());
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, text));
    if ui.is_rect_visible(rect) {
        let lit = response.hovered() || response.has_focus();
        let color = if lit { theme::WHITE } else { color };
        let at = rect.min + vec2(0.0, 4.0);
        ui.painter().galley_with_override_text_color(at, galley, color);
        if response.has_focus() {
            ui.painter().rect_stroke(
                rect.expand2(vec2(5.0, 0.0)),
                6,
                Stroke::new(1.5, theme::WHITE),
                StrokeKind::Outside,
            );
        }
    }
    response.on_hover_cursor(CursorIcon::PointingHand)
}

/// Satu atau dua baris keterangan di tengah halaman.
pub fn notice(ui: &mut Ui, text: &str, detail: Option<&str>, busy: bool) {
    ui.vertical_centered(|ui| {
        ui.add_space((ui.available_height() * 0.34).max(24.0));
        if busy {
            ui.add(Spinner::new().size(24.0).color(theme::ACCENT));
            ui.add_space(8.0);
        }
        ui.label(RichText::new(text).font(theme::regular(15.0)).color(theme::MUTED));
        if let Some(detail) = detail.filter(|detail| !detail.is_empty()) {
            ui.label(RichText::new(detail).font(theme::regular(12.5)).color(theme::FAINT));
        }
    });
}

/// Halaman yang belum ada isinya: ikon besar, penjelasan, dan sebuah tombol
/// kalau ada yang bisa dilakukan. Mengembalikan benar kalau tombolnya diklik.
pub fn empty(ui: &mut Ui, icon: Icon, title: &str, text: &str, button: Option<&str>) -> bool {
    let mut clicked = false;
    ui.vertical_centered(|ui| {
        ui.add_space((ui.available_height() * 0.22).max(24.0));
        let (area, _) = ui.allocate_exact_size(Vec2::splat(84.0), Sense::hover());
        ui.painter().circle_filled(area.center(), 42.0, theme::SURFACE);
        widgets::paint_icon(
            ui.painter(),
            Rect::from_center_size(area.center(), Vec2::splat(38.0)),
            icon,
            theme::ACCENT,
        );
        ui.add_space(10.0);
        ui.label(RichText::new(title).font(theme::bold(20.0)).color(theme::TEXT));
        ui.scope(|ui| {
            ui.set_max_width(440.0);
            ui.label(RichText::new(text).font(theme::regular(14.5)).color(theme::MUTED));
        });
        if let Some(button) = button {
            ui.add_space(12.0);
            clicked = widgets::pill_button(ui, None, button, button, PillLook::Primary).clicked();
        }
    });
    clicked
}

/// Keterangan bahwa isi halaman gagal dimuat, dengan tombol untuk mencoba
/// lagi. Kalau gagalnya karena tidak bisa terhubung, itu yang dikatakan.
pub fn failure(ui: &mut Ui, cx: &mut Cx<'_>, text: &str, offline: bool, detail: &str) {
    ui.vertical_centered(|ui| {
        ui.add_space((ui.available_height() * 0.30).max(24.0));
        ui.label(RichText::new(if offline { OFFLINE } else { text }).font(theme::regular(15.0)).color(theme::MUTED));
        if !detail.is_empty() {
            ui.label(RichText::new(detail).font(theme::regular(12.5)).color(theme::FAINT));
        }
        ui.add_space(12.0);
        if widgets::pill_button(ui, None, "Coba lagi", "Coba lagi", PillLook::Quiet).clicked() {
            cx.actions.push(Action::Retry);
        }
    });
}

/// Satu baris keterangan di bawah judul bagian: sedang dimuat, atau gagal.
pub fn section_note(ui: &mut Ui, text: &str, busy: bool) {
    ui.horizontal(|ui| {
        ui.add_space(INSET);
        if busy {
            ui.add(Spinner::new().size(16.0).color(theme::ACCENT));
        }
        ui.label(RichText::new(text).font(theme::regular(13.5)).color(theme::MUTED));
    });
}

/// Lingkaran berputar di dasar daftar yang lanjutannya sedang dimuat.
pub fn loading_more(ui: &mut Ui) {
    ui.vertical_centered(|ui| {
        ui.add_space(14.0);
        ui.add(Spinner::new().size(22.0).color(theme::ACCENT));
        ui.add_space(14.0);
    });
}

/// Meminta bingkai berikutnya sebentar lagi, untuk batang yang naik turun.
/// Cukup sekitar 15 kali sedetik supaya tetap ringan.
pub fn keep_moving(ui: &Ui) {
    ui.ctx().request_repaint_after(std::time::Duration::from_millis(66));
}

/// Lebar tiap kartu supaya `fits` kartu tepat memenuhi `width`, dengan kartu
/// paling sempit `smallest`.
pub fn spread(width: f32, smallest: f32, gap: f32) -> (usize, f32) {
    let fits = ((width + gap) / (smallest + gap)).floor().max(1.0);
    (fits as usize, (width - (fits - 1.0) * gap) / fits)
}

/// Kartu video paling sempit, termasuk latarnya, dan jarak antarkartunya.
pub const VIDEO_SMALLEST: f32 = 256.0;
pub const VIDEO_GAP: f32 = 4.0;

/// Nama yang dibacakan pembaca layar.
pub fn video_name(video: &Video) -> String {
    let mut name = video.title.clone();
    if !video.owner.name.is_empty() {
        name.push_str(", ");
        name.push_str(&video.owner.name);
    }
    if video.is_live() {
        name.push_str(", siaran langsung");
    } else if let Some(seconds) = video.seconds {
        name.push_str(", ");
        name.push_str(&clock(u64::from(seconds)));
    }
    name
}

/// Pilihan untuk satu video, di menu titik tiga dan di klik kanan.
fn video_menu(ui: &mut Ui, cx: &mut Cx<'_>, video: &Video) {
    ui.spacing_mut().item_spacing.y = 2.0;
    let later = cx.lists.is_later(&video.id);
    let (icon, label) = if later { (Icon::Check, "Hapus dari Tonton nanti") } else { (Icon::Clock, "Tonton nanti") };
    if widgets::menu_row(ui, Some(icon), label, None, later).clicked() {
        cx.actions.push(Action::ToggleLater(video.clone()));
    }
    if widgets::menu_row(ui, Some(Icon::List), "Putar berikutnya", None, false).clicked() {
        cx.actions.push(Action::PlayNext(video.clone()));
    }
    if let Some(channel) = &video.owner.id
        && widgets::menu_row(ui, Some(Icon::Person), "Buka kanal", None, false).clicked()
    {
        cx.actions.push(Action::Go(Route::Channel(channel.clone())));
    }
    if widgets::menu_row(ui, Some(Icon::Copy), "Salin tautan", None, false).clicked() {
        cx.actions.push(Action::Copy { text: video.address(), note: "Tautan disalin" });
    }
    if widgets::menu_row(ui, Some(Icon::Outside), "Buka di YouTube", None, false).clicked() {
        cx.actions.push(Action::OpenOutside(video.address()));
    }
    if cx.library.share(&video.id).is_some()
        && widgets::menu_row(ui, Some(Icon::Trash), "Hapus dari riwayat", None, false).clicked()
    {
        cx.actions.push(Action::Forget(video.id.clone()));
    }
}

const MENU_WIDTH: f32 = 236.0;

/// Memasang menu sebuah video pada kartunya: klik kanan di mana pun, dan
/// tombol titik tiga di `dots` selama kartunya ditunjuk. Benar kalau kliknya
/// mengenai tombol itu.
fn with_menu(
    ui: &mut Ui,
    cx: &mut Cx<'_>,
    card: &Response,
    (dots, look): (Rect, ButtonLook),
    lit: bool,
    video: &Video,
) -> bool {
    let popup = |response: &Response| {
        Popup::menu(response).frame(menu_frame()).width(MENU_WIDTH).close_behavior(PopupCloseBehavior::CloseOnClick)
    };
    let button_id = card.id.with("pilihan");
    let menu_id = button_id.with("menu");
    let mut hit = false;
    if lit || Popup::is_id_open(ui.ctx(), menu_id) {
        let button = widgets::icon_button(ui, dots, button_id, Icon::Dots, "Pilihan", look, true);
        hit = button.clicked();
        popup(&button).id(menu_id).gap(4.0).show(|ui| video_menu(ui, cx, video));
    }
    Popup::context_menu(card).frame(menu_frame()).width(MENU_WIDTH).show(|ui| video_menu(ui, cx, video));
    hit
}

/// Gambar sebuah video dengan tandanya: panjang atau siaran langsung, sejauh
/// mana sudah ditonton, dan tombol Tonton nanti saat ditunjuk. Benar kalau
/// kliknya mengenai tombol itu.
fn video_picture(ui: &mut Ui, cx: &mut Cx<'_>, rect: Rect, video: &Video, id: Id, lit: f32, radius: f32) -> bool {
    let url = widgets::thumbnail(ui, video, rect.width());
    widgets::zoomed_picture(ui, cx.images, rect, Some(&url), radius, lit);
    let playing = cx.watching == Some(video.id.as_str());
    if playing {
        let painter = ui.painter();
        painter.rect_filled(rect, radius, Color32::from_black_alpha(130));
        let size = (rect.height() * 0.22).clamp(14.0, 34.0);
        let bars = Rect::from_center_size(rect.center(), vec2(size, size * 0.9));
        paint::equalizer(painter, bars, theme::WHITE, ui.input(|input| input.time), cx.moving);
        if cx.moving {
            keep_moving(ui);
        }
    }

    // Batang kecil di dasar gambar untuk video yang pernah ditonton.
    let small = rect.width() < 200.0;
    let side = if small { 6.0 } else { 8.0 };
    let mut corner = rect.right_bottom() - vec2(side, side);
    if let Some(share) = cx.library.share(&video.id).filter(|_| !video.is_live()) {
        let track = Rect::from_min_max(
            pos2(rect.left() + side, rect.bottom() - side - 3.0),
            pos2(rect.right() - side, rect.bottom() - side),
        );
        ui.painter().rect_filled(track, 1.5, Color32::from_white_alpha(90));
        let done = Rect::from_min_size(track.min, vec2(track.width() * share.max(0.03), track.height()));
        ui.painter().rect_filled(done, 1.5, theme::PINK);
        corner.y -= 8.0;
    }
    match (video.broadcast, video.seconds) {
        // Di gambar sekecil ini, durasinya menutupi tanda sedang diputar.
        _ if playing && rect.width() < 120.0 => {}
        (Broadcast::Live, _) => widgets::tag(ui.painter(), corner, "LIVE", theme::PINK),
        (Broadcast::Upcoming, _) => widgets::tag(ui.painter(), corner, "Segera", Color32::from_black_alpha(200)),
        (Broadcast::No, Some(seconds)) => {
            widgets::tag(ui.painter(), corner, &clock(u64::from(seconds)), Color32::from_black_alpha(200));
        }
        (Broadcast::No, None) => {}
    }

    if lit <= 0.01 || small {
        return false;
    }
    let later = cx.lists.is_later(&video.id);
    let button = Rect::from_center_size(rect.right_top() + vec2(-24.0, 24.0), Vec2::splat(34.0));
    let label = if later { "Hapus dari Tonton nanti" } else { "Tonton nanti" };
    let icon = if later { Icon::Check } else { Icon::Clock };
    let clicked = widgets::icon_button(ui, button, id.with("nanti"), icon, label, ButtonLook::Over, true).clicked();
    if clicked {
        cx.actions.push(Action::ToggleLater(video.clone()));
    }
    clicked
}

/// Cahaya warna gambar di belakang kartu yang ditunjuk. `lit` 0 sampai 1.
/// Latar kartunya dipasang [`close_backdrop`] setelah tinggi tulisannya
/// diketahui, di tempat yang disisakan di sini.
fn backdrop(ui: &Ui, cx: &Cx<'_>, picture: Rect, url: &str, lit: f32) -> ShapeIdx {
    let slot = ui.painter().add(Shape::Noop);
    if lit > 0.01 {
        let color = cx.images.color(url).unwrap_or(theme::PINK);
        paint::glow(ui.painter(), picture, widgets::PICTURE_RADIUS, color.gamma_multiply(0.4 * lit), 30);
    }
    slot
}

/// Memasang latar kartu sampai sedikit di bawah tulisan terakhirnya.
fn close_backdrop(ui: &Ui, slot: ShapeIdx, card: Rect, lines: &Ui, lit: f32) {
    if lit > 0.01 {
        let bottom = (lines.min_rect().bottom() + INSET).min(card.bottom());
        let area = Rect::from_min_max(card.min, pos2(card.right(), bottom));
        ui.painter().set(slot, Shape::rect_filled(area, 18, Color32::from_white_alpha((16.0 * lit) as u8)));
    }
}

/// Seberapa terang sebuah kartu, 0 sampai 1, mengikuti penunjuk.
fn light(ui: &Ui, response: &Response) -> f32 {
    let hovered = response.contains_pointer() || response.has_focus();
    gerak::toward(ui.ctx(), response.id.with("terang"), hovered, 0.15)
}

/// Yang ditulis di bawah gambar sebuah kartu.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Credit {
    /// Foto kanal, namanya, dan keterangan video.
    Channel,
    /// Hanya keterangan video, untuk halaman kanalnya sendiri.
    None,
}

/// Kartu video selebar `width`, termasuk latarnya.
pub fn video_card(ui: &mut Ui, cx: &mut Cx<'_>, video: &Video, width: f32, credit: Credit) {
    const PHOTO: f32 = 34.0;
    let picture_width = width - 2.0 * INSET;
    let picture_height = picture_width * 9.0 / 16.0;
    let texts = if credit == Credit::Channel { 82.0 } else { 62.0 };
    let height = INSET + picture_height + 12.0 + texts + 4.0;
    let (rect, response) = ui.allocate_exact_size(vec2(width, height), Sense::click());
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, video_name(video)));
    if !ui.is_rect_visible(rect) {
        return;
    }

    let picture = Rect::from_min_size(rect.min + Vec2::splat(INSET), vec2(picture_width, picture_height));
    let lit = light(ui, &response);
    let url = widgets::thumbnail(ui, video, picture.width());
    let slot = backdrop(ui, cx, picture, &url, lit);
    let mut taken = video_picture(ui, cx, picture, video, response.id, lit, widgets::PICTURE_RADIUS);

    let mut left = picture.left();
    let top = picture.bottom() + 12.0;
    if credit == Credit::Channel {
        let photo = Rect::from_min_size(pos2(left, top), Vec2::splat(PHOTO));
        widgets::avatar(ui, cx.images, photo, video.owner.avatar.as_deref(), &video.owner.name);
        if let Some(channel) = &video.owner.id {
            let open = ui.interact(photo, response.id.with("kanal"), Sense::click());
            let name = format!("Buka kanal {}", video.owner.name);
            open.widget_info(|| WidgetInfo::labeled(Role::Button, true, &name));
            if open.on_hover_cursor(CursorIcon::PointingHand).on_hover_text(&video.owner.name).clicked() {
                cx.actions.push(Action::Go(Route::Channel(channel.clone())));
                taken = true;
            }
        }
        left = photo.right() + 11.0;
    }
    let dots = Rect::from_center_size(pos2(picture.right() - 10.0, top + 11.0), Vec2::splat(28.0));
    let area = Rect::from_min_max(pos2(left, top - 1.0), pos2(dots.left() - 2.0, rect.bottom()));
    let mut lines = column(ui, area, Align::Min);
    let color = if cx.watching == Some(video.id.as_str()) { theme::ACCENT } else { theme::TEXT };
    lines.add(clamped_label(&video.title, theme::semibold(14.5), color, 2));
    // Di bawah judul, tulisannya boleh sampai ke bawah tombol titik tiga.
    let mut lines = below(ui, &lines, picture.right());
    if credit == Credit::Channel {
        lines.add(plain_label(RichText::new(&video.owner.name).font(theme::regular(13.0)).color(theme::MUTED)));
    }
    lines.add(plain_label(RichText::new(video.facts()).font(theme::regular(13.0)).color(theme::MUTED)));
    close_backdrop(ui, slot, rect, &lines, lit);
    taken |= with_menu(ui, cx, &response, (dots, ButtonLook::Clear), lit > 0.01, video);

    if response.on_hover_cursor(CursorIcon::PointingHand).clicked() && !taken {
        cx.open(video, picture, widgets::PICTURE_RADIUS, url);
    }
}

/// Kolom lanjutan tepat di bawah tulisan `above`, sampai ke `right`.
fn below(ui: &mut Ui, above: &Ui, right: f32) -> Ui {
    let title = above.min_rect();
    let area = Rect::from_min_max(pos2(title.left(), title.bottom() + 2.0), pos2(right, title.bottom() + 60.0));
    let mut lines = column(ui, area, Align::Min);
    lines.spacing_mut().item_spacing.y = 2.0;
    lines
}

/// Kisi kartu video yang memenuhi lebar halaman.
pub fn grid<'a>(ui: &mut Ui, cx: &mut Cx<'_>, videos: impl Iterator<Item = &'a Video>, credit: Credit) {
    let (fits, width) = spread(ui.available_width(), VIDEO_SMALLEST, VIDEO_GAP);
    let mut videos = videos.peekable();
    ui.spacing_mut().item_spacing.y = 10.0;
    while videos.peek().is_some() {
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = VIDEO_GAP;
            for video in videos.by_ref().take(fits) {
                video_card(ui, cx, video, width, credit);
            }
        });
    }
}

/// Baris video: gambar di kiri, tulisan di kanan. `number` ditulis di depan
/// gambar kalau ada. `after` menggambar tombol tambahan di ujung kanan dan
/// mengembalikan benar kalau kliknya mengenai tombol itu.
pub fn video_line(
    ui: &mut Ui,
    cx: &mut Cx<'_>,
    video: &Video,
    look: LineLook,
    number: Option<usize>,
    on_click: impl FnOnce() -> Action,
) -> Response {
    let picture_size = look.picture();
    let height = picture_size.y + 2.0 * look.pad();
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::click());
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, video_name(video)));
    if !ui.is_rect_visible(rect) {
        return response;
    }
    let lit = light(ui, &response);
    let current = cx.watching == Some(video.id.as_str());
    if current || lit > 0.01 {
        let alpha = (16.0 * lit).max(if current { 14.0 } else { 0.0 });
        ui.painter().rect_filled(rect, 14, Color32::from_white_alpha(alpha as u8));
    }
    let mut left = rect.left() + look.pad();
    if let Some(number) = number {
        let area = Rect::from_min_size(pos2(left, rect.top()), vec2(34.0, rect.height()));
        let color = if current { theme::ACCENT } else { theme::FAINT };
        let text = RichText::new(number.to_string()).font(theme::regular(13.5)).color(color);
        ui.new_child(
            UiBuilder::new()
                .max_rect(area)
                .layout(Layout::centered_and_justified(eframe::egui::Direction::LeftToRight)),
        )
        .add(plain_label(text));
        left = area.right() + 4.0;
    }
    let picture = Rect::from_min_size(pos2(left, rect.top() + look.pad()), picture_size);
    let radius = if look == LineLook::Large { 14.0 } else { 9.0 };
    let mut taken = video_picture(ui, cx, picture, video, response.id, lit, radius);

    let dots = Rect::from_center_size(pos2(rect.right() - 20.0, picture.top() + 13.0), Vec2::splat(28.0));
    let texts = Rect::from_min_max(
        pos2(picture.right() + look.gap(), picture.top()),
        pos2(dots.left() - 4.0, picture.bottom()),
    );
    let mut lines = column(ui, texts, Align::Min);
    let color = if current { theme::ACCENT } else { theme::TEXT };
    match look {
        LineLook::Large => {
            lines.spacing_mut().item_spacing.y = 5.0;
            lines.add_space(2.0);
            lines.add(clamped_label(&video.title, theme::semibold(17.5), color, 2));
            lines.add(plain_label(RichText::new(video.facts()).font(theme::regular(13.0)).color(theme::MUTED)));
            lines.add_space(6.0);
            taken |= owner_line(&mut lines, cx, video);
            if let Some(snippet) = &video.snippet {
                lines.add_space(6.0);
                lines.add(clamped_label(snippet, theme::regular(13.0), theme::MUTED, 2));
            }
        }
        LineLook::Medium | LineLook::Small => {
            let size = if look == LineLook::Medium { 14.0 } else { 13.5 };
            lines.add(clamped_label(&video.title, theme::semibold(size), color, 2));
            let mut lines = below(ui, &lines, rect.right() - 6.0);
            lines.add(plain_label(RichText::new(&video.owner.name).font(theme::regular(12.5)).color(theme::MUTED)));
            // Baris antrean hanya setinggi judul dan nama kanalnya.
            if look == LineLook::Medium {
                lines.add(plain_label(RichText::new(video.facts()).font(theme::regular(12.5)).color(theme::MUTED)));
            }
        }
    }
    taken |= with_menu(ui, cx, &response, (dots, ButtonLook::Clear), lit > 0.01, video);
    let response = response.on_hover_cursor(CursorIcon::PointingHand);
    if response.clicked() && !taken {
        let url = widgets::thumbnail(ui, video, picture.width());
        cx.launch = Some(Launch { rect: picture, radius: radius as u8, url });
        cx.actions.push(on_click());
    }
    response
}

/// Besar baris video.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum LineLook {
    /// Hasil pencarian.
    Large,
    /// Video terkait dan isi playlist.
    Medium,
    /// Antrean di samping video.
    Small,
}

impl LineLook {
    fn picture(self) -> Vec2 {
        match self {
            LineLook::Large => vec2(292.0, 164.25),
            LineLook::Medium => vec2(156.0, 87.75),
            LineLook::Small => vec2(100.0, 56.25),
        }
    }

    /// Tinggi satu baris.
    pub fn height(self) -> f32 {
        self.picture().y + 2.0 * self.pad()
    }

    fn pad(self) -> f32 {
        match self {
            LineLook::Large => INSET,
            LineLook::Medium => 7.0,
            LineLook::Small => 5.0,
        }
    }

    fn gap(self) -> f32 {
        if self == LineLook::Large { 18.0 } else { 12.0 }
    }
}

/// Foto dan nama kanal yang bisa diklik. Benar kalau diklik.
fn owner_line(ui: &mut Ui, cx: &mut Cx<'_>, video: &Video) -> bool {
    if video.owner.name.is_empty() {
        return false;
    }
    let galley = ui.painter().layout_no_wrap(video.owner.name.clone(), theme::regular(13.5), theme::MUTED);
    let width = (26.0 + 9.0 + galley.size().x).min(ui.available_width());
    let (rect, response) = ui.allocate_exact_size(vec2(width, 26.0), Sense::click());
    let name = format!("Buka kanal {}", video.owner.name);
    response.widget_info(|| WidgetInfo::labeled(Role::Button, video.owner.id.is_some(), &name));
    let photo = Rect::from_min_size(rect.min, Vec2::splat(26.0));
    widgets::avatar(ui, cx.images, photo, video.owner.avatar.as_deref(), &video.owner.name);
    let color = if response.hovered() && video.owner.id.is_some() { theme::WHITE } else { theme::MUTED };
    let at = pos2(photo.right() + 9.0, rect.center().y - galley.size().y / 2.0);
    ui.painter().with_clip_rect(rect.intersect(ui.clip_rect())).galley_with_override_text_color(at, galley, color);
    let Some(channel) = &video.owner.id else { return false };
    let clicked = response.on_hover_cursor(CursorIcon::PointingHand).clicked();
    if clicked {
        cx.actions.push(Action::Go(Route::Channel(channel.clone())));
    }
    clicked
}

/// Ukuran sebuah deretan.
#[derive(Clone, Copy, Debug)]
pub struct Lane {
    /// Lebar kartu yang paling sempit.
    pub smallest: f32,
    /// Jarak antarkartu.
    pub gap: f32,
    /// Jarak isi kartu dari tepinya. Judul deretannya ikut masuk sejauh ini,
    /// supaya sejajar dengan gambar pertama.
    pub inset: f32,
}

impl Lane {
    const fn cards(smallest: f32, gap: f32) -> Lane {
        Lane { smallest, gap, inset: INSET }
    }
}

/// Deretan yang digeser ke samping. Kartunya dilebarkan supaya beberapa kartu
/// tepat memenuhi halaman. Tombol geser muncul kalau isinya tidak muat. `open`
/// membuka halaman lengkapnya saat judulnya diklik.
pub fn strip(
    ui: &mut Ui,
    salt: impl std::hash::Hash + Copy + std::fmt::Debug,
    title: &str,
    open: Option<(&mut Vec<Action>, Action)>,
    lane: Lane,
    count: usize,
    mut draw: impl FnMut(&mut Ui, usize, f32),
) {
    // Posisi geser dan batasnya dari bingkai lalu, untuk tombol geser.
    let metrics = ui.make_persistent_id(("rak", salt));
    let [offset, max]: [f32; 2] = ui.data(|data| data.get_temp(metrics)).unwrap_or([0.0, 0.0]);
    let turn = header(ui, title, open, Some((metrics, offset, max)), lane.inset);

    let gap = lane.gap;
    let (_, card) = spread(ui.available_width(), lane.smallest, gap);
    let stride = card + gap;
    let output = ScrollArea::horizontal()
        .id_salt(("rak-geser", salt))
        .scroll_bar_visibility(ScrollBarVisibility::AlwaysHidden)
        .auto_shrink([false, true])
        .show(ui, |ui| {
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                if turn != 0.0 {
                    // Geser sejauh isi yang muat, dibulatkan ke kartu utuh.
                    let fits = ((ui.clip_rect().width() + gap) / stride).floor().max(1.0);
                    ui.scroll_with_delta(vec2(-turn * fits * stride, 0.0));
                }
                for index in 0..count {
                    draw(ui, index, card);
                }
            });
        });
    let max = (output.content_size.x - output.inner_rect.width()).max(0.0);
    ui.data_mut(|data| data.insert_temp(metrics, [output.state.clamped_offset().x, max]));
}

/// Judul bagian. Kalau `open` diberikan, judulnya bisa diklik. Kalau `scroll`
/// diberikan (ID, posisi geser, batas geser) dan isinya tidak muat, tombol
/// geser ikut digambar. Mengembalikan arah geser yang diminta: -1, 0, atau 1.
pub fn header(
    ui: &mut Ui,
    title: &str,
    open: Option<(&mut Vec<Action>, Action)>,
    scroll: Option<(Id, f32, f32)>,
    inset: f32,
) -> f32 {
    const HEIGHT: f32 = 40.0;
    const ARROW: f32 = 32.0;
    let (header_id, header) = ui.allocate_space(vec2(ui.available_width(), HEIGHT));
    let mut title_rect = header.shrink2(vec2(inset, 0.0));
    let mut turn = 0.0;
    if let Some((metrics, offset, max)) = scroll.filter(|(_, _, max)| *max > 0.5) {
        let right =
            Rect::from_center_size(pos2(header.right() - inset - ARROW / 2.0, header.center().y), Vec2::splat(ARROW));
        let left = right.translate(vec2(-(ARROW + 8.0), 0.0));
        title_rect.max.x = left.left() - 12.0;
        let (left_id, right_id) = (metrics.with("kiri"), metrics.with("kanan"));
        let label = format!("Geser {title} ke kiri");
        if widgets::icon_button(ui, left, left_id, Icon::Left, &label, ButtonLook::Soft, offset > 0.5).clicked() {
            turn = -1.0;
        }
        let label = format!("Geser {title} ke kanan");
        if widgets::icon_button(ui, right, right_id, Icon::Right, &label, ButtonLook::Soft, offset < max - 0.5)
            .clicked()
        {
            turn = 1.0;
        }
    }

    let Some((actions, action)) = open else {
        text_in(ui, title_rect, Align::Min, RichText::new(title).font(theme::bold(22.0)).color(theme::TEXT));
        return turn;
    };
    title_rect.max.x -= 26.0;
    let galley = {
        let mut job = LayoutJob::simple(title.to_owned(), theme::bold(22.0), theme::TEXT, title_rect.width());
        job.wrap.max_rows = 1;
        ui.painter().layout_job(job)
    };
    let area = Rect::from_min_size(
        pos2(title_rect.left(), title_rect.center().y - galley.size().y / 2.0),
        galley.size() + vec2(26.0, 0.0),
    );
    let response = ui.interact(area, header_id.with("buka"), Sense::click());
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, format!("Buka {title}")));
    let lit = response.hovered() || response.has_focus();
    let color = if lit { theme::ACCENT } else { theme::TEXT };
    ui.painter().galley_with_override_text_color(area.min, galley, color);
    let glyph = Rect::from_center_size(pos2(area.right() - 9.0, area.center().y + 1.5), Vec2::splat(17.0));
    widgets::paint_icon(ui.painter(), glyph, Icon::Right, if lit { theme::ACCENT } else { theme::FAINT });
    if response.on_hover_cursor(CursorIcon::PointingHand).clicked() {
        actions.push(action);
    }
    turn
}

/// Deretan kartu video biasa.
pub fn video_strip(
    ui: &mut Ui,
    cx: &mut Cx<'_>,
    salt: impl std::hash::Hash + Copy + std::fmt::Debug,
    title: &str,
    open: Option<Route>,
    videos: &[&Video],
    credit: Credit,
) {
    let mut opened = Vec::new();
    let link = open.map(|route| (&mut opened, Action::Go(route)));
    strip(ui, salt, title, link, Lane::cards(VIDEO_SMALLEST, VIDEO_GAP), videos.len(), |ui, index, width| {
        video_card(ui, cx, videos[index], width, credit);
    });
    cx.actions.append(&mut opened);
}

/// Deretan bernomor besar, untuk video yang diurutkan YouTube dari yang paling
/// ramai.
pub fn ranked_strip(
    ui: &mut Ui,
    cx: &mut Cx<'_>,
    salt: impl std::hash::Hash + Copy + std::fmt::Debug,
    title: &str,
    open: Option<Route>,
    videos: &[&Video],
) {
    let mut opened = Vec::new();
    let link = open.map(|route| (&mut opened, Action::Go(route)));
    strip(ui, salt, title, link, Lane::cards(296.0, 6.0), videos.len(), |ui, index, width| {
        ranked_card(ui, cx, index + 1, videos[index], width);
    });
    cx.actions.append(&mut opened);
}

fn ranked_card(ui: &mut Ui, cx: &mut Cx<'_>, number: usize, video: &Video, width: f32) {
    let digits = number.to_string();
    // Angkanya separuh tertutup gambar.
    let gutter = 40.0 + 36.0 * (digits.len() as f32 - 1.0);
    let picture_width = width - 2.0 * INSET - gutter;
    let picture_height = picture_width * 9.0 / 16.0;
    let (rect, response) =
        ui.allocate_exact_size(vec2(width, INSET + picture_height + 12.0 + 62.0 + 4.0), Sense::click());
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, format!("Nomor {number}: {}", video_name(video))));
    if !ui.is_rect_visible(rect) {
        return;
    }
    let picture = Rect::from_min_size(rect.min + vec2(INSET + gutter, INSET), vec2(picture_width, picture_height));
    let lit = light(ui, &response);
    let url = widgets::thumbnail(ui, video, picture.width());
    let slot = backdrop(ui, cx, picture, &url, lit);
    let galley = ui.painter().layout_no_wrap(digits, theme::bold(104.0), theme::WHITE);
    // Tulisan setinggi ini punya ruang kosong di atas dan bawah angkanya.
    let at = pos2(rect.left() + INSET - 4.0, picture.bottom() - galley.size().y * 0.80);
    let ink = if number <= 3 { theme::PINK } else { theme::SURFACE_HIGH };
    ui.painter().galley_with_override_text_color(at, galley, ink);
    let mut taken = video_picture(ui, cx, picture, video, response.id, lit, widgets::PICTURE_RADIUS);

    let top = picture.bottom() + 12.0;
    let dots = Rect::from_center_size(pos2(picture.right() - 10.0, top + 11.0), Vec2::splat(28.0));
    let area = Rect::from_min_max(pos2(picture.left(), top - 1.0), pos2(dots.left() - 2.0, rect.bottom()));
    let mut lines = column(ui, area, Align::Min);
    lines.spacing_mut().item_spacing.y = 2.0;
    lines.add(clamped_label(&video.title, theme::semibold(14.5), theme::TEXT, 2));
    lines.add(plain_label(RichText::new(&video.owner.name).font(theme::regular(13.0)).color(theme::MUTED)));
    close_backdrop(ui, slot, rect, &lines, lit);
    taken |= with_menu(ui, cx, &response, (dots, ButtonLook::Clear), lit > 0.01, video);
    if response.on_hover_cursor(CursorIcon::PointingHand).clicked() && !taken {
        cx.open(video, picture, widgets::PICTURE_RADIUS, url);
    }
}

/// Satu video besar di kiri dengan judul di atas gambarnya, dan beberapa baris
/// di kanan. Mengembalikan banyaknya video yang kebagian tempat.
pub fn featured(ui: &mut Ui, cx: &mut Cx<'_>, title: &str, open: Option<Route>, videos: &[&Video]) -> usize {
    let mut opened = Vec::new();
    header(ui, title, open.map(|route| (&mut opened, Action::Go(route))), None, INSET);
    cx.actions.append(&mut opened);
    let Some((first, rest)) = videos.split_first() else { return 0 };
    let width = ui.available_width() - 2.0 * INSET;
    let gap = 16.0;
    // Kartu besarnya setinggi beberapa baris utuh di kanannya.
    let pad = LineLook::Medium.pad();
    let row = LineLook::Medium.height();
    let wanted = (width * 0.55).min(860.0) * 9.0 / 16.0;
    let rows = (((wanted + 2.0 * pad) / row).round().max(2.0) as usize).min(rest.len().max(2));
    let height = rows as f32 * row - 2.0 * pad;
    let big = if rest.is_empty() { vec2(width, wanted) } else { vec2(height * 16.0 / 9.0, height) };
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        ui.add_space(INSET);
        ui.vertical(|ui| {
            ui.add_space(pad);
            big_card(ui, cx, first, big);
        });
        ui.add_space(gap - pad);
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            for video in rest.iter().take(rows) {
                video_line(ui, cx, video, LineLook::Medium, None, || Action::Watch {
                    video: (*video).clone(),
                    from: None,
                });
            }
        });
    });
    1 + rows.min(rest.len())
}

/// Video yang tidak kebagian tempat di [`featured`]: satu tombol, lalu kartunya
/// setelah tombol itu ditekan.
pub fn leftover(
    ui: &mut Ui,
    cx: &mut Cx<'_>,
    salt: impl std::hash::Hash + Copy + std::fmt::Debug,
    videos: &[&Video],
    credit: Credit,
) {
    if videos.is_empty() {
        return;
    }
    let id = ui.make_persistent_id(("sisanya", salt));
    if ui.data(|data| data.get_temp::<bool>(id)).unwrap_or(false) {
        ui.add_space(6.0);
        return grid(ui, cx, videos.iter().copied(), credit);
    }
    ui.add_space(10.0);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        ui.add_space(INSET);
        let label = format!("Tampilkan {} video lagi", videos.len());
        if widgets::small_pill(ui, Some(Icon::Down), &label, &label, PillLook::Quiet).clicked() {
            ui.data_mut(|data| data.insert_temp(id, true));
        }
    });
}

/// Kartu besar dengan judul di atas gambarnya.
fn big_card(ui: &mut Ui, cx: &mut Cx<'_>, video: &Video, size: Vec2) {
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, video_name(video)));
    if !ui.is_rect_visible(rect) {
        return;
    }
    const RADIUS: u8 = 18;
    let lit = light(ui, &response);
    let url = widgets::thumbnail(ui, video, rect.width());
    let color = cx.images.color(&url).unwrap_or(theme::PINK);
    paint::glow(ui.painter(), rect, RADIUS, color.gamma_multiply(0.15 + 0.3 * lit), 30);
    widgets::zoomed_picture(ui, cx.images, rect, Some(&url), f32::from(RADIUS), lit);
    let lower = Rect::from_min_max(pos2(rect.left(), rect.top() + rect.height() * 0.32), rect.max);
    let corners = CornerRadius { nw: 0, ne: 0, sw: RADIUS, se: RADIUS };
    paint::fade(ui.painter(), lower, corners, Color32::from_black_alpha(225), Side::Bottom);
    let dots = Rect::from_center_size(rect.right_top() + vec2(-26.0, 26.0), Vec2::splat(32.0));
    let texts = Rect::from_min_max(pos2(rect.left() + 20.0, rect.top()), rect.max - vec2(20.0, 16.0));
    let mut lines = ui.new_child(UiBuilder::new().max_rect(texts).layout(Layout::bottom_up(Align::Min)));
    lines.spacing_mut().item_spacing.y = 5.0;
    let mut facts = video.owner.name.clone();
    let numbers = video.facts();
    if !facts.is_empty() && !numbers.is_empty() {
        facts.push_str(" · ");
    }
    facts.push_str(&numbers);
    lines.add(plain_label(RichText::new(facts).font(theme::regular(13.5)).color(theme::WHITE.gamma_multiply(0.82))));
    lines.add(clamped_label(&video.title, theme::bold(22.0), theme::WHITE, 2));
    let corner = rect.min + vec2(18.0, 18.0);
    if video.is_live() {
        widgets::tag_at(ui.painter(), corner, Align2::LEFT_TOP, "LIVE", theme::PINK);
    } else if let Some(seconds) = video.seconds {
        let text = clock(u64::from(seconds));
        widgets::tag_at(ui.painter(), corner, Align2::LEFT_TOP, &text, Color32::from_black_alpha(190));
    }
    let taken = with_menu(ui, cx, &response, (dots, ButtonLook::Over), lit > 0.01, video);
    if response.on_hover_cursor(CursorIcon::PointingHand).clicked() && !taken {
        cx.open(video, rect, f32::from(RADIUS), url);
    }
}

/// Membuka Shorts ke-`index` dari `videos`. Yang lain menyusul saat digeser.
fn watch_shorts(cx: &mut Cx<'_>, videos: &[&Video], index: usize, more: Option<Onward>) {
    let videos = videos.iter().map(|video| (*video).clone()).collect();
    cx.actions.push(Action::WatchShorts { videos, index, more });
}

/// Deretan Shorts: gambar tegak dengan judul di atasnya.
pub fn shorts_strip(
    ui: &mut Ui,
    cx: &mut Cx<'_>,
    salt: impl std::hash::Hash + Copy + std::fmt::Debug,
    title: &str,
    videos: &[&Video],
) {
    let lane = Lane::cards(170.0, 0.0);
    let mut chosen = None;
    strip(ui, salt, title, None, lane, videos.len(), |ui, index, width| {
        if short_card(ui, cx, videos[index], width) {
            chosen = Some(index);
        }
    });
    if let Some(index) = chosen {
        watch_shorts(cx, videos, index, None);
    }
}

/// Kisi Shorts, untuk tab Shorts di halaman kanal. `more` lanjutan daftarnya.
pub fn shorts_grid(ui: &mut Ui, cx: &mut Cx<'_>, videos: &[&Video], more: Option<Onward>) {
    let (fits, width) = spread(ui.available_width(), 186.0, 0.0);
    let mut chosen = None;
    ui.spacing_mut().item_spacing.y = 0.0;
    for (row, line) in videos.chunks(fits).enumerate() {
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            for (place, video) in line.iter().enumerate() {
                if short_card(ui, cx, video, width) {
                    chosen = Some(row * fits + place);
                }
            }
        });
    }
    if let Some(index) = chosen {
        watch_shorts(cx, videos, index, more);
    }
}

/// Kartu Shorts. Benar kalau diklik untuk ditonton.
fn short_card(ui: &mut Ui, cx: &mut Cx<'_>, video: &Video, width: f32) -> bool {
    const RADIUS: u8 = 14;
    let picture_width = width - 2.0 * INSET;
    let size = vec2(width, picture_width * 16.0 / 9.0 + 2.0 * INSET);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, video_name(video)));
    if !ui.is_rect_visible(rect) {
        return false;
    }
    let picture = rect.shrink(INSET);
    let lit = light(ui, &response);
    let url = video.upright();
    if lit > 0.01 {
        let color = cx.images.color(&url).unwrap_or(theme::PINK);
        paint::glow(ui.painter(), picture, RADIUS, color.gamma_multiply(0.5 * lit), 26);
    }
    widgets::zoomed_picture(ui, cx.images, picture, Some(&url), f32::from(RADIUS), lit);
    let lower = Rect::from_min_max(pos2(picture.left(), picture.top() + picture.height() * 0.5), picture.max);
    let corners = CornerRadius { nw: 0, ne: 0, sw: RADIUS, se: RADIUS };
    paint::fade(ui.painter(), lower, corners, Color32::from_black_alpha(220), Side::Bottom);
    let texts = Rect::from_min_max(picture.min + vec2(12.0, 0.0), picture.max - vec2(10.0, 12.0));
    let mut lines = ui.new_child(UiBuilder::new().max_rect(texts).layout(Layout::bottom_up(Align::Min)));
    lines.spacing_mut().item_spacing.y = 4.0;
    let facts = video.facts();
    if !facts.is_empty() {
        let text = RichText::new(facts).font(theme::regular(12.0)).color(theme::WHITE.gamma_multiply(0.8));
        lines.add(plain_label(text));
    }
    lines.add(clamped_label(&video.title, theme::semibold(13.5), theme::WHITE, 3));
    let dots = Rect::from_center_size(picture.right_top() + vec2(-20.0, 20.0), Vec2::splat(28.0));
    let taken = with_menu(ui, cx, &response, (dots, ButtonLook::Over), lit > 0.01, video);
    let opened = response.on_hover_cursor(CursorIcon::PointingHand).clicked() && !taken;
    if opened {
        cx.launch = Some(Launch { rect: picture, radius: RADIUS, url });
    }
    opened
}

/// Kartu playlist paling sempit, dan jarak antarkartunya.
pub const PLAYLIST_SMALLEST: f32 = 218.0;
pub const PLAYLIST_GAP: f32 = 4.0;

/// Tinggi dua lembar yang mengintip di atas gambar playlist.
const STACK: f32 = 12.0;

/// Gambar playlist yang tampak bertumpuk, dengan jumlah isinya di pojok.
/// `rect` termasuk lembar-lembar yang mengintip di atasnya. `lit` 1 selama
/// kartunya ditunjuk.
fn playlist_picture(ui: &Ui, cx: &mut Cx<'_>, rect: Rect, playlist: &Playlist, radius: f32, lit: f32) {
    let picture = Rect::from_min_max(pos2(rect.left(), rect.top() + STACK), rect.max);
    let color = playlist.thumbnail.as_deref().and_then(|url| cx.images.color(url)).unwrap_or(theme::FAINT);
    for (inset, lift, strength) in [(26.0, 0.0, 0.28), (12.0, 6.0, 0.5)] {
        let slab = Rect::from_min_max(
            pos2(rect.left() + inset, rect.top() + lift),
            pos2(rect.right() - inset, picture.top() + radius),
        );
        ui.painter().rect_filled(slab, radius * 0.7, theme::mix(theme::PANEL, color, strength));
    }
    // Celah tipis yang memisahkan gambar dari lembar di belakangnya.
    ui.painter().rect_filled(picture.expand(2.0), radius + 2.0, theme::PANEL);
    widgets::zoomed_picture(ui, cx.images, picture, playlist.thumbnail.as_deref(), radius, lit);
    if let Some(size) = &playlist.size {
        widgets::tag(ui.painter(), picture.right_bottom() - vec2(8.0, 8.0), size, Color32::from_black_alpha(200));
    }
}

/// Deretan playlist.
pub fn playlist_strip(
    ui: &mut Ui,
    cx: &mut Cx<'_>,
    salt: impl std::hash::Hash + Copy + std::fmt::Debug,
    title: &str,
    open: Option<Route>,
    playlists: &[&Playlist],
) {
    let mut opened = Vec::new();
    let link = open.map(|route| (&mut opened, Action::Go(route)));
    let lane = Lane::cards(PLAYLIST_SMALLEST, PLAYLIST_GAP);
    strip(ui, salt, title, link, lane, playlists.len(), |ui, index, width| {
        playlist_card(ui, cx, playlists[index], width);
    });
    cx.actions.append(&mut opened);
}

/// Kisi playlist.
pub fn playlist_grid<'a>(ui: &mut Ui, cx: &mut Cx<'_>, playlists: impl Iterator<Item = &'a Playlist>) {
    let (fits, width) = spread(ui.available_width(), PLAYLIST_SMALLEST, PLAYLIST_GAP);
    let mut playlists = playlists.peekable();
    ui.spacing_mut().item_spacing.y = 10.0;
    while playlists.peek().is_some() {
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = PLAYLIST_GAP;
            for playlist in playlists.by_ref().take(fits) {
                playlist_card(ui, cx, playlist, width);
            }
        });
    }
}

fn playlist_card(ui: &mut Ui, cx: &mut Cx<'_>, playlist: &Playlist, width: f32) {
    let picture_width = width - 2.0 * INSET;
    let picture_height = picture_width * 9.0 / 16.0 + STACK;
    let (rect, response) =
        ui.allocate_exact_size(vec2(width, INSET + picture_height + 10.0 + 62.0 + 2.0), Sense::click());
    let name = if playlist.owner.name.is_empty() {
        format!("Playlist {}", playlist.title)
    } else {
        format!("Playlist {}, {}", playlist.title, playlist.owner.name)
    };
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, &name));
    if !ui.is_rect_visible(rect) {
        return;
    }
    let picture = Rect::from_min_size(rect.min + Vec2::splat(INSET), vec2(picture_width, picture_height));
    let lit = light(ui, &response);
    if lit > 0.01 {
        ui.painter().rect_filled(rect, 18, Color32::from_white_alpha((16.0 * lit) as u8));
    }
    playlist_picture(ui, cx, picture, playlist, widgets::PICTURE_RADIUS, lit);
    let mut taken = false;
    if lit > 0.01 {
        let center = pos2(picture.center().x, picture.center().y + STACK / 2.0);
        let button = Rect::from_center_size(center, Vec2::splat(46.0));
        let label = format!("Putar {}", playlist.title);
        let look = ButtonLook::Primary;
        if widgets::icon_button(ui, button, response.id.with("putar"), Icon::Play, &label, look, true).clicked() {
            cx.actions.push(Action::PlayPlaylist(playlist.clone()));
            taken = true;
        }
    }
    let area = Rect::from_min_max(pos2(picture.left(), picture.bottom() + 9.0), pos2(picture.right(), rect.bottom()));
    let mut lines = column(ui, area, Align::Min);
    lines.spacing_mut().item_spacing.y = 2.0;
    lines.add(clamped_label(&playlist.title, theme::semibold(14.0), theme::TEXT, 2));
    if !playlist.owner.name.is_empty() {
        lines.add(plain_label(RichText::new(&playlist.owner.name).font(theme::regular(12.5)).color(theme::MUTED)));
    }
    if response.on_hover_cursor(CursorIcon::PointingHand).clicked() && !taken {
        cx.actions.push(Action::Go(Route::Playlist(playlist.id.clone())));
    }
}

/// Baris playlist di hasil pencarian.
pub fn playlist_line(ui: &mut Ui, cx: &mut Cx<'_>, playlist: &Playlist) {
    let size = LineLook::Large.picture() + vec2(0.0, STACK);
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), size.y + 2.0 * INSET), Sense::click());
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, format!("Playlist {}", playlist.title)));
    if !ui.is_rect_visible(rect) {
        return;
    }
    let lit = light(ui, &response);
    if lit > 0.01 {
        ui.painter().rect_filled(rect, 14, Color32::from_white_alpha((16.0 * lit) as u8));
    }
    let picture = Rect::from_min_size(rect.min + Vec2::splat(INSET), size);
    playlist_picture(ui, cx, picture, playlist, 14.0, lit);
    let texts = Rect::from_min_max(pos2(picture.right() + 18.0, picture.top() + STACK), rect.max - Vec2::splat(INSET));
    let mut lines = column(ui, texts, Align::Min);
    lines.spacing_mut().item_spacing.y = 5.0;
    lines.add_space(2.0);
    lines.add(clamped_label(&playlist.title, theme::semibold(17.5), theme::TEXT, 2));
    let mut facts = "Playlist".to_owned();
    if !playlist.owner.name.is_empty() {
        facts = format!("Playlist · {}", playlist.owner.name);
    }
    lines.add(plain_label(RichText::new(facts).font(theme::regular(13.0)).color(theme::MUTED)));
    lines.add_space(8.0);
    let mut taken = false;
    if widgets::small_pill(
        &mut lines,
        Some(Icon::Play),
        "Putar semua",
        &format!("Putar semua {}", playlist.title),
        PillLook::Quiet,
    )
    .clicked()
    {
        cx.actions.push(Action::PlayPlaylist(playlist.clone()));
        taken = true;
    }
    if response.on_hover_cursor(CursorIcon::PointingHand).clicked() && !taken {
        cx.actions.push(Action::Go(Route::Playlist(playlist.id.clone())));
    }
}

fn follow_label(following: bool) -> &'static str {
    if following { "Berlangganan" } else { "Langganan" }
}

/// Lebar [`follow_button`] kanal itu.
pub fn follow_width(ui: &Ui, cx: &Cx<'_>, channel: &str) -> f32 {
    widgets::small_pill_width(ui, true, follow_label(cx.lists.is_following(channel)))
}

/// Nama tombol berlangganan untuk pembaca layar.
fn follow_name(channel: &Channel, following: bool) -> String {
    if following {
        format!("Berlangganan {}, klik untuk berhenti", channel.name)
    } else {
        format!("Langganan {}", channel.name)
    }
}

/// Tombol berlangganan sebuah kanal.
pub fn follow_button(ui: &mut Ui, cx: &mut Cx<'_>, channel: &Channel) -> Response {
    let following = cx.lists.is_following(&channel.id);
    let (icon, look) = if following { (Icon::Check, PillLook::On) } else { (Icon::Plus, PillLook::Primary) };
    let name = follow_name(channel, following);
    let response = widgets::small_pill(ui, Some(icon), follow_label(following), &name, look);
    if response.clicked() {
        cx.actions.push(Action::ToggleFollow(channel.clone()));
    }
    response
}

/// Lonceng di samping [`follow_button`]. `rings` benar kalau video baru dari
/// kanal itu diberitahukan.
pub fn bell_button(ui: &mut Ui, cx: &mut Cx<'_>, channel: &Channel, rings: bool) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(36.0), Sense::hover());
    let id = Id::unique(("lonceng", &channel.id));
    let (icon, label) = if rings {
        (Icon::BellFilled, "Berhenti memberi tahu video baru")
    } else {
        (Icon::Bell, "Beri tahu video baru")
    };
    if widgets::icon_button(ui, rect, id, icon, label, ButtonLook::SoftSwitch(rings), true).clicked() {
        cx.actions.push(Action::SetBell { channel: channel.clone(), on: !rings });
    }
}

/// Seperti [`follow_button`], hanya ikonnya, untuk tempat yang sempit.
pub fn follow_round(ui: &mut Ui, cx: &mut Cx<'_>, rect: Rect, id: Id, channel: &Channel) {
    let following = cx.lists.is_following(&channel.id);
    let (icon, look) = if following { (Icon::Check, ButtonLook::Soft) } else { (Icon::Plus, ButtonLook::Primary) };
    if widgets::icon_button(ui, rect, id, icon, &follow_name(channel, following), look, true).clicked() {
        cx.actions.push(Action::ToggleFollow(channel.clone()));
    }
}

/// Baris kanal di hasil pencarian: foto besar, nama, dan tombol berlangganan.
pub fn channel_line(ui: &mut Ui, cx: &mut Cx<'_>, channel: &Channel) {
    const PHOTO: f32 = 104.0;
    let (rect, response) =
        ui.allocate_exact_size(vec2(ui.available_width(), PHOTO + 2.0 * INSET + 8.0), Sense::click());
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, format!("Kanal {}", channel.name)));
    if !ui.is_rect_visible(rect) {
        return;
    }
    let lit = light(ui, &response);
    if lit > 0.01 {
        ui.painter().rect_filled(rect, 14, Color32::from_white_alpha((16.0 * lit) as u8));
    }
    // Fotonya di tengah kolom gambar, sejajar dengan baris video.
    let center = pos2(rect.left() + INSET + LineLook::Large.picture().x / 2.0, rect.center().y);
    let photo = Rect::from_center_size(center, Vec2::splat(PHOTO));
    let color = channel.avatar.as_deref().and_then(|url| cx.images.color(url)).unwrap_or(theme::PINK);
    paint::glow(ui.painter(), photo, PHOTO / 2.0, color.gamma_multiply(0.2 + 0.3 * lit), 28);
    widgets::avatar(ui, cx.images, photo, channel.avatar.as_deref(), &channel.name);

    let button = Rect::from_min_max(pos2(rect.right() - 176.0, rect.top()), rect.max - vec2(16.0, 0.0));
    let left = rect.left() + INSET + LineLook::Large.picture().x + 18.0;
    let texts = Rect::from_min_max(pos2(left, rect.center().y - 44.0), pos2(button.left() - 12.0, rect.bottom()));
    let mut lines = column(ui, texts, Align::Min);
    lines.spacing_mut().item_spacing.y = 4.0;
    lines.add(plain_label(RichText::new(&channel.name).font(theme::bold(18.0)).color(theme::TEXT)));
    let facts: Vec<&str> = [channel.handle.as_deref(), channel.subscribers.as_deref()].into_iter().flatten().collect();
    lines.add(plain_label(RichText::new(facts.join(" · ")).font(theme::regular(13.0)).color(theme::MUTED)));
    if let Some(about) = &channel.about {
        lines.add(clamped_label(about, theme::regular(13.0), theme::FAINT, 2));
    }
    let mut end = ui.new_child(UiBuilder::new().max_rect(button).layout(Layout::right_to_left(Align::Center)));
    let taken = follow_button(&mut end, cx, channel).clicked();
    if response.on_hover_cursor(CursorIcon::PointingHand).clicked() && !taken {
        cx.actions.push(Action::Go(Route::Channel(channel.id.clone())));
    }
}

/// Deretan kanal: foto bundar dengan namanya.
pub fn channel_strip(
    ui: &mut Ui,
    cx: &mut Cx<'_>,
    salt: impl std::hash::Hash + Copy + std::fmt::Debug,
    title: &str,
    channels: &[&Channel],
) {
    const PHOTO: f32 = 88.0;
    strip(ui, salt, title, None, Lane::cards(124.0, 2.0), channels.len(), |ui, index, width| {
        let channel = channels[index];
        let (rect, response) = ui.allocate_exact_size(vec2(width, PHOTO + 62.0), Sense::click());
        response.widget_info(|| WidgetInfo::labeled(Role::Button, true, format!("Kanal {}", channel.name)));
        if !ui.is_rect_visible(rect) {
            return;
        }
        let lit = light(ui, &response);
        if lit > 0.01 {
            ui.painter().rect_filled(rect, 16, Color32::from_white_alpha((16.0 * lit) as u8));
        }
        let photo = Rect::from_center_size(pos2(rect.center().x, rect.top() + 10.0 + PHOTO / 2.0), Vec2::splat(PHOTO));
        widgets::avatar(ui, cx.images, photo, channel.avatar.as_deref(), &channel.name);
        let texts = Rect::from_min_max(pos2(rect.left() + 6.0, photo.bottom() + 8.0), rect.max - vec2(6.0, 0.0));
        let mut lines = column(ui, texts, Align::Center);
        lines.spacing_mut().item_spacing.y = 1.0;
        lines.add(plain_label(RichText::new(&channel.name).font(theme::semibold(13.0)).color(theme::TEXT)));
        if let Some(subscribers) = &channel.subscribers {
            lines.add(plain_label(RichText::new(subscribers).font(theme::regular(11.5)).color(theme::FAINT)));
        }
        if response.on_hover_cursor(CursorIcon::PointingHand).clicked() {
            cx.actions.push(Action::Go(Route::Channel(channel.id.clone())));
        }
    });
}

/// Bagian sebuah tulisan panjang yang bisa diklik.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Spot {
    /// Alamat situs.
    Address(String),
    /// Waktu di video, dalam detik.
    Time(u32),
    /// Kata berawalan `#`.
    Tag(String),
}

/// Mencari alamat, waktu, dan tagar di `text`. Letaknya dalam huruf, bukan
/// bita.
pub fn spots(text: &str) -> Vec<(std::ops::Range<usize>, Spot)> {
    let mut found = Vec::new();
    let mut place = 0;
    for piece in text.split_inclusive(char::is_whitespace) {
        let word = piece.trim_end();
        let open = word.chars().take_while(|letter| "([\"'".contains(*letter)).count();
        let word: &str = word.trim_start_matches(['(', '[', '"', '\'']);
        let word = word.trim_end_matches([')', ']', '"', '\'', ',', '.', ';', '!', '?']);
        let start = place + open;
        let range = start..start + word.chars().count();
        if word.starts_with("https://") || word.starts_with("http://") {
            found.push((range, Spot::Address(word.to_owned())));
        } else if let Some(seconds) = time_in(word) {
            found.push((range, Spot::Time(seconds)));
        } else if word.starts_with('#')
            && word.chars().skip(1).all(|letter| letter.is_alphanumeric() || letter == '_')
            && word.len() > 1
        {
            found.push((range, Spot::Tag(word.to_owned())));
        }
        place += piece.chars().count();
    }
    found
}

/// Membaca `1:23` atau `1:02:03`. Titik tidak dipakai, supaya angka desimal
/// tidak dianggap waktu.
fn time_in(word: &str) -> Option<u32> {
    let parts: Vec<&str> = word.split(':').collect();
    let sound = (2..=3).contains(&parts.len())
        && parts.iter().all(|part| (1..=2).contains(&part.len()) && part.bytes().all(|byte| byte.is_ascii_digit()))
        && parts.last().is_some_and(|last| last.len() == 2);
    if sound { bftx_video_core::model::parse_clock(word) } else { None }
}

/// Tulisan panjang dengan alamat, waktu, dan tagar yang bisa diklik. `rows`
/// membatasi barisnya. Mengembalikan yang diklik, dan benar kalau tulisannya
/// terpotong.
pub fn rich_text(ui: &mut Ui, text: &str, font: FontId, color: Color32, rows: Option<usize>) -> (Option<Spot>, bool) {
    let spots = spots(text);
    let mut job = LayoutJob::default();
    let plain = TextFormat { font_id: font.clone(), color, line_height: Some(font.size * 1.5), ..Default::default() };
    let marked = TextFormat { color: theme::ACCENT, ..plain.clone() };
    // Batas tiap bagian dalam bita, dari letaknya dalam huruf.
    let mut letters = text.char_indices().map(|(at, _)| at).chain([text.len()]).enumerate();
    let mut byte_at =
        |wanted: usize| letters.by_ref().find(|(number, _)| *number == wanted).map_or(text.len(), |(_, at)| at);
    let mut done = 0;
    for (range, _) in &spots {
        let start = byte_at(range.start);
        let end = if range.end > range.start { byte_at(range.end) } else { start };
        job.append(&text[done..start], 0.0, plain.clone());
        job.append(&text[start..end], 0.0, marked.clone());
        done = end;
    }
    job.append(&text[done..], 0.0, plain);
    if let Some(rows) = rows {
        job.wrap.max_rows = rows;
        job.wrap.overflow_character = Some('\u{2026}');
    }
    let (at, galley, response) = Label::new(job).wrap().selectable(false).sense(Sense::click()).layout_in_ui(ui);
    let cut = galley.elided;
    let under = response.hover_pos().and_then(|pointer| {
        let local = pointer - at;
        let inside = galley.rows.iter().any(|row| row.rect_without_leading_space().contains(local.to_pos2()));
        let letter = galley.cursor_from_pos(local).index;
        spots.iter().find(|(range, _)| inside && range.contains(&usize::from(letter))).map(|(_, spot)| spot.clone())
    });
    ui.painter().galley(at, galley, color);
    if under.is_some() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    (under.filter(|_| response.clicked()), cut)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cards_fill_the_row_exactly() {
        let (fits, width) = spread(912.0, 256.0, 4.0);
        assert_eq!(fits, 3);
        assert!((fits as f32 * width + (fits as f32 - 1.0) * 4.0 - 912.0).abs() < 0.01);
        assert!(width >= 256.0);
        // Ruang yang terlalu sempit tetap memuat satu kartu.
        assert_eq!(spread(100.0, 256.0, 4.0), (1, 100.0));
    }

    #[test]
    fn addresses_times_and_tags_are_found() {
        let text = "Bab é (1:23) dan 1:02:03, lihat https://contoh.id/a?b=1. #musik versi 2.30, 12:5 #";
        let found = spots(text);
        let letters: Vec<char> = text.chars().collect();
        let words: Vec<String> = found.iter().map(|(range, _)| letters[range.clone()].iter().collect()).collect();
        assert_eq!(words, ["1:23", "1:02:03", "https://contoh.id/a?b=1", "#musik"]);
        let kinds: Vec<Spot> = found.into_iter().map(|(_, spot)| spot).collect();
        assert_eq!(kinds[0], Spot::Time(83));
        assert_eq!(kinds[1], Spot::Time(3723));
        assert_eq!(kinds[2], Spot::Address("https://contoh.id/a?b=1".to_owned()));
        assert_eq!(kinds[3], Spot::Tag("#musik".to_owned()));
    }

    #[test]
    fn names_for_screen_readers() {
        let mut video = Video { title: "Judul".to_owned(), seconds: Some(83), ..Video::default() };
        assert_eq!(video_name(&video), "Judul, 1:23");
        video.owner.name = "Kanal".to_owned();
        assert_eq!(video_name(&video), "Judul, Kanal, 1:23");
        video.broadcast = Broadcast::Live;
        assert_eq!(video_name(&video), "Judul, Kanal, siaran langsung");
    }
}
