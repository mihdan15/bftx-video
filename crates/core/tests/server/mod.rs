//! Server tiruan untuk pengujian. Menjawab di komputer ini saja, seperti API
//! YouTube, dan mencatat semua yang diminta kepadanya.

// Tiap berkas pengujian hanya memakai sebagian.
#![allow(dead_code)]

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex};
use std::thread;

use bftx_video_core::time;
use serde_json::{Value, json};

/// Satu permintaan yang diterima.
#[derive(Debug, Clone)]
pub struct Asked {
    /// Alamatnya tanpa server dan tanpa isian, misalnya `browse` atau
    /// `feeds/videos.xml`.
    pub path: String,
    /// Isian di alamatnya, setelah tanda tanya.
    pub query: String,
    pub headers: Vec<(String, String)>,
    pub body: Value,
}

impl Asked {
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers.iter().find(|(found, _)| found.eq_ignore_ascii_case(name)).map(|(_, value)| value.as_str())
    }

    /// Membawa sesi akun, seluruhnya atau sebagian.
    pub fn signed(&self) -> bool {
        ["Cookie", "Authorization", "X-Goog-AuthUser", "X-Origin", "X-Youtube-Bootstrap-Logged-In"]
            .iter()
            .any(|name| self.header(name).is_some())
    }

    pub fn text(&self, pointer: &str) -> &str {
        self.body.pointer(pointer).and_then(Value::as_str).unwrap_or("")
    }

    /// Halaman yang diminta, misalnya `FEsubscriptions`.
    pub fn page(&self) -> &str {
        self.text("/browseId")
    }
}

/// Jawaban server: status, isi, dan tujuan pengalihan kalau ada. Isi berupa
/// teks dikirim apa adanya, misalnya umpan kanal.
pub struct Reply {
    pub status: u16,
    pub body: Value,
    pub location: Option<String>,
}

impl From<Value> for Reply {
    fn from(body: Value) -> Reply {
        Reply { status: 200, body, location: None }
    }
}

pub fn status(status: u16) -> Reply {
    Reply { status, body: json!({}), location: None }
}

/// Sambungan yang diputus sebelum dijawab.
pub fn hang_up() -> Reply {
    status(0)
}

pub struct Server {
    address: String,
    asked: Arc<Mutex<Vec<Asked>>>,
}

impl Server {
    /// Menjalankan server yang menjawab dengan `answer`.
    pub fn start(answer: impl Fn(&Asked) -> Reply + Send + Sync + 'static) -> Server {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("http://{}", listener.local_addr().unwrap());
        let asked = Arc::new(Mutex::new(Vec::new()));
        let (answer, log) = (Arc::new(answer), Arc::clone(&asked));
        thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let (answer, log) = (Arc::clone(&answer), Arc::clone(&log));
                thread::spawn(move || {
                    let Some(asked) = read(&stream) else { return };
                    log.lock().unwrap().push(asked.clone());
                    write(stream, &answer(&asked));
                });
            }
        });
        Server { address, asked }
    }

    pub fn address(&self) -> &str {
        &self.address
    }

    /// Semua permintaan sejak terakhir diambil.
    pub fn take(&self) -> Vec<Asked> {
        std::mem::take(&mut self.asked.lock().unwrap())
    }

    /// Seperti [`Server::take`], tanpa mengambilnya.
    pub fn seen(&self) -> Vec<Asked> {
        self.asked.lock().unwrap().clone()
    }
}

fn read(stream: &TcpStream) -> Option<Asked> {
    let mut reader = BufReader::new(stream);
    let mut line = String::new();
    reader.read_line(&mut line).ok()?;
    let target = line.split(' ').nth(1)?;
    let (path, query) = target.split_once('?').unwrap_or((target, ""));
    let path = path.trim_start_matches('/').trim_start_matches("youtubei/v1/").to_owned();
    let query = query.to_owned();
    let mut headers = Vec::new();
    loop {
        let mut line = String::new();
        reader.read_line(&mut line).ok()?;
        let Some((name, value)) = line.trim_end().split_once(": ") else { break };
        headers.push((name.to_owned(), value.to_owned()));
    }
    let mut asked = Asked { path, query, headers, body: Value::Null };
    let length: u64 = asked.header("Content-Length").and_then(|length| length.parse().ok()).unwrap_or(0);
    let mut body = Vec::new();
    reader.take(length).read_to_end(&mut body).ok()?;
    asked.body = serde_json::from_slice(&body).unwrap_or(Value::Null);
    Some(asked)
}

fn write(mut stream: TcpStream, reply: &Reply) {
    if reply.status == 0 {
        return;
    }
    let body = reply.body.as_str().map_or_else(|| reply.body.to_string(), str::to_owned);
    let location = reply.location.as_ref().map(|to| format!("Location: {to}\r\n")).unwrap_or_default();
    let _ = write!(
        stream,
        "HTTP/1.1 {} -\r\nContent-Type: application/json\r\nContent-Length: {}\r\n{location}Connection: close\r\n\r\n{body}",
        reply.status,
        body.len(),
    );
}

/// Jawaban yang ditujukan untuk akun yang dikenal, atau tidak.
pub fn known(answer: Value, signed_in: bool) -> Value {
    let mut answer = answer;
    answer["responseContext"] = json!({
        "visitorData": if signed_in { "PENGUNJUNG-AKUN" } else { "PENGUNJUNG-ANONIM" },
        "mainAppWebResponseContext": { "loggedOut": !signed_in },
    });
    answer
}

/// Menu akun milik Sari Contoh.
pub fn account_menu() -> Value {
    json!({ "actions": [{ "openPopupAction": { "popup": { "multiPageMenuRenderer": { "header": {
        "activeAccountHeaderRenderer": {
            "accountName": { "simpleText": "Sari Contoh" },
            "channelHandle": { "simpleText": "@saricontoh" },
            "accountPhoto": { "thumbnails": [{ "url": "https://yt3.ggpht.com/sari", "width": 108 }] },
        },
    } } } } }] })
}

pub fn video(id: &str, title: &str) -> Value {
    json!({ "richItemRenderer": { "content": { "videoRenderer": {
        "videoId": id,
        "title": { "runs": [{ "text": title }] },
        "ownerText": { "runs": [{ "text": "Dapur Pagi", "navigationEndpoint": { "browseEndpoint": { "browseId": "UCdapurpagi" } } }] },
        "lengthText": { "simpleText": "8.41" },
        "publishedTimeText": { "simpleText": "2 hari yang lalu" },
        "shortViewCountText": { "simpleText": "12 rb x ditonton" },
    } } } })
}

/// Kartu Shorts di halaman kanal atau langganan.
pub fn short_card(id: &str) -> Value {
    json!({ "richItemRenderer": { "content": { "shortsLockupViewModel": {
        "onTap": { "innertubeCommand": { "reelWatchEndpoint": { "videoId": id } } },
        "overlayMetadata": { "primaryText": { "content": format!("Shorts {id}") } },
    } } } })
}

pub fn channel(id: &str, name: &str) -> Value {
    json!({ "channelRenderer": { "channelId": id, "title": { "simpleText": name } } })
}

/// Umpan sebuah kanal: ID, judul, waktu unggah, dan jumlah penonton tiap
/// video.
pub fn feed(videos: &[(&str, &str, u64, u64)]) -> Value {
    let entry = |(id, title, at, views): &(&str, &str, u64, u64)| {
        let (year, month, day) = time::civil_from_days((at / 86_400) as i64);
        let (hour, minute, second) = (at / 3_600 % 24, at / 60 % 60, at % 60);
        format!(
            "<entry><yt:videoId>{id}</yt:videoId><title>{title}</title>\
             <link rel=\"alternate\" href=\"https://www.youtube.com/watch?v={id}\"/>\
             <published>{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}+00:00</published>\
             <media:statistics views=\"{views}\"/></entry>"
        )
    };
    let entries: String = videos.iter().map(entry).collect();
    Value::from(format!("<?xml version=\"1.0\"?><feed><title>Kanal</title>{entries}</feed>"))
}

/// Tab Video sebuah kanal.
pub fn uploads_tab(videos: Vec<Value>) -> Value {
    json!({ "contents": { "twoColumnBrowseResultsRenderer": { "tabs": [{ "tabRenderer": {
        "selected": true,
        "endpoint": { "commandMetadata": { "webCommandMetadata": { "url": "/channel/UCa/videos" } } },
        "content": { "richGridRenderer": { "contents": videos } },
    } }] } } })
}

pub fn playlist(id: &str, title: &str) -> Value {
    json!({ "richItemRenderer": { "content": { "lockupViewModel": {
        "contentId": id,
        "contentType": "LOCKUP_CONTENT_TYPE_PLAYLIST",
        "metadata": { "lockupMetadataViewModel": { "title": { "content": title } } },
    } } } })
}

pub fn more(token: &str) -> Value {
    json!({ "continuationItemRenderer": { "continuationEndpoint": { "continuationCommand": { "token": token } } } })
}

/// Halaman berisi `items`.
pub fn page(items: Vec<Value>) -> Value {
    json!({ "contents": { "twoColumnBrowseResultsRenderer": { "tabs": [{ "tabRenderer": { "content": { "richGridRenderer": { "contents": items } } } }] } } })
}

/// Lanjutan sebuah halaman.
pub fn continued(items: Vec<Value>) -> Value {
    json!({ "onResponseReceivedActions": [{ "appendContinuationItemsAction": { "continuationItems": items } }] })
}
