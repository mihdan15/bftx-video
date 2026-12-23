//! Permintaan alamat video dan kanal, diperiksa dengan server tiruan di
//! komputer ini: klien mana yang ditanya, dan apa yang disampaikan kalau
//! YouTube menolak.

mod server;

use bftx_video_core::youtube::Stream;
use bftx_video_core::{Engine, Error};
use serde_json::{Value, json};
use server::{Asked, Reply, Server, hang_up, status};

const VIDEO: &str = "aaaaaaaaaaa";
/// Alasan klien visionOS untuk video anak.
const REASON: &str = "Video ini tidak tersedia";

fn client(asked: &Asked) -> &str {
    asked.text("/context/client/clientName")
}

/// Videonya boleh diputar. Nama klien yang bertanya ditulis di alamatnya.
fn allowed(asked: &Asked) -> Value {
    json!({
        "playabilityStatus": { "status": "OK" },
        "streamingData": { "hlsManifestUrl": format!("https://manifest.contoh.test/{}", client(asked)) },
        "videoDetails": { "videoId": VIDEO, "title": "Judul", "author": "Kanal", "lengthSeconds": "600" },
    })
}

fn refused(status: &str, reason: &str) -> Value {
    json!({ "playabilityStatus": { "status": status, "reason": reason } })
}

/// Jawaban dengan subtitle dan gambar pratinjau.
fn with_extras(mut answer: Value) -> Value {
    answer["captions"] = json!({ "playerCaptionsTracklistRenderer": { "captionTracks": [
        { "baseUrl": "https://www.youtube.com/api/timedtext?v=a", "name": { "simpleText": "Melayu" }, "languageCode": "ms" },
    ] } });
    answer["storyboards"] = json!({ "playerStoryboardSpecRenderer": {
        "spec": "https://i.contoh.test/$L/$N.jpg?sqp=x|160#90#60#5#5#5000#M$M#tanda",
    } });
    answer
}

/// Menanyakan videonya sekali, dengan nama klien yang ditanya. Dua yang
/// terakhir ditanya bersamaan, jadi urutannya disamakan.
fn stream(answer: impl Fn(&Asked) -> Reply + Send + Sync + 'static) -> (Result<Stream, Error>, Vec<String>) {
    let server = Server::start(answer);
    let outcome = Engine::for_server(server.address()).youtube.stream(VIDEO);
    let asked = server.take();
    for asked in &asked {
        assert_eq!((asked.path.as_str(), asked.text("/videoId")), ("player", VIDEO));
        assert!(!asked.signed(), "alamat video diminta tanpa akun");
        let same = |header: &str, field: &str| {
            assert_eq!(asked.header(header), Some(asked.text(&format!("/context/client/{field}"))), "{header}");
        };
        same("User-Agent", "userAgent");
        same("X-YouTube-Client-Version", "clientVersion");
    }
    let mut names: Vec<String> = asked.iter().map(|asked| client(asked).to_owned()).collect();
    if let Some(rest) = names.get_mut(1..) {
        rest.sort();
    }
    (outcome, names)
}

/// Klien visionOS menolak, dan `other` menjawab untuk klien lain.
fn refused_first(
    other: impl Fn(&Asked) -> Reply + Send + Sync + 'static,
) -> impl Fn(&Asked) -> Reply + Send + Sync + 'static {
    move |asked| if client(asked) == "VISIONOS" { refused("UNPLAYABLE", REASON).into() } else { other(asked) }
}

/// Alasan yang disampaikan ke pengguna.
fn reason(outcome: Result<Stream, Error>) -> (String, String) {
    match outcome {
        Err(Error::Unplayable { status, reason }) => (status, reason),
        other => panic!("seharusnya ditolak, hasilnya {other:?}"),
    }
}

#[test]
fn a_regular_video_is_asked_once() {
    let (outcome, asked) = stream(|asked| with_extras(allowed(asked)).into());
    let stream = outcome.unwrap();
    assert_eq!(asked, ["VISIONOS"]);
    assert_eq!(stream.manifest, "https://manifest.contoh.test/VISIONOS");
    assert_eq!((stream.captions.len(), stream.storyboard.is_some()), (1, true));
}

#[test]
fn a_video_for_kids_comes_from_the_second_client() {
    let (outcome, asked) = stream(refused_first(|asked| match client(asked) {
        "IOS_PRODUCER" => allowed(asked).into(),
        // Yang ini alamat videonya tidak dipakai.
        _ => with_extras(allowed(asked)).into(),
    }));
    let stream = outcome.unwrap();
    assert_eq!(asked, ["VISIONOS", "IOS", "IOS_PRODUCER"]);
    assert_eq!(stream.manifest, "https://manifest.contoh.test/IOS_PRODUCER");
    assert!(stream.user_agent.starts_with("com.google.ios.youtubeproducer/"), "{}", stream.user_agent);
    assert_eq!((stream.title.as_str(), stream.seconds), ("Judul", Some(600)));
    assert_eq!((stream.captions.len(), stream.storyboard.is_some()), (1, true));
}

#[test]
fn a_video_for_kids_plays_without_its_subtitles() {
    let (outcome, _) = stream(refused_first(|asked| match client(asked) {
        "IOS_PRODUCER" => allowed(asked).into(),
        _ => status(400),
    }));
    let stream = outcome.unwrap();
    assert_eq!((stream.captions.len(), stream.storyboard), (0, None));
}

#[test]
fn a_video_nobody_may_play_keeps_its_first_reason() {
    let both = |second: fn(&Asked) -> Reply| {
        let (outcome, asked) = stream(refused_first(second));
        assert_eq!(asked, ["VISIONOS", "IOS", "IOS_PRODUCER"]);
        reason(outcome)
    };
    let first = ("UNPLAYABLE".to_owned(), REASON.to_owned());
    assert_eq!(both(|_| refused("UNPLAYABLE", "Perbarui aplikasinya").into()), first);
    assert_eq!(both(|_| status(400)), first, "klien kedua tidak diterima lagi");
    assert_eq!(both(|_| json!({ "playabilityStatus": { "status": "OK" } }).into()), first, "tanpa daftar HLS");
}

#[test]
fn only_that_kind_of_refusal_is_asked_again() {
    let (outcome, asked) = stream(|_| refused("ERROR", REASON).into());
    assert_eq!((reason(outcome).0.as_str(), asked), ("ERROR", vec!["VISIONOS".to_owned()]));

    // Batas usia: ditanya ulang hanya dengan pengenal pengunjung yang baru.
    let (outcome, asked) = stream(|_| {
        let mut answer = refused("LOGIN_REQUIRED", "Login untuk konfirmasi usia Anda");
        answer["responseContext"] = json!({ "visitorData": "PENGUNJUNG" });
        answer.into()
    });
    assert_eq!(reason(outcome).0, "LOGIN_REQUIRED");
    assert_eq!(asked, ["VISIONOS", "VISIONOS"]);
}

#[test]
fn a_broken_connection_is_not_a_refusal() {
    let (outcome, _) = stream(refused_first(|_| hang_up()));
    assert!(matches!(outcome, Err(Error::Network(_))), "{outcome:?}");
}

#[test]
fn the_visitor_is_asked_for_once() {
    let server = Server::start(|asked| {
        let known = asked.text("/context/client/visitorData") == "PENGUNJUNG";
        assert_eq!(known, asked.header("X-Goog-Visitor-Id") == Some("PENGUNJUNG"));
        if !known {
            let mut answer = refused("LOGIN_REQUIRED", "Login untuk mengonfirmasi bahwa Anda bukan bot");
            answer["responseContext"] = json!({ "visitorData": "PENGUNJUNG" });
            return answer.into();
        }
        match client(asked) {
            "VISIONOS" if asked.text("/videoId") != VIDEO => refused("UNPLAYABLE", REASON).into(),
            _ => allowed(asked).into(),
        }
    });
    let youtube = Engine::for_server(server.address()).youtube;
    youtube.stream(VIDEO).unwrap();
    assert_eq!(server.take().len(), 2, "permintaan pertama sekaligus meminta pengenal");
    youtube.stream(VIDEO).unwrap();
    assert_eq!(server.take().len(), 1);
    assert_eq!(youtube.stream("bbbbbbbbbbb").unwrap().manifest, "https://manifest.contoh.test/IOS_PRODUCER");
    assert_eq!(server.take().len(), 3, "klien kedua memakai pengenal yang sama");
}

#[test]
fn a_channel_name_can_lead_to_an_older_address() {
    let server = Server::start(|asked| {
        let endpoint = match asked.text("/url") {
            "https://www.youtube.com/@baru" => json!({ "browseEndpoint": { "browseId": "UCbaru" } }),
            "https://www.youtube.com/@lama" => json!({ "urlEndpoint": { "url": "https://www.youtube.com/c/lama" } }),
            "https://www.youtube.com/c/lama" => json!({ "browseEndpoint": { "browseId": "UClama" } }),
            "https://www.youtube.com/@berputar" => {
                json!({ "urlEndpoint": { "url": "https://www.youtube.com/@berputar" } })
            }
            _ => json!({}),
        };
        json!({ "endpoint": endpoint }).into()
    });
    let youtube = Engine::for_server(server.address()).youtube;
    for (name, id, requests) in
        [("@baru", Some("UCbaru"), 1), ("@lama", Some("UClama"), 2), ("@berputar", None, 2), ("@kosong", None, 1)]
    {
        assert_eq!(youtube.resolve(name).ok().as_deref(), id, "{name}");
        assert_eq!(server.take().len(), requests, "{name}");
    }
}
