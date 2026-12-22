//! Menjalankan aplikasi yang sebenarnya di luar layar, tanpa suara, lalu
//! memotretnya.
//!
//! Uji di `tests/` menggambar lewat pustaka uji dengan isi buatan. Program ini
//! membuka jendela aplikasi sungguhan dengan kartu grafis komputer ini dan isi
//! dari YouTube, tetapi di luar layar, tanpa mengambil fokus, dan tanpa tombol
//! di bilah tugas. Pengaturan dan koleksi pengguna tidak dibaca dan tidak
//! ditulis. Kalau simpanannya sendiri yang diperiksa, isi `BFTX_VIDEO_DATA`
//! dengan folder kosong. Langkah-langkahnya ditulis berurutan:
//!
//! ```text
//! cargo run -p bftx-video-app --example jendela -- <folder potret> <langkah>...
//! ```
//!
//! - `beranda`, `topik:musik`, `langganan`, `koleksi`, `pengaturan`
//! - `cari:<tulisan>`, `kanal:<id>`, `playlist:<id>`
//! - `tonton:<id>` atau `tonton:<id>@<detik>`, lalu `nanti`, `suka`, `ikuti`
//! - `gulir:<titik>`, `tunjuk:<x>,<y>`, `klik:<x>,<y>`, `kanan:<x>,<y>`,
//!   `tombol:<nama>`, `ketik:<tulisan>`
//! - `layarpenuh` dan `layarpenuh:mati`, yang hanya mengubah isi jendela
//! - `kecilkan` dan `kecilkan:mati`, seperti tombol kecilkan jendela
//! - `ukuran:<lebar>x<tinggi>`, `tunggu:<detik>`, `ukur:<detik>`, dan
//!   `keadaan` untuk menulis keadaan video, subtitle, dan antrean
//! - `potret:<nama>`

use std::collections::{BTreeMap, VecDeque};
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::{Duration, Instant};

use bftx_video_app::player::State;
use bftx_video_app::store::Store;
use bftx_video_app::view::{Action, Load, Route};
use bftx_video_app::{App, NAME};
use bftx_video_core::model::{ChannelTab, Topic, Video};
use bftx_video_core::youtube;
use eframe::egui::{
    self, Event, Key, Modifiers, MouseWheelSource, MouseWheelUnit, PointerButton, Pos2, TouchPhase, pos2, vec2,
};

/// Setelah sebuah langkah, tunggu sampai isinya selesai dimuat, paling cepat
/// dan paling lama sekian.
const AT_LEAST: Duration = Duration::from_millis(700);
const AT_MOST: Duration = Duration::from_secs(9);
/// Batas waktu seluruh pemeriksaan.
const LIMIT: Duration = Duration::from_secs(150);

const TABS: [ChannelTab; 5] =
    [ChannelTab::Home, ChannelTab::Videos, ChannelTab::Shorts, ChannelTab::Live, ChannelTab::Playlists];

#[derive(Debug, Clone)]
enum Step {
    Do(Box<Action>),
    Keep(&'static str),
    Scroll(f32),
    Point(Pos2),
    Click(Pos2, PointerButton),
    Press(Key),
    Write(String),
    Size(f32, f32),
    Minimize(bool),
    Wait(f32),
    Measure(f32),
    Report,
    Shot(String),
}

fn parse(word: &str) -> Result<Step, String> {
    let (name, value) = word.split_once(':').unwrap_or((word, ""));
    let go = |route: Route| Step::Do(Box::new(Action::Go(route)));
    let number = || value.parse::<f32>().map_err(|_| format!("angka salah: {word}"));
    let place = || {
        let (x, y) = value.split_once(',').ok_or_else(|| format!("letak salah: {word}"))?;
        let part = |text: &str| text.parse::<f32>().map_err(|_| format!("letak salah: {word}"));
        Ok::<Pos2, String>(pos2(part(x)?, part(y)?))
    };
    Ok(match name {
        "beranda" => go(Route::Home),
        "langganan" => go(Route::Subscriptions),
        "koleksi" => go(Route::Library),
        "pengaturan" => go(Route::Settings),
        "topik" => {
            let topic = Topic::ALL.into_iter().find(|topic| topic.name().eq_ignore_ascii_case(value));
            go(Route::Topic(topic.ok_or_else(|| format!("topik tidak dikenal: {value}"))?))
        }
        "kanal" => go(Route::Channel(value.to_owned())),
        "tab" => {
            let tab = TABS.into_iter().find(|tab| tab.name().eq_ignore_ascii_case(value));
            Step::Do(Box::new(Action::OpenTab(tab.ok_or_else(|| format!("tab tidak dikenal: {value}"))?)))
        }
        "playlist" => go(Route::Playlist(value.to_owned())),
        "cari" => Step::Do(Box::new(Action::Search(value.to_owned()))),
        "tonton" => {
            let (id, from) = value.split_once('@').map_or((value, None), |(id, from)| (id, from.parse().ok()));
            let video = Video { id: id.to_owned(), ..Video::default() };
            Step::Do(Box::new(Action::Watch { video, from }))
        }
        "nanti" => Step::Keep("nanti"),
        "suka" => Step::Keep("suka"),
        "ikuti" => Step::Keep("ikuti"),
        "kecilkan" => Step::Minimize(value != "mati"),
        "layarpenuh" => Step::Do(Box::new(Action::SetFullscreen(value != "mati"))),
        "lebar" => Step::Do(Box::new(Action::SetWide(value != "mati"))),
        "kecil" => Step::Do(Box::new(Action::Shrink)),
        "kembali" => Step::Do(Box::new(Action::Back)),
        "kualitas" => Step::Do(Box::new(Action::SetQuality(value.parse().ok()))),
        "subtitle" => Step::Do(Box::new(Action::ToggleCaptions)),
        "loncat" => Step::Do(Box::new(Action::Seek(f64::from(number()?)))),
        "gulir" => Step::Scroll(number()?),
        "tunjuk" => Step::Point(place()?),
        "klik" => Step::Click(place()?, PointerButton::Primary),
        "kanan" => Step::Click(place()?, PointerButton::Secondary),
        "tombol" => Step::Press(Key::from_name(value).ok_or_else(|| format!("tombol tidak dikenal: {value}"))?),
        "ketik" => Step::Write(value.to_owned()),
        "ukuran" => {
            let (width, height) = value.split_once('x').ok_or_else(|| format!("ukuran salah: {word}"))?;
            let part = |text: &str| text.parse::<f32>().map_err(|_| format!("ukuran salah: {word}"));
            Step::Size(part(width)?, part(height)?)
        }
        "tunggu" => Step::Wait(number()?),
        "ukur" => Step::Measure(number()?),
        "keadaan" => Step::Report,
        "potret" => Step::Shot(value.to_owned()),
        _ => return Err(format!("langkah tidak dikenal: {word}")),
    })
}

struct Probe {
    app: App,
    target: PathBuf,
    steps: VecDeque<Step>,
    now: Option<Step>,
    since: Instant,
    started: Instant,
    calm: u32,
    pointer: Pos2,
    events: Vec<Event>,
    asked: bool,
    shots: Receiver<Arc<egui::ColorImage>>,
    for_shots: Sender<Arc<egui::ColorImage>>,
    frames: u32,
    /// Gambar video dan bingkai jendela di awal pengukuran.
    counted: Option<(Instant, u32, f64, f64)>,
    /// Alasan tiap bingkai digambar selama pengukuran, dan berapa kali.
    causes: BTreeMap<String, u32>,
}

/// RAM aplikasi dalam MB: yang dipakai sendiri dan yang terlihat di Pengelola
/// Tugas.
fn memory() -> (f64, f64) {
    use windows::Win32::System::ProcessStatus::{
        GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS, PROCESS_MEMORY_COUNTERS_EX2,
    };
    use windows::Win32::System::Threading::GetCurrentProcess;
    let mut counters = PROCESS_MEMORY_COUNTERS_EX2::default();
    let size = size_of::<PROCESS_MEMORY_COUNTERS_EX2>() as u32;
    let pointer = (&raw mut counters).cast::<PROCESS_MEMORY_COUNTERS>();
    if unsafe { GetProcessMemoryInfo(GetCurrentProcess(), pointer, size) }.is_err() {
        return (0.0, 0.0);
    }
    let mb = |bytes: usize| bytes as f64 / (1024.0 * 1024.0);
    (mb(counters.PrivateUsage), mb(counters.PrivateWorkingSetSize))
}

/// Waktu prosesor yang sudah dipakai aplikasi, dalam detik.
fn processor() -> f64 {
    use windows::Win32::Foundation::FILETIME;
    use windows::Win32::System::Threading::{GetCurrentProcess, GetProcessTimes};
    let (mut made, mut ended) = (FILETIME::default(), FILETIME::default());
    let (mut system, mut user) = (FILETIME::default(), FILETIME::default());
    if unsafe { GetProcessTimes(GetCurrentProcess(), &mut made, &mut ended, &mut system, &mut user) }.is_err() {
        return 0.0;
    }
    let seconds =
        |time: FILETIME| ((u64::from(time.dwHighDateTime) << 32) | u64::from(time.dwLowDateTime)) as f64 / 1e7;
    seconds(system) + seconds(user)
}

impl Probe {
    fn settled(&self) -> bool {
        let app = &self.app;
        let page = match app.route() {
            Route::Home | Route::Topic(_) => !app.topics().values().any(Load::is_loading),
            Route::Search => app.search().is_none_or(|search| !search.page.is_loading()),
            Route::Channel(id) => app.channel(id).is_none_or(|view| {
                !view.page.is_loading() && view.tabs.get(&view.tab).is_none_or(|tab| !tab.feed.is_loading())
            }),
            Route::Playlist(id) => app.playlist(id).is_none_or(|view| !view.page.is_loading()),
            Route::Watch(_) => app.watching().is_none_or(|watching| {
                let playing = matches!(app.snapshot().state, State::Playing | State::Paused | State::Ended);
                !watching.details.is_loading() && (watching.failure.is_some() || playing)
            }),
            _ => true,
        };
        page && app.images().waiting() == 0
    }

    /// Mulai sebuah langkah.
    fn begin(&mut self, step: &Step, ctx: &egui::Context) {
        let click = |at: Pos2, button: PointerButton, pressed: bool| Event::PointerButton {
            pos: at,
            button,
            pressed,
            modifiers: Modifiers::NONE,
        };
        match step {
            Step::Do(action) => self.app.perform((**action).clone()),
            Step::Keep(kind) => {
                let Some(video) = self.app.watching().map(|watching| watching.video.clone()) else { return };
                match *kind {
                    "nanti" => self.app.perform(Action::ToggleLater(video)),
                    "suka" => self.app.perform(Action::ToggleLike(video)),
                    _ => {
                        let details = self.app.watching().and_then(|watching| watching.details.ready());
                        if let Some(channel) = details.map(|details| details.channel.clone()) {
                            self.app.perform(Action::ToggleFollow(channel));
                        }
                    }
                }
            }
            Step::Scroll(points) => {
                self.events.push(Event::PointerMoved(self.pointer));
                self.events.push(Event::MouseWheel {
                    unit: MouseWheelUnit::Point,
                    delta: vec2(0.0, -points),
                    phase: TouchPhase::Move,
                    source: MouseWheelSource::Trackpad,
                    modifiers: Modifiers::NONE,
                });
            }
            Step::Point(at) => {
                self.pointer = *at;
                self.events.push(Event::PointerMoved(*at));
            }
            Step::Click(at, button) => {
                self.pointer = *at;
                self.events.push(Event::PointerMoved(*at));
                self.events.push(click(*at, *button, true));
                self.events.push(click(*at, *button, false));
            }
            Step::Press(key) => {
                for pressed in [true, false] {
                    let (key, physical_key) = (*key, None);
                    self.events.push(Event::Key {
                        key,
                        physical_key,
                        pressed,
                        repeat: false,
                        modifiers: Modifiers::NONE,
                    });
                }
            }
            Step::Write(text) => self.events.push(Event::Text(text.clone())),
            Step::Size(width, height) => {
                ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(vec2(*width, *height)));
            }
            Step::Minimize(on) => ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(*on)),
            Step::Wait(_) => {}
            Step::Report => self.report(),
            Step::Measure(_) => {
                self.counted = Some((Instant::now(), self.frames, self.app.snapshot().position, processor()));
                self.causes.clear();
            }
            Step::Shot(_) => {
                let sender = self.for_shots.clone();
                let repaint = ctx.clone();
                ctx.request_screenshot(move |image| {
                    let _ = sender.send(image);
                    repaint.request_repaint();
                });
            }
        }
    }

    /// Keadaan video, subtitle, dan antrean. Alamat subtitle tidak ditulis,
    /// karena memuat alamat IP.
    fn report(&self) {
        let (snapshot, queue) = (self.app.snapshot(), self.app.queue());
        println!("  {:?} di detik {:.1} dari {:.1}", snapshot.state, snapshot.position, snapshot.length);
        println!("  antrean: {} video, sekarang nomor {}", queue.videos.len(), queue.index + 1);
        let Some(watching) = self.app.watching() else { return };
        println!("  video: {} ({})", watching.video.title, watching.video.id);
        let names: Vec<_> = watching.tracks.iter().map(|track| track.name.as_str()).collect();
        println!("  subtitle: {} jalur {names:?}, terpilih {:?}", names.len(), watching.track);
        match &watching.cues {
            Load::Loading => println!("  isi subtitle: dimuat"),
            Load::Failed { .. } => println!("  isi subtitle: gagal"),
            Load::Ready(cues) => {
                let now = youtube::showing(cues, snapshot.position);
                let spans: Vec<_> = now.iter().map(|cue| (cue.start, cue.end)).collect();
                println!("  isi subtitle: {} baris, tampil {spans:?}", cues.len());
            }
        }
    }

    /// Langkah ini sudah selesai.
    fn finished(&mut self, step: &Step) -> bool {
        let waited = self.since.elapsed();
        match step {
            Step::Wait(seconds) => waited.as_secs_f32() >= *seconds,
            Step::Report => true,
            Step::Measure(seconds) => {
                if waited.as_secs_f32() < *seconds {
                    return false;
                }
                if let Some((at, frames, position, busy)) = self.counted.take() {
                    let time = at.elapsed().as_secs_f64();
                    let snapshot = self.app.snapshot();
                    println!(
                        "  ukur {time:.1} dtk: {:.1} bingkai per detik, prosesor {:.1}% satu inti, video maju {:.1} dtk, {:?}, kualitas {:?}, di depan {:.0} dtk",
                        f64::from(self.frames - frames) / time,
                        (processor() - busy) / time * 100.0,
                        snapshot.position - position,
                        snapshot.state,
                        snapshot.quality,
                        snapshot.buffered - snapshot.position,
                    );
                    let mut causes: Vec<_> = self.causes.iter().collect();
                    causes.sort_by_key(|(_, count)| std::cmp::Reverse(**count));
                    for (cause, count) in causes.into_iter().take(4) {
                        println!("    {count} kali karena {cause}");
                    }
                }
                true
            }
            Step::Shot(name) => {
                let Ok(image) = self.shots.try_recv() else { return false };
                let size = (image.width() as u32, image.height() as u32);
                let file = self.target.join(format!("{name}.png"));
                let saved = image::RgbaImage::from_raw(size.0, size.1, image.as_raw().to_vec())
                    .ok_or_else(|| "ukuran potret salah".to_owned())
                    .and_then(|picture| picture.save(&file).map_err(|err| err.to_string()));
                let ((own, visible), (count, bytes)) = (memory(), self.app.images().usage());
                println!(
                    "{name}: {}x{}, RAM {own:.0} MB ({visible:.0} MB di memori), {count} gambar {:.0} MB, {}",
                    size.0,
                    size.1,
                    bytes as f64 / 1_048_576.0,
                    saved.map_or_else(|err| format!("gagal disimpan: {err}"), |()| "tersimpan".to_owned())
                );
                true
            }
            _ => {
                self.calm = if self.settled() { self.calm + 1 } else { 0 };
                (waited >= AT_LEAST && self.calm >= 6) || waited >= AT_MOST
            }
        }
    }
}

impl eframe::App for Probe {
    fn raw_input_hook(&mut self, _ctx: &egui::Context, input: &mut egui::RawInput) {
        // Jendelanya tidak aktif, tetapi masukannya diperlakukan seperti aktif.
        // Yang berlaku hanya masukan dari langkah-langkahnya.
        input.focused = true;
        input.events = std::mem::take(&mut self.events);
    }

    fn on_exit(&mut self) {
        eframe::App::on_exit(&mut self.app);
    }

    fn logic(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        eframe::App::logic(&mut self.app, ctx, frame);
        // Tidak boleh terlihat di monitor pengguna.
        let place = ctx.input(|input| input.viewport().outer_rect);
        let trouble = if place.is_some_and(|place| place.right() > -1000.0) {
            Some(format!("jendelanya pindah ke layar, {place:?}"))
        } else if self.started.elapsed() > LIMIT {
            Some(format!("belum selesai setelah {} detik", LIMIT.as_secs()))
        } else {
            None
        };
        if let Some(trouble) = trouble {
            println!("Gagal: {trouble}, di langkah {:?}", self.now);
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            self.steps.clear();
            self.now = None;
            return;
        }
        if let Some(step) = self.now.take() {
            if self.finished(&step) {
                if let Some(message) = self.app.watching().and_then(|watching| watching.failure.clone()) {
                    println!("  video gagal: {message}");
                }
            } else {
                self.now = Some(step);
            }
        }
        if self.now.is_none() && !self.asked {
            match self.steps.pop_front() {
                Some(step) => {
                    self.since = Instant::now();
                    self.calm = 0;
                    self.begin(&step, ctx);
                    self.now = Some(step);
                }
                None => {
                    self.asked = true;
                    println!(
                        "Kontrol media: {}",
                        if self.app.media_attached() { "terdaftar" } else { "tidak terdaftar" }
                    );
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
            }
        }
        if !matches!(self.now, Some(Step::Measure(_))) {
            ctx.request_repaint_after(Duration::from_millis(30));
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        self.frames += 1;
        if self.counted.is_some() {
            for cause in ui.ctx().repaint_causes() {
                let file = cause.file.rsplit(['/', '\\']).next().unwrap_or_default();
                *self.causes.entry(format!("{file}:{} {}", cause.line, cause.reason)).or_default() += 1;
            }
        }
        eframe::App::ui(&mut self.app, ui, frame);
    }
}

fn main() -> ExitCode {
    let mut words = std::env::args().skip(1);
    let Some(target) = words.next().map(PathBuf::from) else {
        eprintln!("Pemakaian: jendela <folder potret> <langkah>...");
        return ExitCode::from(2);
    };
    let steps: VecDeque<Step> = match words.map(|word| parse(&word)).collect() {
        Ok(steps) => steps,
        Err(problem) => {
            eprintln!("{problem}");
            return ExitCode::from(2);
        }
    };
    if let Err(err) = std::fs::create_dir_all(&target) {
        eprintln!("{}: {err}", target.display());
        return ExitCode::FAILURE;
    }

    let folder = std::env::var_os("BFTX_VIDEO_DATA").filter(|folder| !folder.is_empty());
    let store = folder.map_or_else(Store::nowhere, |folder| Store::at(folder.into()));
    let muted = store.load_settings().muted;
    let mut options = bftx_video_app::options_for(&store);
    // Di luar layar, tanpa fokus, tanpa tombol di bilah tugas.
    options.viewport = options.viewport.with_position([-20000.0, -20000.0]).with_active(false).with_taskbar(false);
    let run = eframe::run_native(
        NAME,
        options,
        Box::new(move |creation| {
            let mut app = App::with_store(&creation.egui_ctx, store, creation.wgpu_render_state.clone());
            app.hold_window();
            // Tanpa suara, sebelum pemutarnya dibuka.
            if !muted {
                app.perform(Action::ToggleMute);
            }
            let (for_shots, shots) = mpsc::channel();
            Ok(Box::new(Probe {
                app,
                target,
                steps,
                now: None,
                since: Instant::now(),
                started: Instant::now(),
                calm: 0,
                pointer: pos2(700.0, 420.0),
                events: Vec::new(),
                asked: false,
                shots,
                for_shots,
                frames: 0,
                counted: None,
                causes: BTreeMap::new(),
            }))
        }),
    );
    match run {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("Jendela tidak bisa dibuka: {err}");
            ExitCode::FAILURE
        }
    }
}
