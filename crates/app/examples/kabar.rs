//! Mencoba notifikasi Windows yang sebenarnya, tanpa jendela dan tanpa bunyi:
//! `cargo run -p bftx-video-app --example kabar -- [detik]`.
//!
//! Satu notifikasi muncul di layar. Setiap detik ditulis berapa yang masih
//! disimpan di pusat notifikasi, dan klik yang sampai ke program ini. Pintasan
//! BFTX Video harus sudah ada di menu Start.
//!
//! Selama itu berjalan, `kabar klik` di terminal lain memanggilnya seperti
//! pusat notifikasi saat notifikasinya diklik.

use std::sync::Arc;
use std::thread::sleep;
use std::time::Duration;

use bftx_video_app::clicks;
use bftx_video_app::identity::{APP_ID, CLICK_CLASS};
use bftx_video_app::toast::{Notice, Toasts};
use bftx_video_core::Engine;
use bftx_video_core::model::{Details, Video};
use windows::UI::Notifications::ToastNotificationManager;
use windows::core::{HSTRING, Result};

/// Big Buck Bunny, film terbuka dari Blender.
const FILM: &str = "aqz-KE-bpKQ";

fn main() {
    let wanted = std::env::args().nth(1).unwrap_or_default();
    if wanted == "klik" {
        return println!("Klik: {:?}", clicks::click(&CLICK_CLASS, FILM));
    }
    let seconds = wanted.parse().unwrap_or(20);
    let engine = Arc::new(Engine::new());
    let video = match engine.youtube.details(FILM) {
        Ok(Details { title, channel, .. }) => {
            Video { id: FILM.to_owned(), title, owner: channel.as_owner(), ..Video::default() }
        }
        Err(err) => return println!("Berhenti: {err}"),
    };
    let toasts = Toasts::new(engine, || println!("Diklik."));
    toasts.show(vec![Notice::Video(video)], true);
    for second in 1..=seconds {
        sleep(Duration::from_secs(1));
        let clicks = toasts.clicks().len();
        println!(
            "{second:>3} detik: disimpan {}, klik {clicks}",
            kept().map_or_else(|err| err.message(), |kept| kept.to_string())
        );
    }
    toasts.clear();
    println!("Dibersihkan: disimpan {:?}", kept());
}

fn kept() -> Result<u32> {
    ToastNotificationManager::History()?.GetHistoryWithId(&HSTRING::from(APP_ID))?.Size()
}
