//! Sesi akun Google untuk YouTube Music.
//!
//! Sesinya adalah kuki yang dipasang Google untuk youtube.com setelah
//! pengguna masuk di halaman Google sendiri. Program ini tidak pernah melihat
//! kata sandi. Permintaan atas nama akun membawa kuki itu dan tanda tangan
//! SAPISIDHASH, yaitu SHA-1 dari waktu, nilai kuki SAPISID, dan asal
//! permintaan. Dengan cara itu juga situs YouTube Music memperkenalkan akun
//! penggunanya ke API-nya sendiri.

use std::fmt;

use crate::http;

/// Asal permintaan yang ditandatangani.
pub const ORIGIN: &str = "https://music.youtube.com";

/// Skema tanda tangan dan kuki yang nilainya ditandatangani. Skema pertama
/// wajib ada. Dua lainnya dikirim juga kalau kukinya ada, seperti situs
/// YouTube Music sendiri.
const SCHEMES: [(&str, &str); 3] =
    [("SAPISIDHASH", "SAPISID"), ("SAPISID1PHASH", "__Secure-1PAPISID"), ("SAPISID3PHASH", "__Secure-3PAPISID")];

/// Kuki yang dipasang youtube.com sendiri di langkah terakhir masuk. Sebelum
/// kuki ini ada, YouTube Music belum mengenali sesinya.
const CONFIRMED: &str = "LOGIN_INFO";

/// Kuki paling banyak dalam satu sesi, dan panjang satu header `Set-Cookie`
/// paling besar yang diterima.
const MAX_COOKIES: usize = 100;
const MAX_SET_COOKIE: usize = 8 * 1024;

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

    /// Benar kalau alur masuknya sudah selesai sampai youtube.com. Sesi yang
    /// diambil sebelum itu tidak dikenali YouTube Music.
    pub fn is_complete(&self) -> bool {
        find(&self.cookies, CONFIRMED).is_some()
    }

    /// Sesi ini dengan nilai kuki terbaru dari header-header `Set-Cookie`
    /// jawaban YouTube pada detik `now` sejak 1970. `None` kalau tidak ada
    /// yang berubah.
    ///
    /// YouTube memperbarui sebagian kuki sesinya dari waktu ke waktu, dan
    /// peramban mengirim nilai yang terbaru. Kuki yang dihapus server
    /// dibiarkan, supaya sesi yang sempat tidak dikenali masih bisa diperiksa
    /// lagi.
    pub fn refreshed<'a>(&self, headers: impl IntoIterator<Item = &'a str>, now: i64) -> Option<Session> {
        let mut cookies = self.cookies.clone();
        for header in headers {
            let Some((name, value)) = fresh_cookie(header, now) else { continue };
            match cookies.iter().position(|(known, _)| known == name) {
                Some(at) => value.clone_into(&mut cookies[at].1),
                None if cookies.len() < MAX_COOKIES => cookies.push((name.to_owned(), value.to_owned())),
                None => {}
            }
        }
        (cookies != self.cookies).then_some(Session { cookies })
    }

    /// Isi header `Cookie`.
    pub fn cookie_header(&self) -> String {
        let pairs: Vec<String> = self.cookies.iter().map(|(name, value)| format!("{name}={value}")).collect();
        pairs.join("; ")
    }

    /// Isi header `Authorization` untuk permintaan yang dikirim pada detik
    /// `seconds` sejak 1970.
    pub fn authorization_at(&self, seconds: i64) -> String {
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

/// Nama dan nilai kuki dari satu header `Set-Cookie`. `None` kalau kukinya
/// tidak berlaku untuk music.youtube.com, sudah lewat masanya, atau dihapus.
fn fresh_cookie(header: &str, now: i64) -> Option<(&str, &str)> {
    if header.len() > MAX_SET_COOKIE {
        return None;
    }
    let mut parts = header.split(';');
    let (name, value) = parts.next()?.split_once('=')?;
    let (name, value) = (name.trim(), value.trim());
    if !is_token(name) || value.is_empty() || !is_cookie_value(value) {
        return None;
    }
    let applies = parts.all(|part| {
        let (key, value) = part.split_once('=').unwrap_or((part, ""));
        let value = value.trim();
        match key.trim().to_ascii_lowercase().as_str() {
            "domain" => {
                let domain = value.trim_start_matches('.').to_ascii_lowercase();
                domain == "youtube.com" || domain == "music.youtube.com"
            }
            "path" => value == "/",
            "max-age" => value.parse::<i64>().map_or(true, |age| age > 0),
            "expires" => http::parse_date(value).is_none_or(|until| until > now),
            _ => true,
        }
    });
    applies.then_some((name, value))
}

/// SHA-1 dari `"{waktu} {kunci} {asal}"`, dalam heksadesimal huruf kecil.
fn sign(seconds: i64, key: &str) -> String {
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

    #[test]
    fn a_sign_in_ends_at_youtube() {
        let halfway = Session::new(pairs(&[("SAPISID", "kunci/abc"), ("SID", "g.a")])).unwrap();
        assert!(!halfway.is_complete(), "kuki Google sudah ada, youtube.com belum menerima masuknya");
        let done = Session::new(pairs(&[("SAPISID", "kunci/abc"), ("LOGIN_INFO", "AFm")])).unwrap();
        assert!(done.is_complete());
        let emptied = Session::new(pairs(&[("SAPISID", "kunci/abc"), ("LOGIN_INFO", "")])).unwrap();
        assert!(!emptied.is_complete());
    }

    #[test]
    fn takes_over_cookies_youtube_renews() {
        const NOW: i64 = 1_797_987_063;
        let session =
            Session::new(pairs(&[("SAPISID", "kunci/abc"), ("SIDCC", "lama"), ("LOGIN_INFO", "AFm")])).unwrap();
        let renewed = session
            .refreshed(
                [
                    "SIDCC=baru; expires=Thu, 23-Dec-2027 00:51:03 GMT; path=/; domain=.youtube.com; priority=high",
                    "__Secure-1PSIDCC=satu; Max-Age=31536000; Path=/; Domain=.youtube.com; Secure; HttpOnly",
                    "LOGIN_INFO=EXPIRED; Domain=.youtube.com; Expires=Mon, 01-Jan-1990 00:00:00 GMT; Path=/",
                    "SAPISID=; Domain=.youtube.com; Max-Age=0; Path=/",
                    "NID=lain; Domain=.google.com; Path=/",
                    "sempit=1; Path=/api",
                    "bukan kuki",
                ],
                NOW,
            )
            .unwrap();
        assert_eq!(renewed.cookie_header(), "SAPISID=kunci/abc; SIDCC=baru; LOGIN_INFO=AFm; __Secure-1PSIDCC=satu");
        assert_eq!(renewed.refreshed(["SIDCC=baru; Path=/"], NOW), None, "tidak ada yang berubah");
        assert_eq!(renewed.refreshed([], NOW), None);

        let many: Vec<String> = (0..500).map(|index| format!("k{index}=1; Path=/")).collect();
        let full = renewed.refreshed(many.iter().map(String::as_str), NOW).unwrap();
        assert_eq!(full.cookies().len(), MAX_COOKIES);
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
