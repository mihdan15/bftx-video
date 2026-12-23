//! Mencari tahu apakah ada versi BFTX Video yang lebih baru, dari rilis
//! terakhir di GitHub.

use serde_json::Value;
use ureq::Agent;

use crate::error::{Error, Result};
use crate::http;

/// Halaman unduhan aplikasi.
pub const WEBSITE: &str = "https://video.bftx.site";

/// Versi yang sedang berjalan.
pub const RUNNING: &str = env!("CARGO_PKG_VERSION");

pub(crate) const GITHUB: &str = "https://api.github.com";
const LATEST: &str = "repos/mihdan15/bftx-video/releases/latest";
/// GitHub menolak permintaan tanpa nama program.
const USER_AGENT: &str = concat!("BFTX-Video/", env!("CARGO_PKG_VERSION"));
const MAX_BYTES: u64 = 512 * 1024;

/// Nomor versi rilis terakhir menurut `github`, misalnya "0.5.0".
pub(crate) fn latest(agent: &Agent, github: &str) -> Result<String> {
    let text = http::fetch_text(agent, &format!("{github}/{LATEST}"), USER_AGENT, MAX_BYTES, "versi terbaru")?;
    version_of(&serde_json::from_str(&text)?)
        .ok_or_else(|| Error::Parse("rilis terakhir di GitHub tidak punya nomor versi".to_owned()))
}

/// Nomor versi dari tanda rilisnya, yang berbentuk `v0.5.0`.
fn version_of(release: &Value) -> Option<String> {
    let version = release.get("tag_name")?.as_str()?.trim().trim_start_matches('v');
    numbers(version).map(|_| version.to_owned())
}

/// `found` lebih baru daripada `running`. Tulisan yang bukan nomor versi tidak
/// pernah lebih baru.
pub fn is_newer(found: &str, running: &str) -> bool {
    matches!((numbers(found), numbers(running)), (Some(found), Some(running)) if found > running)
}

/// Ketiga angka sebuah versi. Akhiran seperti `-beta.1` diabaikan.
fn numbers(version: &str) -> Option<[u32; 3]> {
    let mut parts = version.split(['-', '+']).next()?.split('.');
    let mut numbers = [0; 3];
    for number in &mut numbers {
        *number = parts.next()?.parse().ok()?;
    }
    parts.next().is_none().then_some(numbers)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn versions_are_compared_by_number() {
        assert!(is_newer("0.5.0", "0.4.0"));
        assert!(is_newer("0.10.0", "0.9.9"));
        assert!(is_newer("1.0.0", "0.99.99"));
        assert!(!is_newer("0.4.0", "0.4.0"));
        assert!(!is_newer("0.3.9", "0.4.0"));
        for odd in ["", "besok", "0.5", "0.5.0.1", "0.x.0"] {
            assert!(!is_newer(odd, "0.4.0"), "{odd:?}");
            assert!(!is_newer("0.5.0", odd), "{odd:?}");
        }
        assert!(numbers(RUNNING).is_some());
    }

    #[test]
    fn release_tags_become_versions() {
        assert_eq!(version_of(&json!({ "tag_name": "v0.5.0" })).as_deref(), Some("0.5.0"));
        assert_eq!(version_of(&json!({ "tag_name": "1.2.3-beta.1" })).as_deref(), Some("1.2.3-beta.1"));
        for odd in [json!({}), json!({ "tag_name": null }), json!({ "tag_name": "terbaru" })] {
            assert_eq!(version_of(&odd), None, "{odd}");
        }
    }
}
