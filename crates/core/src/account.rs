//! Sesi akun Google untuk YouTube Music.
//!
//! Sesinya adalah kuki yang dipasang Google untuk youtube.com setelah
//! pengguna masuk di halaman Google sendiri. Program ini tidak pernah melihat
//! kata sandi. Permintaan atas nama akun membawa kuki itu dan tanda tangan
//! SAPISIDHASH, yaitu SHA-1 dari waktu, nilai kuki SAPISID, dan asal
//! permintaan. Dengan cara itu juga situs YouTube Music memperkenalkan akun
//! penggunanya ke API-nya sendiri.

use std::fmt;
use std::time::{SystemTime, UNIX_EPOCH};

/// Asal permintaan yang ditandatangani.
pub const ORIGIN: &str = "https://music.youtube.com";

/// Skema tanda tangan dan kuki yang nilainya ditandatangani. Skema pertama
/// wajib ada. Dua lainnya dikirim juga kalau kukinya ada, seperti situs
/// YouTube Music sendiri.
const SCHEMES: [(&str, &str); 3] =
    [("SAPISIDHASH", "SAPISID"), ("SAPISID1PHASH", "__Secure-1PAPISID"), ("SAPISID3PHASH", "__Secure-3PAPISID")];

/// Kuki-kuki sesi akun Google untuk music.youtube.com.
///
/// Isinya rahasia: siapa pun yang memegangnya bisa memakai YouTube atas nama
/// akun itu. Karena itu `Debug` hanya menulis jumlah kukinya.
#[derive(Clone, PartialEq, Eq)]
pub struct Session {
    cookies: Vec<(String, String)>,
}

impl Session {
    /// Sesi dari kuki-kuki yang berlaku untuk music.youtube.com. Kuki yang
    /// nama atau nilainya tidak bisa dikirim dalam header dibuang. `None`
    /// kalau kuki SAPISID tidak ada, artinya pengguna belum masuk.
    ///
    /// Kalau SAPISID tidak ada tetapi `__Secure-3PAPISID` ada, nilainya
    /// dipakai sebagai SAPISID. Keduanya bernilai sama.
    pub fn new(cookies: Vec<(String, String)>) -> Option<Session> {
        let mut cookies: Vec<(String, String)> =
            cookies.into_iter().filter(|(name, value)| is_token(name) && is_cookie_value(value)).collect();
        if find(&cookies, "SAPISID").is_none() {
            let copy = find(&cookies, "__Secure-3PAPISID")?.to_owned();
            cookies.push(("SAPISID".to_owned(), copy));
        }
        Some(Session { cookies })
    }

    /// Kuki-kukinya, untuk disimpan.
    pub fn cookies(&self) -> &[(String, String)] {
        &self.cookies
    }

    /// Isi header `Cookie`.
    pub fn cookie_header(&self) -> String {
        let pairs: Vec<String> = self.cookies.iter().map(|(name, value)| format!("{name}={value}")).collect();
        pairs.join("; ")
    }

    /// Isi header `Authorization` untuk permintaan yang dikirim sekarang.
    pub fn authorization(&self) -> String {
        let seconds = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
        self.authorization_at(seconds)
    }

    /// Isi header `Authorization` pada detik `seconds` sejak 1970.
    pub fn authorization_at(&self, seconds: u64) -> String {
        let signed: Vec<String> = SCHEMES
            .iter()
            .filter_map(|(scheme, cookie)| {
                let key = find(&self.cookies, cookie)?;
                Some(format!("{scheme} {seconds}_{}", sign(seconds, key)))
            })
            .collect();
        signed.join(" ")
    }
}

impl fmt::Debug for Session {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Session({} kuki)", self.cookies.len())
    }
}

/// Nilai kuki `name`, kalau ada dan tidak kosong.
fn find<'a>(cookies: &'a [(String, String)], name: &str) -> Option<&'a str> {
    cookies.iter().find(|(found, value)| found == name && !value.is_empty()).map(|(_, value)| value.as_str())
}

/// SHA-1 dari `"{waktu} {kunci} {asal}"`, dalam heksadesimal huruf kecil.
fn sign(seconds: u64, key: &str) -> String {
    use std::fmt::Write;
    let message = format!("{seconds} {key} {ORIGIN}");
    let digest = ring::digest::digest(&ring::digest::SHA1_FOR_LEGACY_USE_ONLY, message.as_bytes());
    let mut hex = String::with_capacity(40);
    for byte in digest.as_ref() {
        let _ = write!(hex, "{byte:02x}");
    }
    hex
}

/// Nama kuki: huruf ASCII yang terlihat, tanpa pemisah.
fn is_token(name: &str) -> bool {
    !name.is_empty() && name.bytes().all(|byte| byte.is_ascii_graphic() && !b"()<>@,;:\\\"/[]?={}".contains(&byte))
}

/// Nilai kuki yang boleh dikirim apa adanya: huruf ASCII yang terlihat,
/// tanpa titik koma, koma, dan garis miring terbalik.
fn is_cookie_value(value: &str) -> bool {
    value.bytes().all(|byte| byte.is_ascii_graphic() && !b";,\\".contains(&byte))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pairs(list: &[(&str, &str)]) -> Vec<(String, String)> {
        list.iter().map(|(name, value)| ((*name).to_owned(), (*value).to_owned())).collect()
    }

    #[test]
    fn needs_the_signing_cookie() {
        assert!(Session::new(pairs(&[("PREF", "hl=id"), ("YSC", "abc")])).is_none(), "belum masuk");
        assert!(Session::new(pairs(&[("SAPISID", "")])).is_none(), "nilai kosong tidak dihitung");
        let copied = Session::new(pairs(&[("__Secure-3PAPISID", "kunci/abc")])).unwrap();
        assert!(copied.cookie_header().contains("SAPISID=kunci/abc"), "nilai 3PAPISID dipakai sebagai SAPISID");
    }

    #[test]
    fn cookie_header_skips_unsendable_cookies() {
        let session = Session::new(pairs(&[
            ("SAPISID", "kunci/abc"),
            ("PREF", "f6=40000000&hl=id"),
            ("rusak", "ada spasi"),
            ("juga rusak", "x"),
            ("pemisah", "a;b"),
        ]))
        .unwrap();
        assert_eq!(session.cookie_header(), "SAPISID=kunci/abc; PREF=f6=40000000&hl=id");
        assert_eq!(format!("{session:?}"), "Session(2 kuki)", "isi kuki tidak ditulis");
    }

    /// Angka pembanding dihitung terpisah dengan modul crypto Node.js:
    /// `sha1("1700000000 kunci/abc https://music.youtube.com")`.
    #[test]
    fn signs_like_the_web_client() {
        let session = Session::new(pairs(&[("SAPISID", "kunci/abc"), ("__Secure-3PAPISID", "kunci/abc")])).unwrap();
        let expected = "41cc2dc21415fd509e6259476104d0c070b7000b";
        assert_eq!(
            session.authorization_at(1_700_000_000),
            format!("SAPISIDHASH 1700000000_{expected} SAPISID3PHASH 1700000000_{expected}")
        );
    }
}
