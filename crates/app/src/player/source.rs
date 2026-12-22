//! Menyiapkan video YouTube untuk pemutar bawaan Windows.
//!
//! Windows mengunduh dan mendekode gambarnya sendiri dari daftar HLS yang
//! sudah ditulis ulang mesin. Segmen suaranya diambil lewat mesin dulu, karena
//! harus dibungkus ulang ke bentuk yang diterima Windows (lihat
//! `bftx_video_core::hls::ts`).

use std::sync::atomic::{AtomicI64, AtomicU32, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread;

use bftx_video_core::hls::{Variant, is_packed_audio};
use bftx_video_core::{Engine, Error, Playable};
use windows::Foundation::{IReference, PropertyValue, TimeSpan, TypedEventHandler, Uri};
use windows::Media::Core::MediaSource;
use windows::Media::Playback::MediaPlaybackItem;
use windows::Media::Streaming::Adaptive::{
    AdaptiveMediaSource, AdaptiveMediaSourceCreationStatus, AdaptiveMediaSourceDownloadCompletedEventArgs,
    AdaptiveMediaSourceDownloadRequestedDeferral, AdaptiveMediaSourceDownloadRequestedEventArgs,
    AdaptiveMediaSourceDownloadResult, AdaptiveMediaSourceResourceType,
};
use windows::Security::Cryptography::CryptographicBuffer;
use windows::Storage::Streams::InMemoryRandomAccessStream;
use windows::Web::Http::Filters::{HttpBaseProtocolFilter, HttpCacheReadBehavior, HttpCacheWriteBehavior};
use windows::Web::Http::HttpClient;
use windows::core::{HSTRING, Interface, Ref, Result};

use super::pace::Pace;

/// Berapa kali satu segmen suara dicoba sebelum menyerah.
const AUDIO_TRIES: usize = 3;
/// Sejauh mana video diunduh di depan posisi putar, dalam satuan Windows.
/// Tanpa batas ini Windows menimbun sampai satu setengah menit, yang memakan
/// RAM dan kuota untuk bagian yang mungkin tidak ditonton.
const AHEAD: i64 = 40 * 10_000_000;

type Job = Box<dyn FnOnce() + Send>;

/// Unduhan yang ditahan karena masih terlalu jauh di depan.
pub(super) struct Queue {
    /// Posisi putar sekarang.
    position: AtomicI64,
    /// Posisi terdekat yang ditahan, supaya `advance` murah dipanggil.
    nearest: AtomicI64,
    held: Mutex<Vec<(i64, Job)>>,
}

impl Queue {
    fn new() -> Queue {
        Queue { position: AtomicI64::new(0), nearest: AtomicI64::new(i64::MAX), held: Mutex::new(Vec::new()) }
    }

    fn held(&self) -> MutexGuard<'_, Vec<(i64, Job)>> {
        self.held.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Menjalankan `job` sekarang, atau nanti kalau `start` terlalu jauh.
    fn submit(&self, start: i64, job: Job) {
        {
            let mut held = self.held();
            if start > self.position.load(Ordering::Relaxed) + AHEAD {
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
        if self.nearest.load(Ordering::Relaxed) <= position + AHEAD {
            self.release(position + AHEAD);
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
    /// Panjang menurut YouTube, dipakai sampai pemutar tahu sendiri.
    pub seconds: Option<u32>,
    /// Pilihan kualitas yang diterima Windows, dari yang terkecil.
    pub variants: Vec<Variant>,
}

impl Source {
    /// Menyerahkan video ke Windows. Menunggu jaringan, jadi dipanggil dari
    /// utas kerja, bukan utas jendela.
    pub fn build(engine: &Arc<Engine>, playable: &Playable, pace: &Arc<Pace>) -> std::result::Result<Source, String> {
        build(engine, playable, pace).map_err(|err| format!("pemutar Windows menolak video ini: {}", err.message()))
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
        self.queue.release_all();
        let _ = self.adaptive.Close();
    }
}

/// Menyuruh Windows mengunduh varian pilihan `pace` mulai segmen berikutnya.
fn steer(adaptive: &AdaptiveMediaSource, pace: &Pace, variants: &[Variant], chosen: &AtomicU32, ahead: f64) {
    let current = chosen.load(Ordering::Relaxed);
    let Some(next) = pace.choose(variants, current, ahead).map(|variant| variant.bandwidth) else { return };
    if next == current {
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

fn build(engine: &Arc<Engine>, playable: &Playable, pace: &Arc<Pace>) -> Result<Source> {
    let stream = &playable.stream;
    // Tanpa ini Windows menyimpan segmen video di tembolok peramban lama di
    // disk.
    let filter = HttpBaseProtocolFilter::new()?;
    filter.CacheControl()?.SetReadBehavior(HttpCacheReadBehavior::NoCache)?;
    filter.CacheControl()?.SetWriteBehavior(HttpCacheWriteBehavior::NoCache)?;
    let http = HttpClient::Create(&filter)?;
    http.DefaultRequestHeaders()?.UserAgent()?.TryParseAdd(&HSTRING::from(stream.user_agent))?;

    let list = InMemoryRandomAccessStream::new()?;
    list.WriteAsync(&CryptographicBuffer::CreateFromByteArray(playable.master.playlist.as_bytes())?)?.join()?;
    list.Seek(0)?;
    let address = Uri::CreateUri(&HSTRING::from(stream.manifest.as_str()))?;
    let made = AdaptiveMediaSource::CreateFromStreamWithDownloaderAsync(
        &list,
        &address,
        &HSTRING::from("application/vnd.apple.mpegurl"),
        &http,
    )?
    .join()?;
    if made.Status()? != AdaptiveMediaSourceCreationStatus::Success {
        let code = made.ExtendedError().unwrap_or(windows::Win32::Foundation::E_FAIL);
        return Err(code.into());
    }
    let adaptive = made.MediaSource()?;

    let queue = Arc::new(Queue::new());
    adaptive.DownloadRequested(&{
        let (engine, queue) = (Arc::clone(engine), Arc::clone(&queue));
        let (user_agent, live) = (stream.user_agent, stream.live);
        TypedEventHandler::new(move |_, args: Ref<AdaptiveMediaSourceDownloadRequestedEventArgs>| {
            let args = args.ok()?;
            if args.ResourceType()? != AdaptiveMediaSourceResourceType::MediaSegment {
                return Ok(());
            }
            let url = args.ResourceUri()?.AbsoluteUri()?.to_string();
            let deferral = args.GetDeferral()?;
            let job: Job = if is_packed_audio(&url) {
                audio_job(&engine, url, user_agent, args.Result()?, deferral)
            } else {
                Box::new(move || {
                    let _ = deferral.Complete();
                })
            };
            // Siaran langsung tidak punya bagian yang jauh di depan.
            let start = if live { None } else { args.Position().and_then(|position| position.Value()).ok() };
            queue.submit(start.map_or(0, |start| start.Duration), job);
            Ok(())
        })
    })?;

    let accepted: Vec<u32> = adaptive.AvailableBitrates()?.into_iter().collect();
    let variants: Vec<Variant> =
        playable.master.variants.iter().filter(|variant| accepted.contains(&variant.bandwidth)).cloned().collect();
    let chosen = Arc::new(AtomicU32::new(0));
    if let Some(first) = pace.choose(&variants, 0, 0.0) {
        adaptive.SetInitialBitrate(first.bandwidth)?;
    }
    steer(&adaptive, pace, &variants, &chosen, 0.0);
    adaptive.DownloadCompleted(&{
        let (queue, pace, variants, chosen) =
            (Arc::clone(&queue), Arc::clone(pace), variants.clone(), Arc::clone(&chosen));
        TypedEventHandler::new(
            move |adaptive: Ref<AdaptiveMediaSource>, args: Ref<AdaptiveMediaSourceDownloadCompletedEventArgs>| {
                let (adaptive, args) = (adaptive.ok()?, args.ok()?);
                if args.ResourceType()? != AdaptiveMediaSourceResourceType::MediaSegment
                    || is_packed_audio(&args.ResourceUri()?.AbsoluteUri()?.to_string())
                {
                    return Ok(());
                }
                // Dihitung sejak jawabannya mulai datang, supaya waktu saat
                // unduhan ditahan tidak ikut.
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
        seconds: stream.seconds,
        variants,
    })
}

/// Mengambil segmen suara di utas lain, lalu menyerahkannya ke Windows, yang
/// menunggu sampai `deferral` diselesaikan.
fn audio_job(
    engine: &Arc<Engine>,
    url: String,
    user_agent: &'static str,
    result: AdaptiveMediaSourceDownloadResult,
    deferral: AdaptiveMediaSourceDownloadRequestedDeferral,
) -> Job {
    let engine = Arc::clone(engine);
    let deliver = move || {
        let mut status = 500;
        for _ in 0..AUDIO_TRIES {
            match engine.audio_segment(&url, user_agent) {
                Ok(bytes) => {
                    let handed = CryptographicBuffer::CreateFromByteArray(&bytes)
                        .and_then(|buffer| result.SetBuffer(&buffer))
                        .and_then(|()| result.SetContentType(&HSTRING::from("video/mp2t")));
                    if handed.is_ok() {
                        let _ = deferral.Complete();
                        return;
                    }
                }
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
        let _ = result.SetExtendedStatus(status);
        let _ = deferral.Complete();
    };
    Box::new(move || {
        thread::spawn(deliver);
    })
}
