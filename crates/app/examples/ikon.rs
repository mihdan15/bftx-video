//! Membuat berkas ikon Windows `assets/bftx-video.ico` dari ikon yang digambar
//! di `theme`. Berkas itu ditanam ke `bftx-video.exe` saat build, jadi Explorer
//! dan pintasan menampilkan ikon BFTX Video. Jalankan lagi kalau gambar ikonnya
//! berubah:
//!
//! ```text
//! cargo run -p bftx-video-app --example ikon
//! ```
//!
//! Dengan nama berkas PNG dan sisinya, yang dibuat satu gambar, misalnya untuk
//! situs di `web/`. Angka ketiga adalah jarak ikonnya dari tepi gambar, dipakai
//! di sudut penginstal:
//!
//! ```text
//! cargo run -p bftx-video-app --example ikon -- web/ikon-32.png 32
//! cargo run -p bftx-video-app --example ikon -- windows/ikon.png 160 20
//! ```
//!
//! Kalau ukurannya ditulis lebar kali tinggi, ikonnya mengisi lebar bidang
//! dengan warna yang sama, untuk halaman terakhir penginstal di `windows/`:
//!
//! ```text
//! cargo run -p bftx-video-app --example ikon -- windows/samping.png 403x772
//! ```

use std::io::Cursor;
use std::path::PathBuf;
use std::process::ExitCode;

use bftx_video_app::theme;

/// Ukuran yang dipakai Windows di Explorer, bilah tugas, dan baki, pada skala
/// layar 100 sampai 200 persen.
const SIZES: [usize; 9] = [16, 20, 24, 32, 40, 48, 64, 128, 256];

/// Ikon di tengah bidang selebar `wide` dan setinggi `high`, dengan warna
/// latar ikonnya, jadi yang terlihat hanya gambar di dalamnya.
fn panel(wide: u32, high: u32) -> Option<image::RgbaImage> {
    let pink = theme::PINK;
    let mut panel = image::RgbaImage::from_pixel(wide, high, image::Rgba([pink.r(), pink.g(), pink.b(), 255]));
    let icon = theme::icon_sized(wide as usize);
    let icon = image::RgbaImage::from_raw(icon.width, icon.height, icon.rgba)?;
    image::imageops::overlay(&mut panel, &icon, 0, (i64::from(high) - i64::from(icon.height())) / 2);
    Some(panel)
}

/// Lebar dan tinggi dari tulisan seperti `403x772`.
fn area(text: &str) -> Option<(u32, u32)> {
    let (wide, high) = text.split_once('x')?;
    Some((wide.parse().ok()?, high.parse().ok()?))
}

fn main() -> ExitCode {
    let target = std::env::args_os()
        .nth(1)
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets").join("bftx-video.ico"));

    let single = target.extension().is_some_and(|kind| kind == "png");
    if let Some((wide, high)) = std::env::args().nth(2).as_deref().and_then(area) {
        return match panel(wide, high).map(|panel| panel.save(&target)) {
            Some(Ok(())) => ExitCode::SUCCESS,
            other => {
                eprintln!("{}: {other:?}", target.display());
                ExitCode::FAILURE
            }
        };
    }
    let sizes = if single {
        std::env::args().nth(2).and_then(|side| side.parse().ok()).map_or(vec![32], |side| vec![side])
    } else {
        SIZES.to_vec()
    };

    let margin = std::env::args().nth(3).and_then(|margin| margin.parse().ok()).unwrap_or(0);

    let mut pictures = Vec::new();
    for side in sizes {
        let icon = theme::icon_sized(side - 2 * margin);
        let Some(icon) = image::RgbaImage::from_raw(icon.width, icon.height, icon.rgba) else {
            eprintln!("Ukuran ikon {side} tidak cocok dengan isinya.");
            return ExitCode::FAILURE;
        };
        let mut image = image::RgbaImage::new(side as u32, side as u32);
        image::imageops::replace(&mut image, &icon, margin as i64, margin as i64);
        let mut png = Vec::new();
        if let Err(err) = image.write_to(&mut Cursor::new(&mut png), image::ImageFormat::Png) {
            eprintln!("Ikon {side} tidak bisa dijadikan PNG: {err}");
            return ExitCode::FAILURE;
        }
        pictures.push((side, png));
    }

    if single {
        let png = pictures.pop().map(|(_, png)| png).unwrap_or_default();
        if let Err(err) = std::fs::write(&target, &png) {
            eprintln!("{}: {err}", target.display());
            return ExitCode::FAILURE;
        }
        println!("{} ({} byte)", target.display(), png.len());
        return ExitCode::SUCCESS;
    }

    // Berkas ICO: kepala, satu baris daftar per ukuran, lalu isi tiap gambar
    // dalam bentuk PNG.
    let mut ico = Vec::new();
    ico.extend(0u16.to_le_bytes());
    ico.extend(1u16.to_le_bytes());
    ico.extend((pictures.len() as u16).to_le_bytes());
    let mut offset = 6 + 16 * pictures.len();
    for (side, png) in &pictures {
        // Lebar dan tinggi 256 ditulis sebagai 0.
        let edge = if *side >= 256 { 0 } else { *side as u8 };
        ico.extend([edge, edge, 0, 0]);
        ico.extend(1u16.to_le_bytes());
        ico.extend(32u16.to_le_bytes());
        ico.extend((png.len() as u32).to_le_bytes());
        ico.extend((offset as u32).to_le_bytes());
        offset += png.len();
    }
    for (_, png) in &pictures {
        ico.extend(png);
    }

    if let Err(err) = std::fs::write(&target, &ico) {
        eprintln!("{}: {err}", target.display());
        return ExitCode::FAILURE;
    }
    println!("{} ({} ukuran, {} KB)", target.display(), SIZES.len(), ico.len() / 1024);
    ExitCode::SUCCESS
}
