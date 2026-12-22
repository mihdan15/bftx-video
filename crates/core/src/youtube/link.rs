//! Mengenali alamat YouTube yang ditempel di kolom cari.

use crate::model::is_video_id;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Link {
    /// Video, dengan detik mulainya kalau disebut.
    Video {
        id: String,
        start: Option<u32>,
        /// Alamatnya milik Shorts.
        short: bool,
    },
    Playlist(String),
    Channel(String),
    /// Alamat kanal dengan nama pengenal, misalnya `@BlenderOfficial`. ID-nya
    /// harus ditanyakan ke YouTube.
    Handle(String),
}

/// Membaca alamat YouTube. `None` untuk tulisan biasa.
pub fn parse_link(text: &str) -> Option<Link> {
    let text = text.trim();
    if text.contains(char::is_whitespace) {
        return None;
    }
    let bare = text.strip_prefix("https://").or_else(|| text.strip_prefix("http://")).unwrap_or(text);
    let (host, rest) = bare.split_once('/')?;
    let host = host.to_ascii_lowercase();
    let short = host == "youtu.be";
    if !short && host != "youtube.com" && !host.ends_with(".youtube.com") {
        return None;
    }
    let rest = rest.split('#').next().unwrap_or(rest);
    let (path, query) = rest.split_once('?').unwrap_or((rest, ""));
    let field = |name: &str| {
        query
            .split('&')
            .find_map(|pair| pair.split_once('=').filter(|(key, value)| *key == name && !value.is_empty()))
            .map(|(_, value)| value)
    };
    let video = |id: &str, short: bool| {
        let start = field("t").or(field("start")).and_then(seconds);
        is_video_id(id).then(|| Link::Video { id: id.to_owned(), start, short })
    };

    let mut parts = path.trim_end_matches('/').split('/');
    let first = parts.next().unwrap_or("");
    if short {
        return video(first, false);
    }
    match first {
        "watch" => video(field("v")?, false),
        "shorts" | "live" | "embed" | "v" => video(parts.next()?, first == "shorts"),
        "playlist" => Some(Link::Playlist(field("list")?.to_owned())),
        "channel" => parts.next().filter(|id| id.starts_with("UC")).map(|id| Link::Channel(id.to_owned())),
        "c" | "user" => Some(Link::Handle(format!("{first}/{}", parts.next()?))),
        handle if handle.starts_with('@') && handle.len() > 1 => Some(Link::Handle(handle.to_owned())),
        _ => None,
    }
}

/// Membaca `90`, `90s`, atau `1h2m3s`.
fn seconds(text: &str) -> Option<u32> {
    let mut total = 0u32;
    let mut number = String::new();
    for letter in text.chars() {
        let unit = match letter {
            '0'..='9' => {
                number.push(letter);
                continue;
            }
            'h' => 3_600,
            'm' => 60,
            's' => 1,
            _ => return None,
        };
        total = total.checked_add(number.parse::<u32>().ok()?.checked_mul(unit)?)?;
        number.clear();
    }
    if number.is_empty() { Some(total) } else { total.checked_add(number.parse().ok()?) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognises_youtube_addresses() {
        let video = |start| Some(Link::Video { id: "aqz-KE-bpKQ".to_owned(), start, short: false });
        let short = Some(Link::Video { id: "aqz-KE-bpKQ".to_owned(), start: None, short: true });
        assert_eq!(parse_link("https://www.youtube.com/watch?v=aqz-KE-bpKQ"), video(None));
        assert_eq!(parse_link(" https://youtu.be/aqz-KE-bpKQ?si=abc&t=95 "), video(Some(95)));
        assert_eq!(parse_link("youtube.com/watch?list=PLx&v=aqz-KE-bpKQ&t=1h2m3s"), video(Some(3723)));
        assert_eq!(parse_link("https://m.youtube.com/shorts/aqz-KE-bpKQ?feature=share"), short);
        assert_eq!(parse_link("https://www.youtube.com/live/aqz-KE-bpKQ"), video(None));
        assert_eq!(parse_link("https://www.youtube.com/playlist?list=PLabc"), Some(Link::Playlist("PLabc".to_owned())));
        assert_eq!(parse_link("https://www.youtube.com/channel/UCabc/videos"), Some(Link::Channel("UCabc".to_owned())));
        assert_eq!(parse_link("https://www.youtube.com/@Blender"), Some(Link::Handle("@Blender".to_owned())));
        assert_eq!(parse_link("https://www.youtube.com/user/lama"), Some(Link::Handle("user/lama".to_owned())));
    }

    #[test]
    fn leaves_ordinary_words_alone() {
        for text in [
            "resep nasi goreng",
            "youtube",
            "https://contoh.com/watch?v=aqz-KE-bpKQ",
            "https://youtu.be/salah",
            "ac/dc",
        ] {
            assert_eq!(parse_link(text), None, "{text}");
        }
    }
}
