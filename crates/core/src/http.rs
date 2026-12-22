//! Klien HTTP bersama untuk seluruh mesin.

use std::io::Read;
use std::sync::Arc;
use std::time::Duration;

use ureq::config::IpFamily;
use ureq::tls::{RootCerts, TlsConfig, TlsProvider};
use ureq::{Agent, Body};

use crate::error::{Error, Result};

/// User-Agent peramban desktop, dipakai untuk music.youtube.com.
pub const UA_WEB: &str =
    "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";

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
    let tls = TlsConfig::builder()
        .provider(TlsProvider::Rustls)
        .root_certs(root_certs())
        .unversioned_rustls_crypto_provider(crypto)
        .build();

    Agent::config_builder()
        .tls_config(tls)
        .ip_family(ip_family())
        .https_only(true)
        .http_status_as_error(false)
        .timeout_connect(Some(Duration::from_secs(10)))
        .timeout_recv_response(Some(Duration::from_secs(20)))
        .timeout_recv_body(Some(Duration::from_secs(60)))
        .build()
        .new_agent()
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

/// Pemeriksa sertifikat: milik sistem operasi, kecuali di Android.
fn root_certs() -> RootCerts {
    if cfg!(target_os = "android") { RootCerts::WebPki } else { RootCerts::PlatformVerifier }
}

/// Di Android hanya IPv4. Alamat audio dari YouTube terikat ke alamat IP
/// peminta, dan berkasnya diunduh pemutar Android lewat jalur jaringan Java.
/// Kalau mesin ini meminta lewat IPv6 dan pemutar mengunduh lewat IPv4 (atau
/// sebaliknya), server menolak unduhannya. Pemutar Android juga dibatasi ke
/// IPv4, jadi keduanya selalu memakai alamat yang sama.
fn ip_family() -> IpFamily {
    if cfg!(target_os = "android") { IpFamily::Ipv4Only } else { IpFamily::Any }
}
