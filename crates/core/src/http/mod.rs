//! Klien HTTP bersama untuk seluruh mesin.

mod connect;

use std::io::Read;
use std::sync::Arc;
use std::time::Duration;

use ureq::config::IpFamily;
use ureq::unversioned::resolver::DefaultResolver;
use ureq::unversioned::transport::{ConnectProxyConnector, Connector};
use ureq::{Agent, Body};

use crate::error::{Error, Result};

/// User-Agent peramban desktop, dipakai untuk music.youtube.com.
pub const UA_WEB: &str =
    "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";

/// Sambungan yang menganggur disimpan selama ini untuk dipakai lagi. Bawaan
/// ureq 15 detik, jadi hampir tiap lagu yang diklik harus menyambung ulang.
const KEEP_IDLE: Duration = Duration::from_secs(90);
/// Banyaknya sambungan menganggur yang disimpan, dan penampung tiap sambungan.
/// Bawaan ureq setengah megabita per sambungan. Penampung masuknya harus muat
/// seluruh kepala jawaban.
const MAX_IDLE: usize = 6;
const IN_BUFFER: usize = 64 * 1024;
const OUT_BUFFER: usize = 16 * 1024;

/// Membuat klien HTTP. Klien ini murah untuk disalin dan aman dipakai dari
/// beberapa utas sekaligus; koneksi yang sudah terbuka dipakai ulang.
///
/// Status 4xx dan 5xx tidak dijadikan galat di sini. Pemanggil yang memeriksa
/// status, karena artinya berbeda untuk tiap permintaan (403 pada alamat audio
/// berarti alamatnya kedaluwarsa, misalnya).
pub fn new_agent() -> Agent {
    // rustls menandai penyedia ring usang sejak 0.23.48 karena tidak punya
    // pertukaran kunci pasca-kuantum. Penyedia ini masih berfungsi, dan
    // penggantinya (aws-lc-rs) butuh NASM untuk dibangun di Windows. Ditinjau
    // lagi saat menyiapkan rilis publik.
    #[allow(deprecated)]
    let crypto = Arc::new(rustls::crypto::ring::default_provider());

    let config = Agent::config_builder()
        .ip_family(ip_family())
        .https_only(true)
        .http_status_as_error(false)
        .timeout_connect(Some(Duration::from_secs(10)))
        .timeout_recv_response(Some(Duration::from_secs(20)))
        .timeout_recv_body(Some(Duration::from_secs(60)))
        .max_idle_age(KEEP_IDLE)
        .max_idle_connections(MAX_IDLE)
        .input_buffer_size(IN_BUFFER)
        .output_buffer_size(OUT_BUFFER)
        .build();
    let connector =
        ().chain(ConnectProxyConnector::default()).chain(connect::Dialer::default()).chain(connect::Tls::new(crypto));
    Agent::with_parts(config, connector, DefaultResolver::default())
}

/// Isi jawaban, paling besar `max` byte. `who` nama servernya, untuk pesan
/// galat.
pub fn read_body(response: &mut ureq::http::Response<Body>, max: u64, who: &str) -> Result<Vec<u8>> {
    let mut bytes = Vec::new();
    response
        .body_mut()
        .as_reader()
        .take(max + 1)
        .read_to_end(&mut bytes)
        .map_err(|err| Error::Network(err.to_string()))?;
    if bytes.len() as u64 > max {
        return Err(Error::Parse(format!("jawaban {who} terlalu besar")));
    }
    Ok(bytes)
}

/// Detik sejak 1970 dari tanggal di header HTTP, misalnya
/// `Wed, 23 Dec 2026 00:51:03 GMT`. Bentuk dengan tanda hubung, yang dipakai
/// Google untuk masa berlaku kuki, juga dikenali.
pub fn parse_date(text: &str) -> Option<i64> {
    const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    let mut parts = text.split([' ', ',', '-', ':']).filter(|part| !part.is_empty()).skip(1);
    let day: i64 = parts.next()?.parse().ok()?;
    let name = parts.next()?;
    let month = MONTHS.iter().position(|month| month.eq_ignore_ascii_case(name))? as i64 + 1;
    let mut number = || parts.next()?.parse::<i64>().ok();
    let (year, hour, minute, second) = (number()?, number()?, number()?, number()?);
    let fits = (1..=31).contains(&day)
        && (1970..=9999).contains(&year)
        && (0..24).contains(&hour)
        && (0..60).contains(&minute)
        && (0..=60).contains(&second);
    fits.then(|| days_from_civil(year, month, day) * 86_400 + hour * 3600 + minute * 60 + second)
}

/// Jumlah hari sejak 1 Januari 1970, dengan algoritma `days_from_civil`
/// Howard Hinnant.
fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let year = year - i64::from(month <= 2);
    let era = year.div_euclid(400);
    let year_of_era = year - era * 400;
    let shifted_month = (month + 9) % 12;
    let day_of_year = (153 * shifted_month + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146_097 + day_of_era - 719_468
}

/// Di Android hanya IPv4. Alamat audio dari YouTube terikat ke alamat IP
/// peminta, dan berkasnya diunduh pemutar Android lewat jalur jaringan Java.
/// Kalau mesin ini meminta lewat IPv6 dan pemutar mengunduh lewat IPv4 (atau
/// sebaliknya), server menolak unduhannya. Pemutar Android juga dibatasi ke
/// IPv4, jadi keduanya selalu memakai alamat yang sama.
fn ip_family() -> IpFamily {
    if cfg!(target_os = "android") { IpFamily::Ipv4Only } else { IpFamily::Any }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Angka pembanding dari `Date.parse` di Node.js.
    #[test]
    fn header_dates() {
        assert_eq!(parse_date("Wed, 23 Dec 2026 00:51:03 GMT"), Some(1_797_987_063));
        assert_eq!(parse_date("Thu, 01 Jan 1970 00:00:00 GMT"), Some(0));
        assert_eq!(parse_date("Tue, 29-Feb-2028 23:59:59 GMT"), Some(1_835_481_599));
        assert_eq!(parse_date("Mon, 01-Jan-1990 00:00:00 GMT"), Some(631_152_000));
        for text in ["", "besok", "Wed, 23 Des 2026 00:51:03 GMT", "Wed, 23 Dec 2026", "Wed, 40 Dec 2026 00:51:03 GMT"]
        {
            assert_eq!(parse_date(text), None, "{text}");
        }
    }
}
