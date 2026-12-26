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
//! - `beranda`, `topik:musik`, `langganan`, `koleksi`
//! - `pengaturan` atau `pengaturan:<judul bagian>`, misalnya `pengaturan:Tentang`
//! - `cari:<tulisan>`, `kanal:<id>`, `playlist:<id>`
//! - `tonton:<id>` atau `tonton:<id>@<detik>`, lalu `nanti`, `suka`, `ikuti`
//! - `shorts` atau `shorts:<id>`, lalu `roda:1` atau `roda:-1` untuk memutar
//!   roda tetikus satu takik ke Shorts berikutnya atau sebelumnya, dan
//!   mengukur berapa lama sampai videonya jalan
//! - `gulir:<titik>`, `tunjuk:<x>,<y>`, `klik:<x>,<y>`, `kanan:<x>,<y>`,
//!   `tombol:<nama>`, `ketik:<tulisan>`
//! - `ulangi` dan `ulangi:mati` untuk mengulang videonya begitu selesai
//! - `tidur:<menit>`, `tidur:akhir`, dan `tidur:mati` untuk timer tidurnya
//! - `layarpenuh` dan `layarpenuh:mati`, yang hanya mengubah isi jendela
//! - `kecilkan` dan `kecilkan:mati`, seperti tombol kecilkan jendela
//! - `kecil` untuk mengecilkan video ke pojok, lalu `geser:<x>,<y>` untuk
//!   menggesernya sejauh itu dengan tetikus
//! - `jejak` lalu `jejak:mati`, untuk menulis semulus apa gambar videonya
//!   berpindah di antaranya
//! - `ukuran:<lebar>x<tinggi>`, `tunggu:<detik>`, `ukur:<detik>`, dan
//!   `keadaan` untuk menulis keadaan video, subtitle, dan antrean
//! - `potret:<nama>`
//!
//! Dengan `BFTX_VIDEO_DESKTOP_LAIN=1` jendelanya dibuka di desktop Windows lain
//! yang tidak pernah tampil di layar, jadi jendelanya sendiri boleh diubah:
//! `besarkan`, `kembalikan`, `penuh`, dan `penuh:mati`. `letak` menulis letak
//! dan keadaannya, dan `putuskan` menganggap kartu grafisnya terputus.

use std::collections::{BTreeMap, VecDeque};
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::{Duration, Instant};

use bftx_video_app::player::State;
use bftx_video_app::settings::Section;
use bftx_video_app::sleep::Choice;
use bftx_video_app::store::Store;
use bftx_video_app::view::{Action, Load, Route};
use bftx_video_app::window::{self, Frame, Program};
use bftx_video_app::{App, rescue};
use bftx_video_core::model::{ChannelTab, Topic, Video};
use bftx_video_core::youtube;
use egui::{
    self, Event, Key, Modifiers, MouseWheelSource, MouseWheelUnit, PointerButton, Pos2, Rect, TouchPhase, Vec2,
    ViewportCommand, pos2, vec2,
};

/// Setelah sebuah langkah, tunggu sampai isinya selesai dimuat, paling cepat
/// dan paling lama sekian.
const AT_LEAST: Duration = Duration::from_millis(700);
const AT_MOST: Duration = Duration::from_secs(9);
/// Batas waktu seluruh pemeriksaan.
const LIMIT: Duration = Duration::from_secs(150);
/// Lama penunjuk bergerak saat menggeser video kecil, lalu diam sebelum
/// dilepas.
const DRAG: f32 = 0.6;
const HOLD: f32 = 0.2;

const TABS: [ChannelTab; 5] =
    [ChannelTab::Home, ChannelTab::Videos, ChannelTab::Shorts, ChannelTab::Live, ChannelTab::Playlists];

#[derive(Debug, Clone)]
enum Step {
    Do(Box<Action>),
    Keep(&'static str),
    Scroll(f32),
    Turn(f32),
    Point(Pos2),
    Click(Pos2, PointerButton),
    Press(Key),
    Write(String),
    Size(f32, f32),
    Minimize(bool),
    Window(ViewportCommand),
    Place,
    Lose,
    Drag(Vec2),
    Trace(bool),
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
        "pengaturan" => {
            let named = |section: &Section| section.title().eq_ignore_ascii_case(value);
            let section = (!value.is_empty()).then(|| Section::all().find(named));
            if section == Some(None) {
                return Err(format!("bagian Pengaturan tidak dikenal: {value}"));
            }
            Step::Do(Box::new(Action::OpenSettings(section.flatten())))
        }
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
        "shorts" if value.is_empty() => Step::Do(Box::new(Action::BrowseShorts)),
        "shorts" => {
            let video = Video { id: value.to_owned(), short: true, ..Video::default() };
            Step::Do(Box::new(Action::Watch { video, from: None }))
        }
        "roda" => Step::Turn(number()?),
        "nanti" => Step::Keep("nanti"),
        "suka" => Step::Keep("suka"),
        "ikuti" => Step::Keep("ikuti"),
        "kecilkan" => Step::Minimize(value != "mati"),
        "besarkan" => Step::Window(ViewportCommand::Maximized(true)),
        "kembalikan" => Step::Window(ViewportCommand::Maximized(false)),
        "penuh" => Step::Do(Box::new(Action::SetFullscreen(value != "mati"))),
        "letak" => Step::Place,
        "putuskan" => Step::Lose,
        "layarpenuh" => Step::Do(Box::new(Action::SetFullscreen(value != "mati"))),
        "lebar" => Step::Do(Box::new(Action::SetWide(value != "mati"))),
        "kecil" => Step::Do(Box::new(Action::Shrink)),
        "geser" => Step::Drag(place()?.to_vec2()),
        "jejak" => Step::Trace(value != "mati"),
        "kembali" => Step::Do(Box::new(Action::Back)),
        "kualitas" => Step::Do(Box::new(Action::SetQuality(value.parse().ok()))),
        "subtitle" => Step::Do(Box::new(Action::ToggleCaptions)),
        "loncat" => Step::Do(Box::new(Action::Seek(f64::from(number()?)))),
        "ulangi" => Step::Do(Box::new(Action::SetRepeat(value != "mati"))),
        "tidur" => Step::Do(Box::new(Action::SetSleep(match value {
            "mati" => None,
            "akhir" => Some(Choice::EndOfVideo),
            _ => Some(Choice::After(number()? as u32)),
        }))),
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
    /// Dari mana ke mana video kecilnya sedang digeser.
    drag: Option<(Pos2, Pos2)>,
    /// Letak gambar video di tiap bingkai, kalau sedang dicatat.
    trace: Option<Vec<Mark>>,
    /// Lama pekerjaan aplikasi di bingkai ini.
    logic: Duration,
    turn: Option<Turn>,
    /// Jendelanya ada di desktop yang tidak tampil di layar.
    hidden: bool,
}

/// Satu takik roda tetikus di halaman Shorts, sampai Shorts berikutnya jalan.
struct Turn {
    from: String,
    /// Yang berikutnya sudah siap sebelum rodanya diputar.
    ready: bool,
    playing: Option<Duration>,
    frames: u32,
    last_frame: Instant,
    /// Jarak dua bingkai yang paling lama.
    longest: Duration,
}

/// Letak gambar video dan penunjuk di sebuah bingkai, dan lama aplikasinya
/// menyiapkan bingkai itu: pekerjaannya lalu gambarnya.
struct Mark {
    at: Instant,
    logic: Duration,
    ui: Duration,
    rect: Option<Rect>,
    pointer: Option<Pos2>,
    held: bool,
}

/// Menulis semulus apa gambarnya berpindah selama dicatat.
fn describe(marks: &[Mark]) {
    let moved = |pair: &&[Mark]| pair[0].rect != pair[1].rect;
    let steps: Vec<&[Mark]> = marks.windows(2).filter(moved).collect();
    let mut gaps: Vec<f64> = steps.iter().map(|pair| (pair[1].at - pair[0].at).as_secs_f64() * 1000.0).collect();
    gaps.sort_by(f64::total_cmp);
    let jumps = steps.iter().filter_map(|pair| Some((pair[1].rect?.center() - pair[0].rect?.center()).length()));
    println!(
        "  jejak: {} bingkai, gambarnya bergerak di {} bingkai selama {:.0} ms, jarak antar bingkai {:.1} ms, paling lama {:.1} ms, langkah terjauh {:.0} titik",
        marks.len(),
        gaps.len(),
        gaps.iter().sum::<f64>(),
        gaps.get(gaps.len() / 2).copied().unwrap_or_default(),
        gaps.last().copied().unwrap_or_default(),
        jumps.fold(0.0, f32::max),
    );
    let slowest = steps.iter().max_by_key(|pair| pair[1].at - pair[0].at);
    if let Some([before, after]) = slowest {
        let ms = |time: Duration| time.as_secs_f64() * 1000.0;
        println!(
            "  bingkai terlama: pekerjaan {:.1} ms, isi jendela {:.1} ms, sebelumnya {:.1} dan {:.1} ms",
            ms(after.logic),
            ms(after.ui),
            ms(before.logic),
            ms(before.ui),
        );
    }
    // Selisih antara gambar dan penunjuk harus tetap selama digeser.
    let grips: Vec<Vec2> =
        marks.iter().filter(|mark| mark.held).filter_map(|mark| Some(mark.pointer? - mark.rect?.min)).collect();
    if let Some(first) = grips.first() {
        let late = grips.iter().map(|grip| (*grip - *first).length()).fold(0.0, f32::max);
        println!("  digeser {} bingkai, paling jauh {late:.1} titik dari penunjuknya", grips.len());
    }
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
            Route::Shorts(_) => {
                app.reel().is_some_and(|reel| !reel.search.is_loading())
                    && app.watching().is_some_and(|watching| {
                        let playing = matches!(app.snapshot().state, State::Playing | State::Paused);
                        !watching.details.is_loading() && (watching.failure.is_some() || playing)
                    })
            }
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
            Step::Turn(notches) => {
                let from = self.app.watching().map(|watching| watching.video.id.clone()).unwrap_or_default();
                let ready = self.app.next_is_ready();
                let last_frame = Instant::now();
                self.turn = Some(Turn { from, ready, playing: None, frames: 0, last_frame, longest: Duration::ZERO });
                self.events.push(Event::PointerMoved(self.pointer));
                self.events.push(Event::MouseWheel {
                    unit: MouseWheelUnit::Line,
                    delta: vec2(0.0, -notches),
                    phase: TouchPhase::Move,
                    source: MouseWheelSource::Unknown,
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
                ctx.send_viewport_cmd(ViewportCommand::InnerSize(vec2(*width, *height)));
            }
            Step::Minimize(on) => ctx.send_viewport_cmd(ViewportCommand::Minimized(*on)),
            // Jendela yang dibesarkan muncul di monitor, juga dari luar layar.
            Step::Window(command) if self.hidden => ctx.send_viewport_cmd(command.clone()),
            Step::Window(_) => println!("  dilewati, butuh BFTX_VIDEO_DESKTOP_LAIN"),
            Step::Place => ctx.input(|input| {
                let place = input.viewport();
                println!(
                    "  letak {:?}, isi {:?}, dibesarkan {:?}, layar penuh {:?}, dikecilkan {:?}, {} bingkai",
                    place.outer_rect, place.inner_rect, place.maximized, place.fullscreen, place.minimized, self.frames
                );
            }),
            Step::Lose => {}
            Step::Drag(by) => {
                let Some(from) = self.app.picture_rect().map(|rect| rect.center()) else { return };
                self.pointer = from;
                self.drag = Some((from, from + *by));
                self.events.push(Event::PointerMoved(from));
                self.events.push(click(from, PointerButton::Primary, true));
            }
            Step::Trace(true) => self.trace = Some(Vec::new()),
            Step::Trace(false) => describe(&self.trace.take().unwrap_or_default()),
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
        println!("  timer tidur: {:?}, volume {:.2?}", self.app.sleep(), self.app.volume_in_use());
        println!("  diulang: {}", self.app.repeat());
        println!("  antrean: {} video, sekarang nomor {}", queue.videos.len(), queue.index + 1);
        println!("  gambar di {:?}, video kecil di {:?}", self.app.picture_rect(), self.app.settings().mini);
        if let Some(reel) = self.app.reel() {
            let ready = if self.app.next_is_ready() { "siap" } else { "belum siap" };
            println!("  Shorts nomor {} dari {}, berikutnya {ready}", reel.index + 1, reel.videos.len());
        }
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
            Step::Report | Step::Place | Step::Trace(_) => true,
            Step::Turn(_) => {
                let state = self.app.snapshot().state;
                let id = self.app.watching().map(|watching| watching.video.id.as_str());
                let Some(turn) = &mut self.turn else { return true };
                if turn.playing.is_none() && state == State::Playing && id != Some(turn.from.as_str()) {
                    turn.playing = Some(waited);
                }
                // Geserannya sendiri selesai kurang dari setengah detik.
                if waited < Duration::from_millis(500) || (turn.playing.is_none() && waited < AT_MOST) {
                    return false;
                }
                let playing =
                    turn.playing.map_or_else(|| "tidak jalan".to_owned(), |time| format!("jalan setelah {time:.0?}"));
                println!(
                    "  pindah ke {}: {playing}, {} sebelumnya, {} bingkai, jarak terlama {:.0?}, RAM {:.0} MB",
                    id.unwrap_or("tidak ada"),
                    if turn.ready { "siap" } else { "belum siap" },
                    turn.frames,
                    turn.longest,
                    memory().0,
                );
                self.turn = None;
                true
            }
            Step::Drag(_) => {
                let Some((from, to)) = self.drag else { return true };
                let share = waited.as_secs_f32() / DRAG;
                let at = from.lerp(to, share.min(1.0));
                if at != self.pointer {
                    self.pointer = at;
                    self.events.push(Event::PointerMoved(at));
                }
                if waited.as_secs_f32() < DRAG + HOLD {
                    return false;
                }
                self.drag = None;
                self.events.push(Event::PointerButton {
                    pos: to,
                    button: PointerButton::Primary,
                    pressed: false,
                    modifiers: Modifiers::NONE,
                });
                true
            }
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

impl Program for Probe {
    fn input(&mut self, _ctx: &egui::Context, input: &mut egui::RawInput) {
        // Jendelanya tidak aktif, tetapi masukannya diperlakukan seperti aktif.
        // Yang berlaku hanya masukan dari langkah-langkahnya.
        input.focused = true;
        input.events = std::mem::take(&mut self.events);
    }

    fn background(&self) -> egui::Color32 {
        self.app.background()
    }

    fn closing(&mut self) {
        self.app.closing();
    }

    fn logic(&mut self, ctx: &egui::Context, frame: &Frame) {
        let started = Instant::now();
        self.app.logic(ctx, frame);
        self.logic = started.elapsed();
        // Tidak boleh terlihat di monitor pengguna.
        let place = ctx.input(|input| input.viewport().outer_rect);
        let trouble = if !self.hidden && place.is_some_and(|place| place.right() > -1000.0) {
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
                if let Some(failure) = self.app.watching().and_then(|watching| watching.failure.as_ref()) {
                    println!("  video gagal: {}", failure.reason);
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
                    if matches!(step, Step::Lose) {
                        println!("  kartu grafisnya diputus");
                        frame.lose_graphics();
                    }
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
        if self.drag.is_some() || self.turn.is_some() {
            ctx.request_repaint();
        } else if !matches!(self.now, Some(Step::Measure(_))) {
            ctx.request_repaint_after(Duration::from_millis(30));
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui) {
        self.frames += 1;
        if self.counted.is_some() {
            for cause in ui.ctx().repaint_causes() {
                let file = cause.file.rsplit(['/', '\\']).next().unwrap_or_default();
                *self.causes.entry(format!("{file}:{} {}", cause.line, cause.reason)).or_default() += 1;
            }
        }
        let started = Instant::now();
        if let Some(turn) = &mut self.turn {
            turn.longest = turn.longest.max(started - turn.last_frame);
            turn.last_frame = started;
            turn.frames += 1;
        }
        self.app.ui(ui);
        let spent = started.elapsed();
        if let Some(trace) = &mut self.trace {
            let (pointer, held) = ui.input(|input| (input.pointer.latest_pos(), input.pointer.is_decidedly_dragging()));
            let rect = self.app.picture_rect();
            trace.push(Mark { at: Instant::now(), logic: self.logic, ui: spent, rect, pointer, held });
        }
    }
}

/// Memindahkan program ini ke desktop Windows lain, sebelum ada jendela yang
/// dibuat. Desktop itu hilang sendiri begitu programnya selesai.
fn elsewhere() -> windows::core::Result<()> {
    use windows::Win32::Foundation::GENERIC_ALL;
    use windows::Win32::System::StationsAndDesktops::{CreateDesktopW, DESKTOP_CONTROL_FLAGS, SetThreadDesktop};
    use windows::core::w;
    // Aman: desktopnya dipegang sampai programnya selesai.
    unsafe {
        let name = w!("bftx-video-uji");
        let desktop = CreateDesktopW(name, None, None, DESKTOP_CONTROL_FLAGS(0), GENERIC_ALL.0, None)?;
        SetThreadDesktop(desktop)
    }
}

fn main() -> ExitCode {
    let started = Instant::now();
    let hidden = std::env::var_os("BFTX_VIDEO_DESKTOP_LAIN").is_some();
    if hidden && let Err(err) = elsewhere() {
        eprintln!("Desktop lain tidak bisa dibuat: {err}");
        return ExitCode::FAILURE;
    }
    let mut words = std::env::args().skip(1).filter(|word| word != rescue::AGAIN);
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
    if !hidden {
        options.viewport = options.viewport.with_position([-20000.0, -20000.0]).with_active(false).with_taskbar(false);
    }
    let run = window::run(options, move |ctx, frame| {
        println!("Penggambar: {}", frame.graphics());
        let mut app = App::with_store(ctx, store, Some(frame.canvas()));
        if !hidden {
            app.hold_window();
        }
        // Tanpa suara, sebelum pemutarnya dibuka.
        if !muted {
            app.perform(Action::ToggleMute);
        }
        let (for_shots, shots) = mpsc::channel();
        Box::new(Probe {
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
            drag: None,
            trace: None,
            logic: Duration::ZERO,
            turn: None,
            hidden,
        })
    });
    match run {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            println!("Jendelanya berhenti: {err}");
            // Seperti aplikasinya: dibuka lagi sekali, lalu diberi tahu.
            if std::env::var_os("BFTX_VIDEO_PESAN").is_some() {
                rescue::after(&err, started.elapsed());
            }
            ExitCode::FAILURE
        }
    }
}
