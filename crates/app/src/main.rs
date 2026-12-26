//! BFTX Video, aplikasi desktop.

// Tanpa ini Windows membuka jendela konsol di belakang aplikasi.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::process::ExitCode;
use std::time::Instant;

#[cfg(windows)]
fn main() -> ExitCode {
    // Program yang sama juga menjalankan jendela masuk Google, sebagai proses
    // anak aplikasi.
    if let Some(code) = bftx_video_app::login::run_if_asked() {
        return code;
    }
    let started = Instant::now();
    match bftx_video_app::run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("BFTX Video berhenti: {err}");
            bftx_video_app::rescue::after(&err, started.elapsed());
            ExitCode::FAILURE
        }
    }
}

#[cfg(not(windows))]
fn main() -> ExitCode {
    eprintln!("BFTX Video hanya berjalan di Windows, karena videonya diputar oleh pemutar bawaan Windows.");
    ExitCode::FAILURE
}
