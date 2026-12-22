//! Deretan Shorts yang muncul kalau digeser terus di YouTube.

use serde_json::{Value, json};

use super::items::item_id;
use crate::http;
use crate::model::{Feed, Item, Owner, Video, is_video_id};

/// Penunjuk awal deretan yang dimulai dari Shorts `id`: pesan protobuf dalam
/// base64, dengan ID itu di isian pertamanya.
pub fn starting_at(id: &str) -> String {
    let mut message = vec![0x0a, id.len() as u8];
    message.extend_from_slice(id.as_bytes());
    http::encode(&base64(&message))
}

fn base64(bytes: &[u8]) -> String {
    const LETTERS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut text = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for group in bytes.chunks(3) {
        let joined = group.iter().fold(0u32, |joined, byte| joined << 8 | u32::from(*byte)) << (8 * (3 - group.len()));
        for place in 0..4 {
            let letter = LETTERS[(joined >> (18 - 6 * place) & 63) as usize];
            text.push(if place <= group.len() { char::from(letter) } else { '=' });
        }
    }
    text
}

/// Isian permintaan Shorts pertama tanpa memilih satu pun lebih dulu.
pub fn seedless() -> Value {
    json!({ "inputType": "REEL_WATCH_INPUT_TYPE_SEEDLESS", "params": "CA8%3D", "disablePlayerResponse": true })
}

/// Membaca jawaban [`seedless`]: satu Shorts, dan kunci untuk lanjutannya.
pub fn parse_first(answer: &Value) -> Option<Feed> {
    let video = reel(answer.pointer("/replacementEndpoint/reelWatchEndpoint")?)?;
    let more = answer.get("sequenceContinuation").and_then(Value::as_str).map(str::to_owned);
    Some(Feed { items: vec![Item::Video(video)], more })
}

/// Membaca sepotong deretan. Judul, kanal, dan panjangnya hanya disertakan
/// YouTube untuk Shorts yang pertama.
pub fn parse_sequence(answer: &Value) -> Feed {
    let entries = answer.get("entries").and_then(Value::as_array);
    let mut feed = Feed {
        items: Vec::new(),
        more: answer
            .pointer("/continuationEndpoint/continuationCommand/token")
            .and_then(Value::as_str)
            .map(str::to_owned),
    };
    for video in entries.into_iter().flatten().filter_map(|entry| reel(entry.pointer("/command/reelWatchEndpoint")?)) {
        if feed.items.iter().all(|kept| item_id(kept) != video.id) {
            feed.items.push(Item::Video(video));
        }
    }
    feed
}

fn reel(endpoint: &Value) -> Option<Video> {
    let id = endpoint.get("videoId")?.as_str().filter(|id| is_video_id(id))?;
    let known = endpoint.pointer("/unserializedPrefetchData/playerResponse/videoDetails").unwrap_or(&Value::Null);
    let field = |name: &str| known.get(name).and_then(Value::as_str).filter(|text| !text.is_empty()).map(str::to_owned);
    Some(Video {
        id: id.to_owned(),
        title: field("title").unwrap_or_default(),
        owner: Owner { name: field("author").unwrap_or_default(), id: field("channelId"), avatar: None },
        seconds: field("lengthSeconds").and_then(|seconds| seconds.parse().ok()),
        short: true,
        ..Video::default()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_base64() {
        for (plain, written) in [("", ""), ("a", "YQ=="), ("ab", "YWI="), ("abc", "YWJj"), ("~~~???", "fn5+Pz8/")] {
            assert_eq!(base64(plain.as_bytes()), written, "{plain}");
        }
    }

    #[test]
    fn a_sequence_names_its_first_video() {
        assert_eq!(starting_at("NxE4x228vEo"), "CgtOeEU0eDIyOHZFbw%3D%3D");
    }

    #[test]
    fn a_sequence_can_start_without_a_choice() {
        let answer = json!({
            "replacementEndpoint": { "reelWatchEndpoint": { "videoId": "aaaaaaaaaaa" } },
            "sequenceContinuation": "LAGI",
        });
        let feed = parse_first(&answer).unwrap();
        assert_eq!(
            feed.videos().map(|video| (video.id.as_str(), video.short)).collect::<Vec<_>>(),
            [("aaaaaaaaaaa", true)]
        );
        assert_eq!(feed.more.as_deref(), Some("LAGI"));
        assert_eq!(parse_first(&json!({ "sequenceContinuation": "LAGI" })), None);
    }

    #[test]
    fn reads_a_sequence() {
        let reel = |id: &str| json!({ "command": { "reelWatchEndpoint": { "videoId": id } } });
        let mut first = reel("aaaaaaaaaaa");
        first["command"]["reelWatchEndpoint"]["unserializedPrefetchData"] = json!({ "playerResponse": {
            "videoDetails": { "title": "Judul", "author": "Kanal", "channelId": "UCa", "lengthSeconds": "31" } } });
        let answer = json!({
            "entries": [first, reel("bbbbbbbbbbb"), reel("aaaaaaaaaaa"), { "command": { "adEndpoint": {} } }, reel("salah")],
            "continuationEndpoint": { "continuationCommand": { "token": "LAGI" } },
        });
        let feed = parse_sequence(&answer);
        let videos: Vec<&Video> = feed.videos().collect();
        assert_eq!(videos.iter().map(|video| video.id.as_str()).collect::<Vec<_>>(), ["aaaaaaaaaaa", "bbbbbbbbbbb"]);
        assert!(videos.iter().all(|video| video.short));
        assert_eq!((videos[0].title.as_str(), videos[0].owner.name.as_str()), ("Judul", "Kanal"));
        assert_eq!((videos[0].seconds, videos[1].title.as_str()), (Some(31), ""));
        assert_eq!(feed.more.as_deref(), Some("LAGI"));
        assert_eq!(parse_sequence(&json!({})), Feed::default());
    }
}
