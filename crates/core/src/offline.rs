//! Lagu yang disimpan untuk didengar tanpa internet.
//!
//! Satu lagu satu berkas. Isinya potongan-potongan audio HLS seperti yang
//! dikirim YouTube, jadi lagunya diputar dengan cara yang sama seperti waktu
//! ada internet: di Windows disambung lalu didekode, di Android sebagai daftar
//! HLS. Lagu tanpa daftar HLS disimpan sebagai satu berkas MP4.
//!
//! Berkasnya dikunci dengan AES-256-GCM. Kuncinya dibuat di perangkatnya dan
//! disimpan aplikasinya, jadi lagunya hanya bisa diputar di aplikasi yang
//! menyimpannya. Susunannya, dengan semua angka big-endian:
//!
//! ```text
//! "BMO1"                  4 byte
//! panjang isi             8 byte
//! awal nonce              8 byte, acak
//! bagian 0, 1, 2, ...     isi sebesar PART byte yang terkunci, dan tandanya 16 byte
//! ```
//!
//! Nonce sebuah bagian adalah awal nonce lalu nomor bagiannya (4 byte), dan
//! kepala 20 byte itu ikut diperiksa di tiap bagian. Bagian mana pun bisa
//! dibuka tanpa membuka yang lain, jadi pemutar Android bisa melompat.
//!
//! Isinya panjang daftarnya (4 byte), daftar itu sendiri ([`Contents`] sebagai
//! JSON), lalu audionya.

use std::fs;
use std::io::{self, Read};
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::thread;
use std::time::Duration;

use ring::aead::{AES_256_GCM, Aad, LessSafeKey, Nonce, UnboundKey};
use ring::digest;
use ring::rand::{SecureRandom as _, SystemRandom};
use serde::{Deserialize, Serialize};
use ureq::Agent;

use crate::error::{AUDIO_FILE, Error, Result};
use crate::hls;
use crate::model::Resolved;

/// Lagu yang bisa disimpan paling banyak.
pub const LIMIT: usize = 150;
/// Sisi sampul yang ikut disimpan, dalam piksel.
pub const COVER: u32 = 1024;

/// Kunci berkas-berkasnya.
pub type Key = [u8; 32];

const MAGIC: &[u8; 4] = b"BMO1";
const HEADER: usize = 20;
const TAG: usize = 16;
/// Isi satu bagian yang dikunci.
pub const PART: usize = 64 * 1024;

/// Lagu yang lebih besar dari ini tidak disimpan, sekitar dua setengah jam.
const MAX_SONG: u64 = 150 * 1024 * 1024;
/// Potongan HLS dan permintaan berkas utuh paling besar.
const MAX_SEGMENT: u64 = 8 * 1024 * 1024;
const RANGE: u64 = 1024 * 1024;
/// Potongan yang diambil bersamaan.
const AT_ONCE: usize = 3;
/// Permintaan yang gagal karena jaringan dicoba lagi sesudah jeda ini.
const PAUSES: [Duration; 3] = [Duration::from_millis(400), Duration::from_millis(1500), Duration::from_secs(4)];

/// Isi sebuah lagu yang disimpan.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Contents {
    /// Panjang lagu, dalam mikrodetik.
    pub length: u64,
    /// Selisih kenyaringannya terhadap acuan YouTube, dalam seperseratus dB,
    /// kalau diketahui.
    pub loudness: Option<i32>,
    /// Potongan HLS berurutan: panjangnya dalam mikrodetik, dan ukurannya dalam
    /// byte. Kosong kalau audionya satu berkas MP4.
    pub segments: Vec<(u64, u64)>,
}

impl Contents {
    pub fn duration(&self) -> Duration {
        Duration::from_micros(self.length)
    }

    pub fn loudness_db(&self) -> Option<f32> {
        self.loudness.map(|hundredths| hundredths as f32 / 100.0)
    }
}

/// Audio sebuah lagu, sebelum dikunci atau sesudah dibuka.
#[derive(Debug, Clone, PartialEq)]
pub struct Audio {
    pub contents: Contents,
    pub data: Vec<u8>,
}

/// Kemajuan penyimpanan satu lagu. Dilihat dan dihentikan dari utas lain.
#[derive(Debug, Default)]
pub struct Saving {
    done: AtomicU32,
    total: AtomicU32,
    stopped: AtomicBool,
    /// YouTube sudah menjawab untuk lagu ini.
    answered: AtomicBool,
}

impl Saving {
    /// Bagian yang sudah diambil, dari 0 sampai 1.
    pub fn fraction(&self) -> f32 {
        let total = self.total.load(Ordering::Relaxed).max(1);
        self.done.load(Ordering::Relaxed) as f32 / total as f32
    }

    /// Menghentikan penyimpanannya. Yang sudah diambil dibuang.
    pub fn stop(&self) {
        self.stopped.store(true, Ordering::Relaxed);
    }

    pub fn is_stopped(&self) -> bool {
        self.stopped.load(Ordering::Relaxed)
    }

    pub(crate) fn answered(&self) {
        self.answered.store(true, Ordering::Relaxed);
    }

    /// Kenapa penyimpanan ini gagal dengan `err`.
    pub fn trouble(&self, err: Error) -> Trouble {
        match err {
            Error::Network(_) | Error::Io(_) if self.answered.load(Ordering::Relaxed) => Trouble::Cut,
            Error::Network(_) | Error::Io(_) => Trouble::Offline,
            Error::Status { .. } => Trouble::Refused,
            Error::Unplayable { status, .. } if status == "LOGIN_REQUIRED" => Trouble::Refused,
            _ => Trouble::Never,
        }
    }

    fn step(&self, done: usize, total: usize) -> Result<()> {
        self.total.store(total as u32, Ordering::Relaxed);
        self.done.store(done as u32, Ordering::Relaxed);
        if self.is_stopped() {
            return Err(Error::Io(io::Error::new(io::ErrorKind::Interrupted, "penyimpanannya dihentikan")));
        }
        Ok(())
    }
}

/// Kenapa sebuah lagu tidak tersimpan.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Trouble {
    /// Belum ada jawaban dari YouTube, biasanya karena tidak ada internet.
    /// Mencobanya lagi tidak memakai kuota.
    Offline,
    /// Sambungannya putus selagi lagunya diambil. Percobaan berikutnya mulai
    /// dari awal lagi.
    Cut,
    /// YouTube menolak, mungkin hanya sementara.
    Refused,
    /// Lagunya tidak bisa diambil.
    Never,
    /// Berkasnya tidak bisa ditulis.
    Disk,
}

/// Kunci baru yang acak.
pub fn new_key() -> Result<Key> {
    let mut key = Key::default();
    random(&mut key)?;
    Ok(key)
}

fn random(bytes: &mut [u8]) -> Result<()> {
    SystemRandom::new().fill(bytes).map_err(|_| Error::Io(io::Error::other("sistemnya tidak memberi angka acak")))
}

/// Nama berkas untuk `what`, misalnya ID lagu atau alamat gambar. Isinya hanya
/// angka dan huruf a sampai f, jadi tidak tertukar di sistem yang menyamakan
/// huruf besar dan kecil.
pub fn file_name(what: &str) -> String {
    let hash = digest::digest(&digest::SHA256, what.as_bytes());
    hash.as_ref()[..16].iter().map(|byte| format!("{byte:02x}")).collect()
}

/// Menyimpan `audio` yang dikunci dengan `key` di `path`. Ditulis lewat
/// berkas sementara, supaya tidak ada lagu yang tersimpan separuh.
/// Mengembalikan ukuran berkasnya.
pub fn save(path: &Path, key: &Key, audio: &Audio) -> Result<u64> {
    // Lagu yang dibatalkan lalu langsung diminta lagi bisa ditulis dua kali
    // bersamaan.
    static NUMBER: AtomicU32 = AtomicU32::new(0);
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder)?;
    }
    let temporary = path.with_extension(format!("{}.tmp", NUMBER.fetch_add(1, Ordering::Relaxed)));
    let saved = write(&temporary, key, audio).and_then(|size| {
        // Berkas yang baru ditulis kadang sedang dibuka antivirus.
        for pause in [20, 100, 400] {
            if fs::rename(&temporary, path).is_ok() {
                return Ok(size);
            }
            thread::sleep(Duration::from_millis(pause));
        }
        fs::rename(&temporary, path)?;
        Ok(size)
    });
    if saved.is_err() {
        let _ = fs::remove_file(&temporary);
    }
    saved
}

fn write(path: &Path, key: &Key, audio: &Audio) -> Result<u64> {
    let mut start = [0; 8];
    random(&mut start)?;
    let mut file = fs::File::create(path)?;
    seal(&mut file, key, start, audio)?;
    file.sync_all()?;
    Ok(file.metadata()?.len())
}

/// Membuka lagu di `path` dengan `key`.
pub fn load(path: &Path, key: &Key) -> Result<Audio> {
    open(key, fs::read(path)?)
}

fn cipher(key: &Key) -> Result<LessSafeKey> {
    UnboundKey::new(&AES_256_GCM, key).map(LessSafeKey::new).map_err(|_| broken("kuncinya tidak bisa dipakai"))
}

fn broken(why: &str) -> Error {
    Error::Decode(format!("lagu yang disimpan tidak bisa dibuka: {why}"))
}

fn nonce(header: &[u8; HEADER], part: usize) -> Nonce {
    let mut nonce = [0; 12];
    nonce[..8].copy_from_slice(&header[12..]);
    nonce[8..].copy_from_slice(&(part as u32).to_be_bytes());
    Nonce::assume_unique_for_key(nonce)
}

/// Menulis `audio` yang dikunci dengan `key` ke `to`, bagian demi bagian.
/// `start` awal nonce-nya, dan harus acak untuk tiap lagu.
fn seal(to: &mut impl io::Write, key: &Key, start: [u8; 8], audio: &Audio) -> Result<()> {
    let cipher = cipher(key)?;
    let list = serde_json::to_vec(&audio.contents)?;
    let mut front = (list.len() as u32).to_be_bytes().to_vec();
    front.extend_from_slice(&list);
    let length = front.len() + audio.data.len();

    let mut header = [0; HEADER];
    header[..4].copy_from_slice(MAGIC);
    header[4..12].copy_from_slice(&(length as u64).to_be_bytes());
    header[12..].copy_from_slice(&start);
    to.write_all(&header)?;
    let mut plain = front.as_slice().chain(audio.data.as_slice());
    let mut part = Vec::with_capacity(PART + TAG);
    for index in 0..length.div_ceil(PART) {
        part.clear();
        plain.by_ref().take(PART as u64).read_to_end(&mut part)?;
        cipher
            .seal_in_place_append_tag(nonce(&header, index), Aad::from(header), &mut part)
            .map_err(|_| broken("tidak bisa dikunci"))?;
        to.write_all(&part)?;
    }
    Ok(())
}

/// Kebalikan [`seal`]. Berkas yang berubah atau dikunci dengan kunci lain
/// ditolak.
fn open(key: &Key, mut sealed: Vec<u8>) -> Result<Audio> {
    let cipher = cipher(key)?;
    let header: [u8; HEADER] = *sealed.first_chunk().ok_or_else(|| broken("terlalu pendek"))?;
    if &header[..4] != MAGIC {
        return Err(broken("bukan lagu aplikasi ini"));
    }
    let length = u64::from_be_bytes(header[4..12].try_into().unwrap_or_default());
    // Dibuka di tempatnya, lalu dirapatkan ke belakang bagian sebelumnya.
    let mut end = 0;
    for (index, from) in (HEADER..sealed.len()).step_by(PART + TAG).enumerate() {
        let to = (from + PART + TAG).min(sealed.len());
        let opened = cipher
            .open_in_place(nonce(&header, index), Aad::from(header), &mut sealed[from..to])
            .map_err(|_| broken("isinya berubah atau kuncinya lain"))?
            .len();
        sealed.copy_within(from..from + opened, end);
        end += opened;
    }
    if end as u64 != length {
        return Err(broken("isinya terpotong"));
    }
    sealed.truncate(end);
    let size = sealed.first_chunk().map(|size| u32::from_be_bytes(*size) as usize);
    let audio = 4 + size.ok_or_else(|| broken("isinya kosong"))?;
    let contents = serde_json::from_slice(sealed.get(4..audio).ok_or_else(|| broken("daftarnya terpotong"))?)?;
    sealed.drain(..audio);
    Ok(Audio { contents, data: sealed })
}

/// Mengambil audio lagu yang alamatnya `resolved`. `playlist` daftar HLS-nya,
/// atau kosong untuk mengambil berkas utuhnya.
pub(crate) fn download(agent: &Agent, resolved: &Resolved, playlist: Option<&str>, saving: &Saving) -> Result<Audio> {
    let mut audio = fetch(agent, resolved, playlist, saving)?;
    audio.contents.loudness = resolved.format.loudness_db.map(|db| (db * 100.0).round() as i32);
    Ok(audio)
}

fn fetch(agent: &Agent, resolved: &Resolved, playlist: Option<&str>, saving: &Saving) -> Result<Audio> {
    let user_agent = resolved.user_agent.as_str();
    let get = |url: &str, limit: u64| hls::fetch(agent, url, user_agent, limit, "segmen audio");
    let Some(playlist) = playlist else {
        let length = resolved.format.content_length.ok_or(Error::NoAudioFormat)?;
        let part = |from: u64, to: u64| fetch_range(agent, &resolved.format.url, user_agent, from, to);
        let duration = Duration::from_millis(resolved.format.duration_ms.unwrap_or(0));
        return whole(length, duration, part, saving);
    };
    let list = patiently(|| get(playlist, hls::MAX_PLAYLIST))?;
    let list = String::from_utf8(list).map_err(|_| Error::Parse("daftar HLS bukan teks".to_owned()))?;
    in_segments(&hls::segments(&list, playlist), |url| get(url, MAX_SEGMENT), saving)
}

/// Lagu dari potongan-potongan `list`, yang diambil dengan `get`.
fn in_segments(list: &[hls::Segment], get: impl Fn(&str) -> Result<Vec<u8>> + Sync, saving: &Saving) -> Result<Audio> {
    if list.is_empty() {
        return Err(Error::Parse("daftar audio HLS kosong".to_owned()));
    }
    let contents = Contents { length: 0, loudness: None, segments: Vec::with_capacity(list.len()) };
    let mut audio = Audio { contents, data: Vec::new() };
    let gone = || Error::Io(io::Error::other("pengambilnya berhenti mendadak"));
    let fetch = |segment: &hls::Segment| patiently(|| get(&segment.url));
    for (index, group) in list.chunks(AT_ONCE).enumerate() {
        saving.step(index * AT_ONCE, list.len())?;
        let fetched: Vec<Result<Vec<u8>>> = thread::scope(|scope| {
            let running: Vec<_> = group.iter().map(|segment| scope.spawn(|| fetch(segment))).collect();
            running.into_iter().map(|work| work.join().unwrap_or_else(|_| Err(gone()))).collect()
        });
        for (segment, bytes) in group.iter().zip(fetched) {
            keep(&mut audio, segment.seconds, &bytes?)?;
        }
    }
    saving.step(list.len(), list.len())?;
    Ok(audio)
}

/// Menambahkan satu potongan sepanjang `seconds` detik ke belakang `audio`.
fn keep(audio: &mut Audio, seconds: f64, bytes: &[u8]) -> Result<()> {
    if !hls::starts_with_adts(hls::strip_id3(bytes)) {
        return Err(Error::Parse("segmen HLS bukan audio AAC berformat ADTS".to_owned()));
    }
    if audio.data.len() as u64 + bytes.len() as u64 > MAX_SONG {
        return Err(too_long());
    }
    let length = Duration::from_secs_f64(seconds).as_micros() as u64;
    audio.contents.length += length;
    audio.contents.segments.push((length, bytes.len() as u64));
    audio.data.extend_from_slice(bytes);
    Ok(())
}

/// Lagu dari satu berkas MP4 sepanjang `length` byte. `get` mengambil byte dari
/// awal sampai akhir yang disebut, tidak termasuk akhirnya.
fn whole(length: u64, duration: Duration, get: impl Fn(u64, u64) -> Result<Vec<u8>>, saving: &Saving) -> Result<Audio> {
    if length > MAX_SONG {
        return Err(too_long());
    }
    let parts = length.div_ceil(RANGE) as usize;
    let mut data = Vec::with_capacity(length as usize);
    while (data.len() as u64) < length {
        saving.step(data.len() / RANGE as usize, parts)?;
        let from = data.len() as u64;
        let bytes = patiently(|| get(from, (from + RANGE).min(length)))?;
        if bytes.is_empty() {
            return Err(Error::Network("berkas audionya berhenti di tengah jalan".to_owned()));
        }
        data.extend_from_slice(&bytes);
    }
    saving.step(parts, parts)?;
    let contents = Contents { length: duration.as_micros() as u64, loudness: None, segments: Vec::new() };
    Ok(Audio { contents, data })
}

fn too_long() -> Error {
    Error::Decode("lagunya terlalu panjang untuk disimpan".to_owned())
}

/// Menjalankan `ask`, dan mengulanginya kalau gagalnya karena jaringan.
fn patiently<T>(ask: impl Fn() -> Result<T>) -> Result<T> {
    for pause in PAUSES {
        match ask() {
            Err(Error::Network(_) | Error::Io(_) | Error::Status { code: 500..=599, .. }) => thread::sleep(pause),
            answer => return answer,
        }
    }
    ask()
}

fn fetch_range(agent: &Agent, url: &str, user_agent: &str, from: u64, to: u64) -> Result<Vec<u8>> {
    let mut response = agent
        .get(url)
        .config()
        .timeout_recv_response(Some(hls::RESPONSE_TIMEOUT))
        .timeout_recv_body(Some(hls::BODY_TIMEOUT))
        .build()
        .header("User-Agent", user_agent)
        .header("Range", format!("bytes={from}-{}", to - 1))
        .call()?;
    let code = response.status().as_u16();
    if code != 206 {
        return Err(Error::Status { code, what: AUDIO_FILE });
    }
    let mut bytes = Vec::new();
    response.body_mut().as_reader().take(to - from).read_to_end(&mut bytes)?;
    Ok(bytes)
}

/// Audio yang disimpan sebagai sumber yang siap diputar.
#[cfg(feature = "playback")]
pub fn source(audio: Audio) -> Result<crate::decode::AudioSource> {
    use crate::decode::AudioSource;
    let Audio { contents, mut data } = audio;
    let duration = contents.duration();
    let source = if contents.segments.is_empty() {
        AudioSource::open(Box::new(io::Cursor::new(data)))?
    } else {
        // Sama seperti potongan yang diunduh: tanpa tanda ID3, lalu dirapatkan.
        let (mut at, mut end) = (0, 0);
        for (_, length) in &contents.segments {
            let next = at + *length as usize;
            let sound = hls::strip_id3(data.get(at..next).ok_or_else(|| broken("audionya terpotong"))?).len();
            data.copy_within(next - sound..next, end);
            (at, end) = (next, end + sound);
        }
        data.truncate(end);
        AudioSource::open_as(Box::new(io::Cursor::new(data)), "aac")?
    };
    Ok(source.with_duration(duration))
}

#[cfg(test)]
mod tests {
    use super::*;

    const KEY: Key = [7; 32];
    const START: [u8; 8] = [1, 2, 3, 4, 5, 6, 7, 8];

    /// Potongan HLS karangan ke-`index`: tanda ID3 kosong, lalu isi yang diawali
    /// kata penyelaras ADTS.
    fn segment(index: usize) -> Vec<u8> {
        let mut bytes = b"ID3\x04\x00\x00\x00\x00\x00\x00".to_vec();
        bytes.extend_from_slice(&[0xFF, 0xF1]);
        bytes.extend((0..30_000 + 700 * index).map(|at| (at * 31 + index * 7) as u8));
        bytes
    }

    fn sample() -> Audio {
        let lengths = [5_000_000, 5_000_000, 4_992_290, 5_015_510, 2_500_000];
        let data: Vec<Vec<u8>> = (0..lengths.len()).map(segment).collect();
        let segments = lengths.iter().zip(&data).map(|(length, bytes)| (*length, bytes.len() as u64)).collect();
        let contents = Contents { length: lengths.iter().sum(), loudness: Some(-712), segments };
        Audio { contents, data: data.concat() }
    }

    fn sealed(audio: &Audio) -> Vec<u8> {
        let mut sealed = Vec::new();
        seal(&mut sealed, &KEY, START, audio).unwrap();
        sealed
    }

    #[test]
    fn a_locked_song_opens_only_with_its_key() {
        let audio = sample();
        assert!(audio.data.len() > 2 * PART, "contohnya lebih dari dua bagian");
        let sealed = sealed(&audio);
        assert_eq!(open(&KEY, sealed.clone()).unwrap(), audio);
        assert_eq!(audio.contents.loudness_db(), Some(-7.12));
        // Isinya tidak terbaca di berkasnya.
        let start = &audio.data[..64];
        assert!(!sealed.windows(start.len()).any(|window| window == start));

        assert!(open(&[8; 32], sealed.clone()).is_err(), "kunci perangkat lain");
        for at in [2, 6, 15, HEADER + 5, HEADER + PART + TAG + 9, sealed.len() - 1] {
            let mut changed = sealed.clone();
            changed[at] ^= 1;
            assert!(open(&KEY, changed).is_err(), "byte {at} diubah");
        }
        for length in [0, 3, HEADER, HEADER + PART, sealed.len() - 1, HEADER + 2 * (PART + TAG)] {
            assert!(open(&KEY, sealed[..length].to_vec()).is_err(), "dipotong di {length}");
        }
        // Dua bagian yang ditukar tempatnya juga ditolak.
        let mut swapped = sealed.clone();
        let (first, second) = swapped[HEADER..].split_at_mut(PART + TAG);
        first.swap_with_slice(&mut second[..PART + TAG]);
        assert!(open(&KEY, swapped).is_err());
    }

    #[test]
    fn audio_that_ends_on_a_part_is_kept_whole() {
        // Isi yang tepat sekian bagian, kurang satu byte, dan lebih satu.
        let contents = Contents { length: 1, loudness: None, segments: Vec::new() };
        let front = 4 + serde_json::to_vec(&contents).unwrap().len();
        for size in [PART - 1, PART, PART + 1, 2 * PART] {
            let data = (0..size - front).map(|at| (at * 13) as u8).collect();
            let audio = Audio { contents: contents.clone(), data };
            let sealed = sealed(&audio);
            assert_eq!(sealed.len(), HEADER + size + size.div_ceil(PART) * TAG);
            assert_eq!(open(&KEY, sealed).unwrap(), audio);
        }
        let empty = Audio { contents, data: Vec::new() };
        assert_eq!(open(&KEY, sealed(&empty)).unwrap(), empty);
    }

    #[test]
    fn file_names_are_safe_everywhere() {
        let name = file_name("dQw4w9WgXcQ");
        assert!(name.len() == 32 && name.bytes().all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f')), "{name}");
        assert_eq!(name, file_name("dQw4w9WgXcQ"));
        assert_ne!(name, file_name("dqw4w9wgxcq"), "di Windows, huruf besar dan kecil sama saja");
    }

    #[test]
    fn every_song_is_locked_differently() {
        let folder = std::env::temp_dir().join(format!("bftx-musik-offline-{}", std::process::id()));
        let path = folder.join("satu.lagu");
        let audio = sample();
        let size = save(&path, &KEY, &audio).unwrap();
        let first = fs::read(&path).unwrap();
        assert_eq!(size, first.len() as u64);
        assert_eq!(load(&path, &KEY).unwrap(), audio);
        save(&path, &KEY, &audio).unwrap();
        assert_ne!(fs::read(&path).unwrap(), first);
        assert_eq!(fs::read_dir(&folder).unwrap().count(), 1, "berkas sementaranya tidak tertinggal");
        assert_ne!(new_key().unwrap(), new_key().unwrap());
        fs::remove_dir_all(&folder).unwrap();
        assert!(matches!(load(&path, &KEY), Err(Error::Io(_))));
    }

    /// Berkas contoh yang juga dibuka uji Android, supaya keduanya membaca
    /// susunan yang sama.
    const SAMPLE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../android/app/src/test/resources/contoh.lagu");

    #[test]
    fn android_reads_the_same_file() {
        let hint = "jalankan `cargo test -p bftx-musik-core --lib -- --ignored write_the_offline_sample`";
        let kept = fs::read(SAMPLE).unwrap_or_default();
        assert!(kept == sealed(&sample()), "contohnya bukan dari susunan yang sekarang, {hint}");
    }

    #[test]
    #[ignore = "menulis ulang contoh untuk uji Android"]
    fn write_the_offline_sample() {
        fs::create_dir_all(Path::new(SAMPLE).parent().unwrap()).unwrap();
        fs::write(SAMPLE, sealed(&sample())).unwrap();
    }

    fn list(count: usize) -> Vec<hls::Segment> {
        (0..count).map(|index| hls::Segment { url: index.to_string(), seconds: 5.0 }).collect()
    }

    #[test]
    fn segments_are_kept_as_they_came() {
        let saving = Saving::default();
        let get = |url: &str| {
            // Yang diminta bersamaan tidak selesai menurut urutannya.
            let index: usize = url.parse().unwrap();
            thread::sleep(Duration::from_millis([8, 1, 4][index % 3]));
            Ok(segment(index))
        };
        let audio = in_segments(&list(7), get, &saving).unwrap();
        assert_eq!(audio.contents.duration(), Duration::from_secs(35));
        assert_eq!(audio.data, (0..7).flat_map(segment).collect::<Vec<u8>>());
        assert_eq!(audio.contents.segments[2], (5_000_000, segment(2).len() as u64));
        assert_eq!(saving.fraction(), 1.0);

        assert!(in_segments(&[], |_| Ok(segment(0)), &saving).is_err());
        assert!(in_segments(&list(1), |_| Ok(b"<html>".to_vec()), &saving).is_err(), "bukan audio");
        let refused = |_: &str| Err(Error::Status { code: 403, what: "segmen audio" });
        assert!(matches!(in_segments(&list(2), refused, &saving), Err(Error::Status { code: 403, .. })));
    }

    #[test]
    fn saving_can_be_stopped() {
        let saving = Saving::default();
        let asked = AtomicU32::new(0);
        let get = |url: &str| {
            asked.fetch_add(1, Ordering::Relaxed);
            if url == "1" {
                saving.stop();
            }
            Ok(segment(0))
        };
        let stopped = in_segments(&list(9), get, &saving);
        assert!(matches!(stopped, Err(Error::Io(err)) if err.kind() == io::ErrorKind::Interrupted));
        assert_eq!(asked.into_inner() as usize, AT_ONCE);
    }

    #[test]
    fn errors_say_whether_to_try_again() {
        let unplayable = |status: &str| Error::Unplayable { status: status.to_owned(), reason: String::new() };
        let expected = [
            (Error::Network("putus".to_owned()), Trouble::Offline),
            (Error::Status { code: 403, what: "segmen audio" }, Trouble::Refused),
            (unplayable("LOGIN_REQUIRED"), Trouble::Refused),
            (unplayable("UNPLAYABLE"), Trouble::Never),
            (Error::NoAudioFormat, Trouble::Never),
        ];
        let saving = Saving::default();
        for (err, trouble) in expected {
            assert_eq!(saving.trouble(err), trouble);
        }
        saving.answered();
        assert_eq!(saving.trouble(Error::Network("putus".to_owned())), Trouble::Cut);
        assert_eq!(saving.trouble(Error::Status { code: 403, what: "segmen audio" }), Trouble::Refused);
    }

    #[test]
    fn a_whole_file_is_fetched_in_ranges() {
        let length = 2 * RANGE + 1234;
        let get = |from: u64, to: u64| {
            assert!(to <= length && to - from <= RANGE);
            Ok((from..to).map(|at| at as u8).collect())
        };
        let minutes = Duration::from_secs(180);
        let audio = whole(length, minutes, get, &Saving::default()).unwrap();
        assert_eq!(audio.data.len() as u64, length);
        assert!(audio.data.iter().enumerate().all(|(at, byte)| *byte == at as u8));
        assert_eq!(audio.contents, Contents { length: 180_000_000, loudness: None, segments: Vec::new() });
        assert!(whole(MAX_SONG + 1, minutes, get, &Saving::default()).is_err());
        assert!(whole(10, minutes, |_, _| Ok(Vec::new()), &Saving::default()).is_err(), "berhenti di tengah");
    }
}
