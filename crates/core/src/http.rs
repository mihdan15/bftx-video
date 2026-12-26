//! Klien HTTP bersama untuk seluruh mesin.

use std::io::Read;
use std::net::UdpSocket;
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use ureq::config::IpFamily;
use ureq::http::Response;
use ureq::tls::{RootCerts, TlsConfig, TlsProvider};
use ureq::{Agent, Body};

use crate::error::{Error, Result};

/// User-Agent peramban desktop, dipakai untuk www.youtube.com.
pub const UA_WEB: &str =
    "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/140.0.0.0 Safari/537.36";

/// Paling lama menunggu server mulai menjawab untuk satu potongan video.
/// Biasanya jauh di bawah satu detik, jadi yang lebih lama dari ini lebih baik
/// diminta lagi.
const PIECE_WAIT: Duration = Duration::from_secs(6);

/// Jeda sebelum permintaan yang sambungannya gagal dicoba lagi.
const PAUSES: [Duration; 2] = [Duration::from_millis(250), Duration::from_millis(1000)];
/// Permintaan yang sudah berjalan selama ini tidak dicoba lagi, supaya pengguna
/// tidak menunggu terlalu lama sampai diberi tahu.
const PATIENCE: Duration = Duration::from_secs(12);

/// Membuat klien HTTP. Klien ini murah untuk disalin dan aman dipakai dari
/// beberapa utas sekaligus; koneksi yang sudah terbuka dipakai ulang.
///
/// Status 4xx dan 5xx tidak dijadikan galat di sini. Pemanggil yang memeriksa
/// status, karena artinya berbeda untuk tiap permintaan.
pub fn new_agent() -> Agent {
    agent(true)
}

/// Seperti [`new_agent`]. Hanya pengujian yang membolehkan alamat tanpa TLS,
/// untuk server tiruannya di komputer yang sama.
pub(crate) fn agent(https_only: bool) -> Agent {
    // rustls menandai penyedia ring usang sejak 0.23.48 karena tidak punya
    // pertukaran kunci pasca-kuantum. Penyedia ini masih berfungsi, dan
    // penggantinya (aws-lc-rs) butuh NASM untuk dibangun di Windows.
    #[allow(deprecated)]
    let crypto = Arc::new(rustls::crypto::ring::default_provider());
    let tls = TlsConfig::builder()
        .provider(TlsProvider::Rustls)
        .root_certs(root_certs())
        .unversioned_rustls_crypto_provider(crypto)
        .build();

    Agent::config_builder()
        .tls_config(tls)
        .ip_family(ip_family())
        .https_only(https_only)
        .http_status_as_error(false)
        .timeout_connect(Some(Duration::from_secs(8)))
        .timeout_recv_response(Some(Duration::from_secs(15)))
        .timeout_recv_body(Some(Duration::from_secs(60)))
        .build()
        .new_agent()
}

/// Pemeriksa sertifikat: milik sistem operasi, kecuali di Android, yang
/// pemeriksanya butuh bagian Java tersendiri.
fn root_certs() -> RootCerts {
    if cfg!(target_os = "android") { RootCerts::WebPki } else { RootCerts::PlatformVerifier }
}

/// Hanya IPv4. Alamat video dari YouTube terikat ke alamat IP peminta. Di
/// jaringan yang punya IPv4 dan IPv6, alamatnya bisa diminta lewat yang satu dan
/// videonya diunduh lewat yang lain, lalu server menolaknya. Di Android
/// videonya diunduh pemutarnya sendiri, yang juga dibatasi ke IPv4.
///
/// Di komputer yang jaringannya sama sekali tidak punya IPv4, dipakai yang ada.
fn ip_family() -> IpFamily {
    let only_newer = || !has_route("0.0.0.0:0", "8.8.8.8:53") && has_route("[::]:0", "[2001:4860:4860::8888]:53");
    if !cfg!(target_os = "android") && only_newer() { IpFamily::Any } else { IpFamily::Ipv4Only }
}

/// Benar kalau ada jalan ke `to`. Hanya bertanya ke sistem operasi, tidak ada
/// yang dikirim.
fn has_route(from: &str, to: &str) -> bool {
    UdpSocket::bind(from).is_ok_and(|socket| socket.connect(to).is_ok())
}

/// Mengambil isi `url` dengan User-Agent `user_agent`, paling besar `limit`
/// byte. Status selain 200 menjadi galat.
pub fn fetch(agent: &Agent, url: &str, user_agent: &str, limit: u64, what: &'static str) -> Result<Vec<u8>> {
    content(agent.get(url).header("User-Agent", user_agent).call()?, limit, what)
}

/// Seperti [`fetch`], untuk potongan video, dengan lama isinya mengalir dalam
/// detik. Server yang diam lebih lama dari [`PIECE_WAIT`] tidak ditunggu.
pub fn fetch_piece(
    agent: &Agent,
    url: &str,
    user_agent: &str,
    limit: u64,
    what: &'static str,
) -> Result<(Vec<u8>, f64)> {
    let request = agent.get(url).config().timeout_recv_response(Some(PIECE_WAIT)).build();
    let response = request.header("User-Agent", user_agent).call()?;
    let clock = Instant::now();
    let bytes = content(response, limit, what)?;
    Ok((bytes, clock.elapsed().as_secs_f64()))
}

/// Mengulang `ask` kalau sambungannya gagal, dengan jeda yang makin panjang.
/// Jawaban dari server, apa pun isinya, tidak diulang.
pub(crate) fn persist<T>(mut ask: impl FnMut() -> Result<T>) -> Result<T> {
    let started = Instant::now();
    for pause in PAUSES {
        match ask() {
            Err(Error::Network(_) | Error::Io(_)) if started.elapsed() < PATIENCE => thread::sleep(pause),
            outcome => return outcome,
        }
    }
    ask()
}

/// Mengulang `ask` selama status jawabannya termasuk `passing`, paling banyak
/// `tries` kali dengan jeda `pause`.
pub(crate) fn insist<T>(
    tries: usize,
    pause: Duration,
    passing: fn(u16) -> bool,
    mut ask: impl FnMut() -> Result<T>,
) -> Result<T> {
    for _ in 1..tries {
        match ask() {
            Err(Error::Status { code, .. }) if passing(code) => thread::sleep(pause),
            outcome => return outcome,
        }
    }
    ask()
}

fn content(mut response: Response<Body>, limit: u64, what: &'static str) -> Result<Vec<u8>> {
    let code = response.status().as_u16();
    if code != 200 {
        return Err(Error::Status { code, what });
    }
    let mut bytes = Vec::new();
    response.body_mut().as_reader().take(limit + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > limit {
        return Err(Error::Parse(format!("{what} terlalu besar")));
    }
    Ok(bytes)
}

/// Menulis `text` supaya aman menjadi bagian alamat.
pub fn encode(text: &str) -> String {
    use std::fmt::Write;
    let mut encoded = String::with_capacity(text.len());
    for byte in text.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => encoded.push(byte as char),
            _ => {
                let _ = write!(encoded, "%{byte:02X}");
            }
        }
    }
    encoded
}

/// Seperti [`fetch`], untuk isi berupa teks UTF-8. Sambungan yang gagal dicoba
/// lagi.
pub fn fetch_text(agent: &Agent, url: &str, user_agent: &str, limit: u64, what: &'static str) -> Result<String> {
    let bytes = persist(|| fetch(agent, url, user_agent, limit, what))?;
    String::from_utf8(bytes).map_err(|_| Error::Parse(format!("{what} bukan teks")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodes_words_for_an_address() {
        assert_eq!(encode("lagu 90-an & rock/pop"), "lagu%2090-an%20%26%20rock%2Fpop");
        assert_eq!(encode("é"), "%C3%A9");
    }

    #[test]
    fn a_dropped_connection_is_tried_again() {
        let ask = |failures: usize| {
            let mut asked = 0;
            let outcome = persist(|| {
                asked += 1;
                if asked <= failures { Err(Error::Network("terputus".to_owned())) } else { Ok("isi") }
            });
            (outcome.ok(), asked)
        };
        assert_eq!(ask(0), (Some("isi"), 1));
        assert_eq!(ask(1), (Some("isi"), 2));
        assert_eq!(ask(2), (Some("isi"), 3));
        assert_eq!(ask(3), (None, 3));

        // Jawaban server tidak diulang, juga yang menolak.
        let mut asked = 0;
        let refused: Result<()> = persist(|| {
            asked += 1;
            Err(Error::Status { code: 403, what: "alamat video" })
        });
        assert!(refused.is_err());
        assert_eq!(asked, 1);
    }

    #[test]
    fn the_older_network_is_used_when_there_is_one() {
        // Alamat komputer ini sendiri selalu punya jalan, juga tanpa jaringan.
        assert!(has_route("127.0.0.1:0", "127.0.0.1:53"));
        assert!(!has_route("127.0.0.1:0", "[::1]:53"), "jalannya beda jaringan");
    }

    /// Isi yang datang setelah beberapa jawaban 404, dan berapa kali dimintanya.
    fn insisted(tries: usize, answers: &[u16]) -> (Result<&'static str>, usize) {
        let mut asked = 0;
        let outcome = insist(
            tries,
            Duration::ZERO,
            |code| code == 404,
            || {
                asked += 1;
                match answers.get(asked - 1) {
                    Some(200) | None => Ok("isi"),
                    Some(code) => Err(Error::Status { code: *code, what: "daftar segmen" }),
                }
            },
        );
        (outcome, asked)
    }

    #[test]
    fn a_missing_list_is_asked_again() {
        assert!(matches!(insisted(5, &[200]), (Ok("isi"), 1)));
        assert!(matches!(insisted(5, &[404, 404, 200]), (Ok("isi"), 3)));
        let (outcome, asked) = insisted(3, &[404, 404, 404, 200]);
        assert!(matches!(outcome, Err(Error::Status { code: 404, .. })));
        assert_eq!(asked, 3);
        // Penolakan lain bukan giliran servernya.
        assert!(matches!(insisted(5, &[403, 200]), (Err(Error::Status { code: 403, .. }), 1)));
        assert!(matches!(insisted(5, &[404, 500, 200]), (Err(Error::Status { code: 500, .. }), 2)));
    }
}
