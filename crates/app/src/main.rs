//! BFTX Video, aplikasi desktop.

// Tanpa ini Windows membuka jendela konsol di belakang aplikasi.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::process::ExitCode;

#[cfg(windows)]
fn main() -> ExitCode {
    match bftx_video_app::run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("BFTX Video berhenti: {err}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(not(windows))]
fn main() -> ExitCode {
    eprintln!("BFTX Video hanya berjalan di Windows, karena videonya diputar oleh pemutar bawaan Windows.");
    ExitCode::FAILURE
}
