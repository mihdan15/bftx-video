//! Memeriksa pemutar tanpa jendela dan tanpa suara:
//! `cargo run -p bftx-video-app --example putar -- <id video> [--lama]`.
//!
//! Yang ditulis: berapa lama sampai gambar pertama, berapa gambar per detik
//! yang sampai, kuat sinyal suaranya, lompat, ganti kualitas, dan RAM. Dengan
//! `--lama` videonya hanya diputar 50 detik, untuk melihat RAM dan kualitas
//! otomatis. Suaranya selalu dibisukan.

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::thread::sleep;
use std::time::{Duration, Instant};

use bftx_video_app::player::{Pace, Player, Source, State};
use bftx_video_core::{Engine, Playable};
use windows::Win32::Media::Audio::Endpoints::IAudioMeterInformation;
use windows::Win32::Media::Audio::{
    IAudioSessionControl2, IAudioSessionManager2, IMMDeviceEnumerator, MMDeviceEnumerator, eMultimedia, eRender,
};
use windows::Win32::System::Com::{CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx};
use windows::Win32::System::ProcessStatus::{K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS_EX};
use windows::Win32::System::Threading::{GetCurrentProcess, GetCurrentProcessId};
use windows::core::Interface;

fn main() {
    if let Err(err) = check() {
        println!("Berhenti   : {err}");
    }
}

fn check() -> Result<(), String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let id = args.iter().find(|arg| !arg.starts_with("--")).map_or("aqz-KE-bpKQ", String::as_str);
    let long = args.iter().any(|arg| arg == "--lama");

    let engine = Arc::new(Engine::new());
    let started = Instant::now();
    let playable: Playable = engine.playable(id).map_err(|err| err.to_string())?;
    println!(
        "Alamat     : {} ms, {:?} dari {}",
        started.elapsed().as_millis(),
        playable.stream.title,
        playable.stream.channel
    );
    let wakes = Arc::new(AtomicU64::new(0));
    let counter = Arc::clone(&wakes);
    let mut player = Player::new(None, Arc::new(Pace::new(0)), move || {
        counter.fetch_add(1, Ordering::Relaxed);
    })?;
    let source = Source::build(&engine, &playable, player.pace())?;
    let names: Vec<String> = source.variants.iter().map(|v| format!("{}p{:.0}", v.quality, v.fps)).collect();
    println!("Diterima   : {} ms, kualitas {}, live {}", started.elapsed().as_millis(), names.join(" "), source.live);

    player.set_volume(0.0, true);
    player.load(source, 0.0);
    let first = wait(&player, 15, |player| frames(player) > 0)?;
    println!("Gambar     : pertama {first} ms, jalur gambar dan suara {:?}", player.tracks());

    match loudness(Duration::from_secs(4)) {
        Ok((sessions, peak, sounding)) => println!(
            "Suara      : dibisukan, sinyal puncak {:.0}%, terdengar di {sounding:.0}% waktu, {sessions} sesi",
            peak * 100.0
        ),
        Err(err) => println!("Suara      : tidak bisa diukur, {}", err.message()),
    }

    if long {
        for round in 0..51 {
            if round % 5 == 0 {
                report(&player);
            }
            sleep(Duration::from_secs(1));
        }
        return Ok(());
    }

    for _ in 0..3 {
        let (before, offers, clock) = (frames(&player), player.offers(), Instant::now());
        sleep(Duration::from_secs(1));
        let time = clock.elapsed().as_secs_f64();
        let rate = |count: u64| count as f64 / time;
        print!(
            "  {:>5.1} gambar/dtk dari {:>5.1} tawaran ",
            rate(frames(&player) - before),
            rate(player.offers() - offers)
        );
        report(&player);
    }

    let now = player.snapshot();
    let target = if now.live { (now.length - 120.0).max(0.0) } else { now.length / 2.0 };
    let before = frames(&player);
    player.seek(target);
    let took = wait(&player, 15, |player| near(player, target) && frames(player) > before + 10)?;
    println!("Lompat     : ke {target:.0} dtk, jalan lagi setelah {took} ms");

    for (quality, height) in [(1080, 1080), (360, 360)] {
        player.set_quality(Some(quality));
        let clock = Instant::now();
        let source = Source::build(&engine, &playable, player.pace())?;
        let at = player.snapshot().position;
        let built = clock.elapsed().as_millis();
        player.replace(source);
        let took = wait(&player, 15, |player| {
            player.surfaces().latest().is_some_and(|latest| latest.size.1.min(latest.size.0).abs_diff(height) <= 12)
                && near(player, at)
        })?;
        println!(
            "Kualitas   : {quality}p, sumber baru {built} ms, terlihat {took} ms kemudian di {:.1} dtk (tadi {at:.1})",
            player.snapshot().position
        );
    }

    player.pause();
    sleep(Duration::from_millis(400));
    let (still, position) = (frames(&player), player.snapshot().position);
    sleep(Duration::from_millis(600));
    let now = player.snapshot();
    println!(
        "Jeda       : {:?}, bergeser {:.2} dtk, {} gambar baru",
        now.state,
        now.position - position,
        frames(&player) - still
    );
    player.unload();
    sleep(Duration::from_millis(300));
    println!("Dilepas    : {:?}, {} MB", player.snapshot().state, memory());
    Ok(())
}

/// Kuat sinyal suara proses ini selama `time`: banyaknya sesi suara, puncaknya
/// (0 sampai 1), dan persen waktu ada sinyalnya. Windows mengukurnya sebelum
/// suara dibisukan, jadi tidak perlu ada yang terdengar.
fn loudness(time: Duration) -> windows::core::Result<(usize, f32, f32)> {
    // Aman: pemanggilan COM biasa di utas ini, dan semua antarmukanya dilepas
    // sendiri di akhir fungsi.
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let devices: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let manager: IAudioSessionManager2 =
            devices.GetDefaultAudioEndpoint(eRender, eMultimedia)?.Activate(CLSCTX_ALL, None)?;
        let sessions = manager.GetSessionEnumerator()?;
        let mut meters: Vec<IAudioMeterInformation> = Vec::new();
        for index in 0..sessions.GetCount()? {
            let session: IAudioSessionControl2 = sessions.GetSession(index)?.cast()?;
            if session.GetProcessId()? == GetCurrentProcessId() {
                meters.push(session.cast()?);
            }
        }
        let (clock, mut peak, mut samples, mut sounding) = (Instant::now(), 0.0_f32, 0_u32, 0_u32);
        while clock.elapsed() < time {
            let now = meters.iter().filter_map(|meter| meter.GetPeakValue().ok()).fold(0.0, f32::max);
            peak = peak.max(now);
            samples += 1;
            sounding += u32::from(now > 0.001);
            sleep(Duration::from_millis(20));
        }
        Ok((meters.len(), peak, sounding as f32 / samples.max(1) as f32 * 100.0))
    }
}

fn frames(player: &Player) -> u64 {
    player.surfaces().latest().map_or(0, |latest| latest.frames)
}

fn near(player: &Player, target: f64) -> bool {
    let now = player.snapshot();
    now.state == State::Playing && now.position >= target - 1.0 && now.position < target + 12.0
}

/// Milidetik sampai `done`, atau galat kalau lewat `limit` detik.
fn wait(player: &Player, limit: u64, done: impl Fn(&Player) -> bool) -> Result<u128, String> {
    let clock = Instant::now();
    while clock.elapsed() < Duration::from_secs(limit) {
        if let State::Failed(message) = player.snapshot().state {
            return Err(message);
        }
        if done(player) {
            return Ok(clock.elapsed().as_millis());
        }
        sleep(Duration::from_millis(5));
    }
    Err(format!("habis waktu {limit} detik, keadaan {:?}", player.snapshot()))
}

fn report(player: &Player) {
    let now = player.snapshot();
    let (speed, download) = (player.pace().speed(), player.downloading());
    println!(
        "  {:>7.2} / {:.0} dtk {:?}, {:?}, terunduh {:>2.0} dtk di depan, tampil {}p, mengunduh varian {:.1} Mbps, laju {:.0} Mbps, RAM {} MB",
        now.position,
        now.length,
        now.state,
        player.surfaces().latest().map(|latest| latest.size).unwrap_or_default(),
        now.buffered - now.position,
        now.quality.unwrap_or(0),
        f64::from(download) / 1e6,
        speed as f64 / 1e6,
        memory(),
    );
}

/// RAM proses ini (private bytes) dalam MB.
fn memory() -> usize {
    let mut counters = PROCESS_MEMORY_COUNTERS_EX::default();
    let size = size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32;
    // Aman: `counters` hidup selama pemanggilan dan ukurannya benar.
    let _ = unsafe { K32GetProcessMemoryInfo(GetCurrentProcess(), (&raw mut counters).cast(), size) };
    counters.PrivateUsage / 1024 / 1024
}
