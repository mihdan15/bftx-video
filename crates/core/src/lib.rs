//! Mesin BFTX Video: beranda, pencarian, kanal, playlist, keterangan video,
//! dan alamat videonya. Antarmuka hanya memanggil apa yang ada di sini.

pub mod account;
pub mod error;
pub mod hls;
pub mod http;
pub mod images;
pub mod language;
pub mod model;
pub mod time;
pub mod update;
pub mod uploads;
pub mod youtube;

use std::time::Duration;

use ureq::Agent;

pub use crate::error::{Error, Result};

use crate::youtube::Stream;

/// Daftar HLS yang lebih besar dari ini ditolak.
const MAX_PLAYLIST: u64 = 8 * 1024 * 1024;
/// Segmen suara biasanya di bawah 200 KB.
const MAX_AUDIO_SEGMENT: u64 = 16 * 1024 * 1024;
/// Segmen gambar 1080p60 biasanya di bawah 8 MB.
const MAX_PICTURE_SEGMENT: u64 = 64 * 1024 * 1024;

/// Berapa kali daftar segmen diminta sebelum jawaban 404 dipercaya, dan
/// jedanya.
const LIST_TRIES: usize = 20;
const LIST_PAUSE: Duration = Duration::from_millis(100);

/// Pintu masuk mesin. Satu `Engine` dipakai selama aplikasi berjalan.
pub struct Engine {
    agent: Agent,
    /// Alamat GitHub, tempat versi terbaru aplikasi dicari.
    github: String,
    /// Halaman, pencarian, dan keterangan video.
    pub youtube: youtube::Client,
}

/// Video yang siap diberikan ke pemutar.
#[derive(Debug, Clone)]
pub struct Playable {
    pub stream: Stream,
    pub master: hls::Master,
}

impl Engine {
    pub fn new() -> Engine {
        let agent = http::new_agent();
        Engine { youtube: youtube::Client::new(agent.clone()), agent, github: update::GITHUB.to_owned() }
    }

    /// Mesin yang bertanya ke `server` sebagai ganti situs YouTube dan GitHub.
    /// Hanya untuk pengujian.
    #[doc(hidden)]
    pub fn for_server(server: &str) -> Engine {
        let agent = http::agent(false);
        Engine { youtube: youtube::Client::for_server(agent.clone(), server), agent, github: server.to_owned() }
    }

    /// Mencari alamat sebuah video dan menyiapkan daftar HLS-nya untuk
    /// pemutar Windows.
    pub fn playable(&self, video_id: &str) -> Result<Playable> {
        let stream = self.youtube.stream(video_id)?;
        let text = http::fetch_text(&self.agent, &stream.manifest, stream.user_agent, MAX_PLAYLIST, "daftar HLS")?;
        let master = hls::prepare(&text, &stream.manifest).ok_or(Error::NoFormat)?;
        Ok(Playable { stream, master })
    }

    /// Nomor versi aplikasi yang terakhir dirilis.
    pub fn latest_version(&self) -> Result<String> {
        update::latest(&self.agent, &self.github)
    }

    /// Mengambil gambar: sampul video, foto kanal, spanduk, atau lembar
    /// pratinjau.
    pub fn image(&self, url: &str) -> Result<Vec<u8>> {
        images::fetch(&self.agent, url)
    }

    /// Mengambil satu segmen suara dan membungkusnya ulang ke MPEG-TS untuk
    /// pemutar Windows.
    pub fn audio_segment(&self, url: &str, user_agent: &str) -> Result<Vec<u8>> {
        let (segment, _) = http::fetch_piece(&self.agent, url, user_agent, MAX_AUDIO_SEGMENT, "segmen suara")?;
        hls::ts::wrap(&segment).ok_or_else(|| Error::Parse("segmen suara tidak dikenal".to_owned()))
    }

    /// Mengambil satu segmen gambar, dengan lama isinya mengalir dalam detik.
    pub fn picture_segment(&self, url: &str, user_agent: &str) -> Result<(Vec<u8>, f64)> {
        http::fetch_piece(&self.agent, url, user_agent, MAX_PICTURE_SEGMENT, "segmen gambar")
    }

    /// Mengambil daftar segmen satu varian atau satu suara.
    ///
    /// Untuk video yang baru diunggah, server YouTube bisa menjawab 404 dan
    /// isinya bergantian di alamat yang sama, jadi diminta beberapa kali.
    pub fn segment_list(&self, url: &str, user_agent: &str) -> Result<Vec<u8>> {
        http::insist(
            LIST_TRIES,
            LIST_PAUSE,
            |code| code == 404,
            || http::fetch_piece(&self.agent, url, user_agent, MAX_PLAYLIST, "daftar segmen").map(|(bytes, _)| bytes),
        )
    }
}

impl Default for Engine {
    fn default() -> Engine {
        Engine::new()
    }
}
