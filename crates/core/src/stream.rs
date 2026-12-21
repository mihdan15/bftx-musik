//! Mengambil berkas audio dari server sedikit demi sedikit, sambil bisa
//! dibaca dan dilompati seperti berkas biasa.
//!
//! Server audio YouTube mencekik unduhan yang tidak membawa header `Range`:
//! setelah sekitar 480 KB pertama, lajunya turun ke kira-kira 0,5 KB per detik.
//! Dengan `Range`, laju penuh (3 MB dalam satu detik). Diukur 21 Desember 2026.
//! Karena itu setiap permintaan di sini memakai `Range`.
//!
//! Berkas disimpan di memori. Satu utas mengunduh potongan demi potongan mulai
//! dari posisi yang sedang dibaca, dan berhenti menunggu kalau sudah cukup jauh
//! di depan.

use std::io::{self, Read, Seek, SeekFrom};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::thread;
use std::time::{Duration, Instant};

use symphonia::core::io::MediaSource;
use ureq::Agent;

use crate::error::{Error, Result};

/// Potongan pertama dibuat kecil supaya suara cepat keluar.
const FIRST_CHUNK: u64 = 128 * 1024;
/// Ukuran potongan berikutnya.
const CHUNK: u64 = 512 * 1024;
/// Seberapa jauh di depan posisi baca data boleh diunduh. Lagu biasa (3 sampai
/// 5 MB) terunduh seluruhnya; rekaman panjang diunduh bertahap.
const READ_AHEAD: u64 = 8 * 1024 * 1024;
/// Batas menunggu data sebelum pembacaan dianggap gagal.
const READ_TIMEOUT: Duration = Duration::from_secs(30);
/// Berapa kali satu potongan dicoba sebelum menyerah.
const ATTEMPTS: u32 = 3;

/// Rentang byte yang sudah terunduh: terurut, tidak tumpang tindih, dan tidak
/// bersentuhan. Tiap rentang berbentuk `[awal, akhir)`.
#[derive(Debug, Default, PartialEq, Eq)]
struct Ranges(Vec<(u64, u64)>);

impl Ranges {
    /// Menambah rentang dan menggabungkannya dengan rentang yang tumpang
    /// tindih atau bersentuhan.
    fn insert(&mut self, start: u64, end: u64) {
        if start >= end {
            return;
        }
        let (mut start, mut end) = (start, end);
        let mut merged = Vec::with_capacity(self.0.len() + 1);
        let mut placed = false;
        for &(from, to) in &self.0 {
            if to < start {
                merged.push((from, to));
            } else if from > end {
                if !placed {
                    merged.push((start, end));
                    placed = true;
                }
                merged.push((from, to));
            } else {
                start = start.min(from);
                end = end.max(to);
            }
        }
        if !placed {
            merged.push((start, end));
        }
        self.0 = merged;
    }

    /// Akhir rentang yang memuat `position`, kalau byte itu sudah terunduh.
    fn end_of(&self, position: u64) -> Option<u64> {
        self.0.iter().find(|&&(from, to)| from <= position && position < to).map(|&(_, to)| to)
    }

    /// Celah pertama pada atau setelah `position` dalam berkas sepanjang
    /// `length`, berbentuk `[awal, akhir)`.
    fn gap_from(&self, position: u64, length: u64) -> Option<(u64, u64)> {
        let mut start = position;
        for &(from, to) in &self.0 {
            if to <= start {
                continue;
            }
            if from > start {
                break;
            }
            start = to;
        }
        if start >= length {
            return None;
        }
        let end = self.0.iter().map(|&(from, _)| from).find(|&from| from > start).unwrap_or(length);
        Some((start, end.min(length)))
    }

    fn total(&self) -> u64 {
        self.0.iter().map(|&(from, to)| to - from).sum()
    }
}

struct State {
    data: Vec<u8>,
    have: Ranges,
    /// Posisi yang sedang atau terakhir dibaca. Pengunduh bekerja dari sini.
    demand: u64,
    /// Pesan galat pengunduh. Sekali terisi, pengunduh sudah berhenti.
    error: Option<String>,
    /// Pembaca sudah dilepas; pengunduh harus berhenti.
    closed: bool,
}

struct Shared {
    length: u64,
    state: Mutex<State>,
    /// Dibunyikan saat data baru masuk, posisi baca berubah, atau pembaca
    /// dilepas.
    wake: Condvar,
}

impl Shared {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

/// Berkas audio di server yang bisa dibaca dan dilompati seperti berkas biasa.
pub struct RangeReader {
    shared: Arc<Shared>,
    position: u64,
}

impl RangeReader {
    /// Membuka aliran dari `url`.
    ///
    /// Potongan pertama diambil saat itu juga. Alamat yang salah atau sudah
    /// kedaluwarsa ketahuan di sini, bukan di tengah pemutaran.
    pub fn open(agent: Agent, url: &str, user_agent: &str) -> Result<RangeReader> {
        let fetcher = Fetcher { agent, url: url.to_owned(), user_agent: user_agent.to_owned() };

        let (first, total) = fetcher.fetch(0, FIRST_CHUNK)?;
        let length = total
            .ok_or_else(|| Error::Parse("server tidak menyebut ukuran berkas audio".to_owned()))?;
        let size = usize::try_from(length)
            .map_err(|_| Error::Decode("berkas audio terlalu besar".to_owned()))?;
        if size == 0 || first.is_empty() {
            return Err(Error::Decode("berkas audio kosong".to_owned()));
        }

        let mut data = vec![0u8; size];
        let got = first.len().min(size);
        data[..got].copy_from_slice(&first[..got]);
        let mut have = Ranges::default();
        have.insert(0, got as u64);

        let shared = Arc::new(Shared {
            length,
            state: Mutex::new(State { data, have, demand: 0, error: None, closed: false }),
            wake: Condvar::new(),
        });

        let worker = Arc::clone(&shared);
        thread::Builder::new()
            .name("bftx-musik-unduh".to_owned())
            .spawn(move || download_loop(&worker, &fetcher))?;

        Ok(RangeReader { shared, position: 0 })
    }

    /// Ukuran berkas seluruhnya dalam byte.
    pub fn total_bytes(&self) -> u64 {
        self.shared.length
    }

    /// Pegangan untuk melihat kemajuan unduhan dari utas lain.
    pub fn progress(&self) -> Progress {
        Progress(Arc::clone(&self.shared))
    }
}

impl Read for RangeReader {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        let shared = &self.shared;
        if buffer.is_empty() || self.position >= shared.length {
            return Ok(0);
        }

        let deadline = Instant::now() + READ_TIMEOUT;
        let mut state = shared.lock();
        state.demand = self.position;
        loop {
            if let Some(end) = state.have.end_of(self.position) {
                let count = (end - self.position).min(buffer.len() as u64) as usize;
                let from = self.position as usize;
                buffer[..count].copy_from_slice(&state.data[from..from + count]);
                self.position += count as u64;
                state.demand = self.position;
                drop(state);
                // Pengunduh mungkin sedang menunggu pembaca maju.
                shared.wake.notify_all();
                return Ok(count);
            }
            if let Some(message) = &state.error {
                return Err(io::Error::other(message.clone()));
            }
            let now = Instant::now();
            if now >= deadline {
                return Err(io::Error::new(io::ErrorKind::TimedOut, "data audio tidak kunjung datang"));
            }
            // Bangunkan pengunduh supaya pindah ke posisi ini, lalu tunggu.
            shared.wake.notify_all();
            let (guard, _) = shared
                .wake
                .wait_timeout(state, deadline - now)
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            state = guard;
        }
    }
}

impl Seek for RangeReader {
    /// Melompat hanya mengubah posisi baca. Tidak ada yang diunduh sampai
    /// posisi baru benar-benar dibaca, jadi lompatan sekadar untuk mengukur
    /// panjang berkas tidak memakan data.
    fn seek(&mut self, target: SeekFrom) -> io::Result<u64> {
        let (base, offset) = match target {
            SeekFrom::Start(position) => {
                self.position = position;
                return Ok(position);
            }
            SeekFrom::End(offset) => (self.shared.length, offset),
            SeekFrom::Current(offset) => (self.position, offset),
        };
        match base.checked_add_signed(offset) {
            Some(position) => {
                self.position = position;
                Ok(position)
            }
            None => Err(io::Error::new(io::ErrorKind::InvalidInput, "lompatan ke luar berkas")),
        }
    }
}

impl MediaSource for RangeReader {
    fn is_seekable(&self) -> bool {
        true
    }

    fn byte_len(&self) -> Option<u64> {
        Some(self.shared.length)
    }
}

impl Drop for RangeReader {
    fn drop(&mut self) {
        self.shared.lock().closed = true;
        self.shared.wake.notify_all();
    }
}

/// Kemajuan unduhan sebuah [`RangeReader`].
#[derive(Clone)]
pub struct Progress(Arc<Shared>);

impl Progress {
    pub fn total_bytes(&self) -> u64 {
        self.0.length
    }

    pub fn downloaded_bytes(&self) -> u64 {
        self.0.lock().have.total()
    }

    /// Pesan galat pengunduh, kalau unduhan berhenti sebelum selesai.
    pub fn error(&self) -> Option<String> {
        self.0.lock().error.clone()
    }
}

struct Fetcher {
    agent: Agent,
    url: String,
    user_agent: String,
}

impl Fetcher {
    /// Mengambil byte `[start, end)`. Mengembalikan isinya dan ukuran berkas
    /// seluruhnya menurut server.
    fn fetch(&self, start: u64, end: u64) -> Result<(Vec<u8>, Option<u64>)> {
        let range = format!("bytes={}-{}", start, end - 1);
        let mut response = self
            .agent
            .get(self.url.as_str())
            .header("Range", range.as_str())
            .header("User-Agent", self.user_agent.as_str())
            .header("Accept-Encoding", "identity")
            .call()?;

        let code = response.status().as_u16();
        if code != 206 {
            return Err(Error::Status { code, what: "berkas audio" });
        }
        let total = response
            .headers()
            .get("content-range")
            .and_then(|value| value.to_str().ok())
            .and_then(total_from_content_range);

        let wanted = end - start;
        let mut bytes = Vec::with_capacity(wanted as usize);
        response.body_mut().as_reader().take(wanted).read_to_end(&mut bytes)?;
        Ok((bytes, total))
    }
}

/// Ukuran berkas dari header seperti `bytes 0-1023/3184040`.
fn total_from_content_range(value: &str) -> Option<u64> {
    let (_, total) = value.rsplit_once('/')?;
    total.trim().parse().ok()
}

fn download_loop(shared: &Shared, fetcher: &Fetcher) {
    while let Some((start, end)) = next_job(shared) {
        let outcome = fetch_with_retry(shared, fetcher, start, end);
        let mut state = shared.lock();
        let failed = match outcome {
            Ok(bytes) => {
                let room = (shared.length - start) as usize;
                let count = bytes.len().min(room);
                let from = start as usize;
                state.data[from..from + count].copy_from_slice(&bytes[..count]);
                state.have.insert(start, start + count as u64);
                false
            }
            Err(err) => {
                state.error = Some(err.to_string());
                true
            }
        };
        drop(state);
        shared.wake.notify_all();
        if failed {
            return;
        }
    }
}

/// Menentukan potongan berikutnya, atau menunggu sampai ada yang perlu
/// diunduh. `None` berarti pembaca sudah dilepas.
fn next_job(shared: &Shared) -> Option<(u64, u64)> {
    let mut state = shared.lock();
    loop {
        if state.closed {
            return None;
        }
        if let Some((gap_start, gap_end)) = state.have.gap_from(state.demand, shared.length) {
            if gap_start < state.demand.saturating_add(READ_AHEAD) {
                let size = if gap_start == 0 { FIRST_CHUNK } else { CHUNK };
                return Some((gap_start, gap_end.min(gap_start + size)));
            }
        }
        // Semua data di depan posisi baca sudah ada, atau sudah cukup jauh di
        // depan. Tunggu pembaca maju, melompat, atau dilepas.
        state = shared.wake.wait(state).unwrap_or_else(|poisoned| poisoned.into_inner());
    }
}

fn fetch_with_retry(shared: &Shared, fetcher: &Fetcher, start: u64, end: u64) -> Result<Vec<u8>> {
    let mut attempt = 1;
    loop {
        match fetcher.fetch(start, end) {
            Ok((bytes, _)) if !bytes.is_empty() => return Ok(bytes),
            Ok(_) => return Err(Error::Parse("server mengirim potongan kosong".to_owned())),
            // Mengulang tidak menolong untuk 4xx: alamat kedaluwarsa atau ditolak.
            Err(err @ Error::Status { code: 400..=499, .. }) => return Err(err),
            Err(err) if attempt >= ATTEMPTS => return Err(err),
            Err(_) => {
                if shared.lock().closed {
                    return Err(Error::Network("unduhan dibatalkan".to_owned()));
                }
                thread::sleep(Duration::from_millis(400 * u64::from(attempt)));
                attempt += 1;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ranges(list: &[(u64, u64)]) -> Ranges {
        let mut ranges = Ranges::default();
        for &(start, end) in list {
            ranges.insert(start, end);
        }
        ranges
    }

    #[test]
    fn insert_merges_overlapping_and_touching() {
        assert_eq!(ranges(&[(0, 10), (20, 30)]).0, [(0, 10), (20, 30)]);
        assert_eq!(ranges(&[(20, 30), (0, 10)]).0, [(0, 10), (20, 30)]);
        assert_eq!(ranges(&[(0, 10), (10, 20)]).0, [(0, 20)]);
        assert_eq!(ranges(&[(0, 10), (5, 15)]).0, [(0, 15)]);
        assert_eq!(ranges(&[(0, 10), (20, 30), (40, 50), (5, 45)]).0, [(0, 50)]);
        assert_eq!(ranges(&[(0, 10), (20, 30), (12, 18)]).0, [(0, 10), (12, 18), (20, 30)]);
        assert_eq!(ranges(&[(0, 10), (3, 4)]).0, [(0, 10)]);
        assert!(ranges(&[(5, 5)]).0.is_empty());
    }

    #[test]
    fn end_of_downloaded_run() {
        let ranges = ranges(&[(0, 10), (20, 30)]);
        assert_eq!(ranges.end_of(0), Some(10));
        assert_eq!(ranges.end_of(9), Some(10));
        assert_eq!(ranges.end_of(10), None);
        assert_eq!(ranges.end_of(25), Some(30));
        assert_eq!(ranges.end_of(30), None);
    }

    #[test]
    fn gaps() {
        let ranges = ranges(&[(0, 10), (20, 30)]);
        assert_eq!(ranges.gap_from(0, 100), Some((10, 20)));
        assert_eq!(ranges.gap_from(10, 100), Some((10, 20)));
        assert_eq!(ranges.gap_from(15, 100), Some((15, 20)));
        assert_eq!(ranges.gap_from(20, 100), Some((30, 100)));
        assert_eq!(ranges.gap_from(50, 100), Some((50, 100)));
        assert_eq!(ranges.gap_from(100, 100), None);
        assert_eq!(ranges.gap_from(20, 30), None);
        assert_eq!(Ranges::default().gap_from(0, 100), Some((0, 100)));
        assert_eq!(self::ranges(&[(0, 100)]).gap_from(0, 100), None);
    }

    #[test]
    fn total_counts_downloaded_bytes() {
        assert_eq!(ranges(&[(0, 10), (20, 30)]).total(), 20);
        assert_eq!(Ranges::default().total(), 0);
    }

    #[test]
    fn content_range_total() {
        assert_eq!(total_from_content_range("bytes 0-1023/3184040"), Some(3_184_040));
        assert_eq!(total_from_content_range("bytes 0-1023/*"), None);
        assert_eq!(total_from_content_range("ngawur"), None);
    }

    #[test]
    fn seek_moves_without_downloading() {
        // Pembaca tanpa pengunduh: cukup untuk menguji hitungan posisi.
        let shared = Arc::new(Shared {
            length: 1000,
            state: Mutex::new(State {
                data: vec![7; 1000],
                have: ranges(&[(0, 1000)]),
                demand: 0,
                error: None,
                closed: false,
            }),
            wake: Condvar::new(),
        });
        let mut reader = RangeReader { shared, position: 0 };

        assert_eq!(reader.seek(SeekFrom::End(0)).unwrap(), 1000);
        assert_eq!(reader.seek(SeekFrom::Start(990)).unwrap(), 990);
        let mut buffer = [0u8; 64];
        assert_eq!(reader.read(&mut buffer).unwrap(), 10);
        assert_eq!(&buffer[..10], &[7; 10]);
        assert_eq!(reader.read(&mut buffer).unwrap(), 0, "akhir berkas");
        assert_eq!(reader.seek(SeekFrom::Current(-1000)).unwrap(), 0);
        assert!(reader.seek(SeekFrom::Current(-1)).is_err());
        assert_eq!(reader.byte_len(), Some(1000));
    }

    #[test]
    fn read_reports_download_error_only_for_missing_data() {
        let shared = Arc::new(Shared {
            length: 100,
            state: Mutex::new(State {
                data: vec![1; 100],
                have: ranges(&[(0, 50)]),
                demand: 0,
                error: Some("server menjawab 403 untuk berkas audio".to_owned()),
                closed: false,
            }),
            wake: Condvar::new(),
        });
        let mut reader = RangeReader { shared, position: 0 };
        let mut buffer = [0u8; 80];
        assert_eq!(reader.read(&mut buffer).unwrap(), 50, "data yang sudah ada tetap terbaca");
        let err = reader.read(&mut buffer).unwrap_err();
        assert!(err.to_string().contains("403"));
    }
}
