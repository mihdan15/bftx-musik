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
//! di depan. Data yang datang langsung bisa dibaca, tanpa menunggu potongannya
//! selesai, jadi lagu mulai berbunyi setelah beberapa kilobyte pertama.

use std::io::{self, Read, Seek, SeekFrom};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::thread;
use std::time::{Duration, Instant};

use symphonia::core::io::MediaSource;
use ureq::http::Response;
use ureq::{Agent, Body};

use crate::error::{AUDIO_FILE, Error, Result};

/// Ukuran permintaan pertama, sekitar 24 detik awal lagu. Lagu yang disiapkan
/// lebih awal tetapi tidak jadi diputar hanya memakan kuota sebesar ini.
const FIRST_CHUNK: u64 = 384 * 1024;
/// Ukuran permintaan berikutnya.
const CHUNK: u64 = 512 * 1024;
/// Sebanyak ini dibaca dari server sebelum diserahkan ke pembaca.
const POUR: usize = 16 * 1024;
/// Seberapa jauh di depan posisi baca data boleh diunduh selama lagunya belum
/// diputar. Lebih kecil daripada `FIRST_CHUNK`, supaya membuka lagu tidak
/// memicu permintaan kedua.
const START_AHEAD: u64 = 256 * 1024;
/// Seperti `START_AHEAD`, untuk lagu yang diputar. Lagu biasa (3 sampai 5 MB)
/// terunduh seluruhnya; rekaman panjang diunduh bertahap.
const READ_AHEAD: u64 = 8 * 1024 * 1024;
/// Batas menunggu data sebelum pembacaan dianggap gagal.
const READ_TIMEOUT: Duration = Duration::from_secs(40);
/// Batas waktu satu permintaan potongan. Lebih pendek daripada `READ_TIMEOUT`
/// supaya koneksi yang macet sempat dicoba ulang sebelum pembaca menyerah.
const CHUNK_RESPONSE_TIMEOUT: Duration = Duration::from_secs(8);
const CHUNK_BODY_TIMEOUT: Duration = Duration::from_secs(12);
/// Jeda sebelum mencoba lagi setelah satu potongan gagal diambil. Jeda berlipat
/// dua tiap gagal, sampai `RETRY_MAX`.
const RETRY_FIRST: Duration = Duration::from_millis(400);
const RETRY_MAX: Duration = Duration::from_secs(5);
/// Berkas yang lebih besar dari ini ditolak, karena seluruhnya ditampung di
/// memori.
const MAX_LENGTH: u64 = 1024 * 1024 * 1024;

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
    /// Seberapa jauh di depan `demand` data boleh diunduh.
    reach: u64,
    /// Galat yang tidak bisa diatasi dengan mencoba lagi, misalnya alamat
    /// ditolak server. Sekali terisi, pengunduh sudah berhenti.
    error: Option<String>,
    /// Gangguan terakhir yang masih dicoba ulang, misalnya jaringan putus.
    /// Kosong lagi begitu satu potongan berhasil diambil.
    trouble: Option<String>,
    /// Pembaca sudah dilepas atau unduhan dibatalkan; pengunduh harus berhenti.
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
    fn new(length: u64, data: Vec<u8>) -> Shared {
        Shared {
            length,
            state: Mutex::new(State {
                data,
                have: Ranges::default(),
                demand: 0,
                reach: START_AHEAD,
                error: None,
                trouble: None,
                closed: false,
            }),
            wake: Condvar::new(),
        }
    }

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
    /// Jawaban server untuk potongan pertama ditunggu di sini, jadi alamat yang
    /// salah atau sudah kedaluwarsa ketahuan sebelum lagunya diputar. Hanya
    /// awal lagu yang diunduh sampai [`Progress::take_all`] dipanggil.
    pub fn open(agent: Agent, url: &str, user_agent: &str) -> Result<RangeReader> {
        RangeReader::open_watched(agent, url, user_agent, None)
    }

    /// Seperti [`RangeReader::open`]. Kalau server menolak sebuah potongan
    /// dengan 403, `refused` dinyalakan.
    pub fn open_watched(
        agent: Agent,
        url: &str,
        user_agent: &str,
        refused: Option<Arc<AtomicBool>>,
    ) -> Result<RangeReader> {
        let fetcher = Fetcher { agent, url: url.to_owned(), user_agent: user_agent.to_owned(), refused };

        let (first, total) = fetcher.ask(0, FIRST_CHUNK)?;
        let length = total.ok_or_else(|| Error::Parse("server tidak menyebut ukuran berkas audio".to_owned()))?;
        if length > MAX_LENGTH {
            return Err(Error::Decode("berkas audio terlalu besar untuk ditampung di memori".to_owned()));
        }
        let size = usize::try_from(length).map_err(|_| Error::Decode("berkas audio terlalu besar".to_owned()))?;
        if size == 0 {
            return Err(Error::Decode("berkas audio kosong".to_owned()));
        }

        let shared = Arc::new(Shared::new(length, vec![0u8; size]));
        let worker = Arc::clone(&shared);
        thread::Builder::new().name("bftx-musik-unduh".to_owned()).spawn(move || {
            // Yang gagal di sini diminta lagi oleh pengunduh.
            let _ = pour(&worker, first, 0, FIRST_CHUNK.min(length));
            download_loop(&worker, &fetcher);
        })?;

        Ok(RangeReader { shared, position: 0 })
    }

    /// Ukuran berkas seluruhnya dalam byte.
    pub fn total_bytes(&self) -> u64 {
        self.shared.length
    }

    /// Pegangan untuk melihat kemajuan unduhan dari utas lain.
    pub fn progress(&self) -> Progress {
        Progress(Arc::clone(&self.shared) as Arc<dyn Tracker>)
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
            if state.closed {
                return Err(io::Error::other("unduhan audio dibatalkan"));
            }
            let now = Instant::now();
            if now >= deadline {
                let message = match &state.trouble {
                    Some(trouble) => format!("data audio tidak kunjung datang: {trouble}"),
                    None => "data audio tidak kunjung datang".to_owned(),
                };
                return Err(io::Error::new(io::ErrorKind::TimedOut, message));
            }
            // Bangunkan pengunduh supaya pindah ke posisi ini, lalu tunggu.
            shared.wake.notify_all();
            let (guard, _) =
                shared.wake.wait_timeout(state, deadline - now).unwrap_or_else(|poisoned| poisoned.into_inner());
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

/// Unduhan yang kemajuannya bisa dilihat dari utas lain: berkas utuh di sini,
/// atau segmen HLS di [`crate::hls`].
pub(crate) trait Tracker: Send + Sync {
    fn total(&self) -> u64;
    fn done(&self) -> u64;
    fn error(&self) -> Option<String>;
    fn trouble(&self) -> Option<String>;
    fn take_all(&self);
    fn cancel(&self);
}

impl Tracker for Shared {
    fn total(&self) -> u64 {
        self.length
    }

    fn done(&self) -> u64 {
        self.lock().have.total()
    }

    fn error(&self) -> Option<String> {
        self.lock().error.clone()
    }

    fn trouble(&self) -> Option<String> {
        self.lock().trouble.clone()
    }

    fn take_all(&self) {
        self.lock().reach = READ_AHEAD;
        self.wake.notify_all();
    }

    fn cancel(&self) {
        self.lock().closed = true;
        self.wake.notify_all();
    }
}

/// Kemajuan unduhan sebuah lagu.
#[derive(Clone)]
pub struct Progress(Arc<dyn Tracker>);

impl Progress {
    pub(crate) fn from_tracker(tracker: Arc<dyn Tracker>) -> Progress {
        Progress(tracker)
    }

    /// Ukuran seluruhnya: byte untuk berkas utuh, jumlah segmen untuk HLS.
    pub fn total_bytes(&self) -> u64 {
        self.0.total()
    }

    /// Bagian yang sudah terunduh, dalam satuan yang sama dengan
    /// [`Progress::total_bytes`].
    pub fn downloaded_bytes(&self) -> u64 {
        self.0.done()
    }

    /// Pesan galat pengunduh, kalau unduhan berhenti sebelum selesai.
    pub fn error(&self) -> Option<String> {
        self.0.error()
    }

    /// Gangguan yang masih dicoba ulang oleh pengunduh, misalnya jaringan
    /// putus.
    pub fn trouble(&self) -> Option<String> {
        self.0.trouble()
    }

    /// Lagunya mulai diputar: sisanya boleh diunduh, tidak hanya awalnya.
    pub fn take_all(&self) {
        self.0.take_all();
    }

    /// Menghentikan unduhan. Pembacaan yang sedang menunggu data langsung
    /// gagal, sehingga utas suara tidak tertahan saat pemutaran dihentikan.
    /// Data yang sudah terunduh tetap bisa dibaca.
    pub fn cancel(&self) {
        self.0.cancel();
    }
}

struct Fetcher {
    agent: Agent,
    url: String,
    user_agent: String,
    /// Dinyalakan saat server menolak potongan dengan 403.
    refused: Option<Arc<AtomicBool>>,
}

impl Fetcher {
    /// Meminta byte `[start, end)`. Mengembalikan jawabannya, yang isinya belum
    /// dibaca, dan ukuran berkas seluruhnya menurut server.
    fn ask(&self, start: u64, end: u64) -> Result<(Response<Body>, Option<u64>)> {
        let range = format!("bytes={}-{}", start, end - 1);
        let response = self
            .agent
            .get(self.url.as_str())
            .config()
            .timeout_recv_response(Some(CHUNK_RESPONSE_TIMEOUT))
            .timeout_recv_body(Some(CHUNK_BODY_TIMEOUT))
            .build()
            .header("Range", range.as_str())
            .header("User-Agent", self.user_agent.as_str())
            .header("Accept-Encoding", "identity")
            .call()?;

        let code = response.status().as_u16();
        if code != 206 {
            return Err(Error::Status { code, what: AUDIO_FILE });
        }
        let stated =
            response.headers().get("content-range").and_then(|value| value.to_str().ok()).and_then(parse_content_range);
        match stated {
            Some((from, total)) if from == start => Ok((response, total)),
            Some(_) => Err(Error::Parse("server mengirim bagian berkas yang tidak diminta".to_owned())),
            None => Ok((response, None)),
        }
    }
}

/// Membaca isi jawaban untuk byte `[start, end)` dan menyerahkannya ke pembaca
/// sedikit demi sedikit. Berhenti begitu pembacanya dilepas.
///
/// Isi yang terputus di tengah jalan bukan galat: byte yang sudah datang sah,
/// dan sisanya diminta lagi pada giliran berikutnya. Dengan begitu koneksi
/// lambat tetap maju walau tiap permintaan kena batas waktu.
fn pour(shared: &Shared, mut response: Response<Body>, start: u64, end: u64) -> Result<()> {
    let mut reader = response.body_mut().as_reader().take(end - start);
    let mut buffer = vec![0u8; POUR];
    let mut at = start;
    loop {
        match reader.read(&mut buffer) {
            Ok(0) if at == start => return Err(Error::Network("server mengirim potongan kosong".to_owned())),
            Ok(0) => return Ok(()),
            Ok(count) => {
                let mut state = shared.lock();
                if state.closed {
                    return Ok(());
                }
                let from = at as usize;
                state.data[from..from + count].copy_from_slice(&buffer[..count]);
                at += count as u64;
                state.have.insert(at - count as u64, at);
                state.trouble = None;
                drop(state);
                shared.wake.notify_all();
            }
            Err(err) if err.kind() == io::ErrorKind::Interrupted => {}
            Err(err) if at == start => return Err(err.into()),
            Err(_) => return Ok(()),
        }
    }
}

/// Meminta satu byte berkas di `url` pada posisi `at`. `Some(true)` kalau
/// server menolaknya dengan 403, `Some(false)` kalau dilayani, `None` kalau
/// tidak bisa diketahui, misalnya karena jaringan putus.
pub fn probe_refused(agent: &Agent, url: &str, user_agent: &str, at: u64) -> Option<bool> {
    let range = format!("bytes={at}-{at}");
    let response = agent
        .get(url)
        .config()
        .timeout_recv_response(Some(CHUNK_RESPONSE_TIMEOUT))
        .build()
        .header("Range", range.as_str())
        .header("User-Agent", user_agent)
        .header("Accept-Encoding", "identity")
        .call()
        .ok()?;
    match response.status().as_u16() {
        206 | 200 => Some(false),
        403 => Some(true),
        _ => None,
    }
}

/// Awal rentang dan ukuran berkas dari header seperti
/// `bytes 0-1023/3184040`. Ukuran `*` berarti server tidak menyebutnya.
fn parse_content_range(value: &str) -> Option<(u64, Option<u64>)> {
    let (range, total) = value.trim().strip_prefix("bytes")?.trim_start().split_once('/')?;
    let (start, _) = range.split_once('-')?;
    Some((start.trim().parse().ok()?, total.trim().parse().ok()))
}

fn download_loop(shared: &Shared, fetcher: &Fetcher) {
    let mut wait = RETRY_FIRST;
    while let Some((start, end)) = next_job(shared) {
        let answer = fetcher.ask(start, end).and_then(|(response, _)| pour(shared, response, start, end));
        let message = match answer {
            Ok(()) => {
                wait = RETRY_FIRST;
                continue;
            }
            // Mengulang tidak menolong untuk 4xx: alamat kedaluwarsa atau
            // ditolak. Pengunduh berhenti di sini.
            Err(err @ Error::Status { code: 400..=499, .. }) => {
                if let (Error::Status { code: 403, .. }, Some(refused)) = (&err, &fetcher.refused) {
                    refused.store(true, Ordering::Relaxed);
                }
                shared.lock().error = Some(err.to_string());
                shared.wake.notify_all();
                return;
            }
            Err(err) => err.to_string(),
        };

        // Gangguan lain (jaringan putus, server sibuk) dicoba lagi terus
        // selama pembaca masih ada. Pembaca yang memutuskan kapan menyerah,
        // lewat batas tunggunya sendiri.
        shared.lock().trouble = Some(message);
        if !pause(shared, wait) {
            return;
        }
        wait = (wait * 2).min(RETRY_MAX);
    }
}

/// Menunggu selama `duration`, atau sampai pembaca dilepas. `false` berarti
/// pembaca sudah dilepas.
fn pause(shared: &Shared, duration: Duration) -> bool {
    let deadline = Instant::now() + duration;
    let mut state = shared.lock();
    loop {
        if state.closed {
            return false;
        }
        let now = Instant::now();
        if now >= deadline {
            return true;
        }
        let (guard, _) =
            shared.wake.wait_timeout(state, deadline - now).unwrap_or_else(|poisoned| poisoned.into_inner());
        state = guard;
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
        if let Some((gap_start, gap_end)) = state.have.gap_from(state.demand, shared.length)
            && gap_start < state.demand.saturating_add(state.reach)
        {
            return Some((gap_start, gap_end.min(gap_start + CHUNK)));
        }
        // Semua data di depan posisi baca sudah ada, atau sudah cukup jauh di
        // depan. Tunggu pembaca maju, melompat, atau dilepas.
        state = shared.wake.wait(state).unwrap_or_else(|poisoned| poisoned.into_inner());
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

    /// Berkas sepanjang `length` byte yang semuanya `value`, tanpa pengunduh.
    fn sample(length: u64, value: u8, have: Ranges, error: Option<String>, closed: bool) -> Shared {
        let shared = Shared::new(length, vec![value; length as usize]);
        let mut state = shared.lock();
        (state.have, state.error, state.closed) = (have, error, closed);
        drop(state);
        shared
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
    fn content_range_start_and_total() {
        assert_eq!(parse_content_range("bytes 0-1023/3184040"), Some((0, Some(3_184_040))));
        assert_eq!(parse_content_range("bytes 131072-655359/3184040"), Some((131_072, Some(3_184_040))));
        assert_eq!(parse_content_range("bytes 0-1023/*"), Some((0, None)));
        assert_eq!(parse_content_range("bytes */3184040"), None);
        assert_eq!(parse_content_range("ngawur"), None);
    }

    #[test]
    fn seek_moves_without_downloading() {
        // Pembaca tanpa pengunduh: cukup untuk menguji hitungan posisi.
        let shared = Arc::new(sample(1000, 7, ranges(&[(0, 1000)]), None, false));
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
        let shared = Arc::new(sample(
            100,
            1,
            ranges(&[(0, 50)]),
            Some("server menjawab 403 untuk berkas audio".to_owned()),
            false,
        ));
        let mut reader = RangeReader { shared, position: 0 };
        let mut buffer = [0u8; 80];
        assert_eq!(reader.read(&mut buffer).unwrap(), 50, "data yang sudah ada tetap terbaca");
        let err = reader.read(&mut buffer).unwrap_err();
        assert!(err.to_string().contains("403"));
    }

    #[test]
    fn cancel_fails_a_read_that_needs_missing_data() {
        let shared = Arc::new(sample(100, 1, ranges(&[(0, 50)]), None, false));
        let mut reader = RangeReader { shared, position: 0 };
        reader.progress().cancel();

        let mut buffer = [0u8; 80];
        assert_eq!(reader.read(&mut buffer).unwrap(), 50, "data yang sudah ada tetap terbaca");
        let started = Instant::now();
        let err = reader.read(&mut buffer).unwrap_err();
        assert!(err.to_string().contains("dibatalkan"));
        assert!(started.elapsed() < Duration::from_secs(5), "tidak menunggu batas waktu baca");
    }

    #[test]
    fn pause_ends_early_when_closed() {
        let shared = sample(10, 0, Ranges::default(), None, true);
        let started = Instant::now();
        assert!(!pause(&shared, Duration::from_secs(30)));
        assert!(started.elapsed() < Duration::from_secs(5));

        shared.lock().closed = false;
        assert!(pause(&shared, Duration::from_millis(10)));
    }
}
