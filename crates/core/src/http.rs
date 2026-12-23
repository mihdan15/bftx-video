//! Klien HTTP bersama untuk seluruh mesin.

use std::io::Read;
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
        .timeout_connect(Some(Duration::from_secs(10)))
        .timeout_recv_response(Some(Duration::from_secs(20)))
        .timeout_recv_body(Some(Duration::from_secs(60)))
        .build()
        .new_agent()
}

/// Pemeriksa sertifikat: milik sistem operasi, kecuali di Android, yang
/// pemeriksanya butuh bagian Java tersendiri.
fn root_certs() -> RootCerts {
    if cfg!(target_os = "android") { RootCerts::WebPki } else { RootCerts::PlatformVerifier }
}

/// Di Android hanya IPv4. Alamat video dari YouTube terikat ke alamat IP
/// peminta, sedangkan videonya diunduh pemutar Android lewat jalur jaringan
/// Java. Kalau yang satu lewat IPv6 dan yang lain lewat IPv4, server menolak
/// unduhannya. Pemutarnya juga dibatasi ke IPv4, jadi alamatnya selalu sama.
fn ip_family() -> IpFamily {
    if cfg!(target_os = "android") { IpFamily::Ipv4Only } else { IpFamily::Any }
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

/// Seperti [`fetch`], untuk isi berupa teks UTF-8.
pub fn fetch_text(agent: &Agent, url: &str, user_agent: &str, limit: u64, what: &'static str) -> Result<String> {
    let bytes = fetch(agent, url, user_agent, limit, what)?;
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
