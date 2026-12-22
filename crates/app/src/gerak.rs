//! Animasi kecil: halaman yang memudar masuk, sorotan yang bergeser, ikon yang
//! membesar sesaat, dan gambar video yang berpindah antara halaman tonton dan
//! video kecil.
//!
//! Semuanya paling lama sepertiga detik, supaya terasa halus tanpa membuat
//! pengguna menunggu. Setelah selesai tidak ada yang meminta bingkai baru.
//! Kalau animasi dimatikan di pengaturan Windows (Aksesibilitas, Efek visual,
//! Efek animasi), semuanya langsung selesai.

use std::f32::consts::PI;
use std::hash::Hash;
use std::sync::OnceLock;

use eframe::egui::{Context, Id};

/// Lama halaman atau isi yang baru datang memudar masuk.
pub const PAGE: f64 = 0.2;
/// Lama gambar video berpindah tempat.
pub const FLIGHT: f64 = 0.3;
/// Lama video kecil meluncur ke tempatnya setelah dilepas.
pub const GLIDE: f64 = 0.22;
/// Lama sorotan dan sakelar bergeser.
pub const SHIFT: f32 = 0.16;
/// Lama latar memudar saat sesuatu mulai atau selesai ditunjuk.
pub const HOVER: f32 = 0.12;
/// Lama ikon membesar lalu kembali.
pub const POP: f64 = 0.3;

/// Kurva perlambatan: cepat di awal, pelan di akhir.
pub fn ease_out(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    1.0 - (1.0 - t).powi(3)
}

/// Kurva yang pelan di awal dan di akhir, untuk benda yang berpindah jauh.
pub fn ease_in_out(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Waktu egui pada bingkai ini.
pub fn now(ctx: &Context) -> f64 {
    ctx.input(|input| input.time)
}

/// Kemajuan animasi yang mulai pada waktu egui `since` dan berlangsung
/// `length` detik, dari 0 sampai 1 tanpa kurva. Selama belum selesai,
/// bingkai berikutnya diminta.
pub fn linear(ctx: &Context, since: f64, length: f64) -> f32 {
    if !enabled() || length <= 0.0 {
        return 1.0;
    }
    let t = ((now(ctx) - since) / length).clamp(0.0, 1.0) as f32;
    if t < 1.0 {
        ctx.request_repaint();
    }
    t
}

/// Seperti [`linear`], dengan kurva perlambatan.
pub fn progress(ctx: &Context, since: f64, length: f64) -> f32 {
    ease_out(linear(ctx, since, length))
}

/// Nilai yang bergerak ke 1 selama `on` benar dan ke 0 selama tidak, dalam
/// `seconds` detik. Yang pertama kali digambar langsung di tujuannya.
pub fn toward(ctx: &Context, id: Id, on: bool, seconds: f32) -> f32 {
    ctx.animate_bool_with_time(id, on, if enabled() { seconds } else { 0.0 })
}

/// Seberapa jauh isi di `id` sudah memudar masuk, 0 sampai 1. Mulai lagi dari 0
/// tiap kali `key` berganti. Isi yang pertama kali digambar langsung penuh,
/// karena halamannya sendiri sudah memudar masuk.
pub fn arrival(ctx: &Context, id: Id, key: impl Hash) -> f32 {
    let key = eframe::egui::util::hash(key);
    let now = now(ctx);
    let since = ctx.data_mut(|data| {
        let entry = data.get_temp_mut_or(id, (key, f64::NEG_INFINITY));
        if entry.0 != key {
            *entry = (key, now);
        }
        entry.1
    });
    progress(ctx, since, PAGE)
}

/// Besar ikon yang membesar sesaat waktu `on` baru saja menyala, lalu kembali
/// ke 1.
pub fn pop(ctx: &Context, id: Id, on: bool) -> f32 {
    let now = now(ctx);
    let since = ctx.data_mut(|data| {
        let entry = data.get_temp_mut_or(id, (on, f64::NEG_INFINITY));
        if entry.0 != on {
            *entry = (on, if on { now } else { f64::NEG_INFINITY });
        }
        entry.1
    });
    1.0 + 0.32 * (PI * linear(ctx, since, POP)).sin()
}

/// Animasi menyala, kecuali dimatikan di pengaturan Windows.
pub fn enabled() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(system_allows)
}

#[cfg(windows)]
fn system_allows() -> bool {
    use windows::Win32::UI::WindowsAndMessaging::{
        SPI_GETCLIENTAREAANIMATION, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SystemParametersInfoW,
    };
    use windows::core::BOOL;
    let mut on = BOOL(1);
    // Kalau Windows tidak menjawab, animasi dianggap menyala seperti bawaannya.
    let asked = unsafe {
        SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION,
            0,
            Some((&mut on as *mut BOOL).cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
    };
    asked.is_err() || on.as_bool()
}

#[cfg(not(windows))]
fn system_allows() -> bool {
    true
}

#[cfg(test)]
mod tests {
    use eframe::egui::RawInput;

    use super::*;

    /// Menjalankan satu bingkai pada detik `time` dan mengembalikan hasil
    /// `draw`.
    fn frame<T>(ctx: &Context, time: f64, mut draw: impl FnMut(&Context) -> T) -> T {
        let mut out = None;
        let input = RawInput { time: Some(time), ..RawInput::default() };
        let mut output = ctx.run_ui(input, |ui| out = Some(draw(ui.ctx())));
        output.textures_delta.clear();
        out.expect("bingkainya digambar")
    }

    #[test]
    fn curves_start_at_zero_and_end_at_one() {
        for curve in [ease_out, ease_in_out] {
            assert_eq!([curve(-1.0), curve(0.0), curve(1.0), curve(2.0)], [0.0, 0.0, 1.0, 1.0]);
        }
        assert!(ease_out(0.5) > 0.8, "separuh waktu sudah lebih dari 80 persen jalan");
        assert!(ease_in_out(0.1) < 0.05, "mulainya pelan");
        assert_eq!(ease_in_out(0.5), 0.5);
    }

    #[test]
    fn contents_arrive_again_only_when_they_change() {
        let (ctx, id) = (Context::default(), Id::unique("isi"));
        assert_eq!(frame(&ctx, 1.0, |ctx| arrival(ctx, id, "dimuat")), 1.0, "yang pertama langsung penuh");
        assert_eq!(frame(&ctx, 1.1, |ctx| arrival(ctx, id, "dimuat")), 1.0);
        assert_eq!(frame(&ctx, 1.2, |ctx| arrival(ctx, id, "datang")), 0.0);
        let half = frame(&ctx, 1.3, |ctx| arrival(ctx, id, "datang"));
        assert!(half > 0.5 && half < 1.0, "{half}");
        assert_eq!(frame(&ctx, 1.5, |ctx| arrival(ctx, id, "datang")), 1.0);
    }

    #[test]
    fn icons_swell_when_they_turn_on_and_never_when_they_turn_off() {
        let (ctx, id) = (Context::default(), Id::unique("hati"));
        let size = |time: f64, on: bool| frame(&ctx, time, |ctx| pop(ctx, id, on));
        assert!((size(1.0, true) - 1.0).abs() < 1e-5, "sudah menyala sejak awal");
        assert!((size(1.1, false) - 1.0).abs() < 1e-5);
        assert!((size(2.0, true) - 1.0).abs() < 1e-5);
        assert!(size(2.0 + POP / 2.0, true) > 1.3);
        assert!((size(2.0 + POP, true) - 1.0).abs() < 1e-5);
    }
}
