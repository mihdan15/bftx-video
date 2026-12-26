//! Klien InnerTube, API yang dipakai situs dan aplikasi YouTube sendiri.
//!
//! Beranda, pencarian, kanal, playlist, dan keterangan video memakai klien
//! situs (`WEB`). Alamat video memakai klien visionOS, karena jawabannya
//! memuat daftar HLS yang langsung bisa diputar, tanpa tanda tangan yang harus
//! dipecahkan dengan menjalankan JavaScript pemutar YouTube. Video yang
//! ditandai dibuat untuk anak ditolaknya, jadi untuk itu ada klien lain. Lihat
//! [`Client::stream`].
//!
//! Tanpa akun Google, semuanya anonim. Setelah pengguna masuk, hanya
//! permintaan yang memerlukan akunnya yang membawa sesinya. Lihat [`personal`].

mod captions;
mod items;
mod link;
mod pages;
mod personal;
mod player;
mod rss;
mod shorts;
mod watch;

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError, RwLock};
use std::thread;
use std::time::Duration;

use serde_json::{Value, json};
use ureq::Agent;

use crate::account::ORIGIN;
use crate::error::{Error, Result};
use crate::http::{self, UA_WEB};
use crate::model::{
    Channel, ChannelFeed, ChannelPage, Comments, Details, Feed, Filter, LATER, LIKED, More, PlaylistPage, SearchPage,
    Shelf, Topic, Video, is_video_id,
};
use crate::time;
use crate::uploads::{Checked, Memory, Uploads, settle};
use captions::parse_tracks;
use personal::Login;
use player::parse_storyboards;

pub use captions::{CaptionTrack, Cue, showing};
pub use link::{Link, parse_link};
pub use player::{Storyboard, Stream, Tile, parse_player};

/// Tempat meminta Shorts pertama, lalu deretannya.
const REEL: &str = "reel/reel_item_watch";
const REELS: &str = "reel/reel_watch_sequence";
const SUGGEST: &str = "https://suggestqueries-clients6.youtube.com/complete/search";
/// Kanal yang ditanyai unggahan terbarunya sekaligus.
const CHECKERS: usize = 6;
/// Berapa kali umpan sebuah kanal diminta, dan jedanya. Servernya sering
/// menolak alamat yang sama, bergantian dengan isinya.
const FEED_TRIES: usize = 4;
const FEED_PAUSE: Duration = Duration::from_millis(250);
/// Status dari server yang merasa terlalu sering ditanya.
const TOO_MANY: u16 = 429;
/// Isian untuk membuka tab Video sebuah kanal, dari yang terbaru.
const UPLOADS: &str = "EgZ2aWRlb3PyBgQKAjoA";

/// Aplikasi YouTube yang dipakai namanya saat meminta alamat video.
struct Identity {
    name: &'static str,
    id: &'static str,
    version: &'static str,
    device: &'static str,
    os: &'static str,
    os_version: &'static str,
    /// Alamat video harus diambil dengan User-Agent yang sama dengan yang
    /// memintanya.
    user_agent: &'static str,
}

/// Dipakai untuk semua video. Yang ditandai dibuat untuk anak ditolaknya.
const VISIONOS: Identity = Identity {
    name: "VISIONOS",
    id: "101",
    version: "1.02",
    device: "RealityDevice17,1",
    os: "visionOS",
    os_version: "26.5.23O471",
    user_agent: "Mozilla/5.0 (Macintosh; Intel Mac OS X 15_7_3) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/26.0 Safari/605.1.15",
};

/// Dipakai untuk video anak: aplikasi YouTube Create di iPhone. Daftar HLS-nya
/// sama dengan milik visionOS, tetapi jawabannya tidak membawa subtitle dan
/// gambar pratinjau.
const PRODUCER: Identity = Identity {
    name: "IOS_PRODUCER",
    id: "92",
    version: "0.147.945",
    device: "iPhone16,2",
    os: "iPhone",
    os_version: "18.3.2.22D82",
    user_agent: "com.google.ios.youtubeproducer/0.147.945 (iPhone16,2; U; CPU iOS 18_3_2 like Mac OS X;)",
};

/// Dipakai untuk subtitle dan gambar pratinjau video anak: aplikasi YouTube di
/// iPhone. Videonya sendiri tidak bisa diambil lewat sini, karena alamatnya
/// berhenti menjawab setelah sekitar satu menit.
const IPHONE: Identity = Identity {
    name: "IOS",
    id: "5",
    version: "21.02.3",
    device: "iPhone16,2",
    os: "iPhone",
    os_version: "18.3.2.22D82",
    user_agent: "com.google.ios.youtube/21.02.3 (iPhone16,2; U; CPU iOS 18_3_2 like Mac OS X;)",
};

/// Klien InnerTube.
pub struct Client {
    agent: Agent,
    /// Server yang ditanya. Selalu situs YouTube, kecuali di pengujian.
    server: String,
    hl: String,
    gl: String,
    /// Pengenal pengunjung anonim untuk permintaan alamat video. Diisi oleh
    /// jawaban pertama `player` dan dipakai ulang selama aplikasi berjalan.
    player_visitor: Mutex<Option<String>>,
    /// Pengenal pengunjung anonim untuk klien situs, dari jawaban pertamanya.
    /// Lanjutan daftar hanya dijawab kalau membawa pengenal ini.
    web_visitor: Mutex<Option<String>>,
    /// Sesi akun Google, kalau pengguna sudah masuk.
    login: RwLock<Option<Arc<Login>>>,
}

impl Client {
    pub fn new(agent: Agent) -> Client {
        Client::for_server(agent, ORIGIN)
    }

    pub(crate) fn for_server(agent: Agent, server: &str) -> Client {
        Client {
            agent,
            server: server.to_owned(),
            hl: "id".to_owned(),
            gl: "ID".to_owned(),
            player_visitor: Mutex::new(None),
            web_visitor: Mutex::new(None),
            login: RwLock::new(None),
        }
    }

    /// Meminta alamat sebuah video.
    ///
    /// Video yang ditandai dibuat untuk anak ditolak klien visionOS dengan
    /// status `UNPLAYABLE` dan alasan umum "Video ini tidak tersedia". Jadi yang
    /// ditolaknya ditanyakan sekali lagi lewat [`PRODUCER`]. Batasan lain tetap
    /// berlaku: yang dibatasi wilayah atau keanggotaan ditolak keduanya, dan
    /// yang dibatasi usia tidak ditanyakan lagi.
    pub fn stream(&self, video_id: &str) -> Result<Stream> {
        if !is_video_id(video_id) {
            return Err(Error::BadVideoId(video_id.to_owned()));
        }
        let refusal = match self.stream_as(&VISIONOS, video_id) {
            Err(Error::Unplayable { status, reason }) if status == "UNPLAYABLE" => Error::Unplayable { status, reason },
            outcome => return outcome,
        };
        let (stream, extras) = thread::scope(|scope| {
            let extras = scope.spawn(|| self.ask(&IPHONE, video_id));
            (self.stream_as(&PRODUCER, video_id), extras.join())
        });
        match (stream, extras) {
            (Ok(stream), Ok(Ok(answer))) => {
                Ok(Stream { storyboard: parse_storyboards(&answer), captions: parse_tracks(&answer), ..stream })
            }
            // Tanpa subtitle dan pratinjau pun videonya bisa ditonton.
            (Ok(stream), _) => Ok(stream),
            (Err(Error::Network(detail)), _) => Err(Error::Network(detail)),
            // Alasan yang pertama yang disampaikan, karena alasan yang kedua
            // bisa menyangkut kliennya, misalnya versinya tidak diterima lagi.
            (Err(_), _) => Err(refusal),
        }
    }

    fn stream_as(&self, identity: &Identity, video_id: &str) -> Result<Stream> {
        parse_player(&self.ask(identity, video_id)?, video_id, identity.user_agent)
    }

    /// Jawaban `player` untuk sebuah klien.
    ///
    /// YouTube menolak permintaan yang tidak membawa `visitorData` yang
    /// dikenalnya dengan status `LOGIN_REQUIRED`, tetapi jawaban penolakan itu
    /// membawa `visitorData` baru. Permintaan kedua dengan nilai itu diterima.
    /// Jadi permintaan pertama sejak aplikasi dibuka butuh dua kali jalan,
    /// sesudahnya satu kali.
    fn ask(&self, identity: &Identity, video_id: &str) -> Result<Value> {
        let known = read(&self.player_visitor);
        let mut answer = self.player_request(identity, video_id, known.as_deref())?;
        if answer.pointer("/playabilityStatus/status").and_then(Value::as_str) == Some("LOGIN_REQUIRED")
            && let Some(fresh) = visitor(&answer)
            && known.as_deref() != Some(fresh.as_str())
        {
            answer = self.player_request(identity, video_id, Some(fresh.as_str()))?;
            write(&self.player_visitor, fresh);
        }
        Ok(answer)
    }

    fn player_request(&self, identity: &Identity, video_id: &str, visitor: Option<&str>) -> Result<Value> {
        let mut client = json!({
            "clientName": identity.name,
            "clientVersion": identity.version,
            "deviceMake": "Apple",
            "deviceModel": identity.device,
            "osName": identity.os,
            "osVersion": identity.os_version,
            "userAgent": identity.user_agent,
            "hl": self.hl,
            "gl": self.gl,
        });
        let mut headers = vec![
            ("User-Agent", identity.user_agent),
            ("X-YouTube-Client-Name", identity.id),
            ("X-YouTube-Client-Version", identity.version),
            ("Origin", ORIGIN),
        ];
        if let Some(visitor) = visitor {
            client["visitorData"] = Value::from(visitor);
            headers.push(("X-Goog-Visitor-Id", visitor));
        }
        let body = json!({
            "context": { "client": client },
            "videoId": video_id,
            "contentCheckOk": true,
            "racyCheckOk": true,
        });
        self.post("player", &headers, &body, "alamat video")
    }

    /// Rak-rak sebuah topik.
    pub fn topic(&self, topic: Topic) -> Result<Vec<Shelf>> {
        let id = match topic {
            Topic::Music => "UC-9-kyTW8ZkZNDHQJ6FgpwQ",
            Topic::Gaming => "UCOpNcN46UbXVtpKMrmU4Abg",
            Topic::News => "FEnews_destination",
            Topic::Sports => "FEsports_destination",
            Topic::Live => "UC4R8DWoMoI7CAwX8_LjQHig",
        };
        let shelves = pages::shelves(&self.web("browse", json!({ "browseId": id }), "beranda")?);
        if shelves.is_empty() { Err(Error::Parse("rak beranda tidak ditemukan".to_owned())) } else { Ok(shelves) }
    }

    pub fn search(&self, query: &str, filter: Filter) -> Result<SearchPage> {
        // Penyaring YouTube: pesan protobuf kecil dalam base64.
        let params = match filter {
            Filter::All => "",
            Filter::Videos => "EgIQAQ==",
            Filter::Channels => "EgIQAg==",
            Filter::Playlists => "EgIQAw==",
            Filter::Live => "EgJAAQ==",
            Filter::ThisWeek => "EgQIAxAB",
            Filter::Long => "EgQQARgC",
        };
        let mut fields = json!({ "query": query });
        if !params.is_empty() {
            fields["params"] = Value::from(params);
        }
        Ok(pages::parse_search(&self.web("search", fields, "hasil pencarian")?))
    }

    /// Saran kata selagi pengguna mengetik.
    pub fn suggest(&self, prefix: &str) -> Result<Vec<String>> {
        let url =
            format!("{SUGGEST}?client=youtube&ds=yt&oe=utf-8&hl={}&gl={}&q={}", self.hl, self.gl, http::encode(prefix));
        let text = http::fetch_text(&self.agent, &url, UA_WEB, 256 * 1024, "saran pencarian")?;
        Ok(parse_suggestions(&text))
    }

    /// Lanjutan sebuah daftar. Yang tadi dibaca atas nama akun dilanjutkan atas
    /// nama akun juga.
    pub fn more(&self, from: More, token: &str) -> Result<Feed> {
        let fields = json!({ "continuation": token });
        let what = "lanjutan daftar";
        let answer = match from {
            More::Channel => self.web("browse", fields, what)?,
            More::Search => self.web("search", fields, what)?,
            More::Related => self.best("next", fields, what)?,
            More::Playlist => self.best("browse", fields, what)?,
            More::Shorts => return Ok(shorts::parse_sequence(&self.best(REELS, fields, what)?)),
            More::Account => return self.more_of_account(token),
        };
        Ok(pages::continued(&answer))
    }

    /// Shorts pilihan YouTube, menurut akunnya kalau sedang masuk. Isinya satu,
    /// dan lanjutannya diminta dengan [`More::Shorts`].
    pub fn shorts(&self) -> Result<Feed> {
        shorts::parse_first(&self.best(REEL, shorts::seedless(), "Shorts")?)
            .ok_or_else(|| Error::Parse("deretan Shorts tidak dikenal".to_owned()))
    }

    /// Shorts yang muncul sesudah `video_id` kalau digeser terus di YouTube.
    /// Lanjutannya diminta dengan [`More::Shorts`].
    pub fn shorts_after(&self, video_id: &str) -> Result<Feed> {
        if !is_video_id(video_id) {
            return Err(Error::BadVideoId(video_id.to_owned()));
        }
        let fields = json!({ "sequenceParams": shorts::starting_at(video_id) });
        Ok(shorts::parse_sequence(&self.best(REELS, fields, "deretan Shorts")?))
    }

    pub fn channel(&self, id: &str) -> Result<ChannelPage> {
        let answer = self.web("browse", json!({ "browseId": id }), "halaman kanal")?;
        pages::parse_channel(&answer, id).ok_or_else(|| Error::Parse("halaman kanal tidak dikenal".to_owned()))
    }

    /// Isi tab kanal. `params` berasal dari [`ChannelPage::tabs`].
    pub fn channel_tab(&self, id: &str, params: &str) -> Result<ChannelFeed> {
        let answer = self.web("browse", json!({ "browseId": id, "params": params }), "isi kanal")?;
        Ok(pages::parse_channel_tab(&answer))
    }

    /// Unggahan terakhir sebuah kanal, dari umpannya yang kecil. Kalau umpannya
    /// tetap ditolak, dari halaman kanalnya.
    pub fn latest(&self, id: &str) -> Result<Vec<Video>> {
        match self.feed(id, FEED_TRIES) {
            Err(Error::Status { code, .. }) if code != TOO_MANY => self.uploads_page(id),
            outcome => outcome,
        }
    }

    fn feed(&self, id: &str, tries: usize) -> Result<Vec<Video>> {
        let url = format!("{}/feeds/videos.xml?channel_id={}", self.server, http::encode(id));
        let passing = |code| code == 404 || code >= 500;
        let text = http::insist(tries, FEED_PAUSE, passing, || {
            http::fetch_text(&self.agent, &url, UA_WEB, 4 * 1024 * 1024, "unggahan kanal")
        })?;
        Ok(rss::parse_feed(&text))
    }

    fn uploads_page(&self, id: &str) -> Result<Vec<Video>> {
        let answer = self.web("browse", json!({ "browseId": id, "params": UPLOADS }), "unggahan kanal")?;
        pages::parse_uploads(&answer).ok_or_else(|| Error::Parse("kanal tanpa tab Video".to_owned()))
    }

    /// Unggahan terakhir dari semua kanal di `channels`, ditanyakan beberapa
    /// sekaligus. Kanal yang tidak menjawab tidak disebut.
    fn latest_from(&self, channels: &[Channel]) -> Vec<Uploads> {
        let next = AtomicUsize::new(0);
        // Berapa kanal berturut-turut yang umpannya ditolak, dan yang tidak
        // terjangkau jaringan.
        let (refused, lost) = (AtomicUsize::new(0), AtomicUsize::new(0));
        let found = Mutex::new(Vec::new());
        let check = |channel: &Channel| {
            // Umpan yang sedang rusak untuk semua kanal tidak ditunggu lagi.
            let tries = if refused.load(Ordering::Relaxed) < CHECKERS { FEED_TRIES } else { 1 };
            let outcome = match self.feed(&channel.id, tries) {
                Err(Error::Status { code, .. }) if code != TOO_MANY => {
                    refused.fetch_add(1, Ordering::Relaxed);
                    self.uploads_page(&channel.id)
                }
                outcome => {
                    refused.store(0, Ordering::Relaxed);
                    outcome
                }
            };
            let stop = match &outcome {
                Err(Error::Network(_)) => lost.fetch_add(1, Ordering::Relaxed) + 1 >= CHECKERS,
                Err(Error::Status { code, .. }) => *code == TOO_MANY,
                Err(_) => false,
                Ok(_) => {
                    lost.store(0, Ordering::Relaxed);
                    false
                }
            };
            if stop {
                next.store(channels.len(), Ordering::Relaxed);
            }
            outcome
        };
        thread::scope(|scope| {
            for _ in 0..channels.len().min(CHECKERS) {
                scope.spawn(|| {
                    while let Some(channel) = channels.get(next.fetch_add(1, Ordering::Relaxed)) {
                        let Ok(mut videos) = check(channel) else { continue };
                        for video in &mut videos {
                            video.owner = channel.as_owner();
                        }
                        let uploads = Uploads { channel: channel.id.clone(), videos };
                        found.lock().unwrap_or_else(PoisonError::into_inner).push(uploads);
                    }
                });
            }
        });
        found.into_inner().unwrap_or_else(PoisonError::into_inner)
    }

    /// Memeriksa unggahan `channels`, paling banyak `most` kanal sekali jalan,
    /// dan mencari yang baru menurut `memory`.
    pub fn uploads(&self, channels: &[Channel], mut memory: Memory, most: usize) -> Checked {
        let now = time::now();
        let asked = memory.due(channels, most);
        let mut uploads = self.latest_from(&asked);
        if !uploads.is_empty() {
            memory.asked(&asked, now);
        }
        let mut fresh = Vec::new();
        for uploads in &mut uploads {
            fresh.extend(memory.note(uploads, now, |video| self.starts_later(&video.id)));
            settle(&mut uploads.videos, now);
        }
        settle(&mut fresh, now);
        fresh.sort_by_key(|video| std::cmp::Reverse(video.time()));
        Checked { uploads, fresh, memory }
    }

    /// Videonya belum mulai, atau belum bisa dipastikan.
    fn starts_later(&self, id: &str) -> bool {
        match self.stream(id) {
            Ok(_) => false,
            Err(Error::Unplayable { status, .. }) => status == "LIVE_STREAM_OFFLINE",
            Err(_) => true,
        }
    }

    /// ID kanal dari nama pengenalnya, misalnya `@BlenderOfficial`.
    pub fn resolve(&self, handle: &str) -> Result<String> {
        let mut url = format!("{ORIGIN}/{handle}");
        // Nama sebagian kanal lama dijawab dengan alamat lamanya, yang perlu
        // ditanyakan sekali lagi.
        for _ in 0..2 {
            let answer = self.web("navigation/resolve_url", json!({ "url": url }), "alamat kanal")?;
            let part = |pointer: &str| answer.pointer(pointer).and_then(Value::as_str).map(str::to_owned);
            if let Some(id) = part("/endpoint/browseEndpoint/browseId").filter(|id| id.starts_with("UC")) {
                return Ok(id);
            }
            let Some(next) = part("/endpoint/urlEndpoint/url") else { break };
            url = next;
        }
        Err(Error::Parse("kanal tidak ditemukan".to_owned()))
    }

    pub fn playlist(&self, id: &str) -> Result<PlaylistPage> {
        // Playlist campuran tidak punya halaman sendiri, hanya antrean di
        // halaman tonton.
        let page = if id.starts_with("RD") {
            pages::parse_mix(&self.best("next", json!({ "playlistId": id }), "playlist")?, id)
        } else if id == LATER || id == LIKED {
            pages::parse_playlist(&self.own_playlist(id)?, id)
        } else {
            let answer = self.best("browse", json!({ "browseId": format!("VL{id}") }), "playlist")?;
            pages::parse_playlist(&answer, id)
        };
        page.ok_or_else(|| Error::Parse("playlist tidak bisa dibuka".to_owned()))
    }

    /// Keterangan video, video terkait, dan kunci komentarnya.
    pub fn details(&self, video_id: &str) -> Result<Details> {
        let answer = self.best("next", json!({ "videoId": video_id }), "keterangan video")?;
        watch::parse_details(&answer).ok_or_else(|| Error::Parse("keterangan video tidak dikenal".to_owned()))
    }

    pub fn comments(&self, token: &str) -> Result<Comments> {
        Ok(watch::parse_comments(&self.best("next", json!({ "continuation": token }), "komentar")?))
    }

    /// Isi subtitle. `translate` meminta terjemahan otomatis ke bahasa itu,
    /// yang sering ditolak YouTube kalau diminta tanpa akun.
    pub fn captions(&self, track: &CaptionTrack, translate: Option<&str>) -> Result<Vec<Cue>> {
        let mut url = format!("{}&fmt=json3", track.url);
        if let Some(language) = translate {
            url.push_str("&tlang=");
            url.push_str(&http::encode(language));
        }
        let text = http::fetch_text(&self.agent, &url, VISIONOS.user_agent, 16 * 1024 * 1024, "subtitle")?;
        let answer: Value = serde_json::from_str(&text).map_err(|err| Error::Parse(format!("subtitle: {err}")))?;
        Ok(captions::parse_cues(&answer))
    }

    /// Mengirim permintaan sebagai situs YouTube, tanpa akun.
    fn web(&self, endpoint: &str, fields: Value, what: &'static str) -> Result<Value> {
        self.site(endpoint, fields, what, None)
    }

    /// Mengirim permintaan sebagai situs YouTube, atas nama `login` kalau
    /// diberikan. `fields` adalah isi permintaan selain keterangan klien.
    fn site(&self, endpoint: &str, fields: Value, what: &'static str, login: Option<&Login>) -> Result<Value> {
        let version = web_version();
        let mut client = json!({ "clientName": "WEB", "clientVersion": version, "hl": self.hl, "gl": self.gl });
        let visitor_cell = login.map_or(&self.web_visitor, |login| &login.visitor);
        let known = read(visitor_cell);
        let mut headers = vec![
            ("User-Agent", UA_WEB),
            ("X-YouTube-Client-Name", "1"),
            ("X-YouTube-Client-Version", version.as_str()),
            ("Origin", ORIGIN),
        ];
        if let Some(known) = &known {
            client["visitorData"] = Value::from(known.as_str());
            headers.push(("X-Goog-Visitor-Id", known));
        }
        let signature = login.map(|login| (login.session.cookie_header(), login.session.authorization()));
        if let Some((cookie, authorization)) = &signature {
            headers.extend([
                ("Cookie", cookie.as_str()),
                ("Authorization", authorization.as_str()),
                ("X-Goog-AuthUser", "0"),
                ("X-Origin", ORIGIN),
                ("X-Youtube-Bootstrap-Logged-In", "true"),
            ]);
        }
        let mut body = fields;
        body["context"] = json!({ "client": client });
        let answer = self.post(endpoint, &headers, &body, what)?;
        if known.is_none()
            && let Some(fresh) = visitor(&answer)
        {
            write(visitor_cell, fresh);
        }
        Ok(answer)
    }

    /// Mengirim permintaan ke API. Sambungan yang gagal dicoba lagi. Semua
    /// permintaannya boleh sampai dua kali, juga tombol suka dan langganan.
    fn post(&self, endpoint: &str, headers: &[(&str, &str)], body: &Value, what: &'static str) -> Result<Value> {
        http::persist(|| self.post_once(endpoint, headers, body, what))
    }

    /// Pengalihan tidak diikuti, supaya kuki akun tidak pernah terkirim ke
    /// server lain.
    fn post_once(&self, endpoint: &str, headers: &[(&str, &str)], body: &Value, what: &'static str) -> Result<Value> {
        let url = format!("{}/youtubei/v1/{endpoint}?prettyPrint=false", self.server);
        let mut request = self.agent.post(url).config().max_redirects(0).build();
        for (name, value) in headers {
            request = request.header(*name, *value);
        }
        let mut response = request.send_json(body)?;
        let code = response.status().as_u16();
        if code != 200 {
            return Err(Error::Status { code, what });
        }
        Ok(response.body_mut().with_config().limit(64 * 1024 * 1024).read_json::<Value>()?)
    }
}

fn visitor(answer: &Value) -> Option<String> {
    answer.pointer("/responseContext/visitorData").and_then(Value::as_str).map(str::to_owned)
}

fn read(cell: &Mutex<Option<String>>) -> Option<String> {
    cell.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).clone()
}

fn write(cell: &Mutex<Option<String>>, value: String) {
    *cell.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(value);
}

/// Versi klien situs YouTube berbentuk `2.TTTTBBHH.00.00`. Server menerima
/// tanggal hari ini (UTC), jadi nomor ini tidak perlu diperbarui lewat rilis
/// aplikasi.
fn web_version() -> String {
    let (year, month, day) = time::civil_from_days((time::now() / 86_400) as i64);
    format!("2.{year:04}{month:02}{day:02}.00.00")
}

/// Membaca saran pencarian, yang dibungkus sebagai pemanggilan fungsi:
/// `window.google.ac.h(["kata",[["saran",0,[...]],...],...])`.
fn parse_suggestions(text: &str) -> Vec<String> {
    let body = text.find('(').zip(text.rfind(')')).and_then(|(start, end)| text.get(start + 1..end)).unwrap_or(text);
    let Ok(answer) = serde_json::from_str::<Value>(body) else { return Vec::new() };
    let list = answer.get(1).and_then(Value::as_array);
    list.into_iter().flatten().filter_map(|entry| entry.get(0)?.as_str().map(str::to_owned)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn suggestions() {
        let text = r#"window.google.ac.h(["lagu ter",[["lagu terbaru",0,[512]],["lagu terbaik (2026)",0,[512,433]]],{"k":1}])"#;
        assert_eq!(parse_suggestions(text), ["lagu terbaru", "lagu terbaik (2026)"]);
        assert!(parse_suggestions("<html>").is_empty());
    }

    #[test]
    fn client_version_shape() {
        let version = web_version();
        let parts: Vec<&str> = version.split('.').collect();
        assert_eq!((parts.len(), parts[0], parts[1].len()), (4, "2", 8));
    }

    #[test]
    fn rejects_bad_video_id_without_network() {
        let client = Client::new(crate::http::new_agent());
        assert!(matches!(client.stream("bukan id"), Err(Error::BadVideoId(_))));
    }
}
