//! Membaca jawaban `player`: boleh tidaknya video diputar, dan alamat daftar
//! HLS-nya.

use serde_json::Value;

use super::captions::{CaptionTrack, parse_tracks};
use crate::error::{Error, Result};

/// Yang dibutuhkan untuk memutar satu video.
#[derive(Debug, Clone, PartialEq)]
pub struct Stream {
    pub video_id: String,
    pub title: String,
    pub channel: String,
    pub channel_id: Option<String>,
    /// Panjang video. `None` untuk siaran langsung.
    pub seconds: Option<u32>,
    /// Sedang disiarkan langsung.
    pub live: bool,
    /// Alamat daftar utama HLS.
    pub manifest: String,
    /// User-Agent yang harus dipakai untuk semua alamat videonya.
    pub user_agent: &'static str,
    pub storyboard: Option<Storyboard>,
    pub captions: Vec<CaptionTrack>,
}

/// Lembar-lembar gambar kecil untuk pratinjau saat menggeser posisi.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Storyboard {
    /// Alamat lembar, dengan `$M` di tempat nomor lembarnya.
    url: String,
    pub width: u32,
    pub height: u32,
    pub columns: u32,
    pub rows: u32,
    /// Jumlah gambar kecil seluruhnya.
    pub count: u32,
    /// Jarak antargambar dalam milidetik. Nol berarti tersebar rata.
    interval_ms: u32,
}

/// Letak satu gambar kecil di lembarnya.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tile {
    /// Alamat lembarnya.
    pub url: String,
    pub column: u32,
    pub row: u32,
}

impl Storyboard {
    /// Gambar kecil untuk detik ke-`at` di video sepanjang `length` detik.
    pub fn tile(&self, at: f64, length: f64) -> Tile {
        let index = if self.interval_ms > 0 {
            (at.max(0.0) * 1000.0 / f64::from(self.interval_ms)) as u32
        } else {
            (at.max(0.0) / length.max(1.0) * f64::from(self.count)) as u32
        };
        let index = index.min(self.count.saturating_sub(1));
        let per_sheet = (self.columns * self.rows).max(1);
        let (sheet, inside) = (index / per_sheet, index % per_sheet);
        Tile {
            url: self.url.replace("$M", &sheet.to_string()),
            column: inside % self.columns.max(1),
            row: inside / self.columns.max(1),
        }
    }
}

/// Mengubah jawaban `player` menjadi alamat yang siap diputar.
pub fn parse_player(answer: &Value, video_id: &str, user_agent: &'static str) -> Result<Stream> {
    let status = answer.pointer("/playabilityStatus/status").and_then(Value::as_str).unwrap_or("");
    if status != "OK" {
        let reason = reason(answer);
        let status = if status.is_empty() { "TANPA_STATUS" } else { status };
        return Err(Error::Unplayable { status: status.to_owned(), reason });
    }

    let manifest =
        answer.pointer("/streamingData/hlsManifestUrl").and_then(Value::as_str).ok_or(Error::NoFormat)?.to_owned();
    let details = answer.get("videoDetails");
    let text = |key: &str| details.and_then(|d| d.get(key)).and_then(Value::as_str).map(str::to_owned);
    let live = details.and_then(|d| d.get("isLive")).and_then(Value::as_bool).unwrap_or(false);
    let seconds = text("lengthSeconds").and_then(|length| length.parse().ok()).filter(|seconds| *seconds > 0 && !live);

    Ok(Stream {
        video_id: text("videoId").unwrap_or_else(|| video_id.to_owned()),
        title: text("title").unwrap_or_default(),
        channel: text("author").unwrap_or_default(),
        channel_id: text("channelId"),
        seconds,
        live,
        manifest,
        user_agent,
        storyboard: parse_storyboards(answer),
        captions: parse_tracks(answer),
    })
}

/// Keterangan YouTube kenapa videonya tidak bisa diputar.
fn reason(answer: &Value) -> String {
    let status = answer.get("playabilityStatus");
    let field = |key: &str| status.and_then(|status| status.get(key)).and_then(Value::as_str);
    let screen = status
        .and_then(|status| status.pointer("/errorScreen/playerErrorMessageRenderer/subreason"))
        .map(super::items::text)
        .filter(|text| !text.is_empty());
    match (field("reason"), screen) {
        (Some(reason), Some(detail)) if !reason.contains(&detail) => format!("{reason}. {detail}"),
        (Some(reason), _) => reason.to_owned(),
        (None, detail) => detail.unwrap_or_default(),
    }
}

/// Gambar pratinjau dari jawaban `player`.
pub fn parse_storyboards(answer: &Value) -> Option<Storyboard> {
    parse_storyboard(answer.pointer("/storyboards/playerStoryboardSpecRenderer/spec")?.as_str()?)
}

/// Membaca keterangan storyboard. Bentuknya alamat, lalu satu bagian per
/// ukuran yang dipisah `|`:
/// `lebar#tinggi#jumlah#kolom#baris#jarak#nama#tandatangan`.
fn parse_storyboard(spec: &str) -> Option<Storyboard> {
    let mut parts = spec.split('|');
    let base = parts.next()?;
    let levels: Vec<&str> = parts.collect();
    // Ukuran paling besar yang gambarnya masih kecil (paling lebar 160 titik).
    levels
        .iter()
        .enumerate()
        .filter_map(|(level, fields)| {
            let fields: Vec<&str> = fields.split('#').collect();
            let [width, height, count, columns, rows, interval, name, signature] = fields.as_slice() else {
                return None;
            };
            let number = |text: &str| text.parse::<u32>().ok();
            let url = base.replace("$L", &level.to_string()).replace("$N", name);
            let joint = if url.contains('?') { '&' } else { '?' };
            Some(Storyboard {
                url: format!("{url}{joint}sigh={signature}"),
                width: number(width)?,
                height: number(height)?,
                count: number(count)?,
                columns: number(columns)?,
                rows: number(rows)?,
                interval_ms: number(interval)?,
            })
        })
        .filter(|board| board.width <= 160 && board.count > 0 && board.columns > 0 && board.rows > 0)
        .max_by_key(|board| board.width)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn answer() -> Value {
        json!({
            "playabilityStatus": { "status": "OK" },
            "streamingData": { "hlsManifestUrl": "https://manifest.contoh.test/index.m3u8" },
            "videoDetails": {
                "videoId": "aqz-KE-bpKQ", "title": "Judul", "author": "Kanal", "channelId": "UCabc",
                "lengthSeconds": "635", "isLiveContent": false,
            },
        })
    }

    #[test]
    fn reads_a_video() {
        let stream = parse_player(&answer(), "xxxxxxxxxxx", "UA").unwrap();
        assert_eq!(stream.video_id, "aqz-KE-bpKQ");
        assert_eq!((stream.title.as_str(), stream.channel.as_str()), ("Judul", "Kanal"));
        assert_eq!(stream.seconds, Some(635));
        assert!(!stream.live);
    }

    #[test]
    fn live_has_no_length() {
        let mut answer = answer();
        answer["videoDetails"]["isLive"] = json!(true);
        answer["videoDetails"]["lengthSeconds"] = json!("0");
        let stream = parse_player(&answer, "xxxxxxxxxxx", "UA").unwrap();
        assert!(stream.live);
        assert_eq!(stream.seconds, None);
    }

    #[test]
    fn refusals_keep_the_reason() {
        let refused = json!({ "playabilityStatus": {
            "status": "UNPLAYABLE",
            "reason": "Video tidak tersedia",
            "errorScreen": { "playerErrorMessageRenderer": { "subreason": { "simpleText": "Diblokir di negara Anda" } } },
        } });
        match parse_player(&refused, "aqz-KE-bpKQ", "UA") {
            Err(Error::Unplayable { status, reason }) => {
                assert_eq!(status, "UNPLAYABLE");
                assert_eq!(reason, "Video tidak tersedia. Diblokir di negara Anda");
            }
            other => panic!("seharusnya ditolak, hasilnya {other:?}"),
        }
        assert!(matches!(parse_player(&json!({}), "aqz-KE-bpKQ", "UA"), Err(Error::Unplayable { .. })));
        let without = json!({ "playabilityStatus": { "status": "OK" }, "streamingData": {} });
        assert!(matches!(parse_player(&without, "aqz-KE-bpKQ", "UA"), Err(Error::NoFormat)));
    }

    #[test]
    fn storyboard_tiles() {
        let spec = "https://i.contoh.test/sb/abc/storyboard3_L$L/$N.jpg?sqp=x|48#27#100#10#10#0#default#rs$A|80#45#128#10#10#5000#M$M#rs$B|160#90#128#5#5#5000#M$M#rs$C|320#180#128#3#3#5000#M$M#rs$D";
        let board = parse_storyboard(spec).unwrap();
        assert_eq!((board.width, board.columns, board.count), (160, 5, 128));
        // Detik 130: gambar ke-26, lembar kedua, kolom kedua di baris pertama.
        let tile = board.tile(130.0, 635.0);
        assert_eq!(tile.url, "https://i.contoh.test/sb/abc/storyboard3_L2/M1.jpg?sqp=x&sigh=rs$C");
        assert_eq!((tile.column, tile.row), (1, 0));
        // Lewat dari akhir: gambar terakhir.
        assert!(board.tile(9999.0, 635.0).url.contains("/M5.jpg"));
        assert!(parse_storyboard("https://i.contoh.test/x").is_none());
    }
}
