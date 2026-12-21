//! Audio HLS dari YouTube: lagu dikirim sebagai daftar segmen pendek.
//!
//! Jawaban `player` untuk klien visionOS membawa alamat daftar HLS selain
//! alamat berkas utuh. Pada sebagian sesi, server menolak berkas utuh setelah
//! sekitar 1 MiB, tetapi segmen HLS-nya tetap dilayani. Audio HLS YouTube
//! berbentuk "packed audio" Apple: tiap segmen diawali tanda ID3 berisi waktu,
//! lalu bingkai AAC berformat ADTS.
//!
//! Di sini segmen diunduh berurutan, tanda ID3-nya dibuang, dan sisanya
//! disambung menjadi satu aliran ADTS yang bisa dibaca dan dilompati seperti
//! berkas biasa. Aliran itu dibaca symphonia dengan pembaca ADTS-nya.

use std::io::{self, Read, Seek, SeekFrom};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::thread;
use std::time::{Duration, Instant};

use symphonia::core::io::MediaSource;
use ureq::Agent;

use crate::error::{Error, Result};
use crate::stream::{Progress, Tracker};

/// itag audio AAC-LC dalam daftar HLS, kembaran itag 140 berkas utuh. itag 233
/// (HE-AAC) tidak bisa didekode symphonia.
const AUDIO_ITAG: &str = "234";
/// Batas menunggu data sebelum pembacaan dianggap gagal.
const READ_TIMEOUT: Duration = Duration::from_secs(40);
const RESPONSE_TIMEOUT: Duration = Duration::from_secs(8);
const BODY_TIMEOUT: Duration = Duration::from_secs(15);
/// Jeda sebelum mencoba lagi segmen yang gagal, berlipat dua sampai batasnya.
const RETRY_FIRST: Duration = Duration::from_millis(400);
const RETRY_MAX: Duration = Duration::from_secs(5);
/// Daftar dan segmen yang lebih besar dari ini ditolak.
const MAX_PLAYLIST: u64 = 2 * 1024 * 1024;
const MAX_SEGMENT: u64 = 8 * 1024 * 1024;
/// Seluruh lagu ditampung di memori, paling banyak sebesar ini.
const MAX_TOTAL: usize = 512 * 1024 * 1024;

/// Satu segmen dari daftar HLS.
#[derive(Debug, Clone, PartialEq)]
pub struct Segment {
    pub url: String,
    /// Panjangnya menurut daftar, dalam detik.
    pub seconds: f64,
}

/// Alamat daftar audio AAC (itag 234) dari daftar utama HLS di `base`.
pub fn audio_playlist(master: &str, base: &str) -> Option<String> {
    master.lines().map(str::trim).find_map(|line| {
        let uri = match line.strip_prefix("#EXT-X-MEDIA:") {
            Some(attributes) => attribute(attributes, "URI")?,
            None if !line.is_empty() && !line.starts_with('#') => line.to_owned(),
            None => return None,
        };
        has_itag(&uri, AUDIO_ITAG).then(|| resolve(base, &uri))
    })
}

/// Segmen-segmen daftar media HLS di `base`, berurutan. Daftar berbentuk lain
/// (dengan segmen awal `#EXT-X-MAP` atau potongan byte) tidak dikenali dan
/// menghasilkan daftar kosong.
pub fn segments(media: &str, base: &str) -> Vec<Segment> {
    if media.contains("#EXT-X-MAP") || media.contains("#EXT-X-BYTERANGE") {
        return Vec::new();
    }
    let mut seconds = None;
    let mut list = Vec::new();
    for line in media.lines().map(str::trim) {
        if let Some(rest) = line.strip_prefix("#EXTINF:") {
            seconds = rest.split(',').next().and_then(|value| value.trim().parse::<f64>().ok());
        } else if !line.is_empty() && !line.starts_with('#') {
            list.push(Segment { url: resolve(base, line), seconds: seconds.take().unwrap_or(0.0).max(0.0) });
        }
    }
    list
}

/// Isi segmen tanpa tanda ID3 di depannya. Tanda yang rusak membuat isinya
/// dianggap kosong.
pub fn strip_id3(segment: &[u8]) -> &[u8] {
    let mut rest = segment;
    while rest.len() >= 10 && &rest[..3] == b"ID3" {
        let size = rest[6..10].iter().fold(0usize, |total, byte| (total << 7) | usize::from(byte & 0x7F));
        let footer = if rest[5] & 0x10 != 0 { 10 } else { 0 };
        let Some(rest_after) = rest.get(10 + size + footer..) else { return &[] };
        rest = rest_after;
    }
    rest
}

/// Benar kalau `data` diawali kata penyelaras bingkai ADTS.
fn starts_with_adts(data: &[u8]) -> bool {
    data.len() >= 2 && data[0] == 0xFF && data[1] & 0xF0 == 0xF0
}

/// Nilai `name` dari daftar atribut HLS seperti `TYPE=AUDIO,URI="..."`.
fn attribute(list: &str, name: &str) -> Option<String> {
    let mut rest = list;
    while !rest.is_empty() {
        let (key, after) = rest.split_once('=')?;
        let (value, next) = match after.strip_prefix('"') {
            Some(quoted) => {
                let (value, tail) = quoted.split_once('"')?;
                (value, tail.strip_prefix(',').unwrap_or(tail))
            }
            None => after.split_once(',').unwrap_or((after, "")),
        };
        if key.trim() == name {
            return Some(value.to_owned());
        }
        rest = next;
    }
    None
}

/// Benar kalau alamat `uri` meminta itag `itag`, baik di jalurnya
/// (`/itag/234/`) maupun di kuerinya (`itag=234`).
fn has_itag(uri: &str, itag: &str) -> bool {
    let path = format!("/itag/{itag}");
    let query = format!("itag={itag}");
    uri.match_indices(&path).any(|(at, found)| matches!(uri[at + found.len()..].chars().next(), None | Some('/')))
        || uri.match_indices(&query).any(|(at, found)| {
            matches!(uri[..at].chars().last(), Some('?') | Some('&'))
                && matches!(uri[at + found.len()..].chars().next(), None | Some('&'))
        })
}

/// Alamat lengkap untuk `uri` yang tertulis di daftar di alamat `base`.
fn resolve(base: &str, uri: &str) -> String {
    if uri.starts_with("https://") || uri.starts_with("http://") {
        return uri.to_owned();
    }
    let origin_end =
        base.find("://").map(|scheme| scheme + 3).and_then(|from| base[from..].find('/').map(|at| from + at));
    match (uri.strip_prefix('/'), origin_end) {
        (Some(path), Some(end)) => format!("{}/{path}", &base[..end]),
        _ => {
            let folder = base.split('?').next().unwrap_or(base);
            let folder = folder.rsplit_once('/').map_or(folder, |(folder, _)| folder);
            format!("{folder}/{uri}")
        }
    }
}

struct State {
    /// Aliran ADTS yang sudah terkumpul.
    data: Vec<u8>,
    /// Segmen yang sudah terunduh.
    done: usize,
    /// Semua segmen sudah terunduh.
    finished: bool,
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
        let mut response = self
            .agent
            .get(url)
            .config()
            .timeout_recv_response(Some(RESPONSE_TIMEOUT))
            .timeout_recv_body(Some(BODY_TIMEOUT))
            .build()
            .header("User-Agent", self.user_agent.as_str())
            .call()?;
        let code = response.status().as_u16();
        if code != 200 {
            return Err(Error::Status { code, what });
        }
        let mut bytes = Vec::new();
        response.body_mut().as_reader().take(limit + 1).read_to_end(&mut bytes)?;
        if bytes.len() as u64 > limit {
            return Err(Error::Parse(format!("{what} terlalu besar")));
        }
        Ok(bytes)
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

    const BASE: &str = "https://manifest.contoh.test/api/manifest/hls_variant/id/abc/file/index.m3u8";

    #[test]
    fn picks_the_aac_audio_playlist() {
        let master = "#EXTM3U\n\
            #EXT-X-MEDIA:URI=\"https://manifest.contoh.test/hls_playlist/itag/233/file/index.m3u8\",TYPE=AUDIO,GROUP-ID=\"233\",NAME=\"Default\"\n\
            #EXT-X-MEDIA:URI=\"https://manifest.contoh.test/hls_playlist/itag/234/file/index.m3u8\",TYPE=AUDIO,GROUP-ID=\"234\",NAME=\"Default, kualitas\"\n\
            #EXT-X-STREAM-INF:BANDWIDTH=300000,CODECS=\"mp4a.40.2,avc1.4d400c\",AUDIO=\"234\"\n\
            https://manifest.contoh.test/hls_playlist/itag/160/file/index.m3u8\n";
        assert_eq!(
            audio_playlist(master, BASE).as_deref(),
            Some("https://manifest.contoh.test/hls_playlist/itag/234/file/index.m3u8")
        );
        // itag 2340 bukan itag 234.
        assert_eq!(audio_playlist("#EXTM3U\nhttps://contoh.test/itag/2340/index.m3u8\n", BASE), None);
        // Alamat relatif dan itag di kueri.
        assert_eq!(
            audio_playlist("#EXTM3U\n/hls_playlist/a.m3u8?itag=234&x=1\n", BASE).as_deref(),
            Some("https://manifest.contoh.test/hls_playlist/a.m3u8?itag=234&x=1")
        );
    }

    #[test]
    fn reads_segments_with_their_lengths() {
        let media = "#EXTM3U\n#EXT-X-TARGETDURATION:10\n#EXTINF:5.0,\nhttps://rr.contoh.test/sq/0/file/seg.ts\n\
            #EXTINF:4.5,\nseg-1.ts\n#EXT-X-ENDLIST\n";
        let list = segments(media, "https://rr.contoh.test/dir/index.m3u8?x=1");
        assert_eq!(list.len(), 2);
        assert_eq!(list[0], Segment { url: "https://rr.contoh.test/sq/0/file/seg.ts".to_owned(), seconds: 5.0 });
        assert_eq!(list[1].url, "https://rr.contoh.test/dir/seg-1.ts");
        assert!((list[1].seconds - 4.5).abs() < 1e-9);
        // Bentuk lain tidak dikenali.
        assert!(segments("#EXTM3U\n#EXT-X-MAP:URI=\"init.mp4\"\n#EXTINF:5,\na.m4s\n", BASE).is_empty());
    }

    #[test]
    fn strips_id3_tags() {
        let frame = [0xFF, 0xF1, 0x50, 0x80, 0x01, 0x3F, 0xFC, 0xDE];
        // Tanda ID3 dengan isi 5 byte (ukuran syncsafe), lalu satu bingkai.
        let mut segment = b"ID3\x04\x00\x00\x00\x00\x00\x05".to_vec();
        segment.extend_from_slice(b"isi..");
        segment.extend_from_slice(&frame);
        assert_eq!(strip_id3(&segment), &frame);
        assert!(starts_with_adts(strip_id3(&segment)));
        // Tanpa tanda: apa adanya. Tanda yang ukurannya melewati isi: kosong.
        assert_eq!(strip_id3(&frame), &frame);
        assert!(strip_id3(b"ID3\x04\x00\x00\x00\x00\x7F\x7F").is_empty());
        assert!(!starts_with_adts(b"ID3"));
    }

    #[test]
    fn attributes_with_quotes_and_commas() {
        let list = "TYPE=AUDIO,GROUP-ID=\"234\",NAME=\"Default, kualitas\",URI=\"https://a.test/x,y\"";
        assert_eq!(attribute(list, "NAME").as_deref(), Some("Default, kualitas"));
        assert_eq!(attribute(list, "URI").as_deref(), Some("https://a.test/x,y"));
        assert_eq!(attribute(list, "TYPE").as_deref(), Some("AUDIO"));
        assert_eq!(attribute(list, "BANDWIDTH"), None);
    }

    #[test]
    fn reader_waits_for_segments_and_knows_its_end() {
        let shared = Arc::new(Shared {
            segments: 2,
            state: Mutex::new(State {
                data: vec![1, 2, 3],
                done: 1,
                finished: false,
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
