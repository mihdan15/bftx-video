//! Ikon BFTX Video: layar tancap yang ditonton ramai-ramai.
//!
//! Gambarnya disimpan sebagai jalur, jadi selalu digambar pas untuk ukuran
//! piksel yang diminta. Jalur yang sama dipakai `web/ikon.svg` dan ikon
//! Android, dan uji di bawah memeriksa supaya ketiganya tidak berbeda. Berkas
//! gambar yang dibuat dari sini (ikon exe, ikon PNG situs, dan gambar di
//! jendela installer) ditulis ulang dengan contoh `ikon`.

use egui::{Color32, IconData};
use vello_cpu::color::{AlphaColor, Srgb};
use vello_cpu::kurbo::{Affine, BezPath, Circle, Rect, RoundedRect, Shape};
use vello_cpu::peniko::ImageAlphaType;
use vello_cpu::{Pixmap, RenderContext, RenderSettings, Resources};

use crate::theme::PINK;

const INK: Color32 = Color32::from_rgb(0x0D, 0x10, 0x27);
const CREAM: Color32 = Color32::from_rgb(0xFF, 0xF3, 0xE6);
const ORANGE: Color32 = Color32::from_rgb(0xFF, 0xB0, 0x20);

/// Sisi petak ikon dan jari-jari sudutnya dalam satuan jalur.
const TILE: f64 = 256.0;
const CORNER: f64 = 58.0;
/// Pink yang disisakan di tepi petaknya. Tanpa ini, penonton dan tiangnya
/// menyatu dengan latar yang gelap, dan petaknya tampak terpotong.
const RIM: f64 = 7.0;

/// Ikon sampai sebesar ini memakai gambar sederhana dari [`simple`].
const SIMPLE_UP_TO: usize = 40;

type Part = (&'static str, Color32);

/// Tali yang mengikat layarnya, layarnya, dan tanda putarnya.
const SCREEN: [Part; 3] = [
    (
        "M39.76 46.17A2.5 2.5 0 0 1 42.24 41.83L63.24 53.83A2.5 2.5 0 0 1 60.76 58.17Z\
         M213.76 41.83A2.5 2.5 0 0 1 216.24 46.17L195.24 58.17A2.5 2.5 0 0 1 192.76 53.83Z\
         M39.12 160.24A2.5 2.5 0 0 1 36.88 155.76L56.88 145.76A2.5 2.5 0 0 1 59.12 150.24Z\
         M219.12 155.76A2.5 2.5 0 0 1 216.88 160.24L196.88 150.24A2.5 2.5 0 0 1 199.12 145.76Z",
        ORANGE,
    ),
    ("M56 48C104 56 152 56 200 48L203 154C152 146 104 146 53 154Z", CREAM),
    ("M153.5 96.67A5 5 0 0 1 153.5 105.33L113 128.71A5 5 0 0 1 105.5 124.38L105.5 77.62A5 5 0 0 1 113 73.29Z", PINK),
];

/// Dua tiang di belakang layarnya, dan tiga penonton di depannya. Dasarnya jauh
/// di bawah petak, jadi selalu terpotong tepi petaknya.
const POLES: Part = (
    "M36.5 21.82A5.5 5.5 0 0 1 47.5 22.18L36.9 340.18A5.5 5.5 0 0 1 25.9 339.82Z\
     M208.5 22.18A5.5 5.5 0 0 1 219.5 21.82L230.1 339.82A5.5 5.5 0 0 1 219.1 340.18Z",
    INK,
);
const CROWD: Part = (
    "M47 206A19 19 0 0 1 85 206A19 19 0 0 1 47 206ZM29.9 340V262C29.9 226.9 102.1 226.9 102.1 262V340Z\
     M171 206A19 19 0 0 1 209 206A19 19 0 0 1 171 206ZM153.9 340V262C153.9 226.9 226.1 226.9 226.1 262V340Z\
     M105 196A23 23 0 0 1 151 196A23 23 0 0 1 105 196ZM84.3 340V262C84.3 221.3 171.7 221.3 171.7 262V340Z",
    INK,
);

/// Tiang yang lebih panjang dan penonton yang lebih ke bawah untuk [`tall`].
const TALL_POLES: Part = (
    "M36.5 21.82A5.5 5.5 0 0 1 47.5 22.18L26.9 640.18A5.5 5.5 0 0 1 15.9 639.82Z\
     M208.5 22.18A5.5 5.5 0 0 1 219.5 21.82L240.1 639.82A5.5 5.5 0 0 1 229.1 640.18Z",
    INK,
);
const TALL_CROWD: Part = (
    "M44 330A22 22 0 0 1 88 330A22 22 0 0 1 44 330ZM24.2 460V386C24.2 354.2 107.8 354.2 107.8 386V460Z\
     M168 330A22 22 0 0 1 212 330A22 22 0 0 1 168 330ZM148.2 460V386C148.2 354.2 231.8 354.2 231.8 386V460Z\
     M101 318A27 27 0 0 1 155 318A27 27 0 0 1 101 318ZM76.7 460V386C76.7 347.7 179.3 347.7 179.3 386V460Z",
    INK,
);

/// Yang terlihat di [`tall`] dalam satuan jalur: tepi kiri, tepi kanan, dan dasarnya.
const TALL: [f64; 3] = [10.0, 246.0, 382.0];

/// Ikon selebar `side` piksel. Petaknya bersudut bulat, dan di luarnya bening.
pub fn icon(side: usize) -> IconData {
    // Tepi petaknya jatuh di batas piksel. Ikon terkecil tanpa tepi bening,
    // supaya gambarnya sebesar mungkin.
    let margin = if side <= 20 { 0.0 } else { (side as f64 / 26.0).round() };
    draw(side, margin, CORNER)
}

/// Ikon selebar `side` piksel yang pinknya penuh sampai tepi, untuk sistem yang
/// membulatkan sudutnya sendiri.
pub fn full_icon(side: usize) -> IconData {
    draw(side, 0.0, 0.0)
}

/// Gambar tegak seukuran `width` kali `height` piksel untuk sisi kiri jendela
/// installer, dengan pink penuh sampai tepi.
pub fn tall(width: usize, height: usize) -> IconData {
    let [left, right, bottom] = TALL;
    let scale = width as f64 / (right - left);
    let fit = Affine::translate((-left * scale, height as f64 - bottom * scale)) * Affine::scale(scale);
    let parts = [&TALL_POLES].into_iter().chain(&SCREEN).chain([&TALL_CROWD]);
    let whole = Rect::new(0.0, 0.0, width as f64, height as f64).to_rounded_rect(0.0);
    compose([width, height], [whole, whole], fit, parts.map(shape).collect())
}

/// Ikon dengan petak berjarak `margin` piksel dari tepi gambar. Sudut petaknya
/// `corner` satuan jalur.
fn draw(side: usize, margin: f64, corner: f64) -> IconData {
    let inner = side as f64 - 2.0 * margin;
    let scale = inner / TILE;
    let tile = |inset: f64, corner: f64| {
        let (low, high) = (margin + inset, side as f64 - margin - inset);
        Rect::new(low, low, high, high).to_rounded_rect(corner * scale - inset)
    };
    let shift = Affine::translate((margin, margin));
    // Isinya selalu di petak yang bulat, juga kalau pinknya sampai tepi.
    if side <= SIMPLE_UP_TO {
        compose([side, side], [tile(0.0, corner), tile(1.0, CORNER)], shift, simple(inner))
    } else {
        let parts = [&POLES].into_iter().chain(&SCREEN).chain([&CROWD]).map(shape).collect();
        compose([side, side], [tile(0.0, corner), tile(RIM * scale, CORNER)], shift * Affine::scale(scale), parts)
    }
}

fn shape((path, color): &Part) -> (BezPath, Color32) {
    (BezPath::from_svg(path).expect("jalur ikon bisa dibaca"), *color)
}

/// Gambar yang sama untuk petak selebar `side` piksel yang kecil. Tiang, tali,
/// layar, dan tanda putarnya jatuh di batas piksel, karena bentuk aslinya di
/// ukuran ini kabur. `web/ikon.svg` punya bentuk 16 pikselnya untuk tab
/// peramban.
fn simple(side: f64) -> Vec<(BezPath, Color32)> {
    // Disusun di petak 16 kali 16.
    let unit = side / 16.0;
    let line = |at: f64| (at * unit).round();
    let rect = |left: f64, top: f64, right: f64, bottom: f64| Rect::new(left, top, right, bottom).to_path(0.05);
    // Bagian yang sama di kiri dan di kanan.
    let pair = |left: f64, top: f64, right: f64, bottom: f64, color: Color32| {
        [(rect(left, top, right, bottom), color), (rect(side - right, top, side - left, bottom), color)]
    };

    let pole = line(1.3);
    let inside = pole + line(0.85).max(1.0);
    // Celah antara tiang dan layarnya baru muat mulai sebesar ini. Di bawahnya,
    // talinya tinggal satu piksel di tiangnya.
    let hung = inside + if side >= 22.0 { 1.0 } else { 0.0 };
    let (top, bottom) = (line(2.0), line(9.0));
    let mut parts = Vec::from(pair(pole, line(1.0), inside, side, INK));
    parts.push((rect(hung, top, side - hung, bottom), CREAM));
    parts.extend(pair(pole, top, hung, top + 1.0, ORANGE));
    parts.extend(pair(pole, bottom - 1.0, hung, bottom, ORANGE));

    // Tinggi tanda putarnya sama genap atau ganjilnya dengan layarnya, supaya
    // ujungnya tepat di tengah.
    let (screen, middle) = (bottom - top, f64::midpoint(top, bottom));
    let mut high = (screen * 0.66).round();
    if (screen - high) % 2.0 != 0.0 {
        high += if high < 6.0 { 1.0 } else { -1.0 };
    }
    let wide = high * 0.88;
    let left = (side / 2.0 - wide * 0.42).round();
    let mut play = BezPath::new();
    play.move_to((left, middle - high / 2.0));
    play.line_to((left, middle + high / 2.0));
    play.line_to((left + wide, middle));
    play.close_path();
    parts.push((play, PINK));

    for (x, y, radius) in [(4.0, 12.4, 1.35), (12.0, 12.4, 1.35), (8.0, 11.8, 1.7)] {
        let (x, y, radius) = (x * unit, y * unit, radius * unit);
        parts.push((Circle::new((x, y), radius).to_path(0.05), INK));
        let (shoulder, rise, base) = (radius * 1.9, y + radius * 1.1, side + radius * 0.32);
        let mut body = BezPath::new();
        body.move_to((x - shoulder, base));
        body.curve_to((x - shoulder, rise), (x + shoulder, rise), (x + shoulder, base));
        body.close_path();
        parts.push((body, INK));
    }
    parts
}

/// Petak pink `tile` dengan bagian-bagian gambarnya di dalam `inside`, di
/// gambar seukuran `size` piksel. `fit` mengubah satuan jalurnya menjadi
/// piksel.
fn compose(
    size: [usize; 2],
    [tile, inside]: [RoundedRect; 2],
    fit: Affine,
    parts: Vec<(BezPath, Color32)>,
) -> IconData {
    let [width, height] = size.map(|side| u16::try_from(side).expect("sisi gambar muat di 16 bit"));
    // Di utas ini saja. Gambarnya sekecil ini tidak perlu dibagi.
    let mut context = RenderContext::new_with(width, height, RenderSettings { num_threads: 0, ..Default::default() });
    paint(&mut context, &tile.to_path(0.05), PINK);
    // Isinya digambar penuh dulu, baru dipotong sekali. Kalau tiap bagian
    // dipotong sendiri, tepinya menebal.
    context.push_clip_layer(&inside.to_path(0.05));
    context.set_transform(fit);
    for (path, color) in &parts {
        paint(&mut context, path, *color);
    }
    context.pop_layer();
    context.flush();

    let mut pixels = Pixmap::new(width, height);
    context.render(&mut pixels, &mut Resources::new());
    let mut rgba = pixels.take_rgba8(ImageAlphaType::Alpha);
    // Piksel yang bening pun pink. Kalau ikonnya dikecilkan lagi tanpa
    // memperhitungkan beningnya, warna hitam di sana menggelapkan sudutnya.
    for pixel in rgba.as_chunks_mut::<4>().0.iter_mut().filter(|pixel| pixel[3] == 0) {
        *pixel = [PINK.r(), PINK.g(), PINK.b(), 0];
    }
    IconData { rgba, width: width.into(), height: height.into() }
}

fn paint(context: &mut RenderContext, path: &BezPath, color: Color32) {
    context.set_paint(AlphaColor::<Srgb>::from_rgba8(color.r(), color.g(), color.b(), color.a()));
    context.fill_path(path);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pixel(icon: &IconData, x: usize, y: usize) -> Color32 {
        let at = (y * icon.width as usize + x) * 4;
        let [r, g, b, a] = icon.rgba[at..at + 4].try_into().expect("empat angka");
        Color32::from_rgba_unmultiplied(r, g, b, a)
    }

    #[test]
    fn the_crowd_watches_a_screen_on_a_pink_tile() {
        let icon = icon(278);
        assert_eq!((icon.width, icon.height), (278, 278));
        assert_eq!(icon.rgba.len(), 278 * 278 * 4);
        assert_eq!(pixel(&icon, 0, 0), Color32::TRANSPARENT, "sudutnya tembus pandang");
        // Di ukuran ini satu satuan jalur sama dengan satu piksel, dan petaknya
        // mulai 11 piksel dari tepi.
        let at = |x: usize, y: usize| pixel(&icon, x + 11, y + 11);
        assert_eq!(at(128, 24), PINK, "di atas layarnya");
        assert_eq!(at(12, 128), PINK, "di luar tiangnya");
        assert_eq!(at(39, 100), INK, "tiang kiri");
        assert_eq!(at(217, 100), INK, "tiang kanan");
        assert_eq!(at(51, 50), ORANGE, "talinya");
        assert_eq!(at(70, 100), CREAM, "layarnya");
        assert_eq!(at(124, 101), PINK, "tanda putar di tengah layar");
        assert_eq!(at(128, 196), INK, "penonton di tengah");
        assert_eq!(at(98, 206), PINK, "celah di antara kepalanya");
        assert_eq!(at(128, 245), INK, "bahunya terpotong tepi bawah");
        assert_eq!(at(128, 252), PINK, "petaknya tetap utuh di latar gelap");
    }

    #[test]
    fn small_sizes_are_drawn_for_their_pixels() {
        for side in [16, 20, 24, 30, 32, 36, 40] {
            let icon = icon(side);
            assert_eq!(icon.rgba.len(), side * side * 4);
            // Ikonnya simetris, kecuali tanda putarnya.
            for (x, y) in (0..side / 2).flat_map(|x| (0..side).map(move |y| (x, y))) {
                let (left, right) = (pixel(&icon, x, y), pixel(&icon, side - 1 - x, y));
                let near = |a: u8, b: u8| a.abs_diff(b) <= 3;
                let same = near(left.r(), right.r()) && near(left.g(), right.g()) && near(left.b(), right.b());
                assert!(same || x > side / 4, "ikon {side} tidak simetris di {x}, {y}");
            }
            // Tepi kiri layarnya tajam: dari tali atau tiangnya langsung krem.
            let row: Vec<Color32> = (0..side).map(|x| pixel(&icon, x, side / 4)).collect();
            let start = row.iter().position(|color| *color == CREAM).expect("ada layarnya");
            assert!([INK, PINK].contains(&row[start - 1]), "tepi layar ikon {side} kabur: {:?}", row[start - 1]);
            assert!(row.contains(&INK), "tiang ikon {side} pudar");
            // Tepi bawah petaknya pink dari ujung ke ujung.
            let edge = (0..side).rposition(|y| pixel(&icon, side / 2, y).a() == 255).expect("ada petaknya");
            assert!((side / 3..side * 2 / 3).all(|x| pixel(&icon, x, edge) == PINK), "tepi bawah ikon {side} tertutup");
        }
    }

    #[test]
    fn the_edges_of_the_tile_are_never_half_transparent() {
        for side in [16, 20, 24, 30, 32, 36, 40, 48, 60, 64, 70, 96] {
            let icon = icon(side);
            for along in 0..side {
                for found in [pixel(&icon, along, side / 2), pixel(&icon, side / 2, along)] {
                    assert!(matches!(found.a(), 0 | 255), "tepi ikon {side} setengah bening");
                }
            }
        }
        // Yang penuh tidak punya bagian bening sama sekali.
        assert!(full_icon(180).rgba.as_chunks::<4>().0.iter().all(|pixel| pixel[3] == 255));
    }

    #[test]
    fn the_tall_picture_is_full_of_pink() {
        // Dua piksel per satuan jalur, dengan dasar di 382.
        let icon = tall(472, 904);
        assert_eq!((icon.width, icon.height), (472, 904));
        assert!(icon.rgba.as_chunks::<4>().0.iter().all(|pixel| pixel[3] == 255));
        let at = |x: usize, y: usize| pixel(&icon, (x - 10) * 2, 904 - (382 - y) * 2);
        for (x, y) in [(0, 0), (471, 0), (0, 903), (471, 903)] {
            assert_eq!(pixel(&icon, x, y), PINK, "pojok {x}, {y}");
        }
        assert_eq!(at(70, 100), CREAM, "layarnya");
        assert_eq!(at(128, 240), PINK, "di antara layar dan penontonnya");
        assert_eq!(at(128, 318), INK, "penonton di tengah");
        assert_eq!(at(128, 380), INK, "bahunya sampai tepi bawah");
    }

    /// Situs dan Android memakai jalur yang sama dengan aplikasi ini.
    #[test]
    fn the_site_and_android_use_the_same_picture() {
        let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../../");
        let read = |path: &str| std::fs::read_to_string(format!("{root}{path}")).expect("berkas ikonnya ada");
        let android = |name: &str| format!("android/app/src/main/res/drawable/{name}.xml");
        for file in ["web/ikon.svg".to_owned(), android("ic_launcher_foreground"), android("logo")] {
            let text = read(&file);
            for (path, _) in [&POLES].into_iter().chain(&SCREEN).chain([&CROWD]) {
                assert!(text.contains(path), "{file} belum memakai {path}");
            }
        }
    }
}
