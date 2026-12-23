//! Alur menonton Shorts di aplikasi, dari deretan yang dipilih YouTube sampai
//! halamannya ditinggalkan, dengan server tiruan di komputer ini. Tidak ada
//! yang digambar dan tidak ada yang diputar: server ini menolak memberi alamat
//! videonya. Semua isinya rekaan.

#[path = "../../core/tests/server/mod.rs"]
mod server;

use std::path::PathBuf;
use std::thread;
use std::time::{Duration, Instant};

use bftx_video_app::App;
use bftx_video_app::reel::Reel;
use bftx_video_app::store::Store;
use bftx_video_app::view::{Action, Load, Route};
use bftx_video_core::Engine;
use bftx_video_core::model::{More, Video};
use eframe::egui;
use serde_json::{Value, json};
use server::{Asked, Reply, Server, continued, known, status};

fn short(id: &str) -> Video {
    Video { id: id.to_owned(), short: true, ..Video::default() }
}

fn reel_entries(ids: &[&str], more: &str) -> Value {
    let entries: Vec<Value> =
        ids.iter().map(|id| json!({ "command": { "reelWatchEndpoint": { "videoId": id } } })).collect();
    json!({ "entries": entries, "continuationEndpoint": { "continuationCommand": { "token": more } } })
}

/// Kartu Shorts di halaman kanal.
fn card(id: &str) -> Value {
    json!({ "richItemRenderer": { "content": { "shortsLockupViewModel": {
        "onTap": { "innertubeCommand": { "reelWatchEndpoint": { "videoId": id } } },
        "overlayMetadata": { "primaryText": { "content": format!("Shorts {id}") } },
    } } } })
}

/// Yang diminta: halaman dan isian pentingnya.
fn subject(asked: &Asked) -> String {
    let field = |pointer: &str| asked.text(pointer).to_owned();
    match asked.path.as_str() {
        "reel/reel_item_watch" => "awal".to_owned(),
        "reel/reel_watch_sequence" => format!("deretan {}{}", field("/sequenceParams"), field("/continuation")),
        "browse" => format!("browse {}{}", field("/browseId"), field("/continuation")),
        path => format!("{path} {}", field("/videoId")),
    }
}

fn answer(asked: &Asked) -> Reply {
    let answer = match subject(asked).as_str() {
        "awal" => json!({
            "replacementEndpoint": { "reelWatchEndpoint": { "videoId": "pilihan--01" } },
            "sequenceContinuation": "P1",
        }),
        "deretan P1" => reel_entries(&["pilihan--01", "pilihan--02", "pilihan--03", "pilihan--04"], "P2"),
        "deretan P2" => reel_entries(&["pilihan--05", "pilihan--06", "pilihan--07"], "P3"),
        "deretan P3" => return status(500),
        subject if subject.starts_with("deretan ") => reel_entries(&["sesudah--01", "sesudah--02"], "S2"),
        "browse KANAL2" => continued(vec![card("kanal----03"), card("kanal----04")]),
        subject if subject.starts_with("player ") => {
            json!({ "playabilityStatus": { "status": "ERROR", "reason": "Video tidak tersedia" } })
        }
        _ => json!({}),
    };
    known(answer, false).into()
}

/// Aplikasi dengan server dan folder datanya sendiri.
struct Scene {
    app: App,
    ctx: egui::Context,
    server: Server,
    folder: PathBuf,
}

impl Drop for Scene {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.folder);
    }
}

impl Scene {
    fn new(name: &str) -> Scene {
        let folder = std::env::temp_dir().join(format!("bftx-video-shorts-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        let server = Server::start(answer);
        let ctx = egui::Context::default();
        let app = App::with_engine(&ctx, Engine::for_server(server.address()), Store::at(folder.clone()), None);
        let mut scene = Scene { app, ctx, server, folder };
        scene.until("topik", |scene| !scene.app.topics().values().any(Load::is_loading));
        scene.server.take();
        scene
    }

    fn until(&mut self, what: &str, done: impl Fn(&Scene) -> bool) {
        let limit = Instant::now() + Duration::from_secs(10);
        loop {
            self.app.tick(&self.ctx);
            if done(self) {
                return;
            }
            assert!(Instant::now() < limit, "terlalu lama menunggu {what}, yang diminta {:?}", self.asked(""));
            thread::sleep(Duration::from_millis(2));
        }
    }

    fn press(&mut self, action: Action) {
        self.app.perform(action);
    }

    /// Yang diminta sejak terakhir diambil dan diawali `start`.
    fn asked(&self, start: &str) -> Vec<String> {
        self.server.seen().iter().map(subject).filter(|asked| asked.starts_with(start)).collect()
    }

    fn reel(&self) -> &Reel {
        self.app.reel().expect("halaman Shorts sedang dibuka")
    }

    /// Isi deretannya, dan yang sedang ditonton.
    fn videos(&self) -> (Vec<&str>, usize) {
        let reel = self.reel();
        (reel.videos.iter().map(|video| video.id.as_str()).collect(), reel.index)
    }

    fn watched(&self) -> Option<&str> {
        self.app.watching().map(|watching| watching.video.id.as_str())
    }
}

#[test]
fn youtube_chooses_until_the_sequence_is_long_enough() {
    let mut scene = Scene::new("pilihan");
    scene.press(Action::BrowseShorts);
    assert_eq!(*scene.app.route(), Route::Shorts(1));
    assert!(scene.reel().videos.is_empty() && scene.reel().search.is_loading());
    // Yang pertama langsung dibuka, sisanya menyusul.
    scene.until("Shorts pertama", |scene| scene.watched() == Some("pilihan--01"));
    scene.until("lanjutannya", |scene| scene.videos().0.len() == 7);
    assert_eq!(scene.asked("awal").len() + scene.asked("deretan").len(), 3, "{:?}", scene.asked(""));
    scene.until("alamatnya", |scene| !scene.asked("player pilihan--01").is_empty());

    // Hampir di ujung, lanjutannya diminta lagi. Yang gagal dicoba lagi saat
    // digeser berikutnya, dan yang sudah ada tetap bisa ditonton.
    scene.press(Action::Next);
    scene.press(Action::Next);
    assert_eq!((scene.watched(), scene.videos().1), (Some("pilihan--03"), 2));
    scene.until("lanjutan yang gagal", |scene| matches!(scene.reel().search, Load::Failed { .. }));
    assert_eq!(scene.videos().0.len(), 7);
    let before = scene.asked("deretan P3").len();
    scene.press(Action::Next);
    scene.until("dicoba lagi", |scene| scene.asked("deretan").len() > before + 2);
    assert_eq!(scene.watched(), Some("pilihan--04"));
    scene.press(Action::Previous);
    assert_eq!((scene.watched(), scene.videos().1), (Some("pilihan--03"), 2));
}

#[test]
fn passing_quickly_asks_only_about_the_last_one() {
    let mut scene = Scene::new("cepat");
    let list = ["aaaaaaaaa01", "aaaaaaaaa02", "aaaaaaaaa03", "aaaaaaaaa04"].map(short).to_vec();
    scene.press(Action::WatchShorts { videos: list, index: 0, more: None });
    for _ in 0..3 {
        scene.press(Action::Next);
    }
    assert_eq!(scene.watched(), Some("aaaaaaaaa04"));
    scene.until("keterangannya", |scene| scene.app.watching().is_some_and(|watching| !watching.details.is_loading()));
    assert_eq!(scene.asked("next "), ["next aaaaaaaaa04"], "yang dilewati tidak ikut ditanyakan");
}

#[test]
fn leaving_the_page_stops_and_coming_back_resumes() {
    let mut scene = Scene::new("kembali");
    let list = ["aaaaaaaaa01", "aaaaaaaaa02", "aaaaaaaaa03"].map(short).to_vec();
    scene.press(Action::Go(Route::Library));
    scene.press(Action::WatchShorts { videos: list, index: 1, more: None });
    assert_eq!((scene.app.route(), scene.watched()), (&Route::Shorts(1), Some("aaaaaaaaa02")));
    scene.press(Action::Next);
    scene.press(Action::Go(Route::Settings));
    assert_eq!(scene.watched(), None, "tidak ada yang tetap jalan di pojok");
    scene.press(Action::Back);
    assert_eq!((scene.app.route(), scene.watched()), (&Route::Shorts(1), Some("aaaaaaaaa03")));
    // Kembali sekali lagi ke tempat asalnya, bukan ke Shorts sebelumnya.
    scene.press(Action::Back);
    assert_eq!((scene.app.route(), scene.watched()), (&Route::Library, None));

    // Tombol di sisi kiri membuka deretan yang baru.
    scene.press(Action::BrowseShorts);
    assert_eq!(*scene.app.route(), Route::Shorts(2));
    // Menutup videonya dengan membuka video lain juga meninggalkan deretannya.
    let video = Video { id: "panjang--01".to_owned(), ..Video::default() };
    scene.press(Action::Watch { video, from: None });
    assert_eq!((scene.app.route(), scene.watched()), (&Route::Watch("panjang--01".to_owned()), Some("panjang--01")));
    scene.press(Action::Go(Route::Home));
    assert_eq!(scene.watched(), Some("panjang--01"), "video biasa tetap jalan di pojok");
    scene.press(Action::BrowseShorts);
    scene.until("Shorts pertama", |scene| scene.watched() == Some("pilihan--01"));
}

#[test]
fn only_the_open_video_is_repeated() {
    let mut scene = Scene::new("berulang");
    let long = |id: &str| Action::Watch { video: Video { id: id.to_owned(), ..Video::default() }, from: None };
    scene.press(long("panjang--01"));
    scene.press(Action::SetRepeat(true));
    // Mengecilkannya, membuka halamannya lagi, dan mencoba lagi tidak
    // mengganti videonya.
    for action in [Action::Shrink, long("panjang--01"), Action::RetryVideo] {
        scene.press(action);
        assert!(scene.app.repeat());
    }
    scene.press(long("panjang--02"));
    assert!(!scene.app.repeat(), "video lain diputar sekali");
    scene.press(Action::SetRepeat(true));
    scene.press(Action::WatchShorts { videos: vec![short("aaaaaaaaa01")], index: 0, more: None });
    assert!(!scene.app.repeat());
}

#[test]
fn a_channel_list_comes_before_what_youtube_chooses() {
    let mut scene = Scene::new("kanal");
    let more = Some((More::Channel, "KANAL2".to_owned()));
    let list = vec![short("kanal----01"), short("kanal----02")];
    scene.press(Action::WatchShorts { videos: list, index: 1, more });
    scene.until("sisanya", |scene| scene.videos().0.len() == 6);
    let expected = ["kanal----01", "kanal----02", "kanal----03", "kanal----04", "sesudah--01", "sesudah--02"].to_vec();
    assert_eq!(scene.videos(), (expected, 1));
    assert_eq!(scene.asked("browse KANAL2").len(), 1);
}

#[test]
fn links_to_shorts_open_the_shorts_page() {
    let mut scene = Scene::new("tautan");
    scene.press(Action::OpenLink("https://www.youtube.com/shorts/tautan---01".to_owned()));
    assert_eq!((scene.app.route(), scene.watched()), (&Route::Shorts(1), Some("tautan---01")));
    // Yang ditempel di kolom cari juga.
    scene.press(Action::Search("https://youtube.com/shorts/tautan---02?feature=share".to_owned()));
    assert_eq!((scene.app.route(), scene.watched()), (&Route::Shorts(2), Some("tautan---02")));
    scene.until("sesudahnya", |scene| scene.videos().0.len() > 1);
}

#[test]
fn a_failed_search_can_be_repeated() {
    let folder = std::env::temp_dir().join(format!("bftx-video-shorts-ulang-{}", std::process::id()));
    let mut scene = Scene::new("ulang");
    // Server yang tidak menjawab apa-apa.
    let ctx = egui::Context::default();
    scene.app = App::with_engine(&ctx, Engine::for_server("http://127.0.0.1:9"), Store::at(folder), None);
    scene.press(Action::BrowseShorts);
    scene.until("kegagalannya", |scene| matches!(scene.reel().search, Load::Failed { offline: true, .. }));
    assert_eq!(scene.watched(), None);
    scene.press(Action::Retry);
    assert!(scene.reel().search.is_loading());
}
