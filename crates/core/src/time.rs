//! Tanggal, umur video, dan angka yang diringkas, ditulis seperti YouTube
//! berbahasa Indonesia.

use std::time::{SystemTime, UNIX_EPOCH};

/// Detik sejak 1 Januari 1970 (UTC).
pub fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|since| since.as_secs()).unwrap_or(0)
}

/// Tanggal kalender dari jumlah hari sejak 1 Januari 1970, dengan algoritma
/// `civil_from_days` Howard Hinnant.
pub fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let shifted = days + 719_468;
    let era = shifted.div_euclid(146_097);
    let day_of_era = shifted.rem_euclid(146_097);
    let year_of_era = (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let shifted_month = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * shifted_month + 2) / 5 + 1;
    let month = if shifted_month < 10 { shifted_month + 3 } else { shifted_month - 9 };
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    (year, month, day)
}

/// Kebalikan [`civil_from_days`].
pub fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let year_of_era = year.rem_euclid(400);
    let day_of_year = (153 * (if month > 2 { month - 3 } else { month + 9 }) + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146_097 + day_of_era - 719_468
}

/// Satuan umur video dan panjangnya dalam detik.
const UNITS: [(u64, &str); 6] =
    [(31_536_000, "tahun"), (2_592_000, "bulan"), (604_800, "minggu"), (86_400, "hari"), (3_600, "jam"), (60, "menit")];

/// Jarak waktu `then` dari `now`: "3 hari lalu", atau "Mulai 2 jam lagi"
/// untuk siaran yang belum mulai.
pub fn relative(then: u64, now: u64) -> String {
    let span = then.abs_diff(now);
    let unit = UNITS.iter().find(|(length, _)| span >= *length);
    match (unit, then > now) {
        (Some((length, name)), true) => format!("Mulai {} {name} lagi", span / length),
        (Some((length, name)), false) => format!("{} {name} lalu", span / length),
        (None, true) => "Segera mulai".to_owned(),
        (None, false) => "Baru saja".to_owned(),
    }
}

/// Umur yang ditulis "3 jam lalu", dalam detik: paling sedikit dan paling
/// banyak, karena YouTube membulatkannya ke bawah.
pub fn span(age: &str) -> Option<(u64, u64)> {
    let (count, unit) = age.strip_suffix(" lalu")?.split_once(' ')?;
    let count: u64 = count.parse().ok()?;
    let length = match unit {
        "detik" => 1,
        unit => UNITS.iter().find(|(_, name)| *name == unit)?.0,
    };
    Some((count.checked_mul(length)?, count.checked_add(1)?.checked_mul(length)?))
}

/// Angka yang diringkas: 12345 menjadi "12 rb", 1500000 menjadi "1,5 jt".
pub fn short_count(count: u64) -> String {
    let (unit, name) = match count {
        0..=999 => return count.to_string(),
        1_000..=999_999 => (1_000, "rb"),
        1_000_000..=999_999_999 => (1_000_000, "jt"),
        _ => (1_000_000_000, "M"),
    };
    let tenths = count * 10 / unit;
    if tenths < 100 && !tenths.is_multiple_of(10) {
        format!("{},{} {name}", tenths / 10, tenths % 10)
    } else {
        format!("{} {name}", tenths / 10)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn calendar_dates_go_both_ways() {
        for (days, date) in [(0, (1970, 1, 1)), (19_782, (2024, 2, 29)), (20_819, (2027, 1, 1)), (-1, (1969, 12, 31))] {
            assert_eq!(civil_from_days(days), date);
            assert_eq!(days_from_civil(date.0, date.1, date.2), days);
        }
    }

    #[test]
    fn relative_times() {
        let now = 1_795_000_000;
        assert_eq!(relative(now - 20, now), "Baru saja");
        assert_eq!(relative(now - 7_300, now), "2 jam lalu");
        assert_eq!(relative(now - 3 * 86_400, now), "3 hari lalu");
        assert_eq!(relative(now - 800 * 86_400, now), "2 tahun lalu");
        assert_eq!(relative(now + 7_300, now), "Mulai 2 jam lagi");
        assert_eq!(relative(now + 5, now), "Segera mulai");
    }

    #[test]
    fn ages_become_spans() {
        assert_eq!(span("2 jam lalu"), Some((7_200, 10_800)));
        assert_eq!(span("1 hari lalu"), Some((86_400, 172_800)));
        assert_eq!(span("40 detik lalu"), Some((40, 41)));
        for odd in [
            "",
            "Baru saja",
            "lalu",
            "dua jam lalu",
            "3 windu lalu",
            "Mulai 2 jam lagi",
            "99999999999999999999 jam lalu",
        ] {
            assert_eq!(span(odd), None, "{odd}");
        }
        let now = 1_795_000_000;
        for age in [61, 7_300, 90_000, 700_000, 40_000_000] {
            let (least, most) = span(&relative(now - age, now)).unwrap();
            assert!((least..most).contains(&age), "{age}");
        }
    }

    #[test]
    fn counts() {
        let cases = [
            (0, "0"),
            (999, "999"),
            (1_000, "1 rb"),
            (1_550, "1,5 rb"),
            (12_345, "12 rb"),
            (999_999, "999 rb"),
            (1_500_000, "1,5 jt"),
            (2_300_000_000, "2,3 M"),
        ];
        for (count, text) in cases {
            assert_eq!(short_count(count), text);
        }
    }
}
