//! Jembatan mesin BFTX Video untuk aplikasi Android.
//!
//! Kotlin memanggil satu fungsi, `Native.call(perintah, argumen)`. Argumen
//! dan jawabannya teks JSON. Jawaban yang berhasil berbentuk `{"ok": ...}`,
//! yang gagal `{"error": {"kind": ..., "message": ...}}`. Bentuk datanya ada
//! di [`dto`]. Hampir semua perintah menunggu jaringan, jadi Kotlin
//! memanggilnya di luar utas tampilan.
//!
//! Video tidak diputar di sini. Perintah `open` memberi daftar HLS yang sudah
//! ditulis ulang, lalu pemutar Media3 di Android yang memutarnya.

mod dto;

use std::collections::VecDeque;
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

use bftx_video_core::account::Session;
use bftx_video_core::model::{Filter, More, Topic};
use bftx_video_core::youtube::parse_link;
use bftx_video_core::{Engine, Error, Playable, update};
use jni::JNIEnv;
use jni::objects::{JClass, JString};
use jni::sys::jstring;
use serde_json::{Value, json};

/// Satu mesin selama aplikasi berjalan.
static ENGINE: OnceLock<Engine> = OnceLock::new();

/// Video yang terakhir dibuka, dari yang paling baru. Alamat subtitle dan
/// gambar pratinjaunya tetap di sini, jadi Kotlin cukup menyebut ID videonya.
static OPENED: Mutex<VecDeque<Arc<Playable>>> = Mutex::new(VecDeque::new());

/// Video yang diingat di [`OPENED`].
const OPENED_KEPT: usize = 8;

fn engine() -> &'static Engine {
    ENGINE.get_or_init(Engine::new)
}

fn remember(playable: Arc<Playable>) {
    let mut opened = OPENED.lock().unwrap_or_else(PoisonError::into_inner);
    opened.retain(|kept| kept.stream.video_id != playable.stream.video_id);
    opened.push_front(playable);
    opened.truncate(OPENED_KEPT);
}

fn opened(id: &str) -> Result<Arc<Playable>, Value> {
    let opened = OPENED.lock().unwrap_or_else(PoisonError::into_inner);
    let found = opened.iter().find(|kept| kept.stream.video_id == id).cloned();
    found.ok_or_else(|| failure("args", format!("video {id} belum dibuka")))
}

/// Menjalankan perintah `method` dengan argumen JSON `args` dan mengembalikan
/// jawabannya sebagai teks JSON. Tidak pernah panik ke pemanggil.
pub fn call(method: &str, args: &str) -> String {
    let answer = match std::panic::catch_unwind(|| dispatch(method, args)) {
        Ok(Ok(value)) => json!({ "ok": value }),
        Ok(Err(failure)) => json!({ "error": failure }),
        Err(_) => json!({ "error": { "kind": "other", "message": "mesin berhenti tiba-tiba" } }),
    };
    answer.to_string()
}

/// Jawaban sebuah perintah: isi, atau keterangan galat.
type Answer = Result<Value, Value>;

fn dispatch(method: &str, args: &str) -> Answer {
    let args: Value = if args.trim().is_empty() {
        Value::Null
    } else {
        serde_json::from_str(args).map_err(|err| failure("args", format!("argumen bukan JSON: {err}")))?
    };
    let youtube = &engine().youtube;
    match method {
        "topic" => {
            let topic = topic(&text(&args, "topic")?)?;
            youtube.topic(topic).map(|shelves| dto::shelves(&shelves)).map_err(error)
        }
        "search" => {
            let (query, filter) = (text(&args, "query")?, filter(&text(&args, "filter")?)?);
            youtube.search(&query, filter).map(|page| dto::search(&page)).map_err(error)
        }
        "suggest" => youtube.suggest(&text(&args, "text")?).map(|found| json!(found)).map_err(error),
        "more" => {
            let (from, token) = (more(&text(&args, "from")?)?, text(&args, "token")?);
            youtube.more(from, &token).map(|feed| dto::feed(&feed)).map_err(error)
        }
        "shorts" => youtube.shorts().map(|feed| dto::feed(&feed)).map_err(error),
        "shorts_after" => youtube.shorts_after(&text(&args, "id")?).map(|feed| dto::feed(&feed)).map_err(error),
        "channel" => youtube.channel(&text(&args, "id")?).map(|page| dto::channel_page(&page)).map_err(error),
        "channel_tab" => {
            let (id, params) = (text(&args, "id")?, text(&args, "params")?);
            youtube.channel_tab(&id, &params).map(|tab| dto::channel_feed(&tab)).map_err(error)
        }
        "uploads" => {
            let channels = dto::channels_from(&args)
                .ok_or_else(|| failure("args", "isian channels bukan daftar kanal".to_owned()))?;
            let memory = dto::memory_from(&args)
                .ok_or_else(|| failure("args", "isian memory bukan ingatan kanal".to_owned()))?;
            let most = args.get("most").and_then(Value::as_u64).and_then(|most| usize::try_from(most).ok());
            Ok(dto::checked(&youtube.uploads(&channels, memory, most.unwrap_or(usize::MAX))))
        }
        "handle" => youtube.resolve(&text(&args, "handle")?).map(|id| json!(id)).map_err(error),
        "playlist" => youtube.playlist(&text(&args, "id")?).map(|page| dto::playlist_page(&page)).map_err(error),
        "details" => youtube.details(&text(&args, "id")?).map(|details| dto::details(&details)).map_err(error),
        "comments" => youtube.comments(&text(&args, "token")?).map(|list| dto::comments(&list)).map_err(error),

        "update" => {
            let found = engine().latest_version().map_err(error)?;
            Ok(json!({ "newer": update::is_newer(&found, update::RUNNING), "version": found }))
        }
        "open" => {
            let playable = Arc::new(engine().playable(&text(&args, "id")?).map_err(error)?);
            remember(Arc::clone(&playable));
            Ok(dto::playable(&playable))
        }
        "captions" => {
            let playable = opened(&text(&args, "id")?)?;
            let track = args.get("track").and_then(Value::as_u64).and_then(|track| usize::try_from(track).ok());
            let track = track
                .and_then(|track| playable.stream.captions.get(track))
                .ok_or_else(|| failure("args", "subtitle itu tidak ada".to_owned()))?;
            let translate = args.get("translate").and_then(Value::as_str);
            youtube.captions(track, translate).map(|cues| dto::cues(&cues)).map_err(error)
        }

        "set_session" => match args.get("cookies") {
            None | Some(Value::Null) => {
                youtube.set_session(None);
                Ok(Value::Null)
            }
            Some(list) => {
                let cookies = dto::pairs(list).ok_or_else(|| failure("args", "kuki tidak dikenal".to_owned()))?;
                let session = Session::new(cookies)
                    .ok_or_else(|| failure("signed_out", "kuki sesi Google tidak lengkap".to_owned()))?;
                youtube.set_session(Some(session));
                Ok(Value::Null)
            }
        },
        "account" => youtube.account().map(|account| json!(account)).map_err(error),
        "recommendations" => youtube.recommendations().map(|feed| dto::feed(&feed)).map_err(error),
        "subscriptions" => youtube.subscriptions().map(|feed| dto::feed(&feed)).map_err(error),
        "history" => youtube.history().map(|feed| dto::feed(&feed)).map_err(error),
        "channels" => youtube.subscribed_channels().map(|channels| json!(channels)).map_err(error),
        "playlists" => youtube.playlists().map(|playlists| json!(playlists)).map_err(error),
        "mark" => {
            let (kind, id) = (text(&args, "kind")?, text(&args, "id")?);
            let on =
                args.get("on").and_then(Value::as_bool).ok_or_else(|| failure("args", "isian on kosong".to_owned()))?;
            let done = match kind.as_str() {
                "liked" => youtube.set_liked(&id, on),
                "later" => youtube.set_later(&id, on),
                "following" => youtube.set_subscribed(&id, on),
                "saved" => youtube.set_saved(&id, on),
                other => return Err(failure("args", format!("tombol tidak dikenal: {other}"))),
            };
            done.map(|()| Value::Null).map_err(error)
        }

        // Perintah di bawah ini hanya menghitung, tidak menunggu jaringan.
        "is_newer" => Ok(json!(update::is_newer(&text(&args, "version")?, update::RUNNING))),
        "link" => Ok(parse_link(&text(&args, "text")?).as_ref().map_or(Value::Null, dto::link)),
        "tile" => {
            let playable = opened(&text(&args, "id")?)?;
            let number = |name: &str| args.get(name).and_then(Value::as_f64).unwrap_or(0.0);
            let board = playable.stream.storyboard.as_ref();
            Ok(board.map_or(Value::Null, |board| dto::tile(&board.tile(number("at"), number("length")))))
        }
        other => Err(failure("args", format!("perintah tidak dikenal: {other}"))),
    }
}

fn topic(name: &str) -> Result<Topic, Value> {
    Ok(match name {
        "music" => Topic::Music,
        "gaming" => Topic::Gaming,
        "news" => Topic::News,
        "sports" => Topic::Sports,
        "live" => Topic::Live,
        other => return Err(failure("args", format!("topik tidak dikenal: {other}"))),
    })
}

fn filter(name: &str) -> Result<Filter, Value> {
    Ok(match name {
        "all" => Filter::All,
        "videos" => Filter::Videos,
        "channels" => Filter::Channels,
        "playlists" => Filter::Playlists,
        "live" => Filter::Live,
        "week" => Filter::ThisWeek,
        "long" => Filter::Long,
        other => return Err(failure("args", format!("saringan tidak dikenal: {other}"))),
    })
}

fn more(name: &str) -> Result<More, Value> {
    Ok(match name {
        "channel" => More::Channel,
        "search" => More::Search,
        "related" => More::Related,
        "playlist" => More::Playlist,
        "shorts" => More::Shorts,
        "account" => More::Account,
        other => return Err(failure("args", format!("asal lanjutan tidak dikenal: {other}"))),
    })
}

/// Isian teks `name` dari argumen, tidak boleh kosong.
fn text(args: &Value, name: &str) -> Result<String, Value> {
    args.get(name)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_owned)
        .ok_or_else(|| failure("args", format!("isian {name} kosong")))
}

fn failure(kind: &str, message: String) -> Value {
    json!({ "kind": kind, "message": message })
}

/// Galat mesin untuk Kotlin. `kind` menentukan kalimat yang ditampilkan.
/// Penolakan YouTube (`unplayable`) membawa `status` dan alasannya apa adanya,
/// yang bisa kosong.
fn error(err: Error) -> Value {
    let kind = match &err {
        Error::Unplayable { status, reason } => {
            return json!({ "kind": "unplayable", "status": status, "message": reason });
        }
        Error::Network(_) => "network",
        Error::SignedOut => "signed_out",
        Error::NoFormat => "no_format",
        Error::BadVideoId(_) => "args",
        Error::Status { .. } => "status",
        Error::Parse(_) => "parse",
        Error::Io(_) => "other",
    };
    failure(kind, err.to_string())
}

/// `site.bftx.video.Native.call(String, String): String?` di Kotlin.
#[unsafe(no_mangle)]
pub extern "system" fn Java_site_bftx_video_Native_call<'local>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
    method: JString<'local>,
    args: JString<'local>,
) -> jstring {
    let Ok(method) = env.get_string(&method).map(String::from) else { return std::ptr::null_mut() };
    let Ok(args) = env.get_string(&args).map(String::from) else { return std::ptr::null_mut() };
    let answer = call(&method, &args);
    env.new_string(answer).map(|text| text.into_raw()).unwrap_or(std::ptr::null_mut())
}

#[cfg(test)]
mod tests {
    use bftx_video_core::hls;
    use bftx_video_core::youtube::{Stream, parse_player};

    use super::*;

    fn answer(method: &str, args: &str) -> Value {
        serde_json::from_str(&call(method, args)).unwrap()
    }

    fn kind(method: &str, args: &str) -> String {
        answer(method, args)["error"]["kind"].as_str().unwrap_or("berhasil").to_owned()
    }

    #[test]
    fn bad_calls_answer_with_errors_without_network() {
        for (method, args) in [
            ("entah", "{}"),
            ("search", "bukan json"),
            ("search", r#"{"query": "  ", "filter": "all"}"#),
            ("search", r#"{"query": "a", "filter": "semua"}"#),
            ("topic", r#"{"topic": "masak"}"#),
            ("more", r#"{"from": "mana", "token": "x"}"#),
            ("uploads", r#"{"channels": "UCa"}"#),
            ("uploads", r#"{"channels": [], "memory": {"UCa": 7}}"#),
            ("open", r#"{"id": "bukan id"}"#),
            ("shorts_after", r#"{"id": "bukan id"}"#),
            ("captions", r#"{"id": "aaaaaaaaaaa", "track": 0}"#),
            ("tile", r#"{"id": "aaaaaaaaaaa", "at": 1}"#),
            ("mark", r#"{"kind": "liked", "id": "aaaaaaaaaaa"}"#),
            ("mark", r#"{"kind": "benci", "id": "aaaaaaaaaaa", "on": true}"#),
            ("is_newer", "{}"),
        ] {
            assert_eq!(kind(method, args), "args", "{method} {args}");
        }
    }

    #[test]
    fn channels_that_are_not_asked_keep_their_memory() {
        let kept = json!({ "UCa": { "asked": 5, "until": 4, "seen": ["a"], "waiting": { "b": 3 } } });
        let args = json!({ "channels": [], "memory": kept, "most": 60 }).to_string();
        assert_eq!(answer("uploads", &args)["ok"], json!({ "uploads": [], "fresh": [], "memory": kept }));
        // Kanal yang belum pernah dibaca dikirim Kotlin tanpa isi.
        let unread = answer("uploads", r#"{"channels": [], "memory": {"UCb": {}}}"#)["ok"]["memory"]["UCb"].clone();
        assert_eq!(unread, json!({ "asked": 0, "until": null, "seen": [], "waiting": {} }));
        assert_eq!(answer("uploads", r#"{"channels": []}"#)["ok"]["memory"], json!({}));
    }

    #[test]
    fn versions_are_compared_with_the_running_one() {
        assert_eq!(answer("is_newer", r#"{"version": "99.0.0"}"#)["ok"], true);
        assert_eq!(answer("is_newer", r#"{"version": "0.0.1"}"#)["ok"], false);
    }

    #[test]
    fn links_are_told_apart() {
        let link = |text: &str| answer("link", &json!({ "text": text }).to_string())["ok"].clone();
        assert_eq!(
            link("https://youtu.be/aqz-KE-bpKQ?t=90"),
            json!({ "kind": "video", "id": "aqz-KE-bpKQ", "start": 90, "short": false })
        );
        assert_eq!(link("https://www.youtube.com/shorts/aqz-KE-bpKQ")["short"], true);
        assert_eq!(link("https://www.youtube.com/@BlenderOfficial")["kind"], "handle");
        assert!(link("lagu 90-an").is_null());
    }

    #[test]
    fn addresses_of_an_opened_video_stay_here() {
        let player = json!({
            "playabilityStatus": { "status": "OK" },
            "streamingData": { "hlsManifestUrl": "https://manifest.contoh.test/index.m3u8" },
            "videoDetails": { "videoId": "aqz-KE-bpKQ", "title": "Judul", "author": "Kanal", "lengthSeconds": "635" },
            "storyboards": { "playerStoryboardSpecRenderer": {
                "spec": "https://i.contoh.test/sb/$L/$N.jpg?x=1|160#90#100#5#5#2000#M$M#rahasia" } },
            "captions": { "playerCaptionsTracklistRenderer": { "captionTracks": [
                { "baseUrl": "https://www.contoh.test/teks?ip=1", "name": { "simpleText": "Indonesia" }, "languageCode": "id" }] } },
        });
        let stream: Stream = parse_player(&player, "aqz-KE-bpKQ", "ua").unwrap();
        let list = r#"#EXTM3U
#EXT-X-MEDIA:URI="https://m.contoh.test/en.m3u8",TYPE=AUDIO,GROUP-ID="234",LANGUAGE="en",NAME="English - dubbed-auto",YT-EXT-AUDIO-CONTENT-ID="en.10"
#EXT-X-MEDIA:URI="https://m.contoh.test/id.m3u8",TYPE=AUDIO,GROUP-ID="234",LANGUAGE="id",NAME="Indonesia - original",YT-EXT-AUDIO-CONTENT-ID="id.4",YT-EXT-ABSOLUTE-LOUDNESS=-16.500
#EXT-X-STREAM-INF:BANDWIDTH=1,CODECS="avc1.4D401E,mp4a.40.2",RESOLUTION=640x360,AUDIO="234"
https://m.contoh.test/360.m3u8
"#;
        let master = hls::prepare(list, "https://manifest.contoh.test/index.m3u8").unwrap();
        let playable = Arc::new(Playable { stream, master });
        let mut shown = dto::playable(&playable);
        assert_eq!(
            shown["sounds"],
            json!([
                { "id": "id.4", "name": "Indonesia", "language": "id", "kind": "original", "loudness": -16.5 },
                { "id": "en.10", "name": "Inggris", "language": "en", "kind": "auto", "loudness": null },
            ])
        );
        let given = shown["master"].take();
        assert_eq!(
            given.as_str().map(|given| given.matches("TYPE=AUDIO").count()),
            Some(2),
            "semua suara untuk pemutar"
        );
        assert!(!shown.to_string().contains("contoh.test"), "{shown}");
        remember(playable);

        let tile = answer("tile", r#"{"id": "aqz-KE-bpKQ", "at": 13.0, "length": 635.0}"#)["ok"].clone();
        assert_eq!((tile["column"].as_u64(), tile["row"].as_u64()), (Some(1), Some(1)));
        assert!(tile["url"].as_str().unwrap().contains("M0.jpg"));
        assert_eq!(kind("captions", r#"{"id": "aqz-KE-bpKQ", "track": 4}"#), "args", "jalur yang tidak ada");
    }

    #[test]
    fn refusals_carry_the_words_of_youtube() {
        let refused = error(Error::Unplayable { status: "UNPLAYABLE".to_owned(), reason: "Tidak tersedia".to_owned() });
        assert_eq!(refused, json!({ "kind": "unplayable", "status": "UNPLAYABLE", "message": "Tidak tersedia" }));
        assert_eq!(error(Error::Network("putus".to_owned()))["kind"], "network");
        assert_eq!(error(Error::NoFormat)["kind"], "no_format");
        assert_eq!(error(Error::Status { code: 429, what: "beranda" })["kind"], "status");
    }

    #[test]
    fn session_needs_the_signing_cookie() {
        assert_eq!(kind("set_session", r#"{"cookies": [["PREF", "hl=id"]]}"#), "signed_out");
        assert_eq!(kind("set_session", r#"{"cookies": [["PREF"]]}"#), "args");
        assert!(answer("set_session", r#"{"cookies": null}"#)["ok"].is_null());
        assert_eq!(kind("account", ""), "signed_out", "belum masuk");
        assert_eq!(kind("mark", r#"{"kind": "liked", "id": "aaaaaaaaaaa", "on": true}"#), "signed_out");
    }
}
