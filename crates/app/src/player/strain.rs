//! Menilai apakah komputer ini kuat memutar kualitas yang sekarang.
//!
//! Yang dihitung gambar video yang benar-benar sampai di layar. Kalau terus
//! tertinggal padahal unduhannya cukup, yang tidak kuat komputernya: dekoder
//! videonya, kartu grafisnya, atau prosesornya.

use std::time::{Duration, Instant};

/// Gambarnya dihitung per sekian lama.
const SPAN: Duration = Duration::from_secs(2);
/// Sesudah videonya dibuka, dilompati, atau jendelanya tampil lagi, gambarnya
/// belum teratur selama ini.
const SETTLE: Duration = Duration::from_secs(3);
/// Jeda antarbingkai yang lebih lama dari ini berarti jendelanya tadi tidak
/// digambar, misalnya karena dikecilkan ke bilah tugas.
const GAP: Duration = Duration::from_secs(1);
/// Bagian gambar yang harus sampai di layar. Di bawah batas kedua hitungannya
/// dihitung dua kali, karena sudah jelas tidak kuat.
const ENOUGH: f64 = 0.75;
const HARDLY: f64 = 0.45;
/// Hitungan kurang berturut-turut sebelum komputernya dianggap tidak kuat, jadi
/// program lain yang sibuk sebentar tidak menurunkan kualitasnya.
const MOST_SHORT: u32 = 3;
/// Layar kebanyakan komputer tidak menampilkan lebih dari ini per detik.
const FASTEST: f64 = 60.0;

#[derive(Debug, Default)]
pub struct Strain {
    /// Awal hitungan yang sekarang, dan jumlah gambar yang sudah tampil saat
    /// itu.
    start: Option<(Instant, u64)>,
    last: Option<Instant>,
    /// Hitungan yang kurang berturut-turut.
    short: u32,
}

impl Strain {
    /// Dipanggil tiap bingkai jendela. `shown` jumlah gambar yang sudah tampil,
    /// `fps` gambar per detik videonya, dan `steady` benar selama videonya
    /// berjalan biasa dengan unduhan yang cukup. Hasilnya benar sekali, begitu
    /// jelas komputernya tidak kuat.
    pub fn watch(&mut self, now: Instant, shown: u64, fps: f64, steady: bool) -> bool {
        let gap = self.last.replace(now).is_some_and(|last| now.saturating_duration_since(last) > GAP);
        if !steady || gap || fps <= 0.0 {
            (self.start, self.short) = (None, 0);
            return false;
        }
        let (from, counted) = self.start.get_or_insert((now + SETTLE, shown));
        if now < *from {
            *counted = shown;
            return false;
        }
        let time = now.duration_since(*from);
        if time < SPAN {
            return false;
        }
        let share = shown.saturating_sub(*counted) as f64 / (fps.min(FASTEST) * time.as_secs_f64());
        self.start = Some((now, shown));
        self.short = if share >= ENOUGH { 0 } else { self.short + 1 + u32::from(share < HARDLY) };
        let tired = self.short >= MOST_SHORT;
        if tired {
            (self.start, self.short) = (None, 0);
        }
        tired
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Detik keberapa komputernya dinilai tidak kuat, selama `seconds` detik
    /// dengan `drawn` gambar tampil per detik dari video `fps`.
    fn judged(strain: &mut Strain, start: Instant, seconds: f64, fps: f64, drawn: f64, steady: bool) -> Option<f64> {
        let frames = (seconds * 30.0) as u32;
        (0..frames).map(|frame| f64::from(frame) / 30.0).find(|&at| {
            let now = start + Duration::from_secs_f64(at);
            strain.watch(now, 1000 + (at * drawn) as u64, fps, steady)
        })
    }

    #[test]
    fn a_smooth_video_is_left_alone() {
        let start = Instant::now();
        for (fps, drawn) in [(30.0, 30.0), (60.0, 58.0), (60.0, 47.0), (25.0, 24.0), (120.0, 60.0)] {
            assert_eq!(judged(&mut Strain::default(), start, 60.0, fps, drawn, true), None, "{drawn} dari {fps}");
        }
    }

    #[test]
    fn a_tired_computer_is_noticed_within_seconds() {
        let start = Instant::now();
        let slow = judged(&mut Strain::default(), start, 60.0, 60.0, 38.0, true).unwrap();
        assert!((9.0..9.5).contains(&slow), "{slow}");
        let hopeless = judged(&mut Strain::default(), start, 60.0, 30.0, 4.0, true).unwrap();
        assert!((7.0..7.5).contains(&hopeless), "{hopeless}");
    }

    #[test]
    fn a_short_hiccup_changes_nothing() {
        let start = Instant::now();
        let mut strain = Strain::default();
        let mut shown = 0.0;
        // Lancar, tersendat empat detik karena program lain, lalu lancar lagi.
        let tired = (0..1200).any(|frame| {
            let at = f64::from(frame) / 30.0;
            shown += if (10.0..14.0).contains(&at) { 0.6 } else { 1.0 };
            strain.watch(start + Duration::from_secs_f64(at), shown as u64, 30.0, true)
        });
        assert!(!tired);
    }

    #[test]
    fn waiting_for_the_network_does_not_count() {
        let start = Instant::now();
        let mut strain = Strain::default();
        assert_eq!(judged(&mut strain, start, 30.0, 60.0, 5.0, false), None);
        // Begitu berjalan lagi, hitungannya dimulai dari awal.
        let later = start + Duration::from_secs(30);
        let judged = judged(&mut strain, later, 30.0, 60.0, 5.0, true).unwrap();
        assert!(judged >= 7.0, "{judged}");
    }

    #[test]
    fn a_minimised_window_does_not_count() {
        let start = Instant::now();
        let mut strain = Strain::default();
        assert_eq!(judged(&mut strain, start, 8.0, 30.0, 30.0, true), None);
        // Dua puluh detik di bilah tugas: tidak ada gambar yang tampil.
        let back = start + Duration::from_secs(28);
        assert!(!strain.watch(back, 1240, 30.0, true));
        assert_eq!(judged(&mut strain, back, 10.0, 30.0, 30.0, true), None);
    }
}
