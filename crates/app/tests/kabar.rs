//! Kabar yang dicari aplikasi sendiri selama berjalan: versi barunya, dan
//! unggahan baru dari kanal yang diikuti. Servernya tiruan di komputer ini,
//! tidak ada yang digambar, dan semua isinya rekaan.

#[path = "../../core/tests/server/mod.rs"]
mod server;

use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use bftx_video_app::App;
use bftx_video_app::store::{Settings, Store};
use bftx_video_app::view::{Action, UpdateState};
use bftx_video_core::{Engine, time, update};
use eframe::egui;
use serde_json::json;
use server::{Asked, Reply, Server, status};

const RELEASE: &str = "repos/mihdan15/bftx-video/releases/latest";

/// Yang dijawab server.
#[derive(Default)]
struct World {
    /// Tanda rilis terakhir di GitHub. Kosong berarti servernya sedang rusak.
    release: Option<&'static str>,
}

fn answer(world: &World, asked: &Asked) -> Reply {
    match asked.path.as_str() {
        RELEASE => world.release.map_or_else(|| status(503), |tag| json!({ "tag_name": tag }).into()),
        _ => json!({}).into(),
    }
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
    fn new(name: &str, settings: Settings, world: World) -> Scene {
        let folder = std::env::temp_dir().join(format!("bftx-video-kabar-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        Store::at(folder.clone()).save_settings(&settings).unwrap();
        let world = Arc::new(Mutex::new(world));
        let for_server = Arc::clone(&world);
        let server = Server::start(move |asked| answer(&for_server.lock().unwrap(), asked));
        let ctx = egui::Context::default();
        let app = App::with_engine(&ctx, Engine::for_server(server.address()), Store::at(folder.clone()), None);
        Scene { app, ctx, world, server, folder }
    }

    /// Menutup aplikasi lalu membukanya lagi.
    fn reopen(&mut self) {
        self.app.save();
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
    let mut scene = Scene::new("versi", Settings::default(), World { release: Some("v99.1.0") });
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
    let mut scene = Scene::new("besoknya", settings, World { release: None });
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
fn looking_for_versions_can_be_turned_off() {
    let settings = Settings { check_updates: false, ..Settings::default() };
    let mut scene = Scene::new("versi-mati", settings, World { release: Some("v99.1.0") });
    scene.linger();
    assert_eq!((scene.asked(RELEASE), scene.app.update()), (0, &UpdateState::Unknown));
    scene.app.perform(Action::SetCheckUpdates(true));
    scene.until("versi baru", |scene| matches!(scene.app.update(), UpdateState::Newer(_)));
}
