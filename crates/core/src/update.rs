//! Memeriksa apakah ada versi BFTX Musik yang lebih baru di GitHub.

use serde_json::Value;
use ureq::Agent;

use crate::error::{Error, Result};
use crate::http;
use crate::lyrics::CLIENT;

/// Halaman unduhan.
pub const WEBSITE: &str = "https://musik.bftx.site";
/// Versi mesin dan aplikasi yang sedang berjalan.
pub const RUNNING: &str = env!("CARGO_PKG_VERSION");
const LATEST: &str = "https://api.github.com/repos/mihdan15/bftx-musik/releases/latest";
const MAX_BYTES: u64 = 512 * 1024;

/// Versi rilis terbaru di GitHub, misalnya "0.4.0".
pub fn latest(agent: &Agent) -> Result<String> {
    let mut response =
        agent.get(LATEST).header("User-Agent", CLIENT).header("Accept", "application/vnd.github+json").call()?;
    let code = response.status().as_u16();
    if code != 200 {
        return Err(Error::Status { code, what: "versi terbaru" });
    }
    let bytes = http::read_body(&mut response, MAX_BYTES, "GitHub")?;
    version_of(&serde_json::from_slice(&bytes)?)
        .ok_or_else(|| Error::Parse("rilis terbaru di GitHub tidak punya nomor versi".to_owned()))
}

fn version_of(release: &Value) -> Option<String> {
    let version = release.get("tag_name")?.as_str()?.trim().trim_start_matches('v');
    numbers(version).map(|_| version.to_owned())
}

/// Benar kalau versi `found` lebih baru daripada `running`.
pub fn is_newer(found: &str, running: &str) -> bool {
    matches!((numbers(found), numbers(running)), (Some(found), Some(running)) if found > running)
}

/// Tiga angka versi, misalnya `[0, 4, 0]`. Tanda setelah tanda hubung, seperti
/// "-beta", tidak dihitung.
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
        assert!(is_newer("0.4.0", "0.3.0"));
        assert!(is_newer("0.10.0", "0.9.9"));
        assert!(is_newer("1.0.0", "0.99.0"));
        assert!(!is_newer("0.3.0", "0.3.0"));
        assert!(!is_newer("0.2.9", "0.3.0"));
        assert!(!is_newer("lima", "0.3.0"));
        assert!(!is_newer("0.4", "0.3.0"));
        assert!(numbers(RUNNING).is_some());
    }

    #[test]
    fn release_tags_become_versions() {
        assert_eq!(version_of(&json!({"tag_name": "v0.4.0"})).as_deref(), Some("0.4.0"));
        assert_eq!(version_of(&json!({"tag_name": "0.5.1"})).as_deref(), Some("0.5.1"));
        assert_eq!(version_of(&json!({"tag_name": "terbaru"})), None);
        assert_eq!(version_of(&json!({"message": "Not Found"})), None);
    }
}
