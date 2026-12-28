//! Enkripsi rahasia dengan DPAPI Windows: sesi akun Google dan kunci lagu
//! offline.
//!
//! Data dienkripsi dengan kunci akun Windows pengguna, jadi hanya bisa dibuka
//! lagi oleh akun Windows yang sama di komputer yang sama. Berkas yang
//! disalin ke komputer lain, atau dibuka oleh pengguna Windows lain, tidak
//! terbaca.

/// Tambahan kunci khusus aplikasi ini, supaya data yang dienkripsi program
/// lain lewat DPAPI tidak tertukar dengan data ini.
#[cfg_attr(not(windows), allow(dead_code))]
const ENTROPY: &[u8] = b"BFTX Musik: sesi akun Google";

/// Mengenkripsi `plain`.
#[cfg(windows)]
pub fn protect(plain: &[u8]) -> Result<Vec<u8>, String> {
    use windows::Win32::Security::Cryptography::{CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData};
    use windows::core::w;

    let input = blob(plain);
    let entropy = blob(ENTROPY);
    let mut output = CRYPT_INTEGER_BLOB::default();
    // SAFETY: semua penunjuk menunjuk ke data yang hidup selama panggilan ini,
    // dan hasilnya dibebaskan oleh `take`.
    unsafe {
        CryptProtectData(&input, w!("BFTX Musik"), Some(&entropy), None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut output)
    }
    .map_err(|err| format!("enkripsi gagal: {}", err.message()))?;
    Ok(take(output, false))
}

/// Membuka data hasil [`protect`].
#[cfg(windows)]
pub fn unprotect(sealed: &[u8]) -> Result<Vec<u8>, String> {
    use windows::Win32::Security::Cryptography::{CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptUnprotectData};

    let input = blob(sealed);
    let entropy = blob(ENTROPY);
    let mut output = CRYPT_INTEGER_BLOB::default();
    // SAFETY: sama seperti di `protect`.
    unsafe { CryptUnprotectData(&input, None, Some(&entropy), None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut output) }
        .map_err(|err| format!("data tidak bisa dibuka: {}", err.message()))?;
    Ok(take(output, true))
}

#[cfg(not(windows))]
pub fn protect(_plain: &[u8]) -> Result<Vec<u8>, String> {
    Err("penyimpanan terenkripsi hanya ada di Windows".to_owned())
}

#[cfg(not(windows))]
pub fn unprotect(_sealed: &[u8]) -> Result<Vec<u8>, String> {
    Err("penyimpanan terenkripsi hanya ada di Windows".to_owned())
}

/// Wadah DPAPI yang menunjuk ke `bytes`. DPAPI hanya membaca isinya.
#[cfg(windows)]
fn blob(bytes: &[u8]) -> windows::Win32::Security::Cryptography::CRYPT_INTEGER_BLOB {
    windows::Win32::Security::Cryptography::CRYPT_INTEGER_BLOB {
        cbData: u32::try_from(bytes.len()).unwrap_or(u32::MAX),
        pbData: bytes.as_ptr().cast_mut(),
    }
}

/// Menyalin hasil DPAPI lalu membebaskan memorinya. Hasil yang berupa data
/// terbuka (`wipe`) dihapus dulu isinya sebelum dibebaskan.
#[cfg(windows)]
fn take(blob: windows::Win32::Security::Cryptography::CRYPT_INTEGER_BLOB, wipe: bool) -> Vec<u8> {
    use windows::Win32::Foundation::{HLOCAL, LocalFree};

    if blob.pbData.is_null() {
        return Vec::new();
    }
    let length = blob.cbData as usize;
    // SAFETY: DPAPI mengisi `pbData` dengan `cbData` byte dari LocalAlloc.
    unsafe {
        let bytes = std::slice::from_raw_parts(blob.pbData, length).to_vec();
        if wipe {
            std::ptr::write_bytes(blob.pbData, 0, length);
        }
        LocalFree(Some(HLOCAL(blob.pbData.cast())));
        bytes
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    #[test]
    fn round_trip_hides_the_plain_text() {
        let plain = b"SAPISID=rahasia-rekaan";
        let sealed = protect(plain).unwrap();
        assert!(!sealed.windows(plain.len()).any(|window| window == plain), "isinya tidak tersimpan apa adanya");
        assert_eq!(unprotect(&sealed).unwrap(), plain);

        let mut broken = sealed.clone();
        let last = broken.len() - 1;
        broken[last] ^= 0xff;
        assert!(unprotect(&broken).is_err(), "data yang berubah ditolak");
    }
}
