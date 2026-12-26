//! Yang dilakukan kalau jendelanya tidak bisa dibuka atau tidak bisa digambar
//! lagi.
//!
//! Kartu grafis bisa terputus selagi dipakai, misalnya karena drivernya
//! diperbarui, atau dimulai ulang Windows karena macet. Isi jendelanya ikut
//! hilang, jadi aplikasinya dibuka lagi. Videonya ada di rak Lanjutkan menonton
//! dengan posisi terakhirnya.
//!
//! Kalau variabel lingkungan `BFTX_VIDEO_PESAN` berisi nama berkas, pesannya
//! ditulis ke sana dan tidak ditampilkan. Dipakai pemeriksaan.

use std::ffi::OsString;
use std::io::Write as _;
use std::process::Command;
use std::time::Duration;

use windows::Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MB_OK, MB_SETFOREGROUND, MessageBoxW};
use windows::core::{HSTRING, w};

use crate::window::Error;

/// Penanda di baris perintah untuk aplikasi yang dibuka lagi.
pub const AGAIN: &str = "--buka-lagi";
/// Aplikasi yang dibuka lagi lalu terputus lagi sebelum selama ini tidak dibuka
/// sekali lagi.
const SOON: Duration = Duration::from_secs(60);
/// Berkas pengganti pesannya.
const ENV_FILE: &str = "BFTX_VIDEO_PESAN";

#[derive(Debug, PartialEq, Eq)]
enum Step {
    Reopen,
    Tell(String),
}

/// Membuka lagi aplikasinya, atau memberi tahu kenapa ia berhenti. `ran`
/// lamanya aplikasi ini sudah berjalan.
pub fn after(err: &Error, ran: Duration) {
    let again = std::env::args_os().any(|arg| arg == AGAIN);
    match step(err, again && ran < SOON) {
        Step::Reopen => {
            let opened = std::env::current_exe().and_then(|exe| Command::new(exe).args(arguments()).spawn());
            if let Err(problem) = opened {
                tell(&format!("Kartu grafisnya terputus, dan BFTX Video tidak bisa dibuka lagi: {problem}"));
            }
        }
        Step::Tell(message) => tell(&message),
    }
}

fn step(err: &Error, repeated: bool) -> Step {
    Step::Tell(match err {
        Error::Lost(_) if !repeated => return Step::Reopen,
        Error::Lost(detail) => format!(
            "Kartu grafis komputer ini terputus dua kali berturut-turut, jadi BFTX Video ditutup. Memperbarui driver kartu grafisnya biasanya membantu.\n\nKeterangan dari Windows: {detail}"
        ),
        Error::Graphics(detail) => format!(
            "BFTX Video tidak bisa menggambar jendelanya di komputer ini. Memperbarui driver kartu grafisnya biasanya membantu.\n\nKeterangan dari Windows: {detail}"
        ),
        Error::Window(detail) => {
            format!("Jendela BFTX Video tidak bisa dibuat.\n\nKeterangan dari Windows: {detail}")
        }
    })
}

/// Baris perintah yang sama, dengan penandanya.
fn arguments() -> Vec<OsString> {
    let kept = std::env::args_os().skip(1).filter(|arg| arg != AGAIN);
    kept.chain([OsString::from(AGAIN)]).collect()
}

fn tell(message: &str) {
    if let Some(file) = std::env::var_os(ENV_FILE) {
        if let Ok(mut file) = std::fs::OpenOptions::new().append(true).create(true).open(file) {
            let _ = writeln!(file, "{message}");
        }
        return;
    }
    // Aman: tulisannya hidup sampai pesannya ditutup.
    unsafe {
        MessageBoxW(None, &HSTRING::from(message), w!("BFTX Video"), MB_OK | MB_ICONERROR | MB_SETFOREGROUND);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_lost_card_reopens_the_app_once() {
        let lost = Error::Lost("terputus".to_owned());
        assert_eq!(step(&lost, false), Step::Reopen);
        let Step::Tell(message) = step(&lost, true) else { panic!("dibuka terus") };
        assert!(message.contains("dua kali") && message.ends_with("terputus"), "{message}");
    }

    #[test]
    fn a_window_that_cannot_open_says_why() {
        for err in [Error::Graphics("sebabnya".to_owned()), Error::Window("sebabnya".to_owned())] {
            let Step::Tell(message) = step(&err, false) else { panic!("dibuka terus") };
            assert!(message.contains("BFTX Video") && message.ends_with("sebabnya"), "{message}");
        }
    }
}
