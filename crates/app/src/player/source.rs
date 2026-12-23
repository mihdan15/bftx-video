//! Menyiapkan video YouTube untuk pemutar bawaan Windows.
//!
//! Windows mengunduh dan mendekode gambarnya sendiri dari daftar HLS yang
//! sudah ditulis ulang mesin. Daftar segmennya diambil lewat mesin (lihat
//! `gate`), dan segmen suaranya juga, karena harus dibungkus ulang ke bentuk
//! yang diterima Windows (lihat `bftx_video_core::hls::ts`). Untuk Shorts
//! semuanya diambil lewat mesin dan disimpan di RAM (lihat `stash`).

use std::sync::atomic::{AtomicBool, AtomicI64, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread;

use bftx_video_core::hls::{self, Variant, is_packed_audio};
use bftx_video_core::{Engine, Error, Playable};
use windows::Foundation::{IReference, PropertyValue, TimeSpan, TypedEventHandler, Uri};
use windows::Media::Core::MediaSource;
use windows::Media::Playback::MediaPlaybackItem;
use windows::Media::Streaming::Adaptive::{
    AdaptiveMediaSource, AdaptiveMediaSourceCreationStatus, AdaptiveMediaSourceDownloadCompletedEventArgs,
    AdaptiveMediaSourceDownloadRequestedEventArgs, AdaptiveMediaSourceResourceType,
};
use windows::Security::Cryptography::CryptographicBuffer;
use windows::Storage::Streams::InMemoryRandomAccessStream;
use windows::core::{HSTRING, Interface, Ref, Result};

use super::gate::{self, LIST, Lists};
use super::pace::Pace;
use super::stash::Stash;

/// Berapa kali satu potongan dicoba sebelum menyerah.
const TRIES: usize = 3;
/// Sejauh mana video diunduh di depan posisi putar, dalam satuan Windows.
/// Tanpa batas ini Windows menimbun sampai satu setengah menit, yang memakan
/// RAM dan kuota untuk bagian yang mungkin tidak ditonton.
const AHEAD: i64 = 40 * 10_000_000;
/// Batas yang sama untuk Shorts, yang lebih sering dilewati.
const AHEAD_SHORT: i64 = 15 * 10_000_000;
/// Bagian awal Shorts yang diambil sebelum videonya dipasang, dalam detik.
const WARM: f64 = 5.0;

type Job = Box<dyn FnOnce() + Send>;

/// Unduhan yang ditahan karena masih terlalu jauh di depan.
pub(super) struct Queue {
    /// Batas di depan posisi putar.
    limit: i64,
    /// Posisi putar sekarang.
    position: AtomicI64,
    /// Posisi terdekat yang ditahan, supaya `advance` murah dipanggil.
    nearest: AtomicI64,
    held: Mutex<Vec<(i64, Job)>>,
    /// Videonya sudah dilepas, jadi yang ditahan tidak perlu diunduh lagi.
    closed: AtomicBool,
    /// Jumlah segmen yang pernah diminta Windows.
    pub(super) requests: AtomicU64,
}

impl Queue {
    fn new(limit: i64) -> Queue {
        Queue {
            limit,
            position: AtomicI64::new(0),
            nearest: AtomicI64::new(i64::MAX),
            held: Mutex::new(Vec::new()),
            closed: AtomicBool::new(false),
            requests: AtomicU64::new(0),
        }
    }

    fn held(&self) -> MutexGuard<'_, Vec<(i64, Job)>> {
        self.held.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Menjalankan `job` sekarang, atau nanti kalau `start` terlalu jauh.
    fn submit(&self, start: i64, job: Job) {
        self.requests.fetch_add(1, Ordering::Relaxed);
        {
            let mut held = self.held();
            if start > self.position.load(Ordering::Relaxed) + self.limit {
                held.push((start, job));
                self.nearest.fetch_min(start, Ordering::Relaxed);
                return;
            }
        }
        job();
    }

    /// Berapa detik `end` ada di depan posisi putar.
    fn ahead(&self, end: i64) -> f64 {
        (end - self.position.load(Ordering::Relaxed)) as f64 / super::TICKS
    }

    /// Mencatat posisi putar dan melepas unduhan yang sudah waktunya.
    pub(super) fn advance(&self, position: i64) {
        self.position.store(position, Ordering::Relaxed);
        if self.nearest.load(Ordering::Relaxed) <= position + self.limit {
            self.release(position + self.limit);
        }
    }

    /// Melepas semua unduhan, misalnya karena videonya dilompati.
    pub(super) fn release_all(&self) {
        self.release(i64::MAX);
    }

    fn release(&self, limit: i64) {
        let ready: Vec<Job> = {
            let mut held = self.held();
            let (ready, rest) = std::mem::take(&mut *held).into_iter().partition(|(start, _)| *start <= limit);
            *held = rest;
            self.nearest.store(held.iter().map(|(start, _)| *start).min().unwrap_or(i64::MAX), Ordering::Relaxed);
            let ready: Vec<(i64, Job)> = ready;
            ready.into_iter().map(|(_, job)| job).collect()
        };
        for job in ready {
            job();
        }
    }
}

/// Video yang siap dipasang ke pemutar.
pub struct Source {
    pub(super) adaptive: AdaptiveMediaSource,
    pub(super) item: MediaPlaybackItem,
    pub(super) queue: Arc<Queue>,
    /// Bandwidth varian yang dipilih untuk diunduh.
    chosen: Arc<AtomicU32>,
    pub video_id: String,
    pub live: bool,
    /// Bagian awalnya sudah atau sedang diambil ke simpanan.
    pub(super) warm: bool,
    /// Panjang menurut YouTube, dipakai sampai pemutar tahu sendiri.
    pub seconds: Option<u32>,
    /// Pilihan kualitas yang diterima Windows, dari yang terkecil.
    pub variants: Vec<Variant>,
    /// Suara yang dipasang, menunjuk
    /// [`sounds`](bftx_video_core::hls::Master::sounds) videonya.
    pub sound: usize,
    /// Pengali volume, supaya kerasnya sama dengan video lain.
    pub(super) gain: f32,
}

impl Source {
    /// Menyerahkan video ke Windows, dengan suara ke-`sound`. Dengan `stash`,
    /// potongannya disimpan di sana, dan bagian awalnya langsung mulai diambil
    /// walau videonya belum dipasang. Menunggu jaringan, jadi dipanggil dari
    /// utas kerja, bukan utas jendela.
    pub fn build(
        engine: &Arc<Engine>,
        playable: &Playable,
        sound: usize,
        pace: &Arc<Pace>,
        stash: Option<&Arc<Stash>>,
    ) -> std::result::Result<Source, String> {
        let Playable { stream, master } = playable;
        let first = pace.choose(&master.variants, 0, 0.0).map_or(0, |variant| variant.bandwidth);
        let loader = Loader {
            engine: Arc::clone(engine),
            user_agent: stream.user_agent,
            pace: Arc::clone(pace),
            lists: stash.cloned().unwrap_or_default(),
            stash: stash.filter(|_| !stream.live).cloned(),
        };
        if !stream.live {
            let heard = master.sound(sound).map(|sound| sound.url.as_str());
            let mut lists: Vec<&str> = [master.picture(first), heard].into_iter().flatten().collect();
            if loader.stash.is_some() {
                for list in &lists {
                    let (loader, list) = (loader.clone(), (*list).to_owned());
                    thread::spawn(move || loader.warm(&list));
                }
            }
            // Yang dibuka Windows lebih dulu varian kedua dari bawah, apa pun
            // kualitas yang dipilih sesudahnya.
            let opening = master.variants.get(1).or(master.variants.first());
            lists.extend(opening.and_then(|variant| master.picture(variant.bandwidth)));
            loader.secure(&lists)?;
        }
        build(&loader, playable, sound, first)
            .map_err(|err| format!("pemutar Windows menolak video ini: {}", err.message()))
    }

    /// Memilih ulang kualitas, dengan `ahead` detik sudah terunduh di depan.
    pub(super) fn steer(&self, pace: &Pace, ahead: f64) {
        steer(&self.adaptive, pace, &self.variants, &self.chosen, ahead);
    }

    /// Varian yang sedang tampil.
    pub(super) fn playing(&self) -> Option<&Variant> {
        let bandwidth = self.adaptive.CurrentPlaybackBitrate().ok()?;
        self.variants.iter().min_by_key(|variant| variant.bandwidth.abs_diff(bandwidth))
    }
}

impl Drop for Source {
    fn drop(&mut self) {
        self.queue.closed.store(true, Ordering::Relaxed);
        self.queue.release_all();
        let _ = self.adaptive.Close();
    }
}

/// Menyuruh Windows mengunduh varian pilihan `pace` mulai segmen berikutnya.
fn steer(adaptive: &AdaptiveMediaSource, pace: &Pace, variants: &[Variant], chosen: &AtomicU32, ahead: f64) {
    let current = chosen.load(Ordering::Relaxed);
    if let Some(next) = pace.choose(variants, current, ahead).map(|variant| variant.bandwidth) {
        choose(adaptive, next, chosen);
    }
}

fn choose(adaptive: &AdaptiveMediaSource, next: u32, chosen: &AtomicU32) {
    if next == chosen.load(Ordering::Relaxed) {
        return;
    }
    let lock = || -> Result<()> {
        let value: IReference<u32> = PropertyValue::CreateUInt32(next)?.cast()?;
        // Batas bawah tidak boleh melewati batas atas, jadi batas lama
        // dilepas dulu.
        adaptive.SetDesiredMinBitrate(None)?;
        adaptive.SetDesiredMaxBitrate(&value)?;
        adaptive.SetDesiredMinBitrate(&value)
    };
    if lock().is_ok() {
        chosen.store(next, Ordering::Relaxed);
    }
}

/// Yang diminta Windows dari satu alamat.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Piece {
    /// Daftar segmen satu varian atau satu suara.
    List,
    Picture,
    Sound,
}

impl Piece {
    fn of(kind: AdaptiveMediaSourceResourceType, url: &str) -> Option<Piece> {
        match kind {
            AdaptiveMediaSourceResourceType::Manifest => Some(Piece::List),
            AdaptiveMediaSourceResourceType::MediaSegment if is_packed_audio(url) => Some(Piece::Sound),
            AdaptiveMediaSourceResourceType::MediaSegment => Some(Piece::Picture),
            _ => None,
        }
    }
}

/// Mengunduh potongan lewat mesin.
#[derive(Clone)]
struct Loader {
    engine: Arc<Engine>,
    user_agent: &'static str,
    pace: Arc<Pace>,
    /// Tempat daftar segmennya, supaya masing-masing hanya diambil sekali.
    lists: Arc<Stash>,
    /// Tempat gambar dan suaranya, untuk Shorts.
    stash: Option<Arc<Stash>>,
}

/// Alamat `url` seperti yang ditulis Windows.
fn written(url: &str) -> Result<String> {
    Ok(Uri::CreateUri(&HSTRING::from(url))?.AbsoluteUri()?.to_string())
}

impl Loader {
    /// Isi `url` seperti yang diterima Windows, atau status galatnya.
    fn load(&self, piece: Piece, url: &str) -> std::result::Result<Arc<Vec<u8>>, u32> {
        let stash = if piece == Piece::List { Some(&self.lists) } else { self.stash.as_ref() };
        match stash {
            Some(stash) => stash.fetch(url, || self.download(piece, url)),
            None => self.download(piece, url).map(Arc::new),
        }
    }

    fn download(&self, piece: Piece, url: &str) -> std::result::Result<Vec<u8>, u32> {
        let mut status = 500;
        for _ in 0..TRIES {
            let loaded = match piece {
                Piece::List => self.engine.segment_list(url, self.user_agent),
                Piece::Sound => self.engine.audio_segment(url, self.user_agent),
                Piece::Picture => self.engine.picture_segment(url, self.user_agent).map(|(bytes, seconds)| {
                    self.pace.measure(bytes.len() as u64, seconds);
                    bytes
                }),
            };
            match loaded {
                Ok(bytes) => return Ok(bytes),
                Err(Error::Status { code, .. }) => {
                    status = u32::from(code);
                    // Ditolak, bukan gangguan sesaat.
                    if (400..500).contains(&code) {
                        break;
                    }
                }
                Err(_) => {}
            }
        }
        Err(status)
    }

    /// Menunggu sampai semua daftar segmen di `lists` didapat. Windows tidak
    /// memberi tahu kalau daftar suaranya tidak ada, dan memutar videonya
    /// tanpa suara.
    fn secure(&self, lists: &[&str]) -> std::result::Result<(), String> {
        let load = |list: &str| self.load(Piece::List, &written(list).map_err(|_| 400_u32)?).map(drop);
        let outcome = thread::scope(|scope| {
            let asked: Vec<_> = lists.iter().map(|list| scope.spawn(move || load(list))).collect();
            asked.into_iter().try_for_each(|asked| asked.join().unwrap_or(Err(500)))
        });
        outcome.map_err(|status| match status {
            404 => "Server YouTube belum siap mengirim video ini. Coba lagi nanti.".to_owned(),
            _ => "YouTube tidak mengirim videonya. Periksa sambungan internet, lalu coba lagi.".to_owned(),
        })
    }

    /// Mengambil bagian awal video dari daftar segmen di `list` ke simpanan.
    fn warm(&self, list: &str) {
        let Ok(list) = written(list) else { return };
        let Ok(text) = self.load(Piece::List, &list) else { return };
        let mut seconds = 0.0;
        for (url, length) in hls::segments(&String::from_utf8_lossy(&text), &list) {
            let Ok(url) = written(&url) else { return };
            let piece = if is_packed_audio(&url) { Piece::Sound } else { Piece::Picture };
            seconds += length;
            if self.load(piece, &url).is_err() || seconds >= WARM {
                return;
            }
        }
    }
}

/// Menyerahkan video ke Windows, mulai dari varian dengan bandwidth `first`.
fn build(loader: &Loader, playable: &Playable, sound: usize, first: u32) -> Result<Source> {
    let Playable { stream, master } = playable;
    let (pace, short) = (&loader.pace, loader.stash.is_some());
    let lists: Option<Arc<Lists>> = (!stream.live).then(|| {
        let loader = loader.clone();
        Arc::new(move |url: &str| loader.load(Piece::List, url)) as Arc<Lists>
    });
    let http = gate::client(stream.user_agent, lists)?;

    let list = InMemoryRandomAccessStream::new()?;
    let text = master.playlist(sound);
    list.WriteAsync(&CryptographicBuffer::CreateFromByteArray(text.as_bytes())?)?.join()?;
    list.Seek(0)?;
    let address = Uri::CreateUri(&HSTRING::from(stream.manifest.as_str()))?;
    let made = AdaptiveMediaSource::CreateFromStreamWithDownloaderAsync(&list, &address, &HSTRING::from(LIST), &http)?
        .join()?;
    if made.Status()? != AdaptiveMediaSourceCreationStatus::Success {
        let code = made.ExtendedError().unwrap_or(windows::Win32::Foundation::E_FAIL);
        return Err(code.into());
    }
    let adaptive = made.MediaSource()?;

    let accepted: Vec<u32> = adaptive.AvailableBitrates()?.into_iter().collect();
    let variants: Vec<Variant> =
        master.variants.iter().filter(|variant| accepted.contains(&variant.bandwidth)).cloned().collect();
    let chosen = Arc::new(AtomicU32::new(0));
    let first = variants.iter().find(|variant| variant.bandwidth == first).or(pace.choose(&variants, 0, 0.0));
    if let Some(first) = first {
        adaptive.SetInitialBitrate(first.bandwidth)?;
        choose(&adaptive, first.bandwidth, &chosen);
    }

    let queue = Arc::new(Queue::new(if short { AHEAD_SHORT } else { AHEAD }));
    adaptive.DownloadRequested(&{
        let (queue, live, loader) = (Arc::clone(&queue), stream.live, loader.clone());
        let (variants, chosen) = (variants.clone(), Arc::clone(&chosen));
        TypedEventHandler::new(
            move |adaptive: Ref<AdaptiveMediaSource>, args: Ref<AdaptiveMediaSourceDownloadRequestedEventArgs>| {
                let args = args.ok()?;
                let url = args.ResourceUri()?.AbsoluteUri()?.to_string();
                let Some(piece) = Piece::of(args.ResourceType()?, &url) else { return Ok(()) };
                // Dijawab `gate`.
                if piece == Piece::List {
                    return Ok(());
                }
                let deferral = args.GetDeferral()?;
                let start = args.Position().and_then(|position| position.Value()).ok();
                let job: Job = if piece == Piece::Picture && loader.stash.is_none() {
                    // Diunduh Windows sendiri.
                    Box::new(move || {
                        let _ = deferral.Complete();
                    })
                } else {
                    let end = args.ResourceDuration().and_then(|length| length.Value()).ok();
                    let end = start.zip(end).map(|(start, length)| start.Duration + length.Duration);
                    let (adaptive, result) = (adaptive.ok()?.clone(), args.Result()?);
                    let (loader, queue) = (loader.clone(), Arc::clone(&queue));
                    let (variants, chosen) = (variants.clone(), Arc::clone(&chosen));
                    Box::new(move || {
                        let ready = loader.stash.as_ref().and_then(|stash| stash.get(&url));
                        let give = move |ready: Option<Arc<Vec<u8>>>| {
                            let loaded = match ready {
                                Some(bytes) => Ok(bytes),
                                None if queue.closed.load(Ordering::Relaxed) => Err(410),
                                None => loader.load(piece, &url),
                            };
                            let handed = loaded.and_then(|bytes| {
                                CryptographicBuffer::CreateFromByteArray(&bytes)
                                    .and_then(|buffer| result.SetBuffer(&buffer))
                                    .and_then(|()| result.SetContentType(&HSTRING::from("video/mp2t")))
                                    .map_err(|_| 500)
                            });
                            if let Err(status) = handed {
                                let _ = result.SetExtendedStatus(status);
                            }
                            let _ = deferral.Complete();
                            if let Some(end) = end.filter(|_| piece == Piece::Picture) {
                                steer(&adaptive, &loader.pace, &variants, &chosen, queue.ahead(end));
                            }
                        };
                        if ready.is_some() {
                            give(ready);
                        } else {
                            thread::spawn(move || give(None));
                        }
                    })
                };
                // Siaran langsung tidak punya bagian yang jauh di depan.
                queue.submit(start.filter(|_| !live).map_or(0, |start| start.Duration), job);
                Ok(())
            },
        )
    })?;
    adaptive.DownloadCompleted(&{
        let (queue, pace, variants, chosen) =
            (Arc::clone(&queue), Arc::clone(pace), variants.clone(), Arc::clone(&chosen));
        TypedEventHandler::new(
            move |adaptive: Ref<AdaptiveMediaSource>, args: Ref<AdaptiveMediaSourceDownloadCompletedEventArgs>| {
                let (adaptive, args) = (adaptive.ok()?, args.ok()?);
                let url = args.ResourceUri()?.AbsoluteUri()?.to_string();
                if Piece::of(args.ResourceType()?, &url) != Some(Piece::Picture) {
                    return Ok(());
                }
                // Dihitung sejak jawabannya mulai datang, supaya waktu saat
                // unduhan ditahan tidak ikut. Yang diserahkan aplikasi sendiri
                // tidak punya angka ini.
                let stats = args.Statistics()?;
                let (from, to) = (stats.TimeToHeadersReceived()?.Value()?, stats.TimeToLastByteReceived()?.Value()?);
                let seconds = |span: TimeSpan| span.Duration as f64 / super::TICKS;
                pace.measure(stats.ContentBytesReceivedCount()?, seconds(to) - seconds(from));
                let end = args.Position()?.Value()?.Duration + args.ResourceDuration()?.Value()?.Duration;
                steer(adaptive, &pace, &variants, &chosen, queue.ahead(end));
                Ok(())
            },
        )
    })?;
    let item = MediaPlaybackItem::Create(&MediaSource::CreateFromAdaptiveMediaSource(&adaptive)?)?;
    Ok(Source {
        adaptive,
        item,
        queue,
        chosen,
        video_id: stream.video_id.clone(),
        live: stream.live,
        warm: short,
        seconds: stream.seconds,
        variants,
        sound,
        gain: master.gain(sound),
    })
}
