//! Alur akun Google di aplikasi, dari masuk sampai keluar, dengan server
//! tiruan di komputer ini. Tidak ada yang digambar. Akun, kuki, dan isinya
//! rekaan.

#[path = "../../core/tests/server/mod.rs"]
mod server;

use std::path::PathBuf;
use std::sync::{Arc, Condvar, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use bftx_video_app::App;
use bftx_video_app::account::{AccountState, Personal, Section};
use bftx_video_app::settings;
use bftx_video_app::store::{Library, Settings, Store};
use bftx_video_app::view::{Action, Load, Route};
use bftx_video_core::account::Session;
use bftx_video_core::model::{Channel, LATER, Playlist, Video};
use bftx_video_core::{Engine, time};
use eframe::egui;
use serde_json::{Value, json};
use server::{
    Asked, Reply, Server, account_menu, channel, continued, feed, known, more, page, playlist, short_card, status,
    video,
};

/// Isi akun di server tiruan.
struct World {
    /// Sesinya masih dikenali.
    valid: bool,
    home: Vec<&'static str>,
    later: Vec<String>,
    liked: Vec<String>,
    channels: Vec<String>,
    playlists: Vec<String>,
    /// Umpan tiap kanal: ID video dan kapan diunggah.
    uploads: Vec<(&'static str, u64)>,
    /// Permintaan yang dijawab dengan galat, menurut [`subject`].
    broken: Vec<&'static str>,
    /// Permintaan yang jawabannya ditahan. Isinya tetap menurut keadaan akun
    /// saat ditanyakan.
    held: Vec<&'static str>,
}

impl Default for World {
    fn default() -> World {
        let owned = |list: &[&str]| list.iter().map(|&id| id.to_owned()).collect::<Vec<_>>();
        World {
            valid: true,
            home: vec!["beranda-001", "beranda-002", "beranda-003"],
            later: owned(&["nanti---001"]),
            liked: owned(&["suka----001"]),
            channels: owned(&["UCdapurpagi"]),
            playlists: owned(&["PLresep"]),
            uploads: Vec::new(),
            broken: Vec::new(),
            held: Vec::new(),
        }
    }
}

/// Gambar besar di beranda yang disusun dari topik.
const TOPICS: [&str; 2] = ["topik---001", "topik---002"];

/// Yang diminta: nama halamannya, kunci lanjutannya, atau alamatnya.
fn subject(asked: &Asked) -> String {
    let named = if asked.path == "browse" { [asked.page(), asked.text("/continuation")] } else { ["", ""] };
    named.into_iter().find(|name| !name.is_empty()).unwrap_or(&asked.path).to_owned()
}

fn subjects(asked: &[Asked]) -> Vec<String> {
    asked.iter().map(subject).collect()
}

fn videos(ids: &[impl AsRef<str>]) -> Vec<Value> {
    ids.iter().map(|id| video(id.as_ref(), &format!("Video {}", id.as_ref()))).collect()
}

fn toggle(list: &mut Vec<String>, id: &str, on: bool) {
    list.retain(|kept| kept != id);
    if on {
        list.insert(0, id.to_owned());
    }
}

impl World {
    fn answer(&mut self, asked: &Asked) -> Reply {
        let subject = subject(asked);
        if self.broken.contains(&subject.as_str()) {
            return status(500);
        }
        let mine = self.valid && asked.signed();
        let list = |ids: &[String]| json!({ "contents": { "itemSectionRenderer": { "contents": videos(ids) } } });
        let answer = match subject.as_str() {
            "account/account_menu" if mine => account_menu(),
            "FEwhat_to_watch" if mine => {
                let next = if self.home.is_empty() { None } else { Some(more("BERANDA2")) };
                page(videos(&self.home).into_iter().chain(next).collect())
            }
            // Potongan terakhir mengulang satu video, seperti YouTube.
            "BERANDA2" if mine => continued(
                videos(&["beranda-003", "beranda-004", "beranda-005"]).into_iter().chain([more("BERANDA3")]).collect(),
            ),
            "BERANDA3" if mine => continued(vec![video("beranda-001", "Lagi"), more("BERANDA4")]),
            "FEsubscriptions" if mine => {
                page(videos(&["unggahan001", "unggahan002"]).into_iter().chain([short_card("shorts--001")]).collect())
            }
            "FEhistory" if mine => page(videos(&["riwayat-001"])),
            "feeds/videos.xml" if !self.uploads.is_empty() => {
                let videos: Vec<_> = self.uploads.iter().map(|(id, at)| (*id, *id, *at, 12)).collect();
                return feed(&videos).into();
            }
            "FEchannels" if mine => page(self.channels.iter().map(|id| channel(id, id)).collect()),
            "FEplaylist_aggregation" if mine => page(self.playlists.iter().map(|id| playlist(id, id)).collect()),
            "VLWL" if mine => list(&self.later),
            "VLLL" if mine => list(&self.liked),
            "like/like" | "like/removelike" if mine => {
                let on = subject == "like/like";
                match asked.text("/target/playlistId") {
                    "" => toggle(&mut self.liked, asked.text("/target/videoId"), on),
                    id => toggle(&mut self.playlists, id, on),
                }
                json!({})
            }
            "subscription/subscribe" | "subscription/unsubscribe" if mine => {
                toggle(&mut self.channels, asked.text("/channelIds/0"), subject == "subscription/subscribe");
                json!({})
            }
            "browse/edit_playlist" if mine => {
                let added = asked.text("/actions/0/addedVideoId");
                let id = if added.is_empty() { asked.text("/actions/0/removedVideoId") } else { added };
                toggle(&mut self.later, id, !added.is_empty());
                json!({ "status": "STATUS_SUCCEEDED" })
            }
            "next" => {
                let id = asked.text("/videoId").to_owned();
                let (liked, following) = (self.liked.contains(&id), self.channels.contains(&"UCdapurpagi".to_owned()));
                watch_page(&id, mine && liked, mine && following)
            }
            "player" => json!({ "playabilityStatus": { "status": "ERROR", "reason": "Video tidak tersedia" } }),
            // Semua topik berisi video yang sama, jadi yang tampil besar di
            // beranda hanya dua.
            topic if topic.starts_with("UC") || topic.ends_with("_destination") => {
                let videos = videos(&["topik---001", "topik---002", "topik---003"]);
                json!({ "contents": [{ "richShelfRenderer": { "title": { "simpleText": "Rak" }, "contents": videos } }] })
            }
            _ => json!({}),
        };
        known(answer, mine).into()
    }
}

/// Halaman tonton sebuah video dari kanal Dapur Pagi.
fn watch_page(id: &str, liked: bool, subscribed: bool) -> Value {
    json!({ "contents": { "twoColumnWatchNextResults": { "results": { "results": { "contents": [
        { "videoPrimaryInfoRenderer": {
            "title": { "simpleText": format!("Video {id}") },
            "videoActions": { "likeButtonViewModel": { "likeStatusEntity": {
                "likeStatus": if liked { "LIKE" } else { "INDIFFERENT" },
            } } },
        } },
        { "videoSecondaryInfoRenderer": {
            "owner": { "videoOwnerRenderer": {
                "title": { "simpleText": "Dapur Pagi" },
                "navigationEndpoint": { "browseEndpoint": { "browseId": "UCdapurpagi" } },
            } },
            "subscribeButton": { "subscribeButtonRenderer": { "subscribed": subscribed } },
        } },
    ] } } } } })
}

/// Server tiruan dengan akun yang bisa diubah selama pengujian.
#[derive(Default)]
struct Site {
    world: Mutex<World>,
    released: Condvar,
}

impl Site {
    fn answer(&self, asked: &Asked) -> Reply {
        let mut world = self.world.lock().unwrap();
        let reply = world.answer(asked);
        let subject = subject(asked);
        while world.held.contains(&subject.as_str()) {
            world = self.released.wait(world).unwrap();
        }
        reply
    }

    fn change(&self, change: impl FnOnce(&mut World)) {
        change(&mut self.world.lock().unwrap());
        self.released.notify_all();
    }
}

fn session() -> Session {
    let cookies = [("SAPISID", "rekaan/kunci"), ("SID", "rekaan")];
    Session::new(cookies.map(|(name, value)| (name.to_owned(), value.to_owned())).to_vec()).unwrap()
}

fn some_video(id: &str) -> Video {
    Video { id: id.to_owned(), title: format!("Video {id}"), ..Video::default() }
}

fn ids(videos: &[Video]) -> Vec<&str> {
    videos.iter().map(|video| video.id.as_str()).collect()
}

/// Aplikasi dengan server dan folder datanya sendiri.
struct Scene {
    app: App,
    ctx: egui::Context,
    site: Arc<Site>,
    server: Server,
    folder: PathBuf,
}

impl Drop for Scene {
    fn drop(&mut self) {
        self.site.change(|world| world.held.clear());
        let _ = std::fs::remove_dir_all(&self.folder);
    }
}

impl Scene {
    /// Aplikasi yang belum masuk. Di komputer ini sudah ada satu video di
    /// Tonton nanti dan satu langganan.
    fn new(name: &str) -> Scene {
        let folder = std::env::temp_dir().join(format!("bftx-video-akun-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        let mut library = Library::default();
        library.lists.set_later(&some_video("lokal---001"), true);
        let channel = Channel { id: "UClokal".to_owned(), name: "Kanal Lokal".to_owned(), ..Channel::default() };
        library.lists.set_following(&channel, true);
        let store = Store::at(folder.clone());
        store.save_library(&library).unwrap();
        // Yang diperiksa di sini hanya permintaan ke YouTube.
        store.save_settings(&Settings { check_updates: false, ..Settings::default() }).unwrap();

        let site = Arc::new(Site::default());
        let for_server = Arc::clone(&site);
        let server = Server::start(move |asked| for_server.answer(asked));
        let ctx = egui::Context::default();
        let app = open(&ctx, &server, &folder);
        let mut scene = Scene { app, ctx, site, server, folder };
        // Umpan kanal diminta sekali saat aplikasi dibuka. Ditunggu di sini,
        // supaya tidak terhitung sebagai akibat langkah berikutnya.
        scene.until("umpan kanal", |scene| scene.asked("feeds/videos.xml") == 1);
        scene
    }

    /// Aplikasi yang sudah masuk, dengan semua bagian berandanya.
    fn signed_in(name: &str) -> Scene {
        let mut scene = Scene::new(name);
        scene.sign_in();
        scene
    }

    fn sign_in(&mut self) {
        self.app.sign_in_with(session());
        self.until("masuk", |scene| scene.app.account().personal().is_some());
        self.rest();
    }

    /// Menutup aplikasi lalu membukanya lagi.
    fn reopen(&mut self) {
        self.app.save();
        self.app = open(&self.ctx, &self.server, &self.folder);
    }

    /// Menjalankan aplikasinya sampai `done`.
    fn until(&mut self, what: &str, done: impl Fn(&Scene) -> bool) {
        let limit = Instant::now() + Duration::from_secs(10);
        loop {
            self.app.tick(&self.ctx);
            if done(self) {
                return;
            }
            let asked = || subjects(&self.server.seen());
            assert!(Instant::now() < limit, "terlalu lama menunggu {what}, yang diminta {:?}", asked());
            thread::sleep(Duration::from_millis(2));
        }
    }

    /// Menjalankan aplikasinya sampai tidak ada lagi yang dimuat.
    fn rest(&mut self) {
        self.until("semuanya dimuat", |scene| {
            let app = &scene.app;
            let topics = app.topics().values().any(Load::is_loading);
            let watching = app.watching().is_some_and(|watching| watching.details.is_loading());
            !topics && !watching && !app.account().personal().is_some_and(Personal::is_loading)
        });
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

    fn press(&mut self, action: Action) {
        self.app.perform(action);
    }

    fn personal(&self) -> &Personal {
        self.app.account().personal().expect("masih masuk")
    }

    fn later(&self) -> Vec<&str> {
        ids(&self.app.lists().later)
    }

    fn following(&self) -> Vec<&str> {
        self.app.lists().channels.iter().map(|channel| channel.id.as_str()).collect()
    }

    /// Berapa kali `subject` diminta sejak terakhir diambil.
    fn asked(&self, subject: &str) -> usize {
        subjects(&self.server.seen()).iter().filter(|asked| *asked == subject).count()
    }

    fn account_file(&self) -> PathBuf {
        self.folder.join("akun.bin")
    }
}

#[test]
fn new_uploads_come_from_the_channels_of_the_account() {
    let mut scene = Scene::signed_in("unggahan");
    let now = time::now();
    let check = |scene: &mut Scene| {
        scene.app.check_now();
        scene.until("jawaban kanalnya", |scene| !scene.app.is_checking());
    };
    scene.site.change(|world| world.uploads = vec![("unggahan001", now - 3_600)]);
    scene.press(Action::SetNotify(true));
    check(&mut scene);
    let memory = &scene.app.news().memory;
    assert!(memory.follows("UCdapurpagi") && !memory.follows("UClokal"));
    assert!(scene.app.notices().is_empty(), "yang lama bukan kabar");

    // Yang sudah tampil di halaman Langganan tidak dikabarkan lagi.
    scene.press(Action::Go(Route::Subscriptions));
    let latest = &scene.personal().latest;
    assert_eq!((ids(&latest.videos), ids(&latest.shorts)), (vec!["unggahan001", "unggahan002"], vec!["shorts--001"]));
    scene.site.change(|world| world.uploads.extend([("unggahan002", now - 60), ("shorts--001", now - 50)]));
    check(&mut scene);
    assert!(scene.app.notices().is_empty());

    // Setelah ada yang baru, daftarnya dimuat ulang.
    scene.press(Action::Go(Route::Library));
    scene.rest();
    scene.server.take();
    scene.site.change(|world| world.uploads.insert(0, ("unggahan003", now - 30)));
    check(&mut scene);
    assert_eq!((scene.app.notices().len(), scene.app.news().unseen.len()), (1, 1));
    scene.rest();
    assert_eq!(scene.asked("FEsubscriptions"), 1);
    assert!(scene.server.seen().iter().all(|asked| asked.signed() || subject(asked) == "feeds/videos.xml"));

    // Setelah keluar, yang diikuti kanal di komputer ini.
    scene.press(Action::SignOut);
    let news = scene.app.news();
    assert!(news.unseen.is_empty() && news.memory.follows("UClokal") && !news.memory.follows("UCdapurpagi"));
}

fn open(ctx: &egui::Context, server: &Server, folder: &std::path::Path) -> App {
    App::with_engine(ctx, Engine::for_server(server.address()), Store::at(folder.to_owned()), None)
}

#[test]
fn signing_in_shows_the_account() {
    let mut scene = Scene::new("masuk");
    scene.until("topik", |scene| ids(&scene.app.home().hero) == TOPICS);
    assert!(scene.server.take().iter().all(|asked| !asked.signed()), "sebelum masuk semuanya tanpa akun");
    assert_eq!((scene.later(), scene.following()), (vec!["lokal---001"], vec!["UClokal"]));

    scene.app.sign_in_with(session());
    assert_eq!(*scene.app.account(), AccountState::SigningIn { checking: true });
    assert!(!scene.account_file().exists(), "sesi yang belum dicoba tidak disimpan");
    scene.until("masuk", |scene| scene.app.account().personal().is_some());
    assert!(scene.account_file().exists(), "langsung tersimpan");
    scene.rest();
    scene.press(Action::Go(Route::Library));
    scene.rest();

    let personal = scene.personal();
    assert_eq!((personal.account.name.as_str(), personal.failure(Section::Home)), ("Sari Contoh", None));
    assert_eq!(ids(&personal.home.videos), ["beranda-001", "beranda-002", "beranda-003"]);
    assert_eq!(ids(&personal.latest.videos), ["unggahan001", "unggahan002"]);
    assert_eq!(ids(&personal.history.videos), ["riwayat-001"]);
    assert_eq!((scene.later(), scene.following()), (vec!["nanti---001"], vec!["UCdapurpagi"]));
    assert_eq!(ids(&scene.app.lists().liked), ["suka----001"]);
    assert_eq!(scene.app.lists().playlists[0].id, "PLresep");
    assert_eq!(ids(&scene.app.home().hero), ["beranda-001", "beranda-002", "beranda-003"]);

    // Daftar di komputer ini tidak berubah.
    assert_eq!(ids(&scene.app.library().lists.later), ["lokal---001"]);
    assert_eq!(scene.app.library().lists.channels[0].id, "UClokal");

    // Setiap bagian diminta sekali, dan semuanya atas nama akun.
    let asked = scene.server.take();
    let mut subjects = subjects(&asked);
    subjects.sort();
    assert_eq!(
        subjects,
        [
            "FEchannels",
            "FEhistory",
            "FEplaylist_aggregation",
            "FEsubscriptions",
            "FEwhat_to_watch",
            "VLLL",
            "VLWL",
            "account/account_menu"
        ]
    );
    assert!(asked.iter().all(Asked::signed));

    // Pencarian dan halaman kanal tetap tanpa akun.
    scene.press(Action::Search("resep sop".to_owned()));
    scene.press(Action::Go(Route::Channel("UCdapurpagi".to_owned())));
    scene.until("pencarian", |scene| scene.server.seen().len() == 2);
    assert!(scene.server.take().iter().all(|asked| !asked.signed()));

    scene.app.save();
    for name in ["akun.bin", "koleksi.json", "pengaturan.json"] {
        let bytes = std::fs::read(scene.folder.join(name)).unwrap();
        let text = String::from_utf8_lossy(&bytes);
        assert!(!text.contains("rekaan") && !text.contains("Sari Contoh"), "{name} memuat akunnya apa adanya");
    }
}

#[test]
fn the_account_is_there_again_after_reopening() {
    let mut scene = Scene::signed_in("buka-lagi");
    scene.server.take();
    scene.site.change(|world| world.held = vec!["FEwhat_to_watch"]);
    scene.reopen();

    // Yang tersimpan langsung tampil, dan berandanya didahulukan.
    let personal = scene.personal();
    assert_eq!((personal.account.name.as_str(), ids(&personal.latest.videos).len()), ("Sari Contoh", 2));
    assert_eq!((scene.later(), scene.following()), (vec!["nanti---001"], vec!["UCdapurpagi"]));
    scene.until("berandanya diminta", |scene| scene.asked("FEwhat_to_watch") == 1);
    scene.linger();
    assert_eq!(subjects(&scene.server.seen()), ["FEwhat_to_watch"], "topik dan umpan kanal tidak ikut diminta");

    scene.site.change(|world| {
        world.held.clear();
        world.later = vec!["nanti---002".to_owned()];
    });
    scene.until("bagian lain", |scene| scene.later() == ["nanti---002"]);
    scene.rest();
    let asked = scene.server.take();
    assert!(asked.iter().all(Asked::signed));
    assert_eq!(asked.len(), 6, "{:?}", subjects(&asked));
    assert_eq!(ids(&scene.app.home().hero), ["beranda-001", "beranda-002", "beranda-003"]);
}

#[test]
fn an_expired_session_brings_the_local_lists_back() {
    let mut scene = Scene::signed_in("habis");
    scene.server.take();
    scene.site.change(|world| world.valid = false);
    scene.press(Action::Go(Route::Library));
    scene.until("sesi habis", |scene| *scene.app.account() == AccountState::Expired);
    assert!(!scene.account_file().exists());
    assert_eq!((scene.later(), scene.following()), (vec!["lokal---001"], vec!["UClokal"]));

    // Setelah itu tidak ada lagi yang membawa sesinya.
    scene.linger();
    scene.server.take();
    scene.press(Action::Go(Route::Home));
    scene.press(Action::ToggleLater(some_video("lokal---002")));
    scene.rest();
    assert_eq!(scene.later(), ["lokal---002", "lokal---001"]);
    assert_eq!(ids(&scene.app.home().hero), TOPICS);
    assert!(scene.server.take().iter().all(|asked| !asked.signed()));

    // Yang habis selama aplikasinya tertutup juga dikenali.
    scene.site.change(|world| world.valid = true);
    scene.sign_in();
    assert_eq!(scene.later(), ["nanti---001"]);
    scene.site.change(|world| world.valid = false);
    scene.reopen();
    assert!(scene.app.account().personal().is_some());
    scene.until("sesi habis", |scene| *scene.app.account() == AccountState::Expired);
    scene.until("topik", |scene| ids(&scene.app.home().hero) == TOPICS);
    assert_eq!(scene.later(), ["lokal---002", "lokal---001"]);
    scene.reopen();
    assert_eq!(*scene.app.account(), AccountState::SignedOut);
}

#[test]
fn signing_out_removes_the_account() {
    let mut scene = Scene::signed_in("keluar");
    let later = Route::Playlist(LATER.to_owned());
    scene.press(Action::Go(later.clone()));
    scene.until("Tonton nanti", |scene| {
        scene.app.playlist(LATER).is_some_and(|view| view.page.ready().is_some_and(|page| page.feed.items.len() == 1))
    });
    scene.press(Action::Go(Route::Library));
    scene.rest();
    scene.server.take();

    scene.press(Action::SignOut);
    assert_eq!((scene.app.account(), scene.app.route()), (&AccountState::SignedOut, &Route::Library));
    assert!(!scene.account_file().exists() && scene.app.playlist(LATER).is_none());
    assert_eq!((scene.later(), scene.following()), (vec!["lokal---001"], vec!["UClokal"]));
    scene.press(Action::Back);
    assert_eq!(*scene.app.route(), Route::Home, "Tonton nanti milik akun tidak bisa dibuka lagi dengan kembali");
    scene.linger();
    scene.rest();
    assert!(scene.server.take().iter().all(|asked| !asked.signed()));

    // Dari halaman Tonton nanti sendiri, yang tampil sesudahnya Koleksi.
    scene.sign_in();
    scene.press(Action::Go(later.clone()));
    scene.press(Action::Go(Route::Subscriptions));
    scene.press(Action::Go(later));
    scene.press(Action::Back);
    scene.press(Action::Back);
    scene.press(Action::SignOut);
    assert_eq!(*scene.app.route(), Route::Library);
    scene.press(Action::Forward);
    assert_eq!(*scene.app.route(), Route::Subscriptions);
    scene.press(Action::Forward);
    assert_eq!(*scene.app.route(), Route::Subscriptions, "begitu juga dengan maju");

    scene.reopen();
    assert_eq!(*scene.app.account(), AccountState::SignedOut);
}

#[test]
fn buttons_change_the_account() {
    let mut scene = Scene::signed_in("tombol");
    scene.server.take();
    let playlist = Playlist { id: "PLtaman".to_owned(), title: "Taman".to_owned(), ..Playlist::default() };
    let other = Channel { id: "UCtaman".to_owned(), name: "Taman".to_owned(), ..Channel::default() };
    scene.press(Action::ToggleLater(some_video("baru----001")));
    scene.press(Action::ToggleLike(some_video("baru----001")));
    scene.press(Action::ToggleSave(playlist));
    scene.press(Action::ToggleFollow(other));
    // Langsung terlihat, sebelum dijawab.
    assert_eq!(
        (scene.later(), scene.following()),
        (vec!["baru----001", "nanti---001"], vec!["UCtaman", "UCdapurpagi"])
    );
    // Kanal yang baru dilanggani membawa unggahannya setelah tercatat.
    scene.until("unggahan langganan", |scene| scene.asked("FEsubscriptions") == 1);
    scene.until("tombol lain", |scene| scene.server.seen().len() == 5);
    scene.rest();
    {
        let world = scene.site.world.lock().unwrap();
        assert_eq!((&world.later[0], &world.liked[0]), (&"baru----001".to_owned(), &"baru----001".to_owned()));
        assert_eq!((&world.channels[0], &world.playlists[0]), (&"UCtaman".to_owned(), &"PLtaman".to_owned()));
    }
    assert_eq!(ids(&scene.app.library().lists.later), ["lokal---001"], "koleksi di komputer ini tidak ikut");

    // Ditekan dua kali selagi menunggu: yang terakhir yang berlaku.
    scene.server.take();
    scene.site.change(|world| world.held = vec!["browse/edit_playlist"]);
    let video = some_video("baru----002");
    scene.press(Action::ToggleLater(video.clone()));
    scene.press(Action::ToggleLater(video.clone()));
    assert_eq!(scene.later(), ["baru----001", "nanti---001"]);
    scene.until("permintaan pertama", |scene| scene.asked("browse/edit_playlist") == 1);
    scene.linger();
    assert_eq!(scene.asked("browse/edit_playlist"), 1, "yang kedua menunggu yang pertama");
    scene.site.change(|world| world.held.clear());
    scene.until("permintaan kedua", |scene| scene.asked("browse/edit_playlist") == 2);
    scene.linger();
    assert_eq!(scene.asked("browse/edit_playlist"), 2);
    assert_eq!(scene.site.world.lock().unwrap().later, ["baru----001", "nanti---001"]);
    assert_eq!(scene.later(), ["baru----001", "nanti---001"]);

    // Yang ditolak dikembalikan.
    scene.site.change(|world| world.broken = vec!["browse/edit_playlist", "subscription/unsubscribe"]);
    scene.press(Action::ToggleLater(video));
    scene.press(Action::ToggleFollow(Channel { id: "UCdapurpagi".to_owned(), ..Channel::default() }));
    assert_eq!((scene.later().len(), scene.following()), (3, vec!["UCtaman"]));
    scene.until("dikembalikan", |scene| scene.later().len() == 2 && scene.following().len() == 2);
    assert!(scene.app.account().personal().is_some());
}

#[test]
fn a_list_that_comes_late_does_not_undo_a_button() {
    let mut scene = Scene::new("terlambat");
    scene.site.change(|world| world.held = vec!["VLWL"]);
    scene.app.sign_in_with(session());
    scene.until("daftarnya diminta", |scene| scene.asked("VLWL") == 1 && scene.asked("FEsubscriptions") == 1);

    // Daftarnya disusun sebelum tombol ini ditekan.
    scene.press(Action::ToggleLater(some_video("baru----001")));
    scene.until("tombolnya tercatat", |scene| scene.site.world.lock().unwrap().later.len() == 2);
    scene.linger();
    scene.site.change(|world| world.held.clear());
    scene.rest();
    assert_eq!(scene.later(), ["baru----001", "nanti---001"]);

    // Daftar berikutnya sudah menghitungnya, dan yang diubah dari ponsel
    // diikuti.
    scene.site.change(|world| world.later = vec!["ponsel--001".to_owned()]);
    scene.reopen();
    scene.until("daftar baru", |scene| scene.later() == ["ponsel--001"]);
}

#[test]
fn the_watch_page_knows_the_account() {
    let mut scene = Scene::signed_in("tonton");
    let liked = |scene: &Scene| scene.app.watching().unwrap().liked;
    let video = some_video("suka----001");
    scene.server.take();
    scene.press(Action::Watch { video: video.clone(), from: None });
    scene.rest();
    assert_eq!((liked(&scene), scene.following()), (Some(true), vec!["UCdapurpagi"]));
    scene.until("alamat video", |scene| scene.asked("player") > 0);
    let asked = scene.server.take();
    assert!(asked.iter().all(|asked| asked.signed() == (asked.path == "next")), "alamat videonya diminta tanpa akun");

    // Langganan yang dilepas dari ponsel terlihat begitu videonya dibuka.
    scene.site.change(|world| world.channels.clear());
    scene.press(Action::Watch { video: some_video("lain----001"), from: None });
    scene.rest();
    assert_eq!((liked(&scene), scene.following().len()), (Some(false), 0));
    scene.press(Action::ToggleLike(some_video("lain----001")));
    assert_eq!(liked(&scene), Some(true));
    scene.until("sukanya tercatat", |scene| scene.site.world.lock().unwrap().liked.len() == 2);

    // Setelah keluar, yang berlaku daftar di komputer ini.
    scene.linger();
    scene.press(Action::SignOut);
    assert_eq!(liked(&scene), None);
    scene.rest();
    assert_eq!((liked(&scene), scene.following()), (None, vec!["UClokal"]));

    // Masuk selagi menonton memuat ulang keterangannya atas nama akun.
    scene.sign_in();
    scene.until("keterangan akun", |scene| liked(scene) == Some(true));
    assert_eq!(scene.app.watching().unwrap().video.id, "lain----001");
}

#[test]
fn recommendations_continue_until_they_end() {
    let mut scene = Scene::signed_in("lanjutan");
    scene.server.take();
    scene.press(Action::More);
    scene.press(Action::More);
    scene.until("lanjutannya", |scene| scene.personal().home.videos.len() == 5);
    assert_eq!(ids(&scene.personal().home.videos)[3..], ["beranda-004", "beranda-005"]);
    assert_eq!(ids(&scene.app.home().hero).len(), 3, "gambar besarnya tidak berganti");
    scene.press(Action::More);
    scene.until("akhirnya", |scene| scene.personal().home.more.is_none());
    scene.press(Action::More);
    scene.linger();
    let asked = scene.server.take();
    assert_eq!(subjects(&asked), ["BERANDA2", "BERANDA3"]);
    assert!(asked.iter().all(Asked::signed));
}

#[test]
fn an_account_without_recommendations_gets_the_topics() {
    let mut scene = Scene::new("tanpa-rekomendasi");
    scene.rest();
    scene.site.change(|world| world.home.clear());
    scene.sign_in();
    assert!(!scene.personal().has_home());
    assert_eq!(ids(&scene.app.home().hero), TOPICS);
    // Begitu juga setelah dibuka lagi, waktu topiknya belum ada.
    scene.server.take();
    scene.reopen();
    scene.until("topik", |scene| ids(&scene.app.home().hero) == TOPICS);
    let topics: Vec<Asked> = scene.server.take().into_iter().filter(|asked| subject(asked).contains("UC")).collect();
    assert!(!topics.is_empty() && topics.iter().all(|asked| !asked.signed()));
}

#[test]
fn a_sign_in_that_does_not_work_is_explained() {
    let mut scene = Scene::new("gagal");
    scene.rest();
    scene.site.change(|world| world.valid = false);
    scene.app.sign_in_with(session());
    scene.until("penolakan", |scene| matches!(scene.app.account(), AccountState::Failed(_)));
    assert!(!scene.account_file().exists());
    assert_eq!(scene.app.settings_section(), None, "sebabnya ada di menu akun");
    // Pengaturan yang sedang terbuka berpindah ke bagian yang menampilkannya.
    scene.press(Action::OpenSettings(Some(settings::Section::Playback)));
    scene.app.sign_in_with(session());
    scene.until("penolakan lagi", |scene| matches!(scene.app.account(), AccountState::Failed(_)));
    assert_eq!(scene.app.settings_section(), Some(settings::Section::Account));
    scene.server.take();
    scene.press(Action::Watch { video: some_video("suka----001"), from: None });
    scene.rest();
    assert!(scene.server.take().iter().all(|asked| !asked.signed()));
    assert_eq!(scene.app.watching().unwrap().liked, None);

    // Internet yang putus sebentar tidak membatalkan masuknya. Namanya
    // ditanyakan lagi bersama bagian lain.
    scene.site.change(|world| {
        world.valid = true;
        world.broken = vec!["account/account_menu"];
    });
    scene.app.sign_in_with(session());
    scene.until("masuk", |scene| scene.app.account().personal().is_some());
    scene.rest();
    assert_eq!(scene.personal().account.name, "Akun Google");
    assert!(scene.personal().failure(Section::Identity).is_some());
    scene.site.change(|world| world.broken.clear());
    scene.press(Action::Go(Route::Home));
    scene.until("namanya", |scene| scene.personal().account.name == "Sari Contoh");
}

#[test]
fn a_cancelled_check_changes_nothing() {
    let mut scene = Scene::new("batal");
    scene.rest();
    scene.site.change(|world| world.held = vec!["account/account_menu"]);
    scene.app.sign_in_with(session());
    scene.until("sesinya dicoba", |scene| scene.asked("account/account_menu") == 1);
    scene.press(Action::CancelSignIn);
    assert_eq!(*scene.app.account(), AccountState::SignedOut);
    scene.server.take();
    scene.site.change(|world| world.held.clear());
    scene.linger();
    assert_eq!(*scene.app.account(), AccountState::SignedOut);
    assert!(!scene.account_file().exists());
    assert_eq!(subjects(&scene.server.take()), [""; 0]);
}

#[test]
fn answers_for_the_previous_account_are_dropped() {
    let mut scene = Scene::new("ganti-akun");
    scene.site.change(|world| world.held = vec!["VLWL"]);
    scene.app.sign_in_with(session());
    scene.until("daftarnya diminta", |scene| scene.asked("VLWL") == 1);
    scene.press(Action::SignOut);
    scene.site.change(|world| world.later = vec!["akunlain001".to_owned()]);
    scene.app.sign_in_with(session());
    scene.until("daftarnya diminta lagi", |scene| scene.asked("VLWL") == 2);
    scene.site.change(|world| world.held.clear());
    scene.rest();
    scene.linger();
    assert_eq!(scene.later(), ["akunlain001"]);
}
