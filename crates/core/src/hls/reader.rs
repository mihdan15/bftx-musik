//! Aliran ADTS dari segmen-segmen HLS untuk symphonia, khusus desktop.
//!
//! Segmen diunduh berurutan, tanda ID3-nya dibuang, dan sisanya disambung
//! menjadi satu aliran ADTS yang bisa dibaca dan dilompati seperti berkas
//! biasa. Aliran itu dibaca symphonia dengan pembaca ADTS-nya.

use std::io::{self, Read, Seek, SeekFrom};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::thread;
use std::time::{Duration, Instant};

use symphonia::core::io::MediaSource;
use ureq::Agent;

use super::{MAX_PLAYLIST, Segment, audio_playlist, fetch, segments, starts_with_adts, strip_id3};
use crate::error::{Error, Result};
use crate::stream::{Progress, Tracker};

/// Batas menunggu data sebelum pembacaan dianggap gagal.
const READ_TIMEOUT: Duration = Duration::from_secs(40);
/// Jeda sebelum mencoba lagi segmen yang gagal, berlipat dua sampai batasnya.
const RETRY_FIRST: Duration = Duration::from_millis(400);
const RETRY_MAX: Duration = Duration::from_secs(5);
/// Selama lagunya belum diputar, hanya segmen sebanyak ini yang diunduh, atau
/// sekitar 20 detik pertama.
const START_SEGMENTS: usize = 4;
/// Segmen yang lebih besar dari ini ditolak.
const MAX_SEGMENT: u64 = 8 * 1024 * 1024;
/// Seluruh lagu ditampung di memori, paling banyak sebesar ini.
const MAX_TOTAL: usize = 512 * 1024 * 1024;

struct State {
    /// Aliran ADTS yang sudah terkumpul.
    data: Vec<u8>,
    /// Segmen yang sudah terunduh.
    done: usize,
    /// Semua segmen sudah terunduh.
    finished: bool,
    /// Lagunya diputar, jadi semua segmen boleh diunduh.
    playing: bool,
    /// Galat yang menghentikan pengunduh.
    error: Option<String>,
    /// Gangguan terakhir yang masih dicoba ulang.
    trouble: Option<String>,
    /// Pembaca dilepas atau unduhan dibatalkan.
    closed: bool,
}

pub(crate) struct Shared {
    segments: usize,
    state: Mutex<State>,
    wake: Condvar,
}

impl Shared {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

impl Tracker for Shared {
    /// Kemajuan HLS dihitung per segmen, bukan per byte.
    fn total(&self) -> u64 {
        self.segments as u64
    }

    fn done(&self) -> u64 {
        self.lock().done as u64
    }

    fn error(&self) -> Option<String> {
        self.lock().error.clone()
    }

    fn trouble(&self) -> Option<String> {
        self.lock().trouble.clone()
    }

    fn take_all(&self) {
        self.lock().playing = true;
        self.wake.notify_all();
    }

    fn cancel(&self) {
        self.lock().closed = true;
        self.wake.notify_all();
    }
}

/// Audio HLS yang sudah dibuka.
pub struct Opened {
    pub reader: HlsReader,
    /// Panjang lagu menurut daftar segmen.
    pub duration: Duration,
    pub segments: usize,
}

/// Aliran ADTS dari segmen-segmen HLS, yang bisa dibaca dan dilompati.
pub struct HlsReader {
    shared: Arc<Shared>,
    position: u64,
}

/// Membuka audio HLS dari daftar utama di `manifest`. Daftar audio dan segmen
/// pertama diambil saat itu juga, jadi alamat yang ditolak ketahuan di sini.
/// Segmen sisanya diunduh berurutan di utas lain.
pub fn open(agent: Agent, manifest: &str, user_agent: &str) -> Result<Opened> {
    let fetcher = Fetcher { agent, user_agent: user_agent.to_owned() };
    let master = fetcher.text(manifest)?;
    let playlist = audio_playlist(&master, manifest)
        .ok_or_else(|| Error::Parse("daftar HLS tidak memuat audio AAC".to_owned()))?;
    let list = segments(&fetcher.text(&playlist)?, &playlist);
    let first = list.first().ok_or_else(|| Error::Parse("daftar audio HLS kosong".to_owned()))?;
    let duration = Duration::from_secs_f64(list.iter().map(|segment| segment.seconds).sum::<f64>());

    let bytes = fetcher.bytes(&first.url)?;
    let audio = strip_id3(&bytes);
    if !starts_with_adts(audio) {
        return Err(Error::Decode("segmen HLS bukan audio AAC berformat ADTS".to_owned()));
    }
    let shared = Arc::new(Shared {
        segments: list.len(),
        state: Mutex::new(State {
            data: audio.to_vec(),
            done: 1,
            finished: list.len() == 1,
            playing: false,
            error: None,
            trouble: None,
            closed: false,
        }),
        wake: Condvar::new(),
    });
    if list.len() > 1 {
        let worker = Arc::clone(&shared);
        let rest = list[1..].to_vec();
        thread::Builder::new()
            .name("bftx-musik-hls".to_owned())
            .spawn(move || download_rest(&worker, &fetcher, &rest))?;
    }
    Ok(Opened { reader: HlsReader { shared, position: 0 }, duration, segments: list.len() })
}

impl HlsReader {
    /// Pegangan untuk melihat kemajuan unduhan dari utas lain.
    pub fn progress(&self) -> Progress {
        Progress::from_tracker(Arc::clone(&self.shared) as Arc<dyn Tracker>)
    }
}

impl Read for HlsReader {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        if buffer.is_empty() {
            return Ok(0);
        }
        let shared = &self.shared;
        let deadline = Instant::now() + READ_TIMEOUT;
        let mut state = shared.lock();
        loop {
            let have = state.data.len() as u64;
            if self.position < have {
                let from = self.position as usize;
                let count = (state.data.len() - from).min(buffer.len());
                buffer[..count].copy_from_slice(&state.data[from..from + count]);
                self.position += count as u64;
                return Ok(count);
            }
            if state.finished {
                return Ok(0);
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
                    Some(trouble) => format!("segmen audio tidak kunjung datang: {trouble}"),
                    None => "segmen audio tidak kunjung datang".to_owned(),
                };
                return Err(io::Error::new(io::ErrorKind::TimedOut, message));
            }
            if !state.playing {
                state.playing = true;
                shared.wake.notify_all();
            }
            let (guard, _) =
                shared.wake.wait_timeout(state, deadline - now).unwrap_or_else(|poisoned| poisoned.into_inner());
            state = guard;
        }
    }
}

impl Seek for HlsReader {
    /// Melompat hanya mengubah posisi baca. Ujung aliran baru diketahui setelah
    /// semua segmen terunduh.
    fn seek(&mut self, target: SeekFrom) -> io::Result<u64> {
        let (base, offset) = match target {
            SeekFrom::Start(position) => {
                self.position = position;
                return Ok(position);
            }
            SeekFrom::Current(offset) => (self.position, offset),
            SeekFrom::End(offset) => {
                let state = self.shared.lock();
                if !state.finished {
                    return Err(io::Error::new(io::ErrorKind::Unsupported, "ujung aliran HLS belum diketahui"));
                }
                (state.data.len() as u64, offset)
            }
        };
        match base.checked_add_signed(offset) {
            Some(position) => {
                self.position = position;
                Ok(position)
            }
            None => Err(io::Error::new(io::ErrorKind::InvalidInput, "lompatan ke luar aliran")),
        }
    }
}

impl MediaSource for HlsReader {
    fn is_seekable(&self) -> bool {
        true
    }

    fn byte_len(&self) -> Option<u64> {
        let state = self.shared.lock();
        state.finished.then_some(state.data.len() as u64)
    }
}

impl Drop for HlsReader {
    fn drop(&mut self) {
        self.shared.cancel();
    }
}

struct Fetcher {
    agent: Agent,
    user_agent: String,
}

impl Fetcher {
    fn get(&self, url: &str, limit: u64, what: &'static str) -> Result<Vec<u8>> {
        fetch(&self.agent, url, &self.user_agent, limit, what)
    }

    fn text(&self, url: &str) -> Result<String> {
        let bytes = self.get(url, MAX_PLAYLIST, "daftar HLS")?;
        String::from_utf8(bytes).map_err(|_| Error::Parse("daftar HLS bukan teks".to_owned()))
    }

    fn bytes(&self, url: &str) -> Result<Vec<u8>> {
        self.get(url, MAX_SEGMENT, "segmen audio")
    }
}

/// Mengunduh segmen `rest` berurutan dan menyambungnya ke aliran. Gangguan
/// jaringan dicoba ulang selama pembaca masih ada; penolakan server (4xx)
/// menghentikan pengunduh.
fn download_rest(shared: &Shared, fetcher: &Fetcher, rest: &[Segment]) {
    for segment in rest {
        let mut wait = RETRY_FIRST;
        let mut state = shared.lock();
        while !state.closed && !state.playing && state.done >= START_SEGMENTS {
            state = shared.wake.wait(state).unwrap_or_else(|poisoned| poisoned.into_inner());
        }
        drop(state);
        loop {
            if shared.lock().closed {
                return;
            }
            let message = match fetcher.bytes(&segment.url) {
                Ok(bytes) => {
                    let mut state = shared.lock();
                    if state.data.len() + bytes.len() > MAX_TOTAL {
                        state.error = Some("audio HLS terlalu besar untuk ditampung di memori".to_owned());
                        drop(state);
                        shared.wake.notify_all();
                        return;
                    }
                    state.data.extend_from_slice(strip_id3(&bytes));
                    state.done += 1;
                    state.trouble = None;
                    drop(state);
                    shared.wake.notify_all();
                    break;
                }
                Err(err @ Error::Status { code: 400..=499, .. }) => {
                    shared.lock().error = Some(err.to_string());
                    shared.wake.notify_all();
                    return;
                }
                Err(err) => err.to_string(),
            };
            shared.lock().trouble = Some(message);
            if !pause(shared, wait) {
                return;
            }
            wait = (wait * 2).min(RETRY_MAX);
        }
    }
    shared.lock().finished = true;
    shared.wake.notify_all();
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reader_waits_for_segments_and_knows_its_end() {
        let shared = Arc::new(Shared {
            segments: 2,
            state: Mutex::new(State {
                data: vec![1, 2, 3],
                done: 1,
                finished: false,
                playing: false,
                error: None,
                trouble: None,
                closed: false,
            }),
            wake: Condvar::new(),
        });
        let mut reader = HlsReader { shared: Arc::clone(&shared), position: 0 };
        assert_eq!(reader.byte_len(), None);
        assert!(reader.seek(SeekFrom::End(0)).is_err(), "ujungnya belum diketahui");

        let feeder = Arc::clone(&shared);
        let worker = thread::spawn(move || {
            thread::sleep(Duration::from_millis(50));
            let mut state = feeder.lock();
            state.data.extend_from_slice(&[4, 5]);
            state.done = 2;
            state.finished = true;
            drop(state);
            feeder.wake.notify_all();
        });
        let mut buffer = [0u8; 8];
        assert_eq!(reader.read(&mut buffer).unwrap(), 3);
        assert_eq!(reader.read(&mut buffer).unwrap(), 2, "menunggu segmen kedua");
        assert_eq!(&buffer[..2], &[4, 5]);
        assert_eq!(reader.read(&mut buffer).unwrap(), 0, "akhir aliran");
        worker.join().unwrap();
        assert_eq!(reader.byte_len(), Some(5));
        assert_eq!(reader.seek(SeekFrom::End(-1)).unwrap(), 4);
        assert_eq!(reader.progress().downloaded_bytes(), 2);
    }
}
