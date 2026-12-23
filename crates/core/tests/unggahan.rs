//! Memeriksa unggahan kanal lewat umpannya, dengan server tiruan di komputer
//! ini. Umpan yang asli sering menolak alamat yang sama, bergantian dengan
//! isinya.

mod server;

use std::collections::HashMap;
use std::sync::Mutex;

use bftx_video_core::model::{Channel, Video};
use bftx_video_core::uploads::{Checked, Memory};
use bftx_video_core::{Engine, Error, time};
use serde_json::{Value, json};
use server::{Asked, Reply, Server, feed, hang_up, status, uploads_tab};

const FEED: &str = "feeds/videos.xml";
const HOUR: u64 = 3_600;

fn channel(id: &str) -> Channel {
    Channel { id: id.to_owned(), name: format!("Kanal {id}"), avatar: Some("foto".to_owned()), ..Channel::default() }
}

fn channels(count: usize) -> Vec<Channel> {
    (0..count).map(|number| channel(&format!("UC{number:02}"))).collect()
}

fn memory(channels: &[Channel]) -> Memory {
    let mut memory = Memory::default();
    memory.follow(channels.iter().map(|channel| channel.id.as_str()));
    memory
}

/// Kanal yang umpannya diminta.
fn asked_for(asked: &Asked) -> String {
    asked.query.trim_start_matches("channel_id=").to_owned()
}

fn paths(server: &Server) -> Vec<String> {
    server.take().into_iter().map(|asked| asked.path).collect()
}

fn ids(videos: &[Video]) -> Vec<&str> {
    videos.iter().map(|video| video.id.as_str()).collect()
}

/// Video di halaman kanal, yang umurnya dibulatkan.
fn card(id: &str, age: &str) -> Value {
    json!({ "richItemRenderer": { "content": { "videoRenderer": {
        "videoId": id,
        "title": { "simpleText": "Dari halaman kanal" },
        "lengthText": { "simpleText": "8.41" },
        "publishedTimeText": { "simpleText": age },
        "shortViewCountText": { "simpleText": "12 x ditonton" },
    } } } })
}

#[test]
fn a_refused_feed_is_asked_again() {
    let answers = Mutex::new(vec![503, 404, 200]);
    let server = Server::start(move |_| match answers.lock().unwrap().remove(0) {
        200 => feed(&[("aaaaaaaaaaa", "Satu", 1_798_000_000, 5)]).into(),
        code => status(code),
    });
    let videos = Engine::for_server(server.address()).youtube.latest("UCa").unwrap();
    assert_eq!((ids(&videos), videos[0].time()), (vec!["aaaaaaaaaaa"], Some(1_798_000_000)));
    let asked = server.take();
    assert_eq!(asked.len(), 3);
    assert!(asked.iter().all(|asked| asked.path == FEED && asked_for(asked) == "UCa" && !asked.signed()));
}

#[test]
fn a_feed_that_stays_refused_is_replaced_by_the_page() {
    let server = Server::start(|asked| match asked.path.as_str() {
        FEED => status(503),
        _ => uploads_tab(vec![card("aaaaaaaaaaa", "2 jam yang lalu"), card("bbbbbbbbbbb", "3 hari yang lalu")]).into(),
    });
    let engine = Engine::for_server(server.address());
    let followed = [channel("UCa")];
    let before = time::now();
    let checked = engine.youtube.uploads(&followed, memory(&followed), 9);
    let asked = server.take();
    assert_eq!(asked.iter().filter(|asked| asked.path == FEED).count(), 4);
    let page = asked.last().unwrap();
    assert_eq!((page.page(), page.text("/params")), ("UCa", "EgZ2aWRlb3PyBgQKAjoA"));

    let videos = &checked.uploads[0].videos;
    assert_eq!(ids(videos), ["aaaaaaaaaaa", "bbbbbbbbbbb"]);
    assert_eq!((videos[0].owner.name.as_str(), videos[0].owner.avatar.as_deref()), ("Kanal UCa", Some("foto")));
    let at = videos[0].time().expect("umurnya sudah menjadi waktu");
    assert!((before - 2 * HOUR..=time::now() - 2 * HOUR).contains(&at));
    assert!(checked.fresh.is_empty());
}

#[test]
fn a_channel_without_an_answer_is_left_out() {
    let server = Server::start(|asked| match asked.path.as_str() {
        FEED if asked_for(asked) == "UC01" => feed(&[]).into(),
        _ => status(404),
    });
    let engine = Engine::for_server(server.address());
    assert!(matches!(engine.youtube.latest("UC00"), Err(Error::Status { code: 404, .. })));
    let checked = engine.youtube.uploads(&channels(3), Memory::default(), 9);
    let answered: Vec<&str> = checked.uploads.iter().map(|uploads| uploads.channel.as_str()).collect();
    assert_eq!(answered, ["UC01"], "kanal yang kosong tetap menjawab");
}

#[test]
fn a_server_that_refuses_everyone_is_not_pestered() {
    let server = Server::start(|asked| match asked.path.as_str() {
        FEED => status(500),
        _ => uploads_tab(vec![card("aaaaaaaaaaa", "2 jam yang lalu")]).into(),
    });
    let checked = Engine::for_server(server.address()).youtube.uploads(&channels(30), Memory::default(), 99);
    assert_eq!(checked.uploads.len(), 30, "semuanya dibaca dari halaman kanal");
    let feeds = paths(&server).iter().filter(|path| *path == FEED).count();
    assert!((30..=80).contains(&feeds), "umpannya diminta {feeds} kali");

    let server = Server::start(|_| status(429));
    let checked = Engine::for_server(server.address()).youtube.uploads(&channels(30), Memory::default(), 99);
    assert!(checked.uploads.is_empty());
    let asked = paths(&server);
    assert!(asked.len() <= 12, "diminta {} kali setelah ditolak karena terlalu sering", asked.len());
    assert!(asked.iter().all(|path| path == FEED));
}

#[test]
fn a_dead_connection_stops_the_round() {
    let server = Server::start(|_| hang_up());
    let followed = channels(60);
    let known = memory(&followed);
    let checked = Engine::for_server(server.address()).youtube.uploads(&followed, known.clone(), 99);
    assert_eq!(checked, Checked { memory: known, ..Checked::default() }, "ingatannya tidak berubah");
    let asked = paths(&server);
    assert!(asked.len() <= 40, "diminta {} kali", asked.len());
}

#[test]
fn news_is_told_once_and_premieres_when_they_start() {
    let now = time::now();
    let world: &'static Mutex<HashMap<&str, Value>> = Box::leak(Box::default());
    let answer = move |asked: &Asked| -> Reply {
        let world = world.lock().unwrap();
        match asked.path.as_str() {
            FEED => world.get(asked_for(asked).as_str()).cloned().unwrap_or_else(|| feed(&[])).into(),
            "player" => world["player"].clone().into(),
            other => panic!("{other} tidak perlu diminta"),
        }
    };
    let set = |key: &'static str, value: Value| world.lock().unwrap().insert(key, value);
    let server = Server::start(answer);
    let youtube = Engine::for_server(server.address()).youtube;
    let followed = channels(2);

    let old = ("lamalamalam", "Lama", now - 50 * HOUR, 900);
    set("UC00", feed(&[old]));
    let first = youtube.uploads(&followed, memory(&followed), 9);
    assert_eq!((first.uploads.len(), first.fresh.len()), (2, 0), "pertama kali hanya dicatat");

    // Satu video biasa, dan satu yang baru terdaftar.
    let offline = json!({ "playabilityStatus": { "status": "LIVE_STREAM_OFFLINE", "reason": "Dimulai dalam 2 jam" } });
    set("player", offline);
    let premiere = ("perdanaperd", "Perdana", now - 60, 0);
    set("UC00", feed(&[premiere, ("barubarubar", "Baru", now - 120, 3), old]));
    set("UC01", feed(&[("tetanggatet", "Tetangga", now - 30, 8)]));
    server.take();
    let second = youtube.uploads(&followed, first.memory, 9);
    assert_eq!(ids(&second.fresh), ["tetanggatet", "barubarubar"], "dari yang terbaru");
    assert_eq!(second.fresh[1].owner.name, "Kanal UC00");
    assert_eq!(second.uploads.iter().map(|uploads| uploads.videos.len()).sum::<usize>(), 4);
    assert!(paths(&server).contains(&"player".to_owned()));

    // Setelah mulai, videonya punya alamat.
    set(
        "player",
        json!({
            "playabilityStatus": { "status": "OK" },
            "streamingData": { "hlsManifestUrl": "https://manifest.contoh.test/index.m3u8" },
            "videoDetails": { "videoId": "perdanaperd", "title": "Perdana", "author": "Kanal", "lengthSeconds": "60" },
        }),
    );
    let third = youtube.uploads(&followed, second.memory, 9);
    assert_eq!(ids(&third.fresh), ["perdanaperd"]);
    let fourth = youtube.uploads(&followed, third.memory, 9);
    assert!(fourth.fresh.is_empty());
}
