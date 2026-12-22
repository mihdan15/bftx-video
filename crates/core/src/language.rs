//! Nama bahasa dalam bahasa Indonesia, untuk pilihan suara video. YouTube
//! menyebutnya dalam bahasa masing-masing, misalnya "العربية", dan sebagian
//! hanya dengan kodenya.

/// Nama bahasa menurut bagian pertama kodenya.
const NAMES: [(&str, &str); 98] = [
    ("af", "Afrikaans"),
    ("am", "Amharik"),
    ("ar", "Arab"),
    ("as", "Assam"),
    ("az", "Azerbaijan"),
    ("ban", "Bali"),
    ("be", "Belarusia"),
    ("bg", "Bulgaria"),
    ("bho", "Bhojpuri"),
    ("bn", "Bengali"),
    ("bs", "Bosnia"),
    ("ca", "Katalan"),
    ("ceb", "Cebuano"),
    ("cs", "Ceko"),
    ("cy", "Wales"),
    ("da", "Denmark"),
    ("de", "Jerman"),
    ("el", "Yunani"),
    ("en", "Inggris"),
    ("eo", "Esperanto"),
    ("es", "Spanyol"),
    ("et", "Estonia"),
    ("eu", "Basque"),
    ("fa", "Persia"),
    ("fi", "Finlandia"),
    ("fil", "Filipino"),
    ("fr", "Prancis"),
    ("ga", "Irlandia"),
    ("gl", "Galisia"),
    ("gu", "Gujarat"),
    ("ha", "Hausa"),
    ("he", "Ibrani"),
    ("hi", "Hindi"),
    ("hr", "Kroasia"),
    ("ht", "Kreol Haiti"),
    ("hu", "Hungaria"),
    ("hy", "Armenia"),
    ("id", "Indonesia"),
    ("ig", "Igbo"),
    ("is", "Islandia"),
    ("it", "Italia"),
    ("ja", "Jepang"),
    ("jv", "Jawa"),
    ("ka", "Georgia"),
    ("kk", "Kazakh"),
    ("km", "Khmer"),
    ("kn", "Kannada"),
    ("ko", "Korea"),
    ("ku", "Kurdi"),
    ("ky", "Kirgiz"),
    ("la", "Latin"),
    ("lo", "Lao"),
    ("lt", "Lituania"),
    ("lv", "Latvia"),
    ("mad", "Madura"),
    ("mg", "Malagasi"),
    ("min", "Minangkabau"),
    ("mk", "Makedonia"),
    ("ml", "Malayalam"),
    ("mn", "Mongolia"),
    ("mr", "Marathi"),
    ("ms", "Melayu"),
    ("mt", "Malta"),
    ("my", "Myanmar"),
    ("ne", "Nepal"),
    ("nl", "Belanda"),
    ("no", "Norwegia"),
    ("or", "Odia"),
    ("pa", "Punjabi"),
    ("pl", "Polandia"),
    ("ps", "Pashto"),
    ("pt", "Portugis"),
    ("ro", "Rumania"),
    ("ru", "Rusia"),
    ("sa", "Sanskerta"),
    ("sd", "Sindhi"),
    ("si", "Sinhala"),
    ("sk", "Slovakia"),
    ("sl", "Slovenia"),
    ("so", "Somalia"),
    ("sq", "Albania"),
    ("sr", "Serbia"),
    ("su", "Sunda"),
    ("sv", "Swedia"),
    ("sw", "Swahili"),
    ("ta", "Tamil"),
    ("te", "Telugu"),
    ("th", "Thai"),
    ("tr", "Turki"),
    ("uk", "Ukraina"),
    ("ur", "Urdu"),
    ("uz", "Uzbek"),
    ("vi", "Vietnam"),
    ("xh", "Xhosa"),
    ("yo", "Yoruba"),
    ("yue", "Kanton"),
    ("zh", "Mandarin"),
    ("zu", "Zulu"),
];

/// Nama wilayah atau aksara di belakang kode bahasanya.
const PLACES: [(&str, &str); 24] = [
    ("419", "Amerika Latin"),
    ("ar", "Argentina"),
    ("at", "Austria"),
    ("au", "Australia"),
    ("be", "Belgia"),
    ("br", "Brasil"),
    ("ca", "Kanada"),
    ("ch", "Swiss"),
    ("cn", "Tiongkok"),
    ("co", "Kolombia"),
    ("de", "Jerman"),
    ("es", "Spanyol"),
    ("fr", "Prancis"),
    ("gb", "Britania Raya"),
    ("hans", "Sederhana"),
    ("hant", "Tradisional"),
    ("hk", "Hong Kong"),
    ("in", "India"),
    ("latn", "Latin"),
    ("mx", "Meksiko"),
    ("nl", "Belanda"),
    ("pt", "Portugal"),
    ("tw", "Taiwan"),
    ("us", "AS"),
];

fn find(table: &[(&str, &'static str)], key: &str) -> Option<&'static str> {
    table.iter().find(|(code, _)| *code == key).map(|(_, name)| *name)
}

/// Bahasa tanpa wilayahnya: `en-US` menjadi `en`. Kode lama yang masih dipakai
/// YouTube disamakan dengan kode sekarang.
pub fn base(code: &str) -> String {
    let base = code.split(['-', '_']).next().unwrap_or("").to_ascii_lowercase();
    match base.as_str() {
        "iw" => "he".to_owned(),
        "in" => "id".to_owned(),
        "tl" => "fil".to_owned(),
        "nb" | "nn" => "no".to_owned(),
        _ => base,
    }
}

/// Nama bahasa tanpa wilayahnya. `None` kalau tidak ada di daftar.
pub fn name(code: &str) -> Option<&'static str> {
    find(&NAMES, &base(code))
}

/// Wilayah atau aksara yang disebut di belakang bahasanya.
pub fn place(code: &str) -> Option<String> {
    let place = code.split(['-', '_']).nth(1).filter(|place| !place.is_empty())?;
    Some(find(&PLACES, &place.to_ascii_lowercase()).map_or_else(|| place.to_owned(), str::to_owned))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_and_places() {
        assert_eq!(name("id"), Some("Indonesia"));
        assert_eq!((name("en-US"), place("en-US").as_deref()), (Some("Inggris"), Some("AS")));
        assert_eq!((name("zh-Hant"), place("zh-Hant").as_deref()), (Some("Mandarin"), Some("Tradisional")));
        assert_eq!(place("es-419").as_deref(), Some("Amerika Latin"));
        assert_eq!(place("en-ZZ").as_deref(), Some("ZZ"), "wilayah yang tidak dikenal ditulis apa adanya");
        assert_eq!((name("iw"), name("nb-NO")), (Some("Ibrani"), Some("Norwegia")), "kode lama dan kode cabang");
        assert_eq!((name("xx"), name(""), place("id")), (None, None, None));
    }

    #[test]
    fn the_tables_are_sorted_without_doubles() {
        for table in [&NAMES[..], &PLACES[..]] {
            assert!(table.windows(2).all(|pair| pair[0].0 < pair[1].0));
        }
    }
}
