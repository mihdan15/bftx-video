//! Masuk dengan akun Google. Halaman masuk Google sendiri dibuka di jendela
//! WebView2 (mesin Edge bawaan Windows), lalu kuki sesi youtube.com diambil
//! setelah alur masuknya sampai di YouTube. Aplikasi ini tidak pernah melihat
//! kata sandi.
//!
//! Jendela itu berjalan di proses anak, `bftx-video.exe --masuk-google
//! <folder>`, karena satu proses tidak bisa menjalankan dua putaran jendela
//! winit. Proses anak menulis hasilnya sebagai satu baris ke keluaran
//! standarnya, yang dibaca proses induk lewat pipa. Masukan standarnya juga
//! pipa, yang dipegang proses induk selama jendelanya masih diperlukan. Begitu
//! pipa itu putus, karena dibatalkan atau aplikasinya ditutup, jendelanya
//! menutup diri.
//!
//! Folder profil WebView2-nya sementara dan dihapus setelah selesai. Di sana
//! juga ada kuki google.com, yang tidak dipakai dan tidak disimpan aplikasi
//! ini.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{ChildStdin, Command, ExitCode, Stdio};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::Duration;

use bftx_video_core::account::Session;

/// Penanda di baris perintah untuk proses anak.
pub const FLAG: &str = "--masuk-google";
/// Tambahan penanda untuk pemeriksaan: jendelanya dibuka di luar layar dan
/// selesai begitu halaman masuk Google termuat. Tidak ada yang disimpan.
pub const CHECK_FLAG: &str = "--uji";

/// Awalan baris hasil dari proses anak.
const SESSION_LINE: &str = "BFTX-SESI ";
const CHECK_LINE: &str = "BFTX-UJI ";
const ERROR_LINE: &str = "BFTX-GALAT ";

/// Halaman masuk Google. Alamatnya sama dengan tombol Masuk di
/// www.youtube.com: setelah masuk, Google membuka youtube.com untuk memasang
/// kukinya.
const SIGN_IN_URL: &str = "https://accounts.google.com/ServiceLogin?service=youtube&uilel=3&passive=true&continue=https%3A%2F%2Fwww.youtube.com%2Fsignin%3Faction_handle_signin%3Dtrue%26app%3Ddesktop%26hl%3Did%26next%3D%252F&hl=id";

/// Nama folder profil WebView2 sementara di folder sementara Windows.
const PROFILE: &str = "bftx-video-masuk-google";

/// Hasil jendela masuk.
pub enum SignIn {
    Signed(Session),
    /// Jendelanya ditutup sebelum selesai masuk.
    Cancelled,
    /// Keterangan untuk pengguna.
    Failed(String),
}

/// Pegangan jendela masuk yang sedang atau akan dibuka.
#[derive(Clone, Default)]
pub struct Handle(Arc<Mutex<Line>>);

/// Pipa ke jendela masuk.
#[derive(Default)]
enum Line {
    #[default]
    NotYet,
    /// Dipegang supaya jendelanya tetap terbuka. Jendela itu menutup begitu
    /// pipanya putus, juga kalau aplikasi ini tiba-tiba berhenti.
    Open(#[expect(dead_code, reason = "hanya dipegang")] ChildStdin),
    Closed,
}

impl Handle {
    /// Menutup jendelanya, atau mencegahnya terbuka.
    pub fn close(&self) {
        self.set(Line::Closed);
    }

    fn hold(&self, stdin: ChildStdin) {
        let mut line = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if !matches!(*line, Line::Closed) {
            *line = Line::Open(stdin);
        }
    }

    fn set(&self, to: Line) {
        *self.0.lock().unwrap_or_else(PoisonError::into_inner) = to;
    }
}

/// Menjalankan jendela masuk kalau program ini dipanggil sebagai proses
/// anak. `None` kalau bukan.
pub fn run_if_asked() -> Option<ExitCode> {
    let mut args = std::env::args_os().skip(1);
    if args.next()?.to_str() != Some(FLAG) {
        return None;
    }
    let Some(folder) = args.next().map(PathBuf::from) else { return Some(ExitCode::FAILURE) };
    let check = args.next().is_some_and(|arg| arg.to_str() == Some(CHECK_FLAG));
    Some(child::run(&folder, check))
}

/// Membuka jendela masuk Google dan menunggu sampai pengguna selesai masuk
/// atau jendelanya ditutup. Bisa lama, jadi dijalankan di utas tersendiri.
pub fn sign_in(handle: &Handle) -> SignIn {
    let folder = profile_folder();
    remove_profile(&folder);
    let output = run_child(&folder, handle);
    handle.close();
    remove_profile(&folder);
    match output {
        Ok(output) => read_outcome(&output),
        Err(detail) => SignIn::Failed(detail),
    }
}

/// Menghapus folder profil sisa jendela masuk yang terputus, misalnya karena
/// aplikasinya ditutup selagi jendela masuk masih terbuka.
pub fn clean_leftovers() {
    let folder = profile_folder();
    if folder.exists() || discarded(&folder).exists() {
        let _ = thread::Builder::new().name("bftx-video-bersih".to_owned()).spawn(move || remove_profile(&folder));
    }
}

fn profile_folder() -> PathBuf {
    std::env::temp_dir().join(PROFILE)
}

/// Menghapus folder profil. Proses WebView2 masih memegang berkasnya sesaat
/// setelah jendelanya tertutup, jadi dicoba beberapa kali.
fn remove_profile(folder: &Path) {
    for _ in 0..24 {
        if try_remove(folder) {
            return;
        }
        thread::sleep(Duration::from_millis(250));
    }
}

/// Mencoba menghapus folder profil sekali. Benar kalau sudah tidak ada.
///
/// Namanya diganti dulu. Windows menolaknya selama ada berkas di dalamnya yang
/// masih dibuka, jadi profil yang sedang dipakai jendela masuk dari aplikasi
/// lain tidak terhapus sebagian.
fn try_remove(folder: &Path) -> bool {
    let discarded = discarded(folder);
    let _ = std::fs::rename(folder, &discarded);
    let _ = std::fs::remove_dir_all(&discarded);
    !folder.exists() && !discarded.exists()
}

/// Nama folder profil yang sedang dihapus.
fn discarded(folder: &Path) -> PathBuf {
    folder.with_extension("hapus")
}

/// Menjalankan proses anak sampai selesai dan mengembalikan keluaran
/// standarnya.
fn run_child(folder: &Path, handle: &Handle) -> Result<String, String> {
    use std::os::windows::process::CommandExt;
    // Tanpa jendela konsol, juga untuk build pengembangan.
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    let program = std::env::current_exe().map_err(|err| format!("Letak program tidak diketahui: {err}"))?;
    let mut child = Command::new(program)
        .arg(FLAG)
        .arg(folder)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
        .map_err(|err| format!("Jendela masuk tidak bisa dibuka: {err}"))?;
    if let Some(stdin) = child.stdin.take() {
        handle.hold(stdin);
    }
    let mut output = Vec::new();
    if let Some(mut stdout) = child.stdout.take() {
        let _ = stdout.read_to_end(&mut output);
    }
    let _ = child.wait();
    Ok(String::from_utf8_lossy(&output).into_owned())
}

/// Membaca hasil dari keluaran proses anak. Tanpa baris hasil berarti
/// jendelanya ditutup.
fn read_outcome(output: &str) -> SignIn {
    for line in output.lines() {
        if let Some(json) = line.strip_prefix(SESSION_LINE) {
            let cookies: Vec<(String, String)> = serde_json::from_str(json).unwrap_or_default();
            return match Session::new(cookies) {
                Some(session) => SignIn::Signed(session),
                None => SignIn::Failed("Google tidak memberi sesi YouTube untuk akun ini.".to_owned()),
            };
        }
        if let Some(detail) = line.strip_prefix(ERROR_LINE) {
            return SignIn::Failed(detail.trim().to_owned());
        }
    }
    SignIn::Cancelled
}

/// Alamat HTTPS di youtube.com atau subdomainnya.
fn is_youtube(url: &str) -> bool {
    let Some(rest) = url.strip_prefix("https://") else { return false };
    let host = rest.split(['/', '?', '#']).next().unwrap_or("");
    host == "youtube.com" || host.ends_with(".youtube.com")
}

/// Benar kalau kuki-kuki ini sudah lengkap. `LOGIN_INFO` dipasang paling
/// akhir, jadi selama halamannya belum selesai dimuat (`finished`) kuki itu
/// ditunggu.
fn is_complete(cookies: &[(String, String)], finished: bool) -> bool {
    let known = Session::new(cookies.to_vec()).is_some();
    known && (finished || cookies.iter().any(|(name, value)| name == "LOGIN_INFO" && !value.is_empty()))
}

/// Satu baris tanpa pindah baris, untuk keluaran proses anak.
fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

mod child {
    //! Jendela masuk di proses anak.

    use std::io::{Read, Write};
    use std::path::{Path, PathBuf};
    use std::process::ExitCode;
    use std::thread;
    use std::time::Duration;

    use winit::application::ApplicationHandler;
    use winit::dpi::{LogicalSize, PhysicalPosition};
    use winit::event::WindowEvent;
    use winit::event_loop::{ActiveEventLoop, EventLoop, EventLoopProxy};
    use winit::platform::windows::WindowAttributesExtWindows;
    use winit::window::{Icon, Window, WindowId};
    use wry::{PageLoadEvent, WebContext, WebView, WebViewBuilder};

    use super::{CHECK_LINE, ERROR_LINE, SESSION_LINE, SIGN_IN_URL, is_complete, is_youtube, one_line};

    /// Kuki yang diambil adalah kuki yang dikirim ke alamat ini.
    const YOUTUBE: &str = "https://www.youtube.com";
    /// Pemeriksaan dianggap gagal kalau halaman masuk belum termuat selama ini.
    const CHECK_TIMEOUT: Duration = Duration::from_secs(60);
    /// Halaman masuk Google menyusun formulirnya dengan JavaScript, jadi kolom
    /// email ditunggu sampai sekian kali pemeriksaan, berjarak setengah detik.
    const CHECK_ROUNDS: u32 = 20;
    /// Isi halaman yang dilaporkan pemeriksaan: alamat tanpa kueri, judul,
    /// dan ada tidaknya kolom email atau nomor telepon. Kolom itu bernama
    /// `identifier`; halaman lama memakai tipe `email`.
    const INSPECT: &str = "JSON.stringify({ path: location.host + location.pathname, title: document.title, \
        email: document.querySelector('input[name=identifier], input[type=email]') !== null })";

    enum Event {
        /// Sebuah halaman mulai atau selesai dimuat di jendela ini.
        Page { url: String, finished: bool },
        /// Pipa dari proses induk putus.
        Abandoned,
        /// Jawaban pemeriksaan halaman masuk, berbentuk JSON dari `INSPECT`.
        Inspected(String),
        /// Saatnya memeriksa halaman masuk lagi.
        Recheck,
        /// Waktu pemeriksaan habis.
        TimedOut,
    }

    enum Outcome {
        Session(Vec<(String, String)>),
        Checked(String),
        Failed(String),
    }

    /// Keadaan jendela masuk. Urutan isiannya juga urutan penutupannya:
    /// WebView lebih dulu, lalu jendelanya.
    struct Login {
        webview: Option<WebView>,
        window: Option<Window>,
        context: Option<WebContext>,
        folder: PathBuf,
        check: bool,
        /// Pemeriksaan halaman masuk yang sudah dijalankan.
        rounds: u32,
        proxy: EventLoopProxy<Event>,
        outcome: Option<Outcome>,
    }

    pub fn run(folder: &Path, check: bool) -> ExitCode {
        let event_loop = match EventLoop::<Event>::with_user_event().build() {
            Ok(event_loop) => event_loop,
            Err(err) => return report(Some(Outcome::Failed(format!("Jendela masuk tidak bisa dibuat: {err}")))),
        };
        let proxy = event_loop.create_proxy();
        after("bftx-video-pipa", &proxy, Event::Abandoned, || {
            // Tidak ada yang dikirim lewat pipa ini. Yang ditunggu putusnya.
            let _ = std::io::stdin().lock().read_to_end(&mut Vec::new());
        });
        if check {
            after("bftx-video-batas-uji", &proxy, Event::TimedOut, || thread::sleep(CHECK_TIMEOUT));
        }
        let mut login = Login {
            webview: None,
            window: None,
            context: None,
            folder: folder.to_path_buf(),
            check,
            rounds: 0,
            proxy,
            outcome: None,
        };
        let ran = event_loop.run_app(&mut login);
        login.webview = None;
        login.window = None;
        let outcome = match (login.outcome.take(), ran) {
            (Some(outcome), _) => Some(outcome),
            (None, Err(err)) => Some(Outcome::Failed(format!("Jendela masuk berhenti: {err}"))),
            (None, Ok(())) => None,
        };
        report(outcome)
    }

    /// Mengirim `event` setelah `wait` selesai, tanpa menahan jendelanya.
    fn after(name: &str, proxy: &EventLoopProxy<Event>, event: Event, wait: impl FnOnce() + Send + 'static) {
        let proxy = proxy.clone();
        let _ = thread::Builder::new().name(name.to_owned()).spawn(move || {
            wait();
            let _ = proxy.send_event(event);
        });
    }

    /// Menulis hasil ke keluaran standar. Tanpa hasil berarti jendelanya
    /// ditutup.
    fn report(outcome: Option<Outcome>) -> ExitCode {
        let (line, code) = match outcome {
            Some(Outcome::Session(cookies)) => {
                (Some(format!("{SESSION_LINE}{}", serde_json::to_string(&cookies).unwrap_or_default())), 0)
            }
            Some(Outcome::Checked(text)) => (Some(format!("{CHECK_LINE}{}", one_line(&text))), 0),
            Some(Outcome::Failed(text)) => (Some(format!("{ERROR_LINE}{}", one_line(&text))), 2),
            None => (None, 1),
        };
        if let Some(line) = line {
            let mut out = std::io::stdout().lock();
            let _ = writeln!(out, "{line}");
            let _ = out.flush();
        }
        ExitCode::from(code)
    }

    impl ApplicationHandler<Event> for Login {
        fn resumed(&mut self, event_loop: &ActiveEventLoop) {
            if self.window.is_some() {
                return;
            }
            if let Err(detail) = self.open(event_loop) {
                self.finish(event_loop, Outcome::Failed(detail));
            }
        }

        fn window_event(&mut self, event_loop: &ActiveEventLoop, _window: WindowId, event: WindowEvent) {
            if matches!(event, WindowEvent::CloseRequested) {
                event_loop.exit();
            }
        }

        fn user_event(&mut self, event_loop: &ActiveEventLoop, event: Event) {
            match event {
                Event::Page { url, finished } if self.check => {
                    if finished && url.starts_with("https://accounts.google.com/") && self.rounds == 0 {
                        self.inspect(event_loop);
                    }
                }
                Event::Page { url, finished } => self.look_for_session(event_loop, &url, finished),
                Event::Abandoned => event_loop.exit(),
                Event::Inspected(answer) => self.inspected(event_loop, &answer),
                Event::Recheck => self.inspect(event_loop),
                Event::TimedOut => self.finish(
                    event_loop,
                    Outcome::Failed("Halaman masuk Google tidak termuat dalam 60 detik.".to_owned()),
                ),
            }
        }
    }

    impl Login {
        fn finish(&mut self, event_loop: &ActiveEventLoop, outcome: Outcome) {
            self.outcome = Some(outcome);
            event_loop.exit();
        }

        /// Alurnya berakhir di www.youtube.com. Begitu halamannya mulai dimuat
        /// kukinya sudah terpasang, jadi jendelanya tidak menunggu berandanya
        /// tampil. Tanpa kuki SAPISID pengguna belum masuk, misalnya karena
        /// membuka youtube.com tanpa masuk, dan jendelanya tetap terbuka.
        fn look_for_session(&mut self, event_loop: &ActiveEventLoop, url: &str, finished: bool) {
            let Some(webview) = self.webview.as_ref().filter(|_| is_youtube(url)) else { return };
            let cookies = match webview.cookies_for_url(YOUTUBE) {
                Ok(cookies) => cookies,
                Err(err) => {
                    let detail = format!("Sesi dari Google tidak bisa dibaca: {err}");
                    return self.finish(event_loop, Outcome::Failed(detail));
                }
            };
            let pairs: Vec<(String, String)> =
                cookies.iter().map(|cookie| (cookie.name().to_owned(), cookie.value().to_owned())).collect();
            if is_complete(&pairs, finished) {
                self.finish(event_loop, Outcome::Session(pairs));
            }
        }

        /// Pemeriksaan: meminta isi halaman yang sedang tampil.
        fn inspect(&mut self, event_loop: &ActiveEventLoop) {
            let Some(webview) = &self.webview else { return };
            self.rounds += 1;
            let proxy = self.proxy.clone();
            let asked = webview.evaluate_script_with_callback(INSPECT, move |answer| {
                let _ = proxy.send_event(Event::Inspected(answer));
            });
            if let Err(err) = asked {
                self.finish(event_loop, Outcome::Failed(format!("Halaman masuk tidak bisa diperiksa: {err}")));
            }
        }

        /// Pemeriksaan: halaman masuk Google memeriksa peramban sebelum
        /// menampilkan formulirnya. Kolom email yang tampil berarti jendela ini
        /// diterima. Selama belum tampil, halamannya diperiksa lagi.
        fn inspected(&mut self, event_loop: &ActiveEventLoop, answer: &str) {
            // Hasil evaluate_script berupa JSON dari nilai skripnya, yang di
            // sini sudah berupa teks JSON.
            let text: String = serde_json::from_str(answer).unwrap_or_default();
            let page: serde_json::Value = serde_json::from_str(&text).unwrap_or_default();
            let email = page.get("email").and_then(serde_json::Value::as_bool).unwrap_or(false);
            if !email && self.rounds < CHECK_ROUNDS {
                after("bftx-video-periksa", &self.proxy, Event::Recheck, || {
                    thread::sleep(Duration::from_millis(500));
                });
                return;
            }
            let cookies = self
                .webview
                .as_ref()
                .and_then(|webview| webview.cookies_for_url("https://accounts.google.com").ok())
                .map_or(0, |found| found.len());
            let path = page.get("path").and_then(serde_json::Value::as_str).unwrap_or("?");
            let title = page.get("title").and_then(serde_json::Value::as_str).unwrap_or("?");
            let form = if email { "kolom email tampil" } else { "kolom email tidak tampil" };
            let report = format!(
                "{form} setelah {} kali periksa; halaman {path}, judul \"{title}\"; {cookies} kuki terbaca",
                self.rounds
            );
            self.finish(event_loop, Outcome::Checked(report));
        }

        fn open(&mut self, event_loop: &ActiveEventLoop) -> Result<(), String> {
            let mut attributes = Window::default_attributes()
                .with_title("Masuk dengan Google \u{00B7} BFTX Video")
                .with_inner_size(LogicalSize::new(480.0, 720.0))
                .with_window_icon(icon());
            if self.check {
                // Di luar layar, tanpa tombol di bilah tugas, dan tanpa
                // mengambil fokus, supaya pemeriksaan tidak mengganggu.
                attributes = attributes
                    .with_position(PhysicalPosition::new(-32_000, -32_000))
                    .with_active(false)
                    .with_skip_taskbar(true);
            }
            let window = event_loop
                .create_window(attributes)
                .map_err(|err| format!("Jendela masuk tidak bisa dibuat: {err}"))?;
            let context = self.context.insert(WebContext::new(Some(self.folder.clone())));
            let proxy = self.proxy.clone();
            let webview = WebViewBuilder::new_with_web_context(context)
                .with_url(SIGN_IN_URL)
                .with_on_page_load_handler(move |event, url| {
                    let finished = matches!(event, PageLoadEvent::Finished);
                    let _ = proxy.send_event(Event::Page { url, finished });
                })
                .build(&window)
                .map_err(|err| {
                    format!("WebView2 tidak bisa dibuka. Pasang WebView2 Runtime dari situs Microsoft. ({err})")
                })?;
            self.window = Some(window);
            self.webview = Some(webview);
            Ok(())
        }
    }

    fn icon() -> Option<Icon> {
        let icon = crate::theme::icon();
        Icon::from_rgba(icon.rgba, icon.width, icon.height).ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_child_outcome() {
        let signed = read_outcome("BFTX-SESI [[\"SAPISID\",\"kunci/abc\"],[\"PREF\",\"hl=id\"]]\n");
        let SignIn::Signed(session) = signed else { panic!("seharusnya masuk") };
        assert_eq!(session.cookie_header(), "SAPISID=kunci/abc; PREF=hl=id");

        assert!(matches!(read_outcome(""), SignIn::Cancelled), "jendela ditutup");
        assert!(matches!(read_outcome("BFTX-SESI [[\"PREF\",\"hl=id\"]]"), SignIn::Failed(_)), "tanpa SAPISID");
        assert!(matches!(read_outcome("BFTX-SESI bukan json"), SignIn::Failed(_)));
        let SignIn::Failed(detail) = read_outcome("BFTX-GALAT WebView2 tidak bisa dibuka.\n") else {
            panic!("seharusnya gagal")
        };
        assert_eq!(detail, "WebView2 tidak bisa dibuka.");
    }

    #[test]
    fn only_youtube_pages_end_the_sign_in() {
        for url in ["https://www.youtube.com", "https://youtube.com/", "https://www.youtube.com/?app=desktop"] {
            assert!(is_youtube(url), "{url}");
        }
        for url in [
            "https://accounts.google.com/v3/signin/identifier",
            "http://www.youtube.com/",
            "https://youtube.com.contoh.net/",
            "https://contoh.net/?next=https://www.youtube.com",
        ] {
            assert!(!is_youtube(url), "{url}");
        }
    }

    #[test]
    fn the_session_waits_for_its_last_cookie() {
        let pair = |name: &str| (name.to_owned(), "rekaan".to_owned());
        assert!(!is_complete(&[pair("SAPISID")], false), "LOGIN_INFO belum terpasang");
        assert!(is_complete(&[pair("SAPISID"), pair("LOGIN_INFO")], false));
        assert!(is_complete(&[pair("SAPISID")], true), "halamannya sudah selesai dimuat");
        assert!(!is_complete(&[pair("LOGIN_INFO")], true), "belum masuk");
    }

    #[test]
    fn a_profile_in_use_is_left_whole() {
        let folder = std::env::temp_dir().join(format!("bftx-video-uji-profil-{}", std::process::id()));
        let deep = folder.join("EBWebView").join("Default");
        std::fs::create_dir_all(&deep).unwrap();
        for name in ["Preferences", "Cookies"] {
            std::fs::write(deep.join(name), "rekaan").unwrap();
        }
        let open = std::fs::File::open(deep.join("Cookies")).unwrap();
        assert!(!try_remove(&folder));
        assert!(deep.join("Preferences").exists() && deep.join("Cookies").exists());
        drop(open);

        // Sisa penghapusan yang terputus ikut hilang.
        std::fs::create_dir_all(discarded(&folder)).unwrap();
        std::fs::write(discarded(&folder).join("Cookies"), "rekaan").unwrap();
        assert!(!try_remove(&folder) && !discarded(&folder).exists());
        assert!(try_remove(&folder) && !folder.exists());
        assert!(try_remove(&folder), "yang sudah tidak ada dianggap selesai");
    }

    #[test]
    fn child_lines_stay_on_one_line() {
        assert_eq!(one_line("satu\r\ndua  tiga\n"), "satu dua tiga");
    }
}
