//! Subtitle: daftar jalurnya dan isinya.

use serde_json::Value;

use super::items::text_at;

/// Satu jalur subtitle.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CaptionTrack {
    /// Nama untuk ditampilkan, misalnya "Indonesia" atau "Inggris (dibuat
    /// otomatis)".
    pub name: String,
    /// Kode bahasanya, misalnya `id`.
    pub language: String,
    /// Dibuat otomatis oleh YouTube, bukan oleh pengunggah.
    pub automatic: bool,
    pub translatable: bool,
    /// Memuat alamat IP pengguna, jadi tidak pernah ditulis ke mana pun.
    pub(crate) url: String,
}

/// Satu baris subtitle.
#[derive(Debug, Clone, PartialEq)]
pub struct Cue {
    /// Dalam detik.
    pub start: f64,
    pub end: f64,
    pub text: String,
}

/// Jalur subtitle di jawaban `player`.
pub fn parse_tracks(answer: &Value) -> Vec<CaptionTrack> {
    let tracks = answer.pointer("/captions/playerCaptionsTracklistRenderer/captionTracks").and_then(Value::as_array);
    tracks
        .into_iter()
        .flatten()
        .filter_map(|track| {
            let url = track.get("baseUrl")?.as_str()?;
            Some(CaptionTrack {
                name: text_at(track, "/name")?,
                language: track.get("languageCode")?.as_str()?.to_owned(),
                automatic: track.get("kind").and_then(Value::as_str) == Some("asr"),
                translatable: track.get("isTranslatable").and_then(Value::as_bool).unwrap_or(false),
                url: if url.starts_with('/') { format!("https://www.youtube.com{url}") } else { url.to_owned() },
            })
        })
        .collect()
}

/// Membaca subtitle berbentuk `json3`.
pub fn parse_cues(answer: &Value) -> Vec<Cue> {
    let events = answer.get("events").and_then(Value::as_array);
    let mut cues: Vec<Cue> = events
        .into_iter()
        .flatten()
        .filter_map(|event| {
            let start = event.get("tStartMs")?.as_f64()? / 1000.0;
            let length = event.get("dDurationMs").and_then(Value::as_f64).unwrap_or(0.0) / 1000.0;
            let parts = event.get("segs")?.as_array()?.iter();
            let text: String = parts.filter_map(|part| part.get("utf8")?.as_str()).collect();
            let text = text.replace('\u{200b}', "").trim().to_owned();
            (!text.is_empty()).then_some(Cue { start, end: start + length, text })
        })
        .collect();
    cues.sort_by(|a, b| a.start.total_cmp(&b.start));
    // Sebagian pengunggah menulis tiap baris dua kali, supaya hurufnya
    // bertumpuk di pemutar YouTube.
    cues.dedup_by(|next, kept| {
        let twin = next.text == kept.text && next.start - kept.start < 0.05;
        if twin {
            kept.end = kept.end.max(next.end);
        }
        twin
    });
    cues
}

/// Baris yang tampil di detik `at`. Subtitle otomatis berjalan dua baris
/// sekaligus, jadi paling banyak dua yang terakhir.
pub fn showing(cues: &[Cue], at: f64) -> Vec<&Cue> {
    let started = cues.partition_point(|cue| cue.start <= at);
    let recent = &cues[started.saturating_sub(4)..started];
    let active: Vec<&Cue> = recent.iter().filter(|cue| at < cue.end).collect();
    active[active.len().saturating_sub(2)..].to_vec()
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn reads_tracks_and_cues() {
        let tracks = parse_tracks(&json!({ "captions": { "playerCaptionsTracklistRenderer": { "captionTracks": [
            { "baseUrl": "https://contoh/teks?lang=id", "name": { "simpleText": "Indonesia" }, "languageCode": "id", "isTranslatable": true },
            { "baseUrl": "/api/timedtext?lang=en", "name": { "runs": [{ "text": "Inggris (dibuat otomatis)" }] }, "languageCode": "en", "kind": "asr" },
            { "name": { "simpleText": "tanpa alamat" }, "languageCode": "xx" }
        ] } } }));
        assert_eq!(tracks.len(), 2);
        assert!(!tracks[0].automatic && tracks[0].translatable);
        assert!(tracks[1].automatic && tracks[1].url.starts_with("https://www.youtube.com/api/"));

        let cues = parse_cues(&json!({ "events": [
            { "tStartMs": 0, "dDurationMs": 9000, "id": 1, "wpWinPosId": 1 },
            { "tStartMs": 1000, "dDurationMs": 4000, "segs": [{ "utf8": "baris " }, { "utf8": "satu", "tOffsetMs": 300 }] },
            { "tStartMs": 2500, "dDurationMs": 1500, "aAppend": 1, "segs": [{ "utf8": "\n" }] },
            { "tStartMs": 2500, "dDurationMs": 4000, "segs": [{ "utf8": "baris dua" }] },
            { "tStartMs": 4900, "dDurationMs": 4000, "segs": [{ "utf8": "baris tiga" }] }
        ] }));
        let texts = |at: f64| showing(&cues, at).iter().map(|cue| cue.text.as_str()).collect::<Vec<_>>();
        assert_eq!(cues.len(), 3);
        assert!(texts(0.5).is_empty());
        assert_eq!(texts(1.0), ["baris satu"]);
        assert_eq!(texts(3.0), ["baris satu", "baris dua"]);
        assert_eq!(texts(4.95), ["baris dua", "baris tiga"], "paling banyak dua baris");
        assert_eq!(texts(8.0), ["baris tiga"]);
        assert!(texts(20.0).is_empty());
        assert!(showing(&[], 1.0).is_empty());
    }

    #[test]
    fn a_line_written_twice_shows_once() {
        let line = |start: u32, length: u32, text: &str| json!({ "tStartMs": start, "dDurationMs": length, "segs": [{ "utf8": text }] });
        let cues = parse_cues(&json!({ "events": [
            line(1000, 2000, "halo"), line(1000, 2500, "halo"),
            line(4000, 1000, "satu"), line(4000, 1000, "dua"),
            line(6000, 2000, "lari"), line(7000, 2000, "lari")
        ] }));
        let found: Vec<(f64, f64, &str)> = cues.iter().map(|cue| (cue.start, cue.end, cue.text.as_str())).collect();
        assert_eq!(
            found,
            [(1.0, 3.5, "halo"), (4.0, 5.0, "satu"), (4.0, 5.0, "dua"), (6.0, 8.0, "lari"), (7.0, 9.0, "lari")]
        );
    }
}
