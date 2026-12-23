//! Timer tidur: videonya dijeda sendiri setelah sekian menit, atau berhenti
//! begitu video yang sedang ditonton selesai.

use std::time::{Duration, Instant};

/// Pilihan waktunya, dalam menit.
pub const MINUTES: [u32; 5] = [15, 30, 45, 60, 120];

/// Suaranya memelan selama ini sebelum videonya dijeda.
pub(crate) const FADE: Duration = Duration::from_secs(10);

/// Kapan videonya berhenti.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Choice {
    /// Setelah sekian menit.
    After(u32),
    /// Begitu video yang sedang ditonton selesai.
    EndOfVideo,
}

/// Timer yang sedang berjalan, seperti yang ditulis di layar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Shown {
    pub choice: Choice,
    /// Sisa waktunya dalam detik. Kosong untuk akhir video.
    pub left: Option<u64>,
}

/// Timer yang sedang berjalan.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Timer {
    pub choice: Choice,
    /// Kapan videonya dijeda. Kosong untuk akhir video.
    until: Option<Instant>,
}

impl Timer {
    pub fn start(choice: Choice, now: Instant) -> Timer {
        let until = match choice {
            Choice::After(minutes) => Some(now + Duration::from_secs(60 * u64::from(minutes))),
            Choice::EndOfVideo => None,
        };
        Timer { choice, until }
    }

    /// Sisa waktunya. Kosong untuk akhir video.
    pub fn left(&self, now: Instant) -> Option<Duration> {
        self.until.map(|until| until.saturating_duration_since(now))
    }

    pub fn shown(&self, now: Instant) -> Shown {
        let left = self.left(now).map(|left| left.as_secs() + u64::from(left.subsec_nanos() > 0));
        Shown { choice: self.choice, left }
    }
}

/// Bagian suara yang masih terdengar dengan sisa waktu `left`, dari 0 sampai 1.
pub(crate) fn loudness(left: Duration) -> f32 {
    let share = (left.as_secs_f32() / FADE.as_secs_f32()).min(1.0);
    share * share
}

/// Nama sebuah pilihan waktu.
pub(crate) fn minutes_name(minutes: u32) -> String {
    if minutes.is_multiple_of(60) { format!("{} jam", minutes / 60) } else { format!("{minutes} menit") }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_rest_is_counted_up_to_the_last_second() {
        let start = Instant::now();
        let timer = Timer::start(Choice::After(30), start);
        let left = |passed: f64| timer.shown(start + Duration::from_secs_f64(passed)).left;
        assert_eq!(left(0.0), Some(1800));
        assert_eq!(left(0.5), Some(1800));
        assert_eq!(left(1.0), Some(1799));
        assert_eq!(left(1799.2), Some(1));
        assert_eq!(left(1800.0), Some(0));
        assert_eq!(left(2000.0), Some(0));
        assert_eq!(timer.left(start + Duration::from_secs(1800)), Some(Duration::ZERO));

        let last = Timer::start(Choice::EndOfVideo, start).shown(start);
        assert_eq!(last, Shown { choice: Choice::EndOfVideo, left: None });
    }

    #[test]
    fn the_sound_fades_only_at_the_end() {
        assert_eq!(loudness(Duration::from_secs(3600)), 1.0);
        assert_eq!(loudness(FADE), 1.0);
        assert_eq!(loudness(FADE / 2), 0.25);
        assert_eq!(loudness(Duration::ZERO), 0.0);
        let steps: Vec<f32> = (0..=100).map(|step| loudness(FADE * step / 100)).collect();
        assert!(steps.is_sorted(), "suaranya hanya boleh turun");
    }

    #[test]
    fn choices_are_named_in_minutes_and_hours() {
        let names: Vec<String> = MINUTES.into_iter().map(minutes_name).collect();
        assert_eq!(names, ["15 menit", "30 menit", "45 menit", "1 jam", "2 jam"]);
    }
}
