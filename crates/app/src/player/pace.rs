//! Memilih kualitas dari kecepatan unduh yang terukur dan pilihan pengguna.
//!
//! Pemilih bawaan Windows tidak dipakai, karena ia ikut menghitung waktu saat
//! unduhan sengaja ditahan (lihat `source::Queue`) dan menyangka internetnya
//! melambat.

use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};

use bftx_video_core::hls::Variant;

/// Kualitas pertama selama kecepatan internet belum diketahui.
const FIRST: u32 = 720;
/// Kecepatan unduh harus sekian kali bandwidth varian yang dipilih.
const HEADROOM: f64 = 1.6;
/// Kualitas dinaikkan hanya kalau sekian detik sudah terunduh di depan.
const RAISE_AHEAD: f64 = 6.0;
/// Kualitas diturunkan hanya kalau sisa unduhan di depan kurang dari ini.
const LOWER_AHEAD: f64 = 15.0;

pub struct Pace {
    /// Rata-rata kecepatan unduh dalam bit per detik, 0 kalau belum tahu.
    speed: AtomicU64,
    /// Kualitas pilihan pengguna, 0 berarti otomatis.
    wanted: AtomicU32,
    /// Tinggi gambar di layar dalam piksel, 0 kalau belum tahu.
    height: AtomicU32,
}

impl Pace {
    /// `speed` adalah kecepatan yang terukur di pemakaian sebelumnya, atau 0.
    pub fn new(speed: u64) -> Pace {
        Pace { speed: AtomicU64::new(speed), wanted: AtomicU32::new(0), height: AtomicU32::new(0) }
    }

    pub fn speed(&self) -> u64 {
        self.speed.load(Ordering::Relaxed)
    }

    /// Mencatat satu unduhan `bytes` yang memakan `seconds`.
    pub fn measure(&self, bytes: u64, seconds: f64) {
        if bytes < 50_000 {
            return; // Terlalu kecil untuk mengukur apa-apa.
        }
        let now = bytes as f64 * 8.0 / seconds.max(0.005);
        let old = self.speed();
        let new = if old == 0 { now } else { old as f64 * 0.7 + now * 0.3 };
        self.speed.store(new as u64, Ordering::Relaxed);
    }

    pub fn wanted(&self) -> Option<u32> {
        Some(self.wanted.load(Ordering::Relaxed)).filter(|quality| *quality > 0)
    }

    pub fn set_wanted(&self, quality: Option<u32>) {
        self.wanted.store(quality.unwrap_or(0), Ordering::Relaxed);
    }

    /// Mencatat tinggi gambar di layar. Mengembalikan `true` kalau berubah.
    pub fn set_height(&self, height: u32) -> bool {
        self.height.swap(height, Ordering::Relaxed) != height
    }

    /// Varian yang harus diunduh berikutnya. `current` adalah bandwidth varian
    /// yang sedang diunduh, dan `ahead` jumlah detik yang sudah terunduh di
    /// depan posisi putar.
    pub fn choose<'a>(&self, variants: &'a [Variant], current: u32, ahead: f64) -> Option<&'a Variant> {
        let best =
            |fits: &dyn Fn(&Variant) -> bool| variants.iter().rev().find(|variant| fits(variant)).or(variants.first());
        if let Some(wanted) = self.wanted() {
            return best(&|variant| variant.quality <= wanted);
        }
        // Sedikit lebih kecil dari ukurannya di layar tidak terlihat bedanya.
        let height = self.height.load(Ordering::Relaxed);
        let enough =
            variants.iter().map(|variant| variant.quality).find(|quality| height > 0 && quality * 10 >= height * 9);
        let limit = enough.unwrap_or(u32::MAX);
        let speed = self.speed() as f64;
        let target = best(&|variant| {
            let fast_enough =
                if speed == 0.0 { variant.quality <= FIRST } else { f64::from(variant.bandwidth) * HEADROOM <= speed };
            variant.quality <= limit && fast_enough
        })?;
        let Some(current) = variants.iter().find(|variant| variant.bandwidth == current) else { return Some(target) };
        let too_early_to_raise = target.bandwidth > current.bandwidth && ahead < RAISE_AHEAD;
        let no_need_to_lower = target.bandwidth < current.bandwidth && ahead > LOWER_AHEAD && current.quality <= limit;
        Some(if too_early_to_raise || no_need_to_lower { current } else { target })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LOW: u32 = 700_000;
    const MIDDLE: u32 = 3_300_000;
    const HIGH: u32 = 7_200_000;

    fn choose(pace: &Pace, current: u32, ahead: f64) -> u32 {
        let variants: Vec<Variant> = [(360, LOW), (720, MIDDLE), (1080, HIGH)]
            .into_iter()
            .map(|(quality, bandwidth)| Variant {
                quality,
                width: quality * 16 / 9,
                height: quality,
                fps: 60.0,
                bandwidth,
            })
            .collect();
        pace.choose(&variants, current, ahead).unwrap().bandwidth
    }

    #[test]
    fn starts_at_720_until_the_speed_is_known() {
        let pace = Pace::new(0);
        assert_eq!(choose(&pace, 0, 0.0), MIDDLE);
        pace.measure(5_000_000, 1.0);
        assert_eq!(choose(&pace, MIDDLE, 2.0), MIDDLE, "belum cukup terunduh untuk naik");
        assert_eq!(choose(&pace, MIDDLE, 10.0), HIGH);
    }

    #[test]
    fn a_known_speed_picks_the_first_quality() {
        assert_eq!(choose(&Pace::new(40_000_000), 0, 0.0), HIGH);
        assert_eq!(choose(&Pace::new(2_000_000), 0, 0.0), LOW);
        assert_eq!(choose(&Pace::new(100_000), 0, 0.0), LOW, "yang terkecil tetap diputar");
    }

    #[test]
    fn drops_only_when_the_download_runs_short() {
        let pace = Pace::new(40_000_000);
        for _ in 0..20 {
            pace.measure(500_000, 2.0);
        }
        assert_eq!(choose(&pace, HIGH, 35.0), HIGH, "masih banyak yang terunduh");
        assert_eq!(choose(&pace, HIGH, 8.0), LOW);
    }

    #[test]
    fn a_small_picture_needs_no_more_than_its_size() {
        let pace = Pace::new(90_000_000);
        for (height, bandwidth) in [(200, LOW), (790, MIDDLE), (1440, HIGH), (0, HIGH)] {
            pace.set_height(height);
            assert_eq!(choose(&pace, 0, 30.0), bandwidth, "tinggi {height}");
        }
        pace.set_height(200);
        assert_eq!(choose(&pace, HIGH, 30.0), LOW, "turun walau banyak yang terunduh");
    }

    #[test]
    fn the_users_choice_wins() {
        let pace = Pace::new(90_000_000);
        pace.set_height(200);
        pace.set_wanted(Some(1080));
        assert_eq!(choose(&pace, LOW, 0.0), HIGH);
        pace.set_wanted(Some(480));
        assert_eq!(choose(&pace, HIGH, 30.0), LOW, "480p tidak ada, jadi yang tepat di bawahnya");
        pace.set_wanted(Some(144));
        assert_eq!(choose(&pace, HIGH, 30.0), LOW, "yang terkecil kalau semuanya lebih besar");
        pace.set_wanted(None);
        assert_eq!(pace.wanted(), None);
    }

    #[test]
    fn tiny_downloads_are_not_measured() {
        let pace = Pace::new(0);
        pace.measure(900, 0.0001);
        assert_eq!(pace.speed(), 0);
    }
}
