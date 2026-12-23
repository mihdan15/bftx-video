//! Kabar yang dicari aplikasi sendiri selama berjalan: versi barunya, dan
//! unggahan baru dari kanal yang diikuti. Servernya tiruan di komputer ini,
//! tidak ada yang digambar, dan semua isinya rekaan.

#[path = "../../core/tests/server/mod.rs"]
mod server;

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use bftx_video_app::App;
use bftx_video_app::store::{Library, Settings, Store};
use bftx_video_app::toast::Notice;
use bftx_video_app::view::{Action, Route, UpdateState};
use bftx_video_core::model::Channel;
use bftx_video_core::{Engine, time, update};
use eframe::egui;
use serde_json::json;
use server::{Asked, Reply, Server, feed, status};

const RELEASE: &str = "repos/mihdan15/bftx-video/releases/latest";
const FEED: &str = "feeds/videos.xml";
const HOUR: u64 = 3_600;

/// Yang dijawab server.
#[derive(Default)]
struct World {
    /// Tanda rilis terakhir di GitHub. Kosong berarti servernya sedang rusak.
    release: Option<&'static str>,
    /// Unggahan tiap kanal, dari yang terbaru: ID video dan kapan diunggah.
    /// Kanal yang tidak ada di sini tidak menjawab.
    uploads: BTreeMap<&'static str, Vec<(&'static str, u64)>>,
}

impl World {
    fn releasing(tag: &'static str) -> World {
        World { release: Some(tag), ..World::default() }
    }

    /// Dua kanal, yang satu belum punya video.
    fn with_channels() -> World {
        let uploads = BTreeMap::from([("UCa", vec![("lama-----01", time::now() - 25 * HOUR)]), ("UCb", Vec::new())]);
        World { uploads, ..World::default() }
    }

    fn upload(&mut self, channel: &'static str, video: &'static str) {
        self.uploads.entry(channel).or_default().insert(0, (video, time::now() - 60));
    }
}

fn answer(world: &World, asked: &Asked) -> Reply {
    match asked.path.as_str() {
        RELEASE => world.release.map_or_else(|| status(503), |tag| json!({ "tag_name": tag }).into()),
        FEED => match world.uploads.get(asked.query.trim_start_matches("channel_id=")) {
            Some(uploads) => {
                let videos: Vec<_> = uploads.iter().map(|(id, at)| (*id, *id, *at, 12)).collect();
                feed(&videos).into()
            }
            None => status(404),
        },
        _ => json!({}).into(),
    }
}

fn channel(id: &str) -> Channel {
    Channel { id: id.to_owned(), name: format!("Kanal {id}"), ..Channel::default() }
}

/// Hanya unggahan yang diperiksa, dan yang baru diberitahukan.
fn ringing() -> Settings {
    Settings { check_updates: false, notify: true, ..Settings::default() }
}

/// Aplikasi dengan server dan folder datanya sendiri.
struct Scene {
    app: App,
    ctx: egui::Context,
    world: Arc<Mutex<World>>,
    server: Server,
    folder: PathBuf,
}

impl Drop for Scene {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.folder);
    }
}

impl Scene {
    /// Aplikasi yang melanggani semua kanal di `world`.
    fn new(name: &str, settings: Settings, world: World) -> Scene {
        let folder = std::env::temp_dir().join(format!("bftx-video-kabar-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        let store = Store::at(folder.clone());
        store.save_settings(&settings).unwrap();
        let mut library = Library::default();
        for id in world.uploads.keys() {
            library.lists.set_following(&channel(id), true);
        }
        store.save_library(&library).unwrap();
        let world = Arc::new(Mutex::new(world));
        let for_server = Arc::clone(&world);
        let server = Server::start(move |asked| answer(&for_server.lock().unwrap(), asked));
        let ctx = egui::Context::default();
        let app = App::with_engine(&ctx, Engine::for_server(server.address()), Store::at(folder.clone()), None);
        Scene { app, ctx, world, server, folder }
    }

    /// Seperti [`Scene::new`], setelah kanal-kanalnya selesai dibaca untuk
    /// pertama kali.
    fn read(name: &str, settings: Settings) -> Scene {
        let mut scene = Scene::new(name, settings, World::with_channels());
        scene.answered();
        scene
    }

    /// Menunggu pemeriksaan kanal yang sedang berjalan.
    fn answered(&mut self) {
        assert!(self.app.is_checking());
        self.until("jawaban kanalnya", |scene| !scene.app.is_checking());
    }

    fn check(&mut self) {
        self.app.check_now();
        self.answered();
    }

    /// Judul semua notifikasi yang sudah dibuat.
    fn told(&self) -> Vec<String> {
        self.app.notices().iter().map(Notice::title).collect()
    }

    fn unseen(&self) -> usize {
        self.app.news().unseen.len()
    }

    /// Menutup aplikasi lalu membukanya lagi.
    fn reopen(&mut self) {
        self.reopen_after(|_| {});
    }

    /// Seperti [`Scene::reopen`], dengan `change` mengubah berkasnya selama
    /// aplikasi tertutup.
    fn reopen_after(&mut self, change: impl FnOnce(&Store)) {
        self.app.save();
        change(&Store::at(self.folder.clone()));
        let engine = Engine::for_server(self.server.address());
        self.app = App::with_engine(&self.ctx, engine, Store::at(self.folder.clone()), None);
    }

    fn until(&mut self, what: &str, done: impl Fn(&Scene) -> bool) {
        let limit = Instant::now() + Duration::from_secs(10);
        loop {
            self.app.tick(&self.ctx);
            if done(self) {
                return;
            }
            let asked: Vec<String> = self.server.seen().into_iter().map(|asked| asked.path).collect();
            assert!(Instant::now() < limit, "terlalu lama menunggu {what}, yang diminta {asked:?}");
            thread::sleep(Duration::from_millis(2));
        }
    }

    /// Menjalankan aplikasinya sebentar, untuk memastikan sesuatu tidak
    /// terjadi.
    fn linger(&mut self) {
        let until = Instant::now() + Duration::from_millis(150);
        while Instant::now() < until {
            self.app.tick(&self.ctx);
            thread::sleep(Duration::from_millis(5));
        }
    }

    /// Berapa kali `path` diminta sejak aplikasi pertama dibuka.
    fn asked(&self, path: &str) -> usize {
        self.server.seen().iter().filter(|asked| asked.path == path).count()
    }

    fn change(&self, change: impl FnOnce(&mut World)) {
        change(&mut self.world.lock().unwrap());
    }
}

#[test]
fn a_new_version_is_found_once_a_day() {
    let mut scene = Scene::new("versi", Settings::default(), World::releasing("v99.1.0"));
    assert_eq!(*scene.app.update(), UpdateState::Unknown);
    let newer = UpdateState::Newer("99.1.0".to_owned());
    scene.until("versi baru", |scene| *scene.app.update() == newer);
    let settings = Store::at(scene.folder.clone()).load_settings();
    assert_eq!(settings.update_found.as_deref(), Some("99.1.0"));
    assert!(time::now() - settings.update_checked < 60);
    let request = scene.server.seen().into_iter().find(|asked| asked.path == RELEASE).unwrap();
    assert_eq!(request.header("User-Agent"), Some(format!("BFTX-Video/{}", update::RUNNING).as_str()));
    assert!(!request.signed());

    // Sepanjang hari itu tidak ditanyakan lagi, juga setelah dibuka ulang, dan
    // versi barunya langsung diketahui.
    scene.reopen();
    assert_eq!(*scene.app.update(), newer);
    scene.linger();
    assert_eq!(scene.asked(RELEASE), 1);

    // Tombolnya bertanya kapan saja. Yang sudah diketahui tetap tampil selama
    // itu.
    scene.change(|world| world.release = Some("v99.2.0"));
    scene.app.perform(Action::CheckUpdate);
    assert_eq!(*scene.app.update(), newer);
    scene.until("versi yang lebih baru", |scene| *scene.app.update() == UpdateState::Newer("99.2.0".to_owned()));
}

#[test]
fn a_day_later_the_version_is_asked_again() {
    let yesterday = time::now() - 25 * 3600;
    let settings =
        Settings { update_checked: yesterday, update_found: Some("0.0.1".to_owned()), ..Settings::default() };
    let mut scene = Scene::new("besoknya", settings, World::default());
    assert_eq!(*scene.app.update(), UpdateState::Unknown, "yang ditemukan kemarin lebih lama");

    // Gagal: tidak dicoba terus-menerus, dan tanggal pencariannya tidak maju.
    scene.until("gagal", |scene| *scene.app.update() == UpdateState::Failed);
    scene.linger();
    assert_eq!(scene.asked(RELEASE), 1);
    assert_eq!(scene.app.settings().update_checked, yesterday);

    let running: &'static str = Box::leak(format!("v{}", update::RUNNING).into_boxed_str());
    scene.change(|world| world.release = Some(running));
    scene.app.perform(Action::CheckUpdate);
    assert_eq!(*scene.app.update(), UpdateState::Checking);
    scene.until("jawabannya", |scene| *scene.app.update() == UpdateState::Latest);
}

#[test]
fn a_new_upload_is_told_once() {
    let mut scene = Scene::read("unggahan", ringing());
    let latest = |scene: &Scene| scene.app.lists().latest.iter().map(|video| video.id.clone()).collect::<Vec<_>>();
    assert_eq!(latest(&scene), ["lama-----01"]);
    assert_eq!((scene.told().len(), scene.unseen()), (0, 0), "video yang lama bukan kabar");

    scene.change(|world| world.upload("UCb", "baru-----01"));
    scene.check();
    assert_eq!((scene.told(), scene.unseen()), (vec!["baru-----01".to_owned()], 1));
    assert_eq!(latest(&scene), ["baru-----01", "lama-----01"]);
    assert_eq!(scene.app.notices()[0].detail(), "Kanal UCb");
    scene.check();
    assert_eq!((scene.told().len(), scene.unseen()), (1, 1));

    // Jumlahnya bertahan sampai halaman Langganan dibuka.
    scene.reopen();
    assert_eq!((scene.told().len(), scene.unseen()), (0, 1));
    scene.app.perform(Action::Go(Route::Subscriptions));
    assert_eq!(scene.unseen(), 0);
    scene.reopen();
    assert_eq!(scene.unseen(), 0);

    // Yang sudah ditonton di aplikasi ini tidak dikabarkan.
    scene.reopen_after(|store| {
        let mut library = store.load_library();
        let watched = bftx_video_core::model::Video { id: "ditonton-01".to_owned(), ..Default::default() };
        library.watched(&watched, 20, 600, time::now());
        store.save_library(&library).unwrap();
    });
    scene.change(|world| world.upload("UCa", "ditonton-01"));
    scene.check();
    assert_eq!((scene.told().len(), scene.unseen(), latest(&scene).len()), (0, 0, 3));
}

#[test]
fn one_channel_can_ring_alone() {
    let mut scene = Scene::read("lonceng", Settings { notify: false, ..ringing() });
    assert_eq!(scene.asked(FEED), 2);
    assert!(scene.app.news().memory.is_empty());

    // Kanalnya langsung dibaca, supaya unggahan sesudah ini dikenali. Yang lain
    // tidak ikut ditanya.
    scene.app.perform(Action::SetBell { channel: channel("UCb"), on: true });
    scene.until("kanalnya ditanya", |scene| scene.app.is_checking());
    scene.answered();
    scene.linger();
    assert_eq!(scene.asked(FEED), 3);

    scene.change(|world| {
        world.upload("UCa", "baru-----01");
        world.upload("UCb", "baru-----02");
    });
    scene.check();
    assert_eq!((scene.told(), scene.unseen()), (vec!["baru-----02".to_owned()], 1));

    // Berhenti berlangganan melupakan loncengnya dan jumlahnya.
    scene.app.perform(Action::ToggleFollow(channel("UCb")));
    assert!(scene.app.settings().bells.is_empty() && scene.app.news().memory.is_empty());
    assert_eq!(scene.unseen(), 0);
}

#[test]
fn channels_are_checked_every_half_hour() {
    let mut scene = Scene::read("setengah-jam", ringing());
    scene.linger();
    scene.reopen();
    scene.linger();
    assert_eq!(scene.asked(FEED), 2, "baru saja diperiksa");

    scene.change(|world| world.upload("UCa", "baru-----01"));
    scene.reopen_after(|store| {
        let mut news = store.load_news();
        news.checked -= HOUR / 2;
        store.save_news(&news).unwrap();
    });
    scene.until("kabarnya", |scene| !scene.told().is_empty());
    scene.linger();
    assert_eq!((scene.told().len(), scene.asked(FEED)), (1, 4));

    // Selama tidak ada yang menjawab, tidak ditanya terus-menerus.
    scene.change(|world| world.uploads.clear());
    scene.check();
    let asked = scene.asked(FEED);
    scene.linger();
    assert_eq!(scene.asked(FEED), asked);
    assert_eq!(scene.app.lists().latest.len(), 2, "yang sudah ada tetap tampil");
}

#[test]
fn a_notice_opens_what_it_tells() {
    let mut scene = Scene::read("klik", ringing());
    scene.change(|world| world.upload("UCa", "baru-----01"));
    scene.check();
    let notice = scene.app.notices()[0].clone();
    scene.app.perform(Action::OpenSettings(None));
    scene.app.open_notice(notice);
    assert_eq!(*scene.app.route(), Route::Watch("baru-----01".to_owned()));
    assert_eq!(scene.app.settings_section(), None, "Pengaturan tidak menutupi videonya");
    assert_eq!(scene.unseen(), 0, "sudah dibuka");

    // Lebih dari tiga sekaligus menjadi satu notifikasi.
    scene.change(|world| {
        for (channel, video) in [("UCa", "banyak---01"), ("UCb", "banyak---02"), ("UCa", "banyak---03")] {
            world.upload(channel, video);
        }
        world.upload("UCb", "banyak---04");
    });
    scene.check();
    assert_eq!((scene.told()[1..].to_vec(), scene.unseen()), (vec!["4 video baru".to_owned()], 4));
    let notice = scene.app.notices()[1].clone();
    scene.app.open_notice(notice);
    assert_eq!((scene.app.route(), scene.unseen()), (&Route::Subscriptions, 0));
}

/// Windows tidak menampilkan notifikasi aplikasi yang tidak punya pintasan di
/// menu Start, jadi yang memberi tahu jendelanya sendiri.
#[test]
fn without_a_shortcut_windows_is_not_asked() {
    let mut scene = Scene::read("tanpa-pintasan", Settings { start_menu: Some(false), ..ringing() });
    scene.change(|world| world.upload("UCa", "baru-----01"));
    scene.check();
    assert_eq!((scene.told().len(), scene.unseen()), (0, 1));
}

#[test]
fn looking_for_versions_can_be_turned_off() {
    let settings = Settings { check_updates: false, ..Settings::default() };
    let mut scene = Scene::new("versi-mati", settings, World::releasing("v99.1.0"));
    scene.linger();
    assert_eq!((scene.asked(RELEASE), scene.app.update()), (0, &UpdateState::Unknown));
    scene.app.perform(Action::SetCheckUpdates(true));
    scene.until("versi baru", |scene| matches!(scene.app.update(), UpdateState::Newer(_)));
}
