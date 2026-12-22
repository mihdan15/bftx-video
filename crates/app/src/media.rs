//! Kontrol media Windows: tombol putar, jeda, dan video berikutnya di papan
//! ketik, dan kontrol media di layar kunci dan di menu suara Windows.
//!
//! Windows mengirim tombol yang ditekan dari utasnya sendiri. Tombolnya
//! diteruskan lewat saluran dan dibaca aplikasi di bingkai berikutnya.
//! Keadaan pemutar dikirim ke Windows hanya kalau berubah.

use std::sync::Arc;
use std::sync::mpsc::{self, Receiver};

use bftx_video_core::model::Video;
use windows::Foundation::{TimeSpan, TypedEventHandler, Uri};
use windows::Media::{
    MediaPlaybackStatus, MediaPlaybackType, PlaybackPositionChangeRequestedEventArgs, SystemMediaTransportControls,
    SystemMediaTransportControlsButton, SystemMediaTransportControlsButtonPressedEventArgs,
    SystemMediaTransportControlsTimelineProperties,
};
use windows::Storage::Streams::RandomAccessStreamReference;
use windows::Win32::Foundation::HWND;
use windows::Win32::System::WinRT::ISystemMediaTransportControlsInterop;
use windows::core::{HSTRING, Ref, Result};

use crate::player::{Snapshot, State};

/// Satuan waktu Windows per detik.
const TICKS: f64 = 10_000_000.0;

/// Tombol yang ditekan di kontrol media Windows.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Command {
    Play,
    Pause,
    Next,
    Previous,
    /// Lompat ke detik ini, dari batang posisi di kontrol media Windows.
    Seek(f64),
}

/// Yang ditampilkan kontrol media Windows.
pub struct Now<'a> {
    pub video: Option<&'a Video>,
    pub player: &'a Snapshot,
    pub next: bool,
    pub previous: bool,
}

/// Yang terakhir dikirim ke Windows.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct Shown {
    video: Option<(String, String)>,
    status: Option<MediaPlaybackStatus>,
    next: bool,
    previous: bool,
    /// Posisi dan panjang video, dibulatkan ke detik.
    position: u64,
    length: u64,
}

impl Shown {
    fn of(now: &Now<'_>) -> Shown {
        let status = match now.player.state {
            State::Playing => MediaPlaybackStatus::Playing,
            State::Paused | State::Ended => MediaPlaybackStatus::Paused,
            State::Waiting => MediaPlaybackStatus::Changing,
            State::Empty | State::Failed(_) => MediaPlaybackStatus::Stopped,
        };
        Shown {
            video: now.video.map(|video| (video.id.clone(), video.title.clone())),
            status: now.video.map(|_| status),
            next: now.next,
            previous: now.previous,
            position: now.player.position as u64,
            // Siaran langsung tidak punya panjang.
            length: if now.player.live { 0 } else { now.player.length as u64 },
        }
    }

    /// Posisi perlu dikirim lagi: videonya berganti, panjangnya baru
    /// diketahui, atau posisinya melompat. Selama video berjalan biasa, posisi
    /// dikirim tiap lima detik saja.
    fn timeline_moved(&self, before: &Shown) -> bool {
        let jumped = self.position < before.position || self.position > before.position + 5;
        self.video != before.video || self.length != before.length || jumped
    }
}

pub struct MediaControls {
    commands: Receiver<Command>,
    shown: Shown,
    controls: SystemMediaTransportControls,
}

impl MediaControls {
    /// Mendaftarkan jendela `window` (HWND) ke kontrol media Windows. `wake`
    /// dipanggil tiap ada tombol yang ditekan, supaya bingkai berikutnya
    /// segera digambar.
    pub fn attach(
        window: isize,
        wake: impl Fn() + Send + Sync + 'static,
    ) -> std::result::Result<MediaControls, String> {
        attach(window, Arc::new(wake)).map_err(|err| err.message())
    }

    /// Tombol yang ditekan sejak bingkai lalu.
    pub fn commands(&self) -> Vec<Command> {
        self.commands.try_iter().collect()
    }

    /// Mengirim keadaan pemutar ke Windows: judul, jeda atau berjalan, tombol
    /// yang bisa dipakai, dan posisi. Kalau Windows menolak, kontrolnya hanya
    /// tidak diperbarui.
    pub fn update(&mut self, now: &Now<'_>) {
        let shown = Shown::of(now);
        if shown == self.shown {
            return;
        }
        if shown.position != self.shown.position
            && !shown.timeline_moved(&self.shown)
            && (Shown { position: self.shown.position, ..shown.clone() }) == self.shown
        {
            return;
        }
        let _ = show(&self.controls, now, &shown, &self.shown);
        self.shown = shown;
    }
}

fn attach(window: isize, wake: Arc<dyn Fn() + Send + Sync>) -> Result<MediaControls> {
    let interop = windows::core::factory::<SystemMediaTransportControls, ISystemMediaTransportControlsInterop>()?;
    // Aman: `window` HWND jendela aplikasi yang masih terbuka.
    let controls: SystemMediaTransportControls = unsafe { interop.GetForWindow(HWND(window as *mut _))? };
    controls.SetIsEnabled(true)?;
    controls.SetIsPlayEnabled(true)?;
    controls.SetIsPauseEnabled(true)?;
    controls.SetIsNextEnabled(false)?;
    controls.SetIsPreviousEnabled(false)?;

    let (sender, commands) = mpsc::channel();
    let pressed: TypedEventHandler<SystemMediaTransportControls, SystemMediaTransportControlsButtonPressedEventArgs> = {
        let (sender, wake) = (sender.clone(), Arc::clone(&wake));
        TypedEventHandler::new(move |_, args: Ref<SystemMediaTransportControlsButtonPressedEventArgs>| {
            let command = match args.ok()?.Button()? {
                SystemMediaTransportControlsButton::Play => Some(Command::Play),
                SystemMediaTransportControlsButton::Pause => Some(Command::Pause),
                SystemMediaTransportControlsButton::Next => Some(Command::Next),
                SystemMediaTransportControlsButton::Previous => Some(Command::Previous),
                _ => None,
            };
            if let Some(command) = command {
                let _ = sender.send(command);
                wake();
            }
            Ok(())
        })
    };
    controls.ButtonPressed(&pressed)?;
    let seek: TypedEventHandler<SystemMediaTransportControls, PlaybackPositionChangeRequestedEventArgs> =
        TypedEventHandler::new(move |_, args: Ref<PlaybackPositionChangeRequestedEventArgs>| {
            let ticks = args.ok()?.RequestedPlaybackPosition()?.Duration.max(0);
            let _ = sender.send(Command::Seek(ticks as f64 / TICKS));
            wake();
            Ok(())
        });
    controls.PlaybackPositionChangeRequested(&seek)?;
    Ok(MediaControls { commands, shown: Shown::default(), controls })
}

fn show(controls: &SystemMediaTransportControls, now: &Now<'_>, shown: &Shown, before: &Shown) -> Result<()> {
    if shown.video != before.video {
        let updater = controls.DisplayUpdater()?;
        updater.ClearAll()?;
        if let Some(video) = now.video {
            updater.SetType(MediaPlaybackType::Video)?;
            let properties = updater.VideoProperties()?;
            properties.SetTitle(&HSTRING::from(video.title.as_str()))?;
            properties.SetSubtitle(&HSTRING::from(video.owner.name.as_str()))?;
            // Windows mengambil gambarnya sendiri dari alamat ini.
            let uri = Uri::CreateUri(&HSTRING::from(video.thumbnail(320.0)))?;
            updater.SetThumbnail(&RandomAccessStreamReference::CreateFromUri(&uri)?)?;
        }
        updater.Update()?;
    }
    if shown.status != before.status {
        controls.SetPlaybackStatus(shown.status.unwrap_or(MediaPlaybackStatus::Closed))?;
    }
    if shown.next != before.next {
        controls.SetIsNextEnabled(shown.next)?;
    }
    if shown.previous != before.previous {
        controls.SetIsPreviousEnabled(shown.previous)?;
    }
    if shown.timeline_moved(before) && shown.video.is_some() {
        let span = |seconds: u64| TimeSpan { Duration: (seconds as f64 * TICKS) as i64 };
        let timeline = SystemMediaTransportControlsTimelineProperties::new()?;
        timeline.SetStartTime(span(0))?;
        timeline.SetEndTime(span(shown.length))?;
        timeline.SetMinSeekTime(span(0))?;
        timeline.SetMaxSeekTime(span(shown.length))?;
        timeline.SetPosition(span(shown.position.min(shown.length)))?;
        controls.UpdateTimelineProperties(&timeline)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shown(id: &str, state: State, position: f64) -> Shown {
        let video = Video { id: id.to_owned(), title: "Judul".to_owned(), ..Video::default() };
        let player = Snapshot { state, position, length: 200.0, ..Snapshot::default() };
        Shown::of(&Now { video: Some(&video), player: &player, next: true, previous: false })
    }

    #[test]
    fn only_changes_are_sent() {
        let first = shown("a", State::Playing, 10.0);
        assert_eq!(first.status, Some(MediaPlaybackStatus::Playing));

        // Berjalan biasa: posisi tidak dikirim tiap detik.
        assert!(!shown("a", State::Playing, 13.2).timeline_moved(&first));
        // Melompat maju jauh, mundur, atau ganti video: dikirim.
        assert!(shown("a", State::Playing, 60.0).timeline_moved(&first));
        assert!(shown("a", State::Playing, 2.0).timeline_moved(&first));
        assert!(shown("b", State::Playing, 10.0).timeline_moved(&first));

        // Tanpa video: tidak ada keadaan pemutar untuk Windows.
        let player = Snapshot::default();
        let empty = Shown::of(&Now { video: None, player: &player, next: false, previous: false });
        assert_eq!((empty.video, empty.status), (None, None));
    }
}
