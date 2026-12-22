//! Permintaan kecil ke Windows: membuka alamat di peramban, dan menahan layar
//! supaya tidak mati selama video diputar.

use windows::Win32::System::Power::{ES_CONTINUOUS, ES_DISPLAY_REQUIRED, ES_SYSTEM_REQUIRED, SetThreadExecutionState};
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
use windows::core::{HSTRING, w};

/// Membuka alamat situs di peramban bawaan. Selain alamat situs diabaikan,
/// karena Windows juga menjalankan program lewat jalan yang sama.
pub fn open_address(address: &str) {
    if !is_web_address(address) {
        return;
    }
    // Aman: semua tulisannya masih hidup sampai panggilan ini selesai.
    unsafe {
        ShellExecuteW(None, w!("open"), &HSTRING::from(address), None, None, SW_SHOWNORMAL);
    }
}

fn is_web_address(address: &str) -> bool {
    let host = address.strip_prefix("https://").or_else(|| address.strip_prefix("http://"));
    host.is_some_and(|host| host.starts_with(|first: char| first.is_alphanumeric()))
        && !address.contains(|letter: char| letter.is_whitespace() || letter.is_control() || letter == '"')
}

/// Menahan layar dan komputer supaya tidak mati selagi `on`. Berlaku untuk
/// utas yang memanggilnya, jadi selalu dipanggil dari utas jendela.
pub fn keep_screen_on(on: bool) {
    let state = if on { ES_CONTINUOUS | ES_DISPLAY_REQUIRED | ES_SYSTEM_REQUIRED } else { ES_CONTINUOUS };
    // Aman: hanya mengubah penanda milik utas ini.
    unsafe {
        SetThreadExecutionState(state);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_web_addresses_are_opened() {
        assert!(is_web_address("https://www.youtube.com/watch?v=aqz-KE-bpKQ"));
        assert!(is_web_address("http://contoh.id"));
        for refused in [
            "file:///C:/Windows/notepad.exe",
            "C:\\Windows\\notepad.exe",
            "https://",
            "https:// a",
            "javascript:x",
            "https://a.id\" b",
        ] {
            assert!(!is_web_address(refused), "{refused}");
        }
    }
}
