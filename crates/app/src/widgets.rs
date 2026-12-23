//! Kendali yang digambar sendiri: ikon, tombol, batang geser, dan gambar.

use std::f32::consts::{PI, TAU};
use std::sync::Arc;

use eframe::egui::epaint::{Galley, Mesh};
use eframe::egui::text::{LayoutJob, TextWrapping};
use eframe::egui::{
    Align2, Color32, CornerRadius, CursorIcon, EventFilter, FontId, Id, Key, Painter, Pos2, Rect, Response, Role,
    Sense, Shape, Stroke, StrokeKind, Ui, Vec2, WidgetInfo, lerp, pos2, vec2,
};

use bftx_video_core::model::Video;

use crate::gerak;
use crate::images::{Images, Shown};
use crate::paint;
use crate::theme;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Icon {
    Play,
    Pause,
    Next,
    Previous,
    /// Putar lagi dari awal.
    Replay,
    /// Dua panah yang saling menyusul, untuk mengulang terus.
    Repeat,
    /// Lingkaran berputar selagi video dimuat.
    Loading,
    Home,
    Search,
    /// Layar tegak dengan tanda putar.
    Shorts,
    /// Tumpukan video, untuk halaman Langganan.
    Subscriptions,
    /// Deretan buku, untuk halaman Koleksi.
    Library,
    /// Hati bergaris, untuk video yang belum disukai.
    Heart,
    /// Hati penuh, untuk video yang disukai.
    HeartFilled,
    /// Tanda centang, untuk yang sudah tersimpan.
    Check,
    /// Tanda tambah, untuk menyimpan.
    Plus,
    /// Dua panah bersilang, untuk memutar acak.
    Shuffle,
    /// Roda gigi, untuk Pengaturan dan setelan video.
    Settings,
    /// Bagian-bagian Pengaturan: folder data, menu Start, pintasan papan ketik,
    /// dan keterangan aplikasi.
    Folder,
    Tiles,
    Keyboard,
    Info,
    /// Siku ke empat arah: kembali, maju, menggeser deretan kartu, dan membuka
    /// keterangan.
    Left,
    Right,
    Up,
    Down,
    /// Topik beranda.
    Note,
    Gamepad,
    Newspaper,
    Ball,
    Live,
    /// Pengganti foto kanal yang belum ada.
    Person,
    /// Jam, untuk Tonton nanti.
    Clock,
    /// Jam dengan panah mundur, untuk riwayat tontonan.
    History,
    /// Bulan sabit, untuk timer tidur.
    Moon,
    /// Lonceng bergaris, untuk kanal yang video barunya tidak diberitahukan.
    Bell,
    /// Lonceng penuh, untuk yang diberitahukan.
    BellFilled,
    Captions,
    /// Balon percakapan, untuk komentar.
    Comments,
    /// Gelombang suara, untuk memilih suara asli atau dub.
    Sound,
    /// Huruf A, untuk tampilan subtitle.
    Letter,
    /// Video kecil di pojok jendela.
    Mini,
    /// Video selebar jendela.
    Wide,
    Fullscreen,
    Shrink,
    /// Dua lembar bertumpuk, untuk menyalin tautan.
    Copy,
    /// Panah keluar kotak, untuk membuka di peramban.
    Outside,
    Dots,
    /// Daftar dengan tanda putar, untuk playlist dan antrean.
    List,
    Trash,
    /// Panah keluar pintu, untuk keluar dari akun.
    Leave,
    /// Panah turun ke wadah, untuk versi baru aplikasi.
    Download,
    /// Tombol jendela.
    Minimize,
    Maximize,
    Restore,
    Close,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ButtonLook {
    /// Lingkaran pink yang bercahaya, untuk tombol utama.
    Primary,
    /// Tanpa latar, pink dengan titik di bawahnya kalau menyala. Untuk tombol
    /// subtitle.
    Switch(bool),
    /// Tanpa latar, untuk tombol di atas video.
    Ghost,
    /// Lingkaran tipis tembus pandang, untuk tombol di atas isi halaman.
    Soft,
    /// Seperti `Soft`, dengan ikon pink kalau menyala.
    SoftSwitch(bool),
    /// Tanpa latar sampai ditunjuk, untuk tombol kecil di samping tulisan.
    Clear,
    /// Lingkaran gelap, untuk tombol di atas gambar yang terang atau gelap.
    Over,
    /// Tombol jendela: persegi tanpa latar sampai ditunjuk.
    Window,
    /// Tombol tutup jendela: merah saat ditunjuk.
    Close,
}

/// Tombol berisi ikon. `label` dibacakan pembaca layar dan muncul saat tombol
/// ditunjuk.
pub fn icon_button(
    ui: &mut Ui,
    rect: Rect,
    id: Id,
    icon: Icon,
    label: &str,
    look: ButtonLook,
    enabled: bool,
) -> Response {
    let sense = if enabled { Sense::click() } else { Sense::hover() };
    let response = ui.interact(rect, id, sense);
    response.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, label));

    let painter = ui.painter();
    let center = rect.center();
    let radius = rect.width().min(rect.height()) / 2.0;
    let pressed = enabled && response.is_pointer_button_down_on();
    let hovered = enabled && response.hovered();
    let lit = gerak::toward(ui.ctx(), id.with("terang"), hovered || pressed, gerak::HOVER);
    let window = matches!(look, ButtonLook::Window | ButtonLook::Close);
    // Lingkaran tembus pandang di belakang ikon yang ditunjuk.
    let halo = |resting: f32, hovered: f32, held: u8| {
        let alpha = if pressed { held } else { (resting + (hovered - resting) * lit) as u8 };
        if alpha > 0 {
            painter.circle_filled(center, radius, Color32::from_white_alpha(alpha));
        }
    };

    let ink = match look {
        ButtonLook::Primary => {
            let size = if pressed { radius - 1.5 } else { radius };
            let circle = Rect::from_center_size(center, Vec2::splat(2.0 * size));
            if enabled {
                paint::glow(painter, circle, size, theme::PINK.gamma_multiply(0.4 + 0.2 * lit), 22);
            }
            paint::accent(painter, circle, size, if enabled { 1.0 } else { 0.4 });
            painter.circle_filled(center, size, Color32::from_white_alpha((24.0 * lit) as u8));
            theme::WHITE
        }
        ButtonLook::Ghost => {
            halo(0.0, 18.0, 30);
            if enabled { theme::WHITE } else { theme::MUTED.gamma_multiply(0.4) }
        }
        ButtonLook::Switch(on) => {
            halo(0.0, 18.0, 30);
            if on {
                painter.circle_filled(pos2(center.x, rect.bottom() - 1.0), 2.0, theme::PINK);
                theme::PINK
            } else {
                theme::mix(theme::MUTED, theme::WHITE, lit)
            }
        }
        ButtonLook::Soft if enabled => {
            halo(16.0, 34.0, 34);
            theme::TEXT
        }
        ButtonLook::SoftSwitch(on) => {
            halo(20.0, 38.0, 38);
            if on { theme::PINK } else { theme::WHITE }
        }
        ButtonLook::Soft => {
            halo(6.0, 6.0, 6);
            theme::FAINT.gamma_multiply(0.6)
        }
        ButtonLook::Clear => {
            halo(0.0, 26.0, 40);
            theme::mix(theme::MUTED, theme::WHITE, lit)
        }
        ButtonLook::Over => {
            painter.circle_filled(center, radius, Color32::from_black_alpha((165.0 + 50.0 * lit) as u8));
            theme::WHITE
        }
        ButtonLook::Close => {
            painter.rect_filled(rect, 0, theme::DANGER.gamma_multiply(lit));
            theme::mix(theme::TEXT, theme::WHITE, lit)
        }
        ButtonLook::Window => {
            painter.rect_filled(rect, 0, Color32::from_white_alpha(if pressed { 26 } else { (16.0 * lit) as u8 }));
            theme::TEXT
        }
    };
    if response.has_focus() {
        let ring = Stroke::new(2.0, theme::WHITE);
        if window {
            painter.rect_stroke(rect.shrink(2.0), 4, ring, StrokeKind::Inside);
        } else {
            painter.circle_stroke(center, radius + 2.5, ring);
        }
    }

    let size = match look {
        ButtonLook::Window | ButtonLook::Close => 10.0,
        ButtonLook::Primary => radius,
        ButtonLook::Clear if icon == Icon::Close => radius * 0.72,
        ButtonLook::Ghost
        | ButtonLook::Soft
        | ButtonLook::SoftSwitch(_)
        | ButtonLook::Clear
        | ButtonLook::Switch(_) => radius * 1.05,
        ButtonLook::Over => radius * 0.95,
    };
    glyph(ui, Rect::from_center_size(center, Vec2::splat(size)), icon, ink);

    if enabled { response.on_hover_cursor(CursorIcon::PointingHand).on_hover_text(label) } else { response }
}

/// Ikon sebuah kendali. [`Icon::Loading`] berputar.
fn glyph(ui: &Ui, area: Rect, icon: Icon, color: Color32) {
    if icon == Icon::Loading {
        let turn = ui.input(|input| input.time) as f32 * 0.9;
        paint_spinner(ui.painter(), area.center(), area.width() * 0.38, turn, color);
        ui.ctx().request_repaint();
    } else {
        paint_icon(ui.painter(), area, icon, color);
    }
}

/// Menggambar ikon di dalam `area`. Titik-titiknya ditulis dalam satuan 0
/// sampai 1 dari sisi `area`.
pub fn paint_icon(painter: &Painter, area: Rect, icon: Icon, color: Color32) {
    let at = |x: f32, y: f32| pos2(area.left() + x * area.width(), area.top() + y * area.height());
    let bar = |left: f32, right: f32| Rect::from_min_max(at(left, 0.22), at(right, 0.78));
    let filled = |points: Vec<Pos2>| Shape::convex_polygon(points, color, Stroke::NONE);
    let corner = area.width() * 0.06;
    let stroke = Stroke::new((area.width() * 0.095).clamp(1.5, 2.4), color);
    // Tombol jendela bergaris tipis, seperti tombol jendela Windows.
    let thin = Stroke::new(1.0, color);
    let frame = |left: f32, top: f32, right: f32, bottom: f32| {
        let rect = Rect::from_min_max(at(left, top), at(right, bottom));
        painter.rect_stroke(rect, area.width() * 0.12, stroke, StrokeKind::Middle);
    };

    match icon {
        Icon::Play => {
            painter.add(filled(vec![at(0.32, 0.18), at(0.84, 0.50), at(0.32, 0.82)]));
        }
        Icon::Pause => {
            painter.rect_filled(bar(0.26, 0.42), corner, color);
            painter.rect_filled(bar(0.58, 0.74), corner, color);
        }
        Icon::Next => {
            painter.add(filled(vec![at(0.20, 0.22), at(0.64, 0.50), at(0.20, 0.78)]));
            painter.rect_filled(bar(0.68, 0.80), corner, color);
        }
        Icon::Previous => {
            painter.add(filled(vec![at(0.80, 0.22), at(0.80, 0.78), at(0.36, 0.50)]));
            painter.rect_filled(bar(0.20, 0.32), corner, color);
        }
        Icon::Loading => {}
        Icon::Home => {
            let house = vec![at(0.20, 0.84), at(0.20, 0.44), at(0.50, 0.16), at(0.80, 0.44), at(0.80, 0.84)];
            painter.add(Shape::closed_line(house, stroke));
            painter.line_segment([at(0.42, 0.84), at(0.42, 0.62)], stroke);
            painter.line_segment([at(0.42, 0.62), at(0.58, 0.62)], stroke);
            painter.line_segment([at(0.58, 0.62), at(0.58, 0.84)], stroke);
        }
        Icon::Search => {
            painter.circle_stroke(at(0.44, 0.44), 0.27 * area.width(), stroke);
            painter.line_segment([at(0.64, 0.64), at(0.87, 0.87)], stroke);
        }
        Icon::Replay => {
            // Tiga perempat lingkaran dengan ujung panah di kiri atas.
            painter.add(arc(at(0.5, 0.52), 0.34 * area.width(), -0.42, 0.42, stroke));
            painter.add(filled(vec![at(0.12, 0.10), at(0.16, 0.44), at(0.44, 0.30)]));
        }
        Icon::Repeat => {
            let upper = [(0.14, 0.50), (0.14, 0.40), (0.20, 0.31), (0.30, 0.28), (0.86, 0.28)];
            let head = [(0.70, 0.12), (0.87, 0.28), (0.70, 0.44)];
            for turned in [false, true] {
                let spot = |(x, y): (f32, f32)| if turned { at(1.0 - x, 1.0 - y) } else { at(x, y) };
                painter.add(Shape::line(upper.map(spot).to_vec(), stroke));
                painter.add(Shape::line(head.map(spot).to_vec(), stroke));
            }
        }
        Icon::Shorts => {
            frame(0.22, 0.10, 0.78, 0.90);
            painter.add(filled(vec![at(0.42, 0.36), at(0.64, 0.50), at(0.42, 0.64)]));
        }
        Icon::Comments => {
            let bubble = [
                (0.20, 0.14),
                (0.80, 0.14),
                (0.90, 0.24),
                (0.90, 0.60),
                (0.80, 0.70),
                (0.48, 0.70),
                (0.28, 0.88),
                (0.28, 0.70),
                (0.20, 0.70),
                (0.10, 0.60),
                (0.10, 0.24),
            ];
            painter.add(Shape::closed_line(bubble.map(|(x, y)| at(x, y)).to_vec(), stroke));
            painter.line_segment([at(0.30, 0.34), at(0.70, 0.34)], stroke);
            painter.line_segment([at(0.30, 0.50), at(0.56, 0.50)], stroke);
        }
        Icon::Subscriptions => {
            painter.line_segment([at(0.30, 0.14), at(0.70, 0.14)], stroke);
            painter.line_segment([at(0.20, 0.28), at(0.80, 0.28)], stroke);
            frame(0.10, 0.42, 0.90, 0.88);
            painter.add(filled(vec![at(0.43, 0.54), at(0.62, 0.65), at(0.43, 0.76)]));
        }
        Icon::Library => {
            painter.line_segment([at(0.22, 0.18), at(0.22, 0.84)], stroke);
            painter.line_segment([at(0.45, 0.18), at(0.45, 0.84)], stroke);
            painter.line_segment([at(0.62, 0.22), at(0.84, 0.82)], stroke);
        }
        Icon::Heart => heart_outline(painter, &heart_points(area), stroke),
        Icon::HeartFilled => {
            let points = heart_points(area);
            painter.add(fan(at(0.5, 0.52), &points, color));
            // Garis tepinya supaya halus.
            heart_outline(painter, &points, Stroke::new(1.0, color));
        }
        Icon::Bell | Icon::BellFilled => {
            let dome = (0..=16).map(|step| {
                let angle = (0.5 + 0.5 * step as f32 / 16.0) * TAU;
                at(0.5 + 0.25 * angle.cos(), 0.43 + 0.25 * angle.sin())
            });
            let mut points = vec![at(0.14, 0.73), at(0.25, 0.59)];
            points.extend(dome);
            points.extend([at(0.75, 0.59), at(0.86, 0.73)]);
            if icon == Icon::BellFilled {
                painter.add(fan(at(0.5, 0.5), &points, color));
            }
            painter.add(Shape::closed_line(points, stroke));
            painter.line_segment([at(0.5, 0.09), at(0.5, 0.18)], stroke);
            painter.add(arc(at(0.5, 0.78), 0.12 * area.width(), 0.05, 0.45, stroke));
        }
        Icon::Check => {
            painter.add(Shape::line(vec![at(0.18, 0.52), at(0.42, 0.76), at(0.84, 0.28)], stroke));
        }
        Icon::Plus => {
            painter.line_segment([at(0.5, 0.18), at(0.5, 0.82)], stroke);
            painter.line_segment([at(0.18, 0.5), at(0.82, 0.5)], stroke);
        }
        Icon::Shuffle => {
            // Dua jalur bersilang dengan ujung panah di kanan.
            painter.add(Shape::line(vec![at(0.12, 0.30), at(0.34, 0.30), at(0.62, 0.70), at(0.86, 0.70)], stroke));
            painter.add(Shape::line(vec![at(0.12, 0.70), at(0.34, 0.70), at(0.62, 0.30), at(0.86, 0.30)], stroke));
            painter.add(Shape::line(vec![at(0.74, 0.18), at(0.86, 0.30), at(0.74, 0.42)], stroke));
            painter.add(Shape::line(vec![at(0.74, 0.58), at(0.86, 0.70), at(0.74, 0.82)], stroke));
        }
        Icon::Clock => {
            painter.circle_stroke(at(0.5, 0.5), 0.37 * area.width(), stroke);
            painter.add(Shape::line(vec![at(0.5, 0.27), at(0.5, 0.52), at(0.67, 0.60)], stroke));
        }
        Icon::Moon => {
            // Lingkaran besar tanpa pojok kanan atasnya, lalu lengkung yang
            // lebih kecil kembali ke ujungnya.
            let on = |center: Pos2, radius: f32, degrees: f32| {
                let angle = degrees.to_radians();
                at(center.x + radius * angle.cos(), center.y + radius * angle.sin())
            };
            let outer = (0..=20).map(|step| on(pos2(0.5, 0.5), 0.375, 5.0 + 13.0 * step as f32));
            let inner = (1..16).map(|step| on(pos2(0.702, 0.298), 0.292, 216.5 - 163.0 * step as f32 / 16.0));
            painter.add(Shape::closed_line(outer.chain(inner).collect(), stroke));
        }
        Icon::Sound => {
            for (x, half) in [(0.12, 0.10), (0.31, 0.27), (0.50, 0.38), (0.69, 0.20), (0.88, 0.08)] {
                painter.line_segment([at(x, 0.5 - half), at(x, 0.5 + half)], stroke);
            }
        }
        Icon::Letter => {
            painter.add(Shape::line(vec![at(0.18, 0.84), at(0.50, 0.16), at(0.82, 0.84)], stroke));
            painter.line_segment([at(0.30, 0.62), at(0.70, 0.62)], stroke);
        }
        Icon::History => {
            painter.add(arc(at(0.53, 0.5), 0.35 * area.width(), -0.44, 0.36, stroke));
            painter.add(Shape::line(vec![at(0.06, 0.24), at(0.20, 0.42), at(0.38, 0.28)], stroke));
            painter.add(Shape::line(vec![at(0.53, 0.29), at(0.53, 0.52), at(0.68, 0.60)], stroke));
        }
        Icon::Gamepad => {
            frame(0.06, 0.26, 0.94, 0.76);
            painter.line_segment([at(0.22, 0.51), at(0.42, 0.51)], stroke);
            painter.line_segment([at(0.32, 0.41), at(0.32, 0.61)], stroke);
            painter.circle_filled(at(0.64, 0.58), 0.055 * area.width(), color);
            painter.circle_filled(at(0.76, 0.44), 0.055 * area.width(), color);
        }
        Icon::Newspaper => {
            frame(0.12, 0.16, 0.88, 0.84);
            painter.rect_filled(Rect::from_min_max(at(0.27, 0.31), at(0.73, 0.44)), corner, color);
            painter.line_segment([at(0.27, 0.57), at(0.73, 0.57)], stroke);
            painter.line_segment([at(0.27, 0.70), at(0.58, 0.70)], stroke);
        }
        Icon::Ball => {
            // Bola basket: lingkaran, dua garis lurus, dan dua lengkung.
            let radius = 0.38 * area.width();
            painter.circle_stroke(at(0.5, 0.5), radius, stroke);
            painter.line_segment([at(0.5, 0.12), at(0.5, 0.88)], stroke);
            painter.line_segment([at(0.12, 0.5), at(0.88, 0.5)], stroke);
            painter.add(arc(at(0.02, 0.5), 0.33 * area.width(), -0.13, 0.13, stroke));
            painter.add(arc(at(0.98, 0.5), 0.33 * area.width(), 0.37, 0.63, stroke));
        }
        Icon::Live => {
            painter.circle_filled(at(0.5, 0.5), 0.10 * area.width(), color);
            for radius in [0.25, 0.43] {
                painter.add(arc(at(0.5, 0.5), radius * area.width(), -0.13, 0.13, stroke));
                painter.add(arc(at(0.5, 0.5), radius * area.width(), 0.37, 0.63, stroke));
            }
        }
        Icon::Captions => {
            frame(0.06, 0.20, 0.94, 0.80);
            for (left, right, y) in [(0.20, 0.44, 0.48), (0.56, 0.80, 0.48), (0.20, 0.56, 0.64), (0.68, 0.80, 0.64)] {
                painter.line_segment([at(left, y), at(right, y)], stroke);
            }
        }
        Icon::Mini => {
            frame(0.06, 0.18, 0.94, 0.82);
            painter.rect_filled(Rect::from_min_max(at(0.50, 0.48), at(0.84, 0.72)), corner, color);
        }
        Icon::Wide => frame(0.04, 0.27, 0.96, 0.73),
        Icon::Fullscreen | Icon::Shrink => {
            // Empat siku: menghadap keluar untuk membesar, ke dalam untuk
            // mengecil.
            let (outer, inner) = if icon == Icon::Fullscreen { (0.16, 0.38) } else { (0.38, 0.16) };
            for (x, y) in [(0.0, 0.0), (1.0, 0.0), (0.0, 1.0), (1.0, 1.0)] {
                let side = |amount: f32, edge: f32| if edge == 0.0 { amount } else { 1.0 - amount };
                let bend = at(side(outer, x), side(outer, y));
                let ends = [at(side(inner, x), side(outer, y)), at(side(outer, x), side(inner, y))];
                painter.add(Shape::line(vec![ends[0], bend, ends[1]], stroke));
            }
        }
        Icon::Copy => {
            frame(0.34, 0.34, 0.86, 0.86);
            painter.add(Shape::line(
                vec![at(0.20, 0.66), at(0.14, 0.60), at(0.14, 0.20), at(0.20, 0.14), at(0.60, 0.14), at(0.66, 0.20)],
                stroke,
            ));
        }
        Icon::Outside => {
            painter.add(Shape::line(
                vec![at(0.44, 0.20), at(0.18, 0.20), at(0.18, 0.82), at(0.80, 0.82), at(0.80, 0.56)],
                stroke,
            ));
            painter.line_segment([at(0.44, 0.56), at(0.84, 0.16)], stroke);
            painter.add(Shape::line(vec![at(0.60, 0.16), at(0.84, 0.16), at(0.84, 0.40)], stroke));
        }
        Icon::Dots => {
            for y in [0.22, 0.5, 0.78] {
                painter.circle_filled(at(0.5, y), (0.085 * area.width()).max(1.5), color);
            }
        }
        Icon::List => {
            painter.line_segment([at(0.10, 0.24), at(0.90, 0.24)], stroke);
            painter.line_segment([at(0.10, 0.50), at(0.52, 0.50)], stroke);
            painter.line_segment([at(0.10, 0.76), at(0.52, 0.76)], stroke);
            painter.add(filled(vec![at(0.64, 0.44), at(0.94, 0.63), at(0.64, 0.82)]));
        }
        Icon::Trash => {
            painter.line_segment([at(0.14, 0.26), at(0.86, 0.26)], stroke);
            painter.add(Shape::line(vec![at(0.36, 0.25), at(0.40, 0.14), at(0.60, 0.14), at(0.64, 0.25)], stroke));
            painter.add(Shape::line(vec![at(0.24, 0.27), at(0.29, 0.86), at(0.71, 0.86), at(0.76, 0.27)], stroke));
        }
        Icon::Leave => {
            let door = [(0.40, 0.84), (0.24, 0.84), (0.16, 0.76), (0.16, 0.24), (0.24, 0.16), (0.40, 0.16)];
            painter.add(Shape::line(door.map(|(x, y)| at(x, y)).to_vec(), stroke));
            painter.line_segment([at(0.40, 0.50), at(0.84, 0.50)], stroke);
            painter.add(Shape::line(vec![at(0.66, 0.32), at(0.84, 0.50), at(0.66, 0.68)], stroke));
        }
        Icon::Download => {
            painter.line_segment([at(0.50, 0.12), at(0.50, 0.60)], stroke);
            painter.add(Shape::line(vec![at(0.30, 0.42), at(0.50, 0.62), at(0.70, 0.42)], stroke));
            painter.add(Shape::line(vec![at(0.15, 0.66), at(0.15, 0.85), at(0.85, 0.85), at(0.85, 0.66)], stroke));
        }
        Icon::Settings => {
            // Lingkaran dengan delapan gigi.
            let center = at(0.5, 0.5);
            painter.circle_stroke(center, 0.24 * area.width(), stroke);
            painter.circle_stroke(center, 0.08 * area.width(), Stroke::new(stroke.width * 0.9, color));
            for tooth in 0..8 {
                let angle = tooth as f32 / 8.0 * TAU;
                let direction = vec2(angle.cos(), angle.sin());
                let inner = center + direction * 0.26 * area.width();
                let outer = center + direction * 0.40 * area.width();
                painter.line_segment([inner, outer], Stroke::new(stroke.width * 1.3, color));
            }
        }
        Icon::Folder => {
            let edge = [(0.12, 0.78), (0.12, 0.24), (0.40, 0.24), (0.50, 0.36), (0.88, 0.36), (0.88, 0.78)];
            painter.add(Shape::closed_line(edge.map(|(x, y)| at(x, y)).to_vec(), stroke));
        }
        Icon::Tiles => {
            for (x, y) in [(0.14, 0.14), (0.54, 0.14), (0.14, 0.54), (0.54, 0.54)] {
                painter.rect_filled(Rect::from_min_max(at(x, y), at(x + 0.32, y + 0.32)), corner, color);
            }
        }
        Icon::Keyboard => {
            frame(0.06, 0.24, 0.94, 0.78);
            for x in [0.26, 0.42, 0.58, 0.74] {
                painter.circle_filled(at(x, 0.43), 0.05 * area.width(), color);
            }
            painter.line_segment([at(0.32, 0.61), at(0.68, 0.61)], stroke);
        }
        Icon::Info => {
            painter.circle_stroke(at(0.5, 0.5), 0.38 * area.width(), stroke);
            painter.line_segment([at(0.5, 0.47), at(0.5, 0.70)], stroke);
            painter.circle_filled(at(0.5, 0.32), 0.065 * area.width(), color);
        }
        Icon::Left => {
            painter.add(Shape::line(vec![at(0.60, 0.22), at(0.34, 0.50), at(0.60, 0.78)], stroke));
        }
        Icon::Right => {
            painter.add(Shape::line(vec![at(0.40, 0.22), at(0.66, 0.50), at(0.40, 0.78)], stroke));
        }
        Icon::Up => {
            painter.add(Shape::line(vec![at(0.22, 0.62), at(0.50, 0.36), at(0.78, 0.62)], stroke));
        }
        Icon::Down => {
            painter.add(Shape::line(vec![at(0.22, 0.38), at(0.50, 0.64), at(0.78, 0.38)], stroke));
        }
        Icon::Note => {
            painter.circle_filled(at(0.37, 0.72), 0.14 * area.width(), color);
            painter.rect_filled(Rect::from_min_max(at(0.44, 0.22), at(0.51, 0.72)), 0.0, color);
            painter.add(filled(vec![at(0.51, 0.22), at(0.75, 0.31), at(0.75, 0.46), at(0.51, 0.37)]));
        }
        Icon::Person => {
            painter.circle_filled(at(0.50, 0.36), 0.17 * area.width(), color);
            // Bahu: setengah lonjong di bawah kepala.
            let shoulders = (0..=16)
                .map(|step| {
                    let angle = PI + PI * step as f32 / 16.0;
                    at(0.50 + 0.32 * angle.cos(), 0.92 + 0.32 * angle.sin())
                })
                .collect();
            painter.add(filled(shoulders));
        }
        Icon::Minimize => {
            painter.line_segment([at(0.0, 0.5), at(1.0, 0.5)], thin);
        }
        Icon::Maximize => {
            painter.rect_stroke(Rect::from_min_max(at(0.0, 0.0), at(1.0, 1.0)), 1.0, thin, StrokeKind::Inside);
        }
        Icon::Restore => {
            painter.rect_stroke(Rect::from_min_max(at(0.0, 0.22), at(0.78, 1.0)), 1.0, thin, StrokeKind::Inside);
            painter.add(Shape::line(
                vec![at(0.22, 0.22), at(0.22, 0.0), at(1.0, 0.0), at(1.0, 0.78), at(0.78, 0.78)],
                thin,
            ));
        }
        Icon::Close => {
            painter.line_segment([at(0.0, 0.0), at(1.0, 1.0)], thin);
            painter.line_segment([at(1.0, 0.0), at(0.0, 1.0)], thin);
        }
    }
}

/// Lengkung lingkaran. `from` dan `to` dalam putaran penuh, dihitung searah
/// jarum jam dari kanan.
fn arc(center: Pos2, radius: f32, from: f32, to: f32, stroke: Stroke) -> Shape {
    let points = (0..=28)
        .map(|step| {
            let angle = (from + (to - from) * step as f32 / 28.0) * TAU;
            center + radius * vec2(angle.cos(), angle.sin())
        })
        .collect();
    Shape::line(points, stroke)
}

/// Bidang penuh di dalam `edge`: kipas segitiga dari `center`.
fn fan(center: Pos2, edge: &[Pos2], color: Color32) -> Shape {
    let mut mesh = Mesh::default();
    mesh.colored_vertex(center, color);
    for point in edge {
        mesh.colored_vertex(*point, color);
    }
    let count = edge.len() as u32;
    for index in 0..count {
        mesh.add_triangle(0, 1 + index, 1 + (index + 1) % count);
    }
    Shape::mesh(mesh)
}

/// Titik-titik tepi hati di dalam `area`, dari rumus hati yang biasa.
fn heart_points(area: Rect) -> Vec<Pos2> {
    const STEPS: usize = 48;
    (0..STEPS)
        .map(|step| {
            let angle = step as f32 / STEPS as f32 * TAU;
            let x = 16.0 * angle.sin().powi(3);
            let y = 13.0 * angle.cos() - 5.0 * (2.0 * angle).cos() - 2.0 * (3.0 * angle).cos() - (4.0 * angle).cos();
            // x dari -16 sampai 16, y dari -17 sampai sekitar 12.
            let left = 0.5 + x / 16.0 * 0.42;
            let top = 0.13 + (12.0 - y) / 29.0 * 0.76;
            pos2(area.left() + left * area.width(), area.top() + top * area.height())
        })
        .collect()
}

/// Garis tepi hati, digambar sebagai dua belahan dari lekuk atas ke ujung
/// bawah. Satu garis tertutup akan memberi taji panjang di lekuk dan ujungnya.
fn heart_outline(painter: &Painter, points: &[Pos2], stroke: Stroke) {
    let half = points.len() / 2;
    painter.add(Shape::line(points[..=half].to_vec(), stroke));
    let mut left = points[half..].to_vec();
    left.push(points[0]);
    painter.add(Shape::line(left, stroke));
}

/// Tiga perempat lingkaran yang berputar. `turn` dalam putaran penuh.
pub fn paint_spinner(painter: &Painter, center: Pos2, radius: f32, turn: f32, color: Color32) {
    let points = (0..=24)
        .map(|step| {
            let angle = (turn + 0.75 * step as f32 / 24.0) * TAU;
            center + radius * vec2(angle.cos(), angle.sin())
        })
        .collect();
    painter.add(Shape::line(points, Stroke::new(2.2, color)));
}

/// Ikon pengeras suara dengan gelombang sesuai `volume` (0 sampai 1).
pub fn paint_speaker(painter: &Painter, area: Rect, volume: f32, color: Color32) {
    let at = |x: f32, y: f32| pos2(area.left() + x * area.width(), area.top() + y * area.height());
    let stroke = Stroke::new(1.6, color);

    painter.rect_filled(Rect::from_min_max(at(0.10, 0.38), at(0.28, 0.62)), 1.0, color);
    painter.add(Shape::convex_polygon(
        vec![at(0.26, 0.38), at(0.50, 0.20), at(0.50, 0.80), at(0.26, 0.62)],
        color,
        Stroke::NONE,
    ));

    if volume <= 0.0 {
        painter.line_segment([at(0.64, 0.38), at(0.88, 0.62)], stroke);
        painter.line_segment([at(0.88, 0.38), at(0.64, 0.62)], stroke);
        return;
    }
    let wave = |radius: f32| {
        let points = (0..=10)
            .map(|step| {
                let angle = (-0.14 + 0.28 * step as f32 / 10.0) * TAU;
                at(0.50, 0.50) + radius * area.width() * vec2(angle.cos(), angle.sin())
            })
            .collect();
        Shape::line(points, stroke)
    };
    painter.add(wave(0.17));
    if volume > 0.5 {
        painter.add(wave(0.33));
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PillLook {
    /// Pink pekat, untuk tindakan utama di sebuah halaman.
    Primary,
    /// Tembus pandang, untuk tindakan pendamping.
    Quiet,
    /// Seperti `Quiet` dengan ikon pink, untuk pilihan yang sedang menyala.
    On,
    /// Bergaris tepi saja, untuk tindakan pendamping di atas gambar.
    Outline,
}

/// Tombol lonjong bertulisan, dengan ikon di depannya kalau ada. `name`
/// dibacakan pembaca layar, dan harus memuat tulisan tombolnya.
pub fn pill_button(ui: &mut Ui, icon: Option<Icon>, label: &str, name: &str, look: PillLook) -> Response {
    pill(ui, icon, label, name, look, 42.0)
}

/// Seperti [`pill_button`], lebih pendek, untuk baris dan kartu.
pub fn small_pill(ui: &mut Ui, icon: Option<Icon>, label: &str, name: &str, look: PillLook) -> Response {
    pill(ui, icon, label, name, look, SMALL_PILL)
}

/// Lebar [`small_pill`] dengan tulisan itu, dengan atau tanpa ikon.
pub fn small_pill_width(ui: &Ui, icon: bool, label: &str) -> f32 {
    pill_text(ui, icon, label, SMALL_PILL).1
}

/// Tinggi [`small_pill`].
const SMALL_PILL: f32 = 36.0;
/// Jarak ikon tombol lonjong ke tulisannya.
const PILL_GAP: f32 = 9.0;

/// Tulisan tombol lonjong setinggi itu, dan lebar seluruh tombolnya.
fn pill_text(ui: &Ui, icon: bool, label: &str, height: f32) -> (Arc<Galley>, f32) {
    let font = theme::semibold(if height > 40.0 { 14.5 } else { 13.5 });
    let galley = ui.painter().layout_no_wrap(label.to_owned(), font, theme::WHITE);
    let icon_width = if icon { height * 0.38 + PILL_GAP } else { 0.0 };
    let width = (galley.size().x + icon_width + 2.0 * height * 0.48).ceil();
    (galley, width)
}

fn pill(ui: &mut Ui, icon: Option<Icon>, label: &str, name: &str, look: PillLook, height: f32) -> Response {
    let side = height * 0.48;
    let icon_side = height * 0.38;
    let ink = theme::WHITE;
    let (galley, width) = pill_text(ui, icon.is_some(), label, height);
    let (rect, response) = ui.allocate_exact_size(vec2(width, height), Sense::click());
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, name));

    // Ikon pilihan yang baru dinyalakan membesar sesaat.
    let swell = gerak::pop(ui.ctx(), response.id.with("nyala"), look == PillLook::On);
    if ui.is_rect_visible(rect) {
        let lit = lit(ui, &response);
        let painter = ui.painter();
        let radius = height / 2.0;
        match look {
            PillLook::Primary => {
                paint::accent(painter, rect, radius, 1.0);
                painter.rect_filled(rect, radius, Color32::from_white_alpha((26.0 * lit) as u8));
            }
            PillLook::Quiet | PillLook::On => {
                painter.rect_filled(rect, radius, Color32::from_white_alpha((20.0 + 18.0 * lit) as u8));
            }
            PillLook::Outline => {
                painter.rect_filled(rect, radius, Color32::from_black_alpha((110.0 - 50.0 * lit) as u8));
                let edge = Stroke::new(1.5, Color32::from_white_alpha((110.0 + 90.0 * lit) as u8));
                painter.rect_stroke(rect, radius, edge, StrokeKind::Inside);
            }
        }
        focus_ring(ui, &response, rect, radius);
        let mut left = rect.left() + side;
        if let Some(icon) = icon {
            let area = Rect::from_min_size(pos2(left, rect.center().y - icon_side / 2.0), Vec2::splat(icon_side));
            let color = if look == PillLook::On { theme::PINK } else { ink };
            glyph(ui, area.scale_from_center(swell), icon, color);
            left += icon_side + PILL_GAP;
        }
        ui.painter().galley(pos2(left, rect.center().y - galley.size().y / 2.0), galley, ink);
    }
    response.on_hover_cursor(CursorIcon::PointingHand)
}

/// Seberapa terang latar kendali yang ditunjuk atau ditekan, 0 sampai 1.
pub fn lit(ui: &Ui, response: &Response) -> f32 {
    let on = response.hovered() || response.has_focus() || response.is_pointer_button_down_on();
    gerak::toward(ui.ctx(), response.id.with("terang"), on, gerak::HOVER)
}

/// Garis putih di sekeliling kendali yang sedang dipakai papan ketik.
pub fn focus_ring(ui: &Ui, response: &Response, rect: Rect, radius: f32) {
    if response.has_focus() {
        let ring = Stroke::new(2.0, theme::WHITE);
        ui.painter().rect_stroke(rect.expand(2.5), radius + 2.5, ring, StrokeKind::Middle);
    }
}

/// Satu pilihan di sederet pilihan: tab, penyaring, dan urutan. Yang sedang
/// dipakai putih dengan tulisan gelap.
pub fn chip(ui: &mut Ui, label: &str, selected: bool) -> Response {
    const HEIGHT: f32 = 34.0;
    let galley = ui.painter().layout_no_wrap(label.to_owned(), theme::semibold(13.5), theme::TEXT);
    let (rect, response) = ui.allocate_exact_size(vec2(galley.size().x + 28.0, HEIGHT), Sense::click());
    response.widget_info(|| WidgetInfo::selected(Role::Button, true, selected, label));
    if ui.is_rect_visible(rect) {
        let on = gerak::toward(ui.ctx(), response.id.with("dipakai"), selected, gerak::SHIFT);
        let resting = Color32::from_white_alpha((18.0 + 18.0 * lit(ui, &response)) as u8);
        ui.painter().rect_filled(rect, 10, theme::mix(resting, theme::TEXT, on));
        focus_ring(ui, &response, rect, 10.0);
        let at = rect.center() - galley.size() / 2.0;
        ui.painter().galley_with_override_text_color(at, galley, theme::mix(theme::TEXT, theme::BG, on));
    }
    response.on_hover_cursor(CursorIcon::PointingHand)
}

/// Satu baris tulisan, dipotong dengan elipsis kalau lebih lebar dari `room`.
fn one_line(painter: &Painter, text: &str, font: FontId, color: Color32, room: f32) -> Arc<Galley> {
    let mut job = LayoutJob::simple_singleline(text.to_owned(), font, color);
    job.wrap = TextWrapping::truncate_at_width(room.max(0.0));
    painter.layout_job(job)
}

/// Satu pilihan di menu. `on` benar untuk pilihan yang sedang dipakai.
pub fn menu_row(ui: &mut Ui, icon: Option<Icon>, label: &str, detail: Option<&str>, on: bool) -> Response {
    const HEIGHT: f32 = 36.0;
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), HEIGHT), Sense::click());
    response.widget_info(|| WidgetInfo::selected(Role::Button, true, on, label));
    if ui.is_rect_visible(rect) {
        let painter = ui.painter();
        painter.rect_filled(rect, 8, Color32::from_white_alpha((20.0 * lit(ui, &response)) as u8));
        let mut left = rect.left() + 12.0;
        if let Some(icon) = icon {
            let area = Rect::from_min_size(pos2(left, rect.center().y - 8.0), Vec2::splat(16.0));
            let color = if on { theme::PINK } else { theme::MUTED };
            paint_icon(painter, area, icon, color);
            left += 28.0;
        }
        let at = pos2(left, rect.center().y);
        let label = painter.text(at, Align2::LEFT_CENTER, label, theme::regular(14.0), theme::TEXT);
        if let Some(detail) = detail {
            let right = rect.right() - 12.0;
            let galley = one_line(painter, detail, theme::regular(13.0), theme::MUTED, right - label.right() - 12.0);
            let at = pos2(right - galley.size().x, rect.center().y - galley.size().y / 2.0);
            painter.galley(at, galley, theme::MUTED);
        }
    }
    response.on_hover_cursor(CursorIcon::PointingHand)
}

/// Pilihan di dalam menu. Yang sedang dipakai bertanda centang, dan tulisan
/// yang lain tetap sejajar dengannya.
pub fn option_row(ui: &mut Ui, label: &str, detail: Option<&str>, on: bool) -> Response {
    const HEIGHT: f32 = 36.0;
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), HEIGHT), Sense::click());
    response.widget_info(|| WidgetInfo::selected(Role::RadioButton, true, on, label));
    if ui.is_rect_visible(rect) {
        let painter = ui.painter();
        painter.rect_filled(rect, 8, Color32::from_white_alpha((20.0 * lit(ui, &response)) as u8));
        if on {
            let area = Rect::from_min_size(pos2(rect.left() + 12.0, rect.center().y - 8.0), Vec2::splat(16.0));
            paint_icon(painter, area, Icon::Check, theme::PINK);
        }
        let mut right = rect.right() - 12.0;
        if let Some(detail) = detail {
            let at = pos2(right, rect.center().y);
            let detail = painter.text(at, Align2::RIGHT_CENTER, detail, theme::regular(13.0), theme::MUTED);
            right = detail.left() - 8.0;
        }
        let left = rect.left() + 40.0;
        let font = if on { theme::semibold(14.0) } else { theme::regular(14.0) };
        let galley = one_line(painter, label, font, theme::TEXT, right - left);
        painter.galley(pos2(left, rect.center().y - galley.size().y / 2.0), galley, theme::TEXT);
    }
    response.on_hover_cursor(CursorIcon::PointingHand)
}

/// Satu tujuan di sisi kiri. `active` benar untuk halaman yang sedang dibuka,
/// yang sorotannya digambar pemanggil karena bergeser dari satu tujuan ke
/// tujuan lain. `narrow` hanya menggambar ikonnya, dengan nama yang muncul saat
/// ditunjuk. `news` banyaknya video baru di sana.
pub fn nav_item(ui: &mut Ui, icon: Icon, label: &str, active: bool, narrow: bool, news: usize) -> Response {
    const HEIGHT: f32 = 42.0;
    const ICON: f32 = 19.0;

    let name = if news > 0 { format!("{label}, {news} video baru") } else { label.to_owned() };
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), HEIGHT), Sense::click());
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, &name));

    let painter = ui.painter();
    let lit = lit(ui, &response);
    if !active {
        painter.rect_filled(rect, 12, Color32::from_white_alpha((12.0 * lit) as u8));
    }
    if response.has_focus() {
        painter.rect_stroke(rect, 12, Stroke::new(1.5, theme::ACCENT), StrokeKind::Inside);
    }

    let color = if active { theme::WHITE } else { theme::mix(theme::MUTED, theme::WHITE, lit) };
    let left = if narrow { rect.center().x - ICON / 2.0 } else { rect.left() + 16.0 };
    let area = Rect::from_min_size(pos2(left, rect.center().y - ICON / 2.0), Vec2::splat(ICON));
    paint_icon(painter, area, icon, color);
    if narrow {
        if news > 0 {
            count_badge(painter, area.right_top() + vec2(3.0, 0.0), news, 9);
        }
        return response.on_hover_cursor(CursorIcon::PointingHand).on_hover_text(name);
    }
    let font = if active { theme::semibold(14.5) } else { theme::regular(14.5) };
    painter.text(pos2(area.right() + 14.0, rect.center().y), Align2::LEFT_CENTER, label, font, color);
    if news > 0 {
        count_badge(painter, pos2(rect.right() - 24.0, rect.center().y), news, 99);
    }
    response.on_hover_cursor(CursorIcon::PointingHand)
}

/// Lonjong pink berisi `count`, atau `most` dan tanda tambah kalau lebih dari
/// itu.
fn count_badge(painter: &Painter, center: Pos2, count: usize, most: usize) {
    const HEIGHT: f32 = 18.0;
    let text = if count > most { format!("{most}+") } else { count.to_string() };
    let galley = painter.layout_no_wrap(text, theme::bold(11.0), theme::WHITE);
    let rect = Rect::from_center_size(center, vec2((galley.size().x + 10.0).max(HEIGHT), HEIGHT));
    painter.rect_filled(rect, HEIGHT / 2.0, theme::PINK);
    painter.galley(rect.center() - galley.size() / 2.0, galley, theme::WHITE);
}

/// Jarak isi satu baris pengaturan dari tepi kiri dan kanannya.
const ROW_SIDE: f32 = 20.0;

/// Latar, judul, dan keterangan satu baris pengaturan, dengan ruang selebar
/// `control` di kanannya.
fn setting_row(ui: &mut Ui, title: &str, detail: &str, control: f32, sense: Sense) -> (Rect, Response) {
    let width = ui.available_width();
    let text_width = (width - control - 3.0 * ROW_SIDE).max(120.0);
    let painter = ui.painter().clone();
    let heading = painter.layout(title.to_owned(), theme::semibold(15.0), theme::WHITE, text_width);
    let note = painter.layout(detail.to_owned(), theme::regular(13.0), theme::MUTED, text_width);
    let texts = heading.size().y + 4.0 + note.size().y;
    let (rect, response) = ui.allocate_exact_size(vec2(width, (texts + 2.0 * 16.0).max(64.0)), sense);
    if !ui.is_rect_visible(rect) {
        return (rect, response);
    }
    let lit = if sense.senses_click() { lit(ui, &response) } else { 0.0 };
    painter.rect_filled(rect, 14, Color32::from_white_alpha((8.0 + 6.0 * lit) as u8));
    if response.has_focus() {
        painter.rect_stroke(rect, 14, Stroke::new(1.5, theme::ACCENT), StrokeKind::Inside);
    }
    let top = rect.center().y - texts / 2.0;
    let note_top = top + heading.size().y + 4.0;
    painter.galley(pos2(rect.left() + ROW_SIDE, top), heading, theme::WHITE);
    painter.galley(pos2(rect.left() + ROW_SIDE, note_top), note, theme::MUTED);
    (rect, response)
}

/// Satu pilihan nyala atau mati: judul dan keterangannya di kiri, sakelar di
/// kanan. Seluruh barisnya bisa diklik.
pub fn switch_row(ui: &mut Ui, title: &str, detail: &str, on: bool) -> Response {
    const SWITCH: Vec2 = vec2(44.0, 24.0);
    let (rect, response) = setting_row(ui, title, detail, SWITCH.x, Sense::click());
    response.widget_info(|| WidgetInfo::selected(Role::Switch, true, on, title));
    ui.ctx().accesskit_node_builder(response.id, |node| node.set_description(detail));
    if ui.is_rect_visible(rect) {
        let center = pos2(rect.right() - ROW_SIDE - SWITCH.x / 2.0, rect.center().y);
        paint_switch(ui, Rect::from_center_size(center, SWITCH), response.id, on, 40.0);
    }
    response.on_hover_cursor(CursorIcon::PointingHand)
}

/// Seperti [`switch_row`], untuk kendali lain sebesar `control`. Mengembalikan
/// letak barisnya dan letak kendalinya.
pub fn control_row(ui: &mut Ui, title: &str, detail: &str, control: Vec2) -> (Rect, Rect) {
    let (rect, response) = setting_row(ui, title, detail, control.x, Sense::hover());
    response.widget_info(|| WidgetInfo::labeled(Role::Label, true, format!("{title}. {detail}")));
    let center = pos2(rect.right() - ROW_SIDE - control.x / 2.0, rect.center().y);
    (rect, Rect::from_center_size(center, control))
}

/// Sakelar di `area`. Bulatannya bergeser dan warnanya berganti pelan-pelan.
/// `resting` terangnya selama mati.
fn paint_switch(ui: &Ui, area: Rect, id: Id, on: bool, resting: f32) {
    let on = gerak::toward(ui.ctx(), id.with("sakelar"), on, gerak::SHIFT);
    let radius = area.height() / 2.0;
    let fill = theme::mix(Color32::from_white_alpha(resting as u8), theme::PINK, on);
    ui.painter().rect_filled(area, radius, fill);
    let knob = lerp(area.left() + radius..=area.right() - radius, gerak::ease_in_out(on));
    ui.painter().circle_filled(pos2(knob, area.center().y), radius - 3.0, theme::WHITE);
}

/// Sakelar kecil dengan namanya di kiri, selebar ruang yang ada.
pub fn switch(ui: &mut Ui, label: &str, on: bool) -> Response {
    const SWITCH: Vec2 = vec2(38.0, 21.0);
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), 34.0), Sense::click());
    response.widget_info(|| WidgetInfo::selected(Role::Switch, true, on, label));
    if ui.is_rect_visible(rect) {
        let painter = ui.painter();
        let at = pos2(rect.left() + 7.0, rect.center().y);
        painter.text(at, Align2::LEFT_CENTER, label, theme::semibold(14.5), theme::TEXT);
        let area = Rect::from_center_size(pos2(rect.right() - 7.0 - SWITCH.x / 2.0, rect.center().y), SWITCH);
        paint_switch(ui, area, response.id, on, 40.0 + 20.0 * lit(ui, &response));
        focus_ring(ui, &response, area, SWITCH.y / 2.0);
    }
    response.on_hover_cursor(CursorIcon::PointingHand)
}

/// Sudut gambar video.
pub const PICTURE_RADIUS: f32 = 12.0;

/// Gambar di `url` yang mengisi `rect` tanpa gepeng. Selama belum ada, yang
/// tampil bidang polos.
pub fn picture(ui: &Ui, images: &mut Images, rect: Rect, url: Option<&str>, radius: impl Into<CornerRadius>) {
    zoomed_picture(ui, images, rect, url, radius, 0.0);
}

/// Seperti [`picture`], dengan isi yang membesar sedikit di dalam bidangnya
/// sejauh `zoom`, dari 0 sampai 1.
pub fn zoomed_picture(
    ui: &Ui,
    images: &mut Images,
    rect: Rect,
    url: Option<&str>,
    radius: impl Into<CornerRadius>,
    zoom: f32,
) {
    if !ui.is_rect_visible(rect) {
        return;
    }
    let radius = radius.into();
    let shown = url.and_then(|url| images.whole(url, picture_points(rect.size())));
    if shown.is_none_or(|shown| shown.opacity < 1.0) {
        ui.painter().rect_filled(rect, radius, theme::SURFACE);
    }
    if let Some(shown) = shown {
        paint_picture(ui.painter(), rect, shown, radius, zoom);
    }
}

/// Sisi terpendek gambar untuk bidang berukuran `size`: cukup untuk tingginya,
/// atau untuk lebarnya kalau gambarnya 16:9.
pub fn picture_points(size: Vec2) -> f32 {
    size.y.max(size.x * 9.0 / 16.0)
}

/// Menggambar `shown` yang mengisi `rect` tanpa gepeng. `zoom` seperti di
/// [`zoomed_picture`].
pub fn paint_picture(painter: &Painter, rect: Rect, shown: Shown, radius: CornerRadius, zoom: f32) {
    const ZOOM: f32 = 0.05;
    let uv = paint::covering_uv(shown.size, rect.size()).scale_from_center(1.0 / (1.0 + ZOOM * zoom));
    paint::texture(painter, rect, radius, shown.id, uv, Color32::WHITE.gamma_multiply(shown.opacity));
}

/// Alamat gambar `video` untuk bidang selebar `width` titik di layar ini.
pub fn thumbnail(ui: &Ui, video: &Video, width: f32) -> String {
    video.thumbnail(width * ui.ctx().pixels_per_point())
}

/// Foto bundar sebuah kanal. Kalau fotonya tidak ada, yang tampil huruf
/// pertama namanya.
pub fn avatar(ui: &Ui, images: &mut Images, rect: Rect, url: Option<&str>, name: &str) {
    if !ui.is_rect_visible(rect) {
        return;
    }
    let radius = rect.width() / 2.0;
    let shown = url.and_then(|url| images.shown(url, rect.width()));
    if shown.is_none_or(|shown| shown.opacity < 1.0) {
        let painter = ui.painter();
        painter.circle_filled(rect.center(), radius, theme::SURFACE_HIGH);
        let letter =
            name.chars().find(|letter| letter.is_alphanumeric()).map(|letter| letter.to_uppercase().to_string());
        match letter {
            Some(letter) if url.is_none() => {
                let font = theme::semibold(rect.height() * 0.42);
                painter.text(rect.center(), Align2::CENTER_CENTER, letter, font, theme::MUTED);
            }
            _ => {
                let area = Rect::from_center_size(rect.center(), Vec2::splat(rect.width() * 0.5));
                paint_icon(painter, area, Icon::Person, theme::LINE);
            }
        }
    }
    if let Some(shown) = shown {
        let uv = paint::covering_uv(shown.size, rect.size());
        paint::texture(ui.painter(), rect, radius, shown.id, uv, Color32::WHITE.gamma_multiply(shown.opacity));
    }
}

/// Tulisan kecil di atas gambar: panjang video, atau tanda siaran langsung.
/// `corner` pojok kanan bawahnya.
pub fn tag(painter: &Painter, corner: Pos2, text: &str, fill: Color32) {
    tag_at(painter, corner, Align2::RIGHT_BOTTOM, text, fill);
}

/// Seperti [`tag`], dengan `corner` di pojok mana pun menurut `align`.
pub fn tag_at(painter: &Painter, corner: Pos2, align: Align2, text: &str, fill: Color32) {
    let galley = painter.layout_no_wrap(text.to_owned(), theme::semibold(11.5), theme::WHITE);
    let rect = align.anchor_size(corner, galley.size() + vec2(12.0, 5.0));
    painter.rect_filled(rect, 5, fill);
    painter.galley(rect.min + vec2(6.0, 2.5), galley, theme::WHITE);
}

/// Batang geser mendatar, untuk volume.
pub struct Bar<'a> {
    pub id: Id,
    /// Nama yang dibacakan pembaca layar.
    pub label: &'a str,
    /// Nilai yang ditampilkan, 0 sampai 1.
    pub value: f32,
    /// Bagian yang sudah terunduh, kalau perlu ditampilkan.
    pub buffered: Option<f32>,
    /// Besar langkah untuk tombol panah kiri dan kanan.
    pub step: f32,
    pub enabled: bool,
}

pub struct BarOutput {
    /// Nilai di bawah penunjuk selagi batang ditekan atau digeser.
    pub held: Option<f32>,
    /// Nilai yang dipilih: penunjuk dilepas, atau tombol panah ditekan.
    pub chosen: Option<f32>,
}

const KNOB: f32 = 6.5;
const TRACK: f32 = 4.0;

impl Bar<'_> {
    /// Menggambar batang di tengah `rect` dan mengembalikan apa yang dilakukan
    /// pengguna padanya.
    pub fn show(self, ui: &mut Ui, rect: Rect) -> BarOutput {
        let sense = if self.enabled { Sense::click_and_drag() } else { Sense::hover() };
        let response = ui.interact(rect, self.id, sense);
        let value = self.value.clamp(0.0, 1.0);
        response.widget_info(|| WidgetInfo::slider(self.enabled, f64::from(value), self.label));

        let track = Rect::from_center_size(rect.center(), vec2((rect.width() - 2.0 * KNOB).max(1.0), TRACK));
        let value_at = |pos: Pos2| ((pos.x - track.left()) / track.width()).clamp(0.0, 1.0);

        let mut held = None;
        let mut chosen = None;
        if self.enabled {
            let pointer = response.interact_pointer_pos().map(value_at);
            if response.is_pointer_button_down_on() {
                held = pointer;
            }
            if response.drag_stopped() || response.clicked() {
                chosen = pointer;
            }
            if response.has_focus() {
                // Panah kiri dan kanan dipakai batang ini, bukan untuk pindah
                // fokus ke kendali lain.
                let filter = EventFilter { horizontal_arrows: true, ..Default::default() };
                ui.memory_mut(|memory| memory.set_focus_lock_filter(response.id, filter));
                let (left, right) =
                    ui.input(|input| (input.key_pressed(Key::ArrowLeft), input.key_pressed(Key::ArrowRight)));
                if left != right {
                    let step = if right { self.step } else { -self.step };
                    chosen = Some((value + step).clamp(0.0, 1.0));
                }
            }
        }

        let shown = held.unwrap_or(value);
        let active = held.is_some() || response.hovered() || response.has_focus();
        let grown = gerak::toward(ui.ctx(), self.id.with("tebal"), active, 0.1);
        let painter = ui.painter();
        let track = track.expand2(vec2(0.0, grown));
        let radius = track.height() / 2.0;
        let x_at = |value: f32| track.left() + value * track.width();
        let part = |upto: f32| Rect::from_min_max(track.min, pos2(x_at(upto).max(track.left() + 0.01), track.bottom()));

        painter.rect_filled(track, radius, Color32::from_white_alpha(30));
        if let Some(buffered) = self.buffered {
            painter.rect_filled(part(buffered.clamp(0.0, 1.0)), radius, Color32::from_white_alpha(28));
        }
        if !self.enabled {
            // Batang yang tidak bisa digeser tetap menunjukkan nilainya, redup
            // dan tanpa pegangan.
            painter.rect_filled(part(shown), radius, Color32::from_white_alpha(90));
        } else if shown > 0.0 {
            paint::accent(painter, part(shown), radius, 1.0);
        }
        if self.enabled && grown > 0.01 {
            let knob = pos2(x_at(shown), track.center().y);
            let radius = KNOB * grown;
            paint::glow(painter, Rect::from_center_size(knob, Vec2::splat(2.0 * radius)), radius, theme::PINK, 12);
            painter.circle_filled(knob, radius, theme::WHITE);
            if response.has_focus() {
                painter.circle_stroke(knob, KNOB + 3.5, Stroke::new(2.0, theme::WHITE));
            }
        }

        if self.enabled {
            response.on_hover_cursor(CursorIcon::PointingHand);
        }
        BarOutput { held, chosen }
    }
}
