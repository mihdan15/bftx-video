//! Pemutar video.
//!
//! Yang mengunduh, mendekode, dan menyelaraskan gambar dengan suara adalah
//! `MediaPlayer` bawaan Windows, yang memakai dekoder H.264 di kartu grafis.
//! Aplikasi ini hanya menyiapkan daftarnya (`source`) dan mengambil gambar
//! jadinya untuk digambar di jendela (`surface`).

mod gate;
mod pace;
mod screen;
mod source;
mod stash;
mod strain;
mod surface;

use std::sync::atomic::{AtomicBool, AtomicI64, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use bftx_video_core::hls::Variant;
use windows::Foundation::{TimeSpan, TypedEventHandler};
use windows::Media::Playback::{MediaPlaybackState, MediaPlayer, MediaPlayerError, MediaPlayerFailedEventArgs};
use windows::Win32::Foundation::{ERROR_MOD_NOT_FOUND, LUID, REGDB_E_CLASSNOTREG};
use windows::core::{Ref, Result};

pub use pace::Pace;
pub use screen::{Picture, Screen};
use source::Queue;
pub use source::Source;
pub use stash::Stash;
pub use strain::Strain;
pub use surface::{Latest, SLOTS, Shared, Surfaces};

/// Satuan waktu Windows per detik.
const TICKS: f64 = 10_000_000.0;
/// Selama sekian milidetik sesudah lompat, semua gambar disalin tanpa disaring,
/// karena posisinya sudah berubah sebelum gambar barunya datang.
const SETTLE_MS: u64 = 700;

/// Siaran langsung dianggap diputar di ujungnya kalau tertinggal kurang dari
/// sekian detik.
pub const LIVE_EDGE: f64 = 45.0;

/// Windows edisi N, dan Windows yang komponennya dikurangi, tidak punya pemutar
/// media.
const MISSING: &str = "Pemutar media bawaan Windows tidak ada di komputer ini. Windows edisi N butuh Media Feature Pack, yang dipasang lewat Pengaturan Windows di bagian Fitur opsional.";

/// Keadaan pemutar.
#[derive(Debug, Clone, Default, PartialEq)]
pub enum State {
    /// Belum ada video.
    #[default]
    Empty,
    /// Membuka video, atau menunggu unduhan.
    Waiting,
    Playing,
    Paused,
    /// Selesai sampai akhir.
    Ended,
    Failed(String),
}

/// Keadaan pemutar pada satu saat, untuk digambar.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Snapshot {
    pub state: State,
    /// Dalam detik.
    pub position: f64,
    /// Detik pertama yang bisa dijangkau. Selain siaran langsung selalu nol.
    pub start: f64,
    /// Panjang video dalam detik. Untuk siaran langsung, ujung yang bisa
    /// dijangkau.
    pub length: f64,
    /// Sampai detik berapa videonya sudah diunduh.
    pub buffered: f64,
    pub rate: f64,
    pub live: bool,
    /// Kualitas yang sedang tampil.
    pub quality: Option<u32>,
}

/// Yang dilaporkan Windows dari utasnya sendiri.
struct Events {
    failure: Mutex<Option<String>>,
    ended: AtomicBool,
    /// Gambar per detik video yang dipasang, sebagai bit `f32`.
    fps: AtomicU32,
    /// Nomor gambar yang terakhir disalin.
    frame: AtomicI64,
    /// Milidetik sejak `start` saat terakhir melompat atau memasang video.
    moved: AtomicU64,
    /// Posisi mulai siaran langsung, dipasang begitu videonya terbuka.
    from: Mutex<Option<TimeSpan>>,
    /// Antrean unduhan video yang dipasang, supaya ikut maju.
    queue: Mutex<Option<Arc<Queue>>>,
    /// Berapa kali Windows menawarkan gambar.
    offers: AtomicU64,
    start: Instant,
    wake: Box<dyn Fn() + Send + Sync>,
}

impl Events {
    fn now(&self) -> u64 {
        self.start.elapsed().as_millis() as u64
    }

    fn reset(&self) {
        *self.failure.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = None;
        self.ended.store(false, Ordering::Relaxed);
        self.touch();
    }

    fn touch(&self) {
        self.frame.store(-1, Ordering::Relaxed);
        self.moved.store(self.now(), Ordering::Relaxed);
    }
}

pub struct Player {
    media: MediaPlayer,
    surfaces: Arc<Surfaces>,
    events: Arc<Events>,
    source: Option<Source>,
    pace: Arc<Pace>,
    rate: f64,
    repeat: bool,
    /// Volume pilihan pengguna, dan pengalinya untuk video yang dipasang.
    volume: f32,
    gain: f32,
}

impl Player {
    /// Membuka pemutar. `adapter` adalah kartu grafis jendela, dan `pace`
    /// pemilih kualitas yang juga dipakai saat membuat `Source`. `wake`
    /// dipanggil dari utas Windows tiap ada gambar atau kabar baru.
    pub fn new(
        adapter: Option<LUID>,
        pace: Arc<Pace>,
        wake: impl Fn() + Send + Sync + 'static,
    ) -> std::result::Result<Player, String> {
        open(adapter, pace, Box::new(wake)).map_err(|err| refusal(&err))
    }

    /// Pemilih kualitas, dipakai saat membuat `Source`.
    pub fn pace(&self) -> &Arc<Pace> {
        &self.pace
    }

    /// Tempat gambar video.
    pub fn surfaces(&self) -> &Arc<Surfaces> {
        &self.surfaces
    }

    /// Memasang video dan langsung memutarnya dari detik `from`.
    pub fn load(&mut self, source: Source, from: f64) {
        self.surfaces.clear();
        self.install(source, from, true);
    }

    /// Memasang video tanpa memutarnya. Gambar pertamanya disiapkan, jadi
    /// begitu [`play`](Player::play) dipanggil videonya langsung jalan.
    pub fn hold(&mut self, source: Source) {
        self.surfaces.clear();
        self.install(source, 0.0, false);
    }

    /// Suara yang sedang dipasang, seperti di [`Source::sound`].
    pub fn sound(&self) -> Option<usize> {
        self.source.as_ref().map(|source| source.sound)
    }

    /// Memasang ulang video yang sama di posisi yang sama, dengan kualitas atau
    /// suara lain. Gambar terakhir tetap tampil sampai yang baru datang.
    pub fn replace(&mut self, source: Source) {
        let now = self.snapshot();
        // Siaran langsung yang diputar di ujungnya disambung di ujungnya juga.
        let edge = now.live && now.length - now.position < LIVE_EDGE;
        self.install(source, if edge { 0.0 } else { now.position }, now.state != State::Paused);
    }

    fn install(&mut self, source: Source, from: f64, play: bool) {
        let fps = source.variants.iter().map(|variant| variant.fps).fold(0.0, f32::max);
        self.events.reset();
        self.events.fps.store(if fps > 0.0 { fps } else { 30.0 }.to_bits(), Ordering::Relaxed);
        *self.events.queue.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(Arc::clone(&source.queue));
        source.queue.advance(span(from).Duration);
        // Posisi yang dipasang sebelum videonya terbuka diabaikan untuk siaran
        // langsung, yang selalu mulai dari ujungnya.
        let late = (source.live && from > 0.5).then(|| span(from));
        *self.events.from.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = late;
        // Yang bagian awalnya sudah diambil dimulai dengan kualitas itu.
        if !source.warm {
            source.steer(&self.pace, 0.0);
        }
        self.gain = source.gain;
        self.apply_volume();
        let start = || -> Result<()> {
            self.media.SetSource(&source.item)?;
            let session = self.media.PlaybackSession()?;
            if from > 0.5 && !source.live {
                session.SetPosition(span(from))?;
            }
            session.SetPlaybackRate(if source.live { 1.0 } else { self.rate })?;
            if play { self.media.Play() } else { self.media.Pause() }
        };
        if let Err(err) = start() {
            self.fail(err.message());
        }
        self.source = Some(source);
    }

    /// Melepas video.
    pub fn unload(&mut self) {
        let _ = self.media.Pause();
        let _ = self.media.SetSource(None);
        *self.events.queue.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = None;
        self.source = None;
        self.surfaces.clear();
        self.events.reset();
    }

    pub fn play(&self) {
        // Setelah selesai, tombol putar mengulang dari awal.
        if self.events.ended.swap(false, Ordering::Relaxed) {
            self.seek(0.0);
        }
        let _ = self.media.Play();
    }

    pub fn pause(&self) {
        let _ = self.media.Pause();
    }

    /// Melompat ke detik `to`.
    pub fn seek(&self, to: f64) {
        self.events.ended.store(false, Ordering::Relaxed);
        self.events.touch();
        if let Some(source) = &self.source {
            source.queue.advance(span(to).Duration);
        }
        if let Ok(session) = self.media.PlaybackSession() {
            let _ = session.SetPosition(span(to));
        }
        // Yang masih ditahan milik bagian lama. Windows membatalkannya sendiri.
        if let Some(source) = &self.source {
            source.queue.release_all();
        }
    }

    /// Mengulang videonya dari awal begitu selesai, tanpa berhenti. Murah
    /// dipanggil berulang.
    pub fn set_repeat(&mut self, on: bool) {
        if self.repeat != on && self.media.SetIsLoopingEnabled(on).is_ok() {
            self.repeat = on;
        }
    }

    /// Mengatur volume, 0 sampai 1. Video yang lebih keras dari biasanya
    /// dipelankan lagi dari angka ini.
    pub fn set_volume(&mut self, volume: f32, muted: bool) {
        self.volume = volume.clamp(0.0, 1.0);
        self.apply_volume();
        let _ = self.media.SetIsMuted(muted);
    }

    fn apply_volume(&self) {
        let _ = self.media.SetVolume(f64::from(self.volume * self.gain));
    }

    /// Volume yang sampai di Windows. Untuk program pemeriksa.
    pub fn volume(&self) -> f64 {
        self.media.Volume().unwrap_or_default()
    }

    /// Mengatur kecepatan putar, 1 berarti biasa.
    pub fn set_rate(&mut self, rate: f64) {
        self.rate = rate;
        let live = self.source.as_ref().is_some_and(|source| source.live);
        if let Ok(session) = self.media.PlaybackSession() {
            let _ = session.SetPlaybackRate(if live { 1.0 } else { rate });
        }
    }

    /// Mengunci kualitas, misalnya 1080, atau `None` untuk otomatis. Bagian
    /// yang sudah terunduh tetap berkualitas lama. Supaya langsung terlihat,
    /// pasang ulang videonya dengan `replace`.
    pub fn set_quality(&self, quality: Option<u32>) {
        self.pace.set_wanted(quality);
        self.steer();
    }

    /// Mencatat tinggi gambar video di layar dalam piksel. Kualitas otomatis
    /// tidak melebihi yang terlihat.
    pub fn set_height(&self, height: u32) {
        if self.pace.set_height(height) {
            self.steer();
        }
    }

    /// Benar kalau kualitas yang sedang tampil di bawah yang pantas untuk
    /// ukuran gambarnya sekarang.
    pub fn falls_short(&self) -> bool {
        let Some(source) = &self.source else { return false };
        let best = self.pace.choose(&source.variants, 0, 0.0);
        best.zip(source.playing()).is_some_and(|(best, now)| best.quality > now.quality)
    }

    fn steer(&self) {
        if let Some(source) = &self.source {
            let now = self.snapshot();
            source.steer(&self.pace, now.buffered - now.position);
        }
    }

    /// Varian yang sedang tampil.
    pub fn playing(&self) -> Option<&Variant> {
        self.source.as_ref().and_then(Source::playing)
    }

    /// Pilihan kualitas video yang terpasang, dari yang terkecil.
    pub fn variants(&self) -> &[Variant] {
        self.source.as_ref().map_or(&[], |source| &source.variants)
    }

    /// Bandwidth varian yang sedang diunduh, untuk memeriksa kualitas otomatis.
    pub fn downloading(&self) -> u32 {
        self.source.as_ref().and_then(|source| source.adaptive.CurrentDownloadBitrate().ok()).unwrap_or(0)
    }

    pub fn video_id(&self) -> Option<&str> {
        self.source.as_ref().map(|source| source.video_id.as_str())
    }

    fn fail(&self, message: String) {
        *self.events.failure.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(message);
    }

    /// Jumlah tawaran gambar dari Windows sejak pemutar dibuka, untuk
    /// memeriksa kelancaran.
    pub fn offers(&self) -> u64 {
        self.events.offers.load(Ordering::Relaxed)
    }

    /// Jumlah segmen yang diminta Windows untuk video yang terpasang, untuk
    /// memeriksa apakah yang sudah terunduh diminta lagi.
    pub fn requests(&self) -> u64 {
        self.source.as_ref().map_or(0, |source| source.queue.requests.load(Ordering::Relaxed))
    }

    /// Jumlah jalur gambar dan suara yang dikenal Windows, untuk memeriksa
    /// video yang terpasang.
    pub fn tracks(&self) -> (u32, u32) {
        let count = |source: &Source| -> Result<(u32, u32)> {
            Ok((source.item.VideoTracks()?.Size()?, source.item.AudioTracks()?.Size()?))
        };
        self.source.as_ref().and_then(|source| count(source).ok()).unwrap_or_default()
    }

    pub fn snapshot(&self) -> Snapshot {
        let Some(source) = &self.source else { return Snapshot { rate: self.rate, ..Snapshot::default() } };
        let failure = self.events.failure.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).clone();
        let mut snapshot = Snapshot {
            state: State::Waiting,
            length: f64::from(source.seconds.unwrap_or(0)),
            rate: self.rate,
            live: source.live,
            quality: source.playing().map(|variant| variant.quality),
            ..Snapshot::default()
        };
        if let Some(message) = failure {
            snapshot.state = State::Failed(message);
            return snapshot;
        }
        let Ok(session) = self.media.PlaybackSession() else { return snapshot };
        snapshot.position = session.Position().map_or(0.0, seconds);
        snapshot.state = match session.PlaybackState() {
            Ok(MediaPlaybackState::Playing) => State::Playing,
            Ok(MediaPlaybackState::Paused) => State::Paused,
            _ => State::Waiting,
        };
        if self.events.ended.load(Ordering::Relaxed) {
            snapshot.state = State::Ended;
        }
        if source.live {
            let range = session.GetSeekableRanges().ok().and_then(|ranges| {
                let last = ranges.GetAt(ranges.Size().ok()?.checked_sub(1)?).ok()?;
                Some((seconds(last.Start), seconds(last.End)))
            });
            let (start, end) = range.unwrap_or((snapshot.position, snapshot.position));
            snapshot.start = start.min(snapshot.position);
            snapshot.length = end.max(snapshot.position);
        } else if let Some(length) = session.NaturalDuration().ok().map(seconds).filter(|length| *length > 0.0) {
            snapshot.length = length;
        }
        if let Ok(ranges) = session.GetBufferedRanges() {
            snapshot.buffered = ranges
                .into_iter()
                .map(|range| (seconds(range.Start), seconds(range.End)))
                .filter(|(start, end)| *start <= snapshot.position + 0.5 && *end >= snapshot.position)
                .map(|(_, end)| end)
                .fold(snapshot.position, f64::max);
        }
        snapshot
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        let _ = self.media.SetIsVideoFrameServerEnabled(false);
        let _ = self.media.Close();
    }
}

fn open(adapter: Option<LUID>, pace: Arc<Pace>, wake: Box<dyn Fn() + Send + Sync>) -> Result<Player> {
    let surfaces = Arc::new(Surfaces::new(adapter)?);
    let events = Arc::new(Events {
        failure: Mutex::new(None),
        ended: AtomicBool::new(false),
        fps: AtomicU32::new(30.0f32.to_bits()),
        frame: AtomicI64::new(-1),
        moved: AtomicU64::new(0),
        from: Mutex::new(None),
        queue: Mutex::new(None),
        offers: AtomicU64::new(0),
        start: Instant::now(),
        wake,
    });

    let media = MediaPlayer::new()?;
    // Kontrol media Windows diurus aplikasi sendiri, dengan judul dan gambar
    // videonya.
    media.CommandManager()?.SetIsEnabled(false)?;
    media.SetIsVideoFrameServerEnabled(true)?;

    media.VideoFrameAvailable(&{
        let (surfaces, events) = (Arc::clone(&surfaces), Arc::clone(&events));
        TypedEventHandler::new(move |player: Ref<MediaPlayer>, _| receive(player.ok()?, &surfaces, &events))
    })?;
    media.MediaOpened(&{
        let events = Arc::clone(&events);
        TypedEventHandler::new(move |player: Ref<MediaPlayer>, _| {
            let from = events.from.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).take();
            if let Some(from) = from {
                player.ok()?.PlaybackSession()?.SetPosition(from)?;
            }
            (events.wake)();
            Ok(())
        })
    })?;
    media.MediaFailed(&{
        let events = Arc::clone(&events);
        TypedEventHandler::new(move |_, args: Ref<MediaPlayerFailedEventArgs>| {
            let args = args.ok()?;
            let message = describe(args.Error()?, args.ErrorMessage()?.to_string());
            *events.failure.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(message);
            (events.wake)();
            Ok(())
        })
    })?;
    media.MediaEnded(&{
        let events = Arc::clone(&events);
        TypedEventHandler::new(move |_, _| {
            events.ended.store(true, Ordering::Relaxed);
            (events.wake)();
            Ok(())
        })
    })?;
    let changed = |events: &Arc<Events>| {
        let events = Arc::clone(events);
        TypedEventHandler::new(move |_, _| {
            (events.wake)();
            Ok(())
        })
    };
    let session = media.PlaybackSession()?;
    session.PlaybackStateChanged(&changed(&events))?;
    session.SeekCompleted(&{
        let events = Arc::clone(&events);
        TypedEventHandler::new(move |_, _| {
            events.touch();
            (events.wake)();
            Ok(())
        })
    })?;
    Ok(Player { media, surfaces, events, source: None, pace, rate: 1.0, repeat: false, volume: 1.0, gain: 1.0 })
}

/// Dipanggil Windows tiap layar disegarkan, lebih sering daripada gambar
/// videonya berganti. Gambar disalin hanya kalau nomornya sudah berganti.
fn receive(player: &MediaPlayer, surfaces: &Surfaces, events: &Events) -> Result<()> {
    events.offers.fetch_add(1, Ordering::Relaxed);
    let session = player.PlaybackSession()?;
    let position = session.Position()?;
    if let Some(queue) = &*events.queue.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) {
        queue.advance(position.Duration);
    }
    let fps = f64::from(f32::from_bits(events.fps.load(Ordering::Relaxed)));
    let frame = (seconds(position) * fps + 0.5) as i64;
    let settling = events.now().saturating_sub(events.moved.load(Ordering::Relaxed)) < SETTLE_MS;
    if events.frame.swap(frame, Ordering::Relaxed) == frame && !settling {
        return Ok(());
    }
    if surfaces.receive(player)? {
        (events.wake)();
    }
    Ok(())
}

/// Kenapa pemutarnya tidak bisa dibuka, untuk pengguna.
fn refusal(err: &windows::core::Error) -> String {
    let missing = [REGDB_E_CLASSNOTREG, ERROR_MOD_NOT_FOUND.to_hresult()];
    if missing.contains(&err.code()) {
        return MISSING.to_owned();
    }
    format!("Pemutar Windows tidak bisa dibuka: {}", err.message())
}

/// Keterangan galat pemutar untuk pengguna.
fn describe(error: MediaPlayerError, detail: String) -> String {
    match error {
        MediaPlayerError::NetworkError => "Video tidak bisa diunduh. Periksa sambungan internet.".to_owned(),
        MediaPlayerError::DecodingError => "Video tidak bisa didekode di komputer ini.".to_owned(),
        MediaPlayerError::SourceNotSupported => "Format video ini tidak didukung Windows.".to_owned(),
        _ if detail.trim().is_empty() => "Pemutar Windows berhenti tanpa keterangan.".to_owned(),
        _ => detail,
    }
}

fn seconds(span: TimeSpan) -> f64 {
    span.Duration as f64 / TICKS
}

fn span(seconds: f64) -> TimeSpan {
    TimeSpan { Duration: (seconds.max(0.0) * TICKS) as i64 }
}

#[cfg(test)]
mod tests {
    use windows::Win32::Foundation::E_FAIL;

    use super::*;

    #[test]
    fn a_windows_without_its_player_says_what_to_install() {
        assert_eq!(refusal(&REGDB_E_CLASSNOTREG.into()), MISSING);
        assert_eq!(refusal(&windows::core::Error::from(ERROR_MOD_NOT_FOUND.to_hresult())), MISSING);
        assert!(refusal(&E_FAIL.into()).starts_with("Pemutar Windows tidak bisa dibuka: "));
    }
}
