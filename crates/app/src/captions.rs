//! Tampilan subtitle: pilihannya, cara menuliskannya di atas video, dan deretan
//! pilihan yang dipakai Pengaturan dan menu pemutar.

use std::f32::consts::TAU;
use std::sync::Arc;

use eframe::egui::emath::GuiRounding as _;
use eframe::egui::text::LayoutJob;
use eframe::egui::{
    Align, Align2, Color32, CornerRadius, CursorIcon, Galley, Painter, Pos2, Rect, Role, Sense, Shape, Stroke,
    StrokeKind, Ui, Vec2, WidgetInfo, pos2, vec2,
};
use serde::{Deserialize, Serialize};

use crate::{gerak, theme, widgets};

/// Yang ditulis selama belum ada yang diucapkan.
pub const SAMPLE: &str = "Contoh subtitle, seperti ini tampilannya.";
/// Huruf yang lebih kecil dari ini tidak terbaca.
const SMALLEST: f32 = 11.0;
/// Tinggi huruf ukuran sedang di contoh, seperti di halaman tonton.
const SAMPLE_SIZE: f32 = 20.0;
/// Warna gambar di belakang huruf contoh, di antara terang dan gelap.
const SCENERY: Color32 = Color32::from_rgb(0x7E, 0x92, 0xCF);

/// Tampilan subtitle pilihan pengguna.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct CaptionLook {
    pub size: Size,
    pub ink: Ink,
    pub backing: Backing,
    pub edge: Edge,
    pub spot: Spot,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Size {
    Small,
    #[default]
    Medium,
    Large,
    Huge,
}

/// Warna hurufnya.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Ink {
    #[default]
    White,
    Yellow,
    Green,
    Blue,
    Pink,
}

/// Kotak hitam di belakang tulisannya.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Backing {
    None,
    Thin,
    #[default]
    Medium,
    Solid,
}

/// Tepi hitam di sekeliling hurufnya.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Edge {
    #[default]
    None,
    Shadow,
    Outline,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Spot {
    #[default]
    Bottom,
    Top,
}

impl Size {
    /// Dibandingkan dengan ukuran sedang.
    fn scale(self) -> f32 {
        match self {
            Size::Small => 0.78,
            Size::Medium => 1.0,
            Size::Large => 1.3,
            Size::Huge => 1.7,
        }
    }
}

impl Ink {
    fn color(self) -> Color32 {
        match self {
            Ink::White => theme::WHITE,
            Ink::Yellow => Color32::from_rgb(0xFF, 0xE1, 0x4D),
            Ink::Green => Color32::from_rgb(0x7C, 0xF2, 0x9A),
            Ink::Blue => Color32::from_rgb(0x7F, 0xDB, 0xFF),
            Ink::Pink => theme::ACCENT,
        }
    }
}

impl Backing {
    fn color(self) -> Color32 {
        Color32::from_black_alpha(match self {
            Backing::None => 0,
            Backing::Thin => 90,
            Backing::Medium => 190,
            Backing::Solid => 255,
        })
    }
}

/// Satu bagian tampilan yang bisa dipilih.
trait Choice: Copy + PartialEq + 'static {
    const TITLE: &'static str;
    const ALL: &'static [Self];

    fn name(self) -> &'static str;

    /// Menggambar contoh pilihan ini di kotaknya.
    fn paint(self, painter: &Painter, tile: Rect);
}

impl Choice for Size {
    const TITLE: &'static str = "Ukuran";
    const ALL: &'static [Size] = &[Size::Small, Size::Medium, Size::Large, Size::Huge];

    fn name(self) -> &'static str {
        match self {
            Size::Small => "Kecil",
            Size::Medium => "Sedang",
            Size::Large => "Besar",
            Size::Huge => "Sangat besar",
        }
    }

    fn paint(self, painter: &Painter, tile: Rect) {
        letter(painter, tile, tile.height() * 0.42 * self.scale(), Edge::None);
    }
}

impl Choice for Ink {
    const TITLE: &'static str = "Warna";
    const ALL: &'static [Ink] = &[Ink::White, Ink::Yellow, Ink::Green, Ink::Blue, Ink::Pink];

    fn name(self) -> &'static str {
        match self {
            Ink::White => "Putih",
            Ink::Yellow => "Kuning",
            Ink::Green => "Hijau",
            Ink::Blue => "Biru",
            Ink::Pink => "Merah muda",
        }
    }

    fn paint(self, painter: &Painter, tile: Rect) {
        painter.circle_filled(tile.center(), tile.height() * 0.25, self.color());
    }
}

impl Choice for Backing {
    const TITLE: &'static str = "Latar";
    const ALL: &'static [Backing] = &[Backing::None, Backing::Thin, Backing::Medium, Backing::Solid];

    fn name(self) -> &'static str {
        match self {
            Backing::None => "Tidak ada",
            Backing::Thin => "Tipis",
            Backing::Medium => "Sedang",
            Backing::Solid => "Pekat",
        }
    }

    fn paint(self, painter: &Painter, tile: Rect) {
        let side = tile.height();
        painter.rect_filled(tile.shrink(side * 0.12), side * 0.14, SCENERY);
        painter.rect_filled(tile.shrink(side * 0.24), side * 0.08, self.color());
        letter(painter, tile, side * 0.38, Edge::None);
    }
}

impl Choice for Edge {
    const TITLE: &'static str = "Tepi huruf";
    const ALL: &'static [Edge] = &[Edge::None, Edge::Shadow, Edge::Outline];

    fn name(self) -> &'static str {
        match self {
            Edge::None => "Tidak ada",
            Edge::Shadow => "Bayangan",
            Edge::Outline => "Garis",
        }
    }

    fn paint(self, painter: &Painter, tile: Rect) {
        let side = tile.height();
        painter.rect_filled(tile.shrink(side * 0.12), side * 0.14, SCENERY);
        letter(painter, tile, side * 0.5, self);
    }
}

impl Choice for Spot {
    const TITLE: &'static str = "Letak";
    const ALL: &'static [Spot] = &[Spot::Bottom, Spot::Top];

    fn name(self) -> &'static str {
        match self {
            Spot::Bottom => "Bawah",
            Spot::Top => "Atas",
        }
    }

    fn paint(self, painter: &Painter, tile: Rect) {
        let side = tile.height();
        let screen = Rect::from_center_size(tile.center(), vec2(side * 0.66, side * 0.46));
        painter.rect_stroke(screen, side * 0.08, Stroke::new(1.5, theme::MUTED), StrokeKind::Middle);
        let gap = side * 0.11;
        let y = if self == Spot::Top { screen.top() + gap } else { screen.bottom() - gap };
        let line = Rect::from_center_size(pos2(screen.center().x, y), vec2(side * 0.38, 2.5));
        painter.rect_filled(line, 1, theme::WHITE);
    }
}

/// Huruf contoh di tengah `tile`.
fn letter(painter: &Painter, tile: Rect, size: f32, edge: Edge) {
    let galley = painter.layout_no_wrap("A".to_owned(), theme::semibold(size), theme::WHITE);
    let at = Align2::CENTER_CENTER.align_size_within_rect(galley.size(), tile).min;
    lettering(painter, at, &galley, edge, size);
}

/// Tulisan dengan tepinya. Tepinya salinan hitam dari tulisan yang sama,
/// digeser sedikit.
fn lettering(painter: &Painter, at: Pos2, galley: &Arc<Galley>, edge: Edge, size: f32) {
    let pixels = painter.pixels_per_point();
    // Dibulatkan ke piksel, supaya tepinya sama tebal di tiap sisi.
    let at = at.round_to_pixels(pixels);
    let width = |share: f32| (size * share * pixels).round().max(1.0);
    let behind = |offset: Vec2, opacity: u8| {
        let ink = Color32::from_black_alpha(opacity);
        painter.galley_with_override_text_color(at + offset / pixels, Arc::clone(galley), ink);
    };
    match edge {
        Edge::None => {}
        Edge::Shadow => {
            behind(Vec2::splat(width(0.1)), 120);
            behind(Vec2::splat(width(0.06)), 230);
        }
        Edge::Outline => {
            const SIDES: usize = 16;
            for side in 0..SIDES {
                let around = Vec2::angled(TAU * side as f32 / SIDES as f32) * width(0.065);
                behind(around.round(), 255);
            }
        }
    }
    painter.galley(at, Arc::clone(galley), theme::WHITE);
}

/// Menulis `lines` di tepi bawah atau atas bidang `room`. `size` tinggi huruf
/// ukuran sedang.
pub fn paint(painter: &Painter, room: Rect, lines: &[&str], look: CaptionLook, size: f32) {
    let size = (size * look.size.scale()).max(SMALLEST);
    let pad = vec2(size * 0.35, size * 0.12);
    let top = look.spot == Spot::Top;
    let mut edge = if top { room.top() } else { room.bottom() };
    // Dari tepinya ke tengah gambar.
    for index in 0..lines.len() {
        let line = if top { lines[index] } else { lines[lines.len() - 1 - index] };
        let mut job = LayoutJob::simple(line.to_owned(), theme::semibold(size), look.ink.color(), room.width() * 0.86);
        job.halign = Align::Center;
        let galley = painter.layout_job(job);
        let area = galley.size() + 2.0 * pad;
        let y = if top { edge } else { edge - area.y };
        let area = Rect::from_min_size(pos2(room.center().x - area.x / 2.0, y), area);
        painter.rect_filled(area, size * 0.2, look.backing.color());
        lettering(painter, pos2(room.center().x, area.top() + pad.y), &galley, look.edge, size);
        edge = if top { area.bottom() + 2.0 } else { area.top() - 2.0 };
    }
}

/// Contoh subtitle di atas pemandangan malam bersalju, yang punya bagian terang
/// dan gelap.
pub fn preview(ui: &mut Ui, look: CaptionLook) {
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(vec2(width, (width * 0.32).clamp(160.0, 220.0)), Sense::hover());
    if !ui.is_rect_visible(rect) {
        return;
    }
    let painter = ui.painter();
    let at = |x: f32, y: f32| pos2(rect.left() + x * rect.width(), rect.top() + y * rect.height());
    let triangle = |points: [Pos2; 3], color: Color32| {
        painter.add(Shape::convex_polygon(points.to_vec(), color, Stroke::NONE));
    };
    painter.rect_filled(rect, 12, Color32::from_rgb(0x1D, 0x28, 0x5C));
    painter.circle_filled(at(0.84, 0.24), rect.height() * 0.1, Color32::from_rgb(0xF4, 0xE8, 0xC4));
    for (left, peak, right, height) in [(0.0, 0.15, 0.36, 0.34), (0.2, 0.44, 0.7, 0.16), (0.58, 0.8, 1.0, 0.42)] {
        triangle([at(peak, height), at(right, 0.72), at(left, 0.72)], Color32::from_rgb(0x36, 0x46, 0x90));
    }
    let snow = Rect::from_min_max(at(0.0, 0.68), rect.max);
    painter.rect_filled(snow, CornerRadius { nw: 0, ne: 0, sw: 12, se: 12 }, Color32::from_rgb(0xE2, 0xE9, 0xFA));
    for (x, foot, height) in [
        (0.06, 0.8, 0.34),
        (0.12, 0.9, 0.42),
        (0.38, 0.84, 0.3),
        (0.66, 0.92, 0.44),
        (0.73, 0.8, 0.3),
        (0.94, 0.88, 0.4),
    ] {
        // Tiga tingkat, makin ke atas makin kecil.
        for (step, share) in [(0.0, 1.0), (0.3, 0.76), (0.58, 0.5)] {
            let half = height * share * 0.34 * rect.height();
            let (base, tip) = (at(x, foot - height * step), at(x, foot - height * (step + 0.46)));
            let points = [tip, base + vec2(half, 0.0), base - vec2(half, 0.0)];
            triangle(points, Color32::from_rgb(0x12, 0x1A, 0x3D));
        }
    }
    paint(painter, rect.shrink2(vec2(0.0, 18.0)), &[SAMPLE], look, SAMPLE_SIZE);
}

/// Deretan pilihan tampilan, dengan kotak contoh setinggi `tile`. `named`
/// menulis nama pilihan yang dipakai di bawah judulnya. Mengembalikan tampilan
/// yang baru dipilih.
pub fn options(ui: &mut Ui, look: CaptionLook, tile: f32, named: bool) -> Option<CaptionLook> {
    let mut chosen = None;
    if let Some(size) = row(ui, look.size, tile, named) {
        chosen = Some(CaptionLook { size, ..look });
    }
    if let Some(ink) = row(ui, look.ink, tile, named) {
        chosen = Some(CaptionLook { ink, ..look });
    }
    if let Some(backing) = row(ui, look.backing, tile, named) {
        chosen = Some(CaptionLook { backing, ..look });
    }
    if let Some(edge) = row(ui, look.edge, tile, named) {
        chosen = Some(CaptionLook { edge, ..look });
    }
    if let Some(spot) = row(ui, look.spot, tile, named) {
        chosen = Some(CaptionLook { spot, ..look });
    }
    chosen.filter(|chosen| *chosen != look)
}

fn row<T: Choice>(ui: &mut Ui, current: T, tile: f32, named: bool) -> Option<T> {
    const GAP: f32 = 6.0;
    const RADIUS: f32 = 9.0;
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), tile), Sense::hover());
    let title = |ui: &Ui, y: f32, align: Align2, text: &str, font, color| {
        ui.painter().text(pos2(rect.left(), y), align, text, font, color);
    };
    let middle = rect.center().y;
    if named {
        title(ui, middle - 1.0, Align2::LEFT_BOTTOM, T::TITLE, theme::semibold(14.5), theme::TEXT);
        title(ui, middle + 1.0, Align2::LEFT_TOP, current.name(), theme::regular(13.0), theme::MUTED);
    } else {
        title(ui, middle, Align2::LEFT_CENTER, T::TITLE, theme::regular(14.0), theme::TEXT);
    }

    let mut chosen = None;
    let mut left = rect.right() - T::ALL.len() as f32 * (tile + GAP) + GAP;
    for value in T::ALL {
        let area = Rect::from_min_size(pos2(left, rect.top()), Vec2::splat(tile));
        left += tile + GAP;
        let on = *value == current;
        let response = ui.interact(area, ui.scope_id().with((T::TITLE, value.name())), Sense::click());
        let label = format!("{}: {}", T::TITLE, value.name());
        response.widget_info(|| WidgetInfo::selected(Role::RadioButton, true, on, &label));
        if ui.is_rect_visible(area) {
            let lit = widgets::lit(ui, &response);
            ui.painter().rect_filled(area, RADIUS, Color32::from_white_alpha((14.0 + 18.0 * lit) as u8));
            value.paint(ui.painter(), area);
            let shown = gerak::toward(ui.ctx(), response.id.with("dipakai"), on, gerak::SHIFT);
            let ring = Stroke::new(2.0, theme::PINK.gamma_multiply(shown));
            ui.painter().rect_stroke(area, RADIUS, ring, StrokeKind::Inside);
            widgets::focus_ring(ui, &response, area, RADIUS);
        }
        if response.on_hover_cursor(CursorIcon::PointingHand).on_hover_text(value.name()).clicked() {
            chosen = Some(*value);
        }
    }
    chosen
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_look_survives_its_file() {
        let look = CaptionLook {
            size: Size::Huge,
            ink: Ink::Yellow,
            backing: Backing::None,
            edge: Edge::Outline,
            spot: Spot::Top,
        };
        let text = serde_json::to_string(&look).unwrap();
        assert_eq!(text, r#"{"size":"huge","ink":"yellow","backing":"none","edge":"outline","spot":"top"}"#);
        assert_eq!(serde_json::from_str::<CaptionLook>(&text).unwrap(), look);
        // Pengaturan dari versi lama belum menyebut semuanya.
        let part: CaptionLook = serde_json::from_str(r#"{"size":"large"}"#).unwrap();
        assert_eq!(part, CaptionLook { size: Size::Large, ..CaptionLook::default() });
    }
}
