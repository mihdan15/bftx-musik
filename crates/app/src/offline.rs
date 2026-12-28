//! Lagu offline: yang disimpan lewat tombol Simpan offline, untuk didengar
//! tanpa internet.
//!
//! Semuanya di `offline` di folder data: daftarnya (`daftar.json`), kunci
//! berkas lagunya (`kunci.bin`, dienkripsi dengan DPAPI), dan untuk tiap lagu
//! audionya yang terkunci (lihat [`bftx_musik_core::offline`]), liriknya, dan
//! sampulnya. Lagu yang diminta bersamaan disimpan satu per satu.

use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock, PoisonError};
use std::time::{Duration, Instant};
use std::{fs, thread};

use bftx_musik_core::lyrics::Found;
use bftx_musik_core::model::Song;
use bftx_musik_core::offline::{self, Audio, Key, Saving};
use bftx_musik_core::player::Loaded;
use bftx_musik_core::{Engine, images};
use serde::{Deserialize, Serialize};

use crate::store::Store;
use crate::vault;

pub use bftx_musik_core::offline::{LIMIT, Trouble};

const FOLDER: &str = "offline";
const LIST: &str = "daftar.json";
const KEY: &str = "kunci.bin";
/// Akhiran berkas audio, lirik, dan sampul.
const SONG: &str = "lagu";
const LYRICS: &str = "lirik";
const COVER: &str = "gambar";
/// Akhiran berkas yang belum selesai ditulis.
const UNFINISHED: &str = "tmp";

/// Jeda antar lagu yang disimpan, supaya permintaannya tidak beruntun.
const BETWEEN: Duration = Duration::from_secs(2);
/// Jeda sebelum mencoba lagi selama tidak ada internet, supaya lagunya cepat
/// tersimpan begitu internetnya kembali.
const UNREACHED: Duration = Duration::from_secs(10);
/// Jeda sebelum lagu yang putus di tengah jalan atau ditolak dicoba lagi,
/// berlipat dua tiap kali gagal sampai [`LONGEST`].
const RETRY: Duration = Duration::from_secs(30);
const LONGEST: Duration = Duration::from_secs(5 * 60);
/// Lagu yang ditolak YouTube sebanyak ini tidak dicoba lagi.
const REFUSALS: u32 = 3;

/// Keadaan sebuah lagu.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Kept {
    No,
    /// Menunggu giliran atau menunggu internet.
    Waiting,
    /// Sedang diambil, dari 0 sampai 1.
    Saving(f32),
    Yes,
}

/// Lagu-lagu offline.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Offline {
    /// Semua lagunya, yang terakhir diminta lebih dulu.
    pub songs: Vec<Song>,
    /// ID lagu yang belum tersimpan, yang paling dulu diminta lebih dulu.
    pub waiting: Vec<String>,
    /// Kemajuan lagu pertama di `waiting` selama sedang diambil.
    #[serde(skip)]
    pub progress: Option<f32>,
}

impl Offline {
    pub fn of(&self, video_id: &str) -> Kept {
        match (self.waiting.iter().position(|id| id == video_id), self.progress) {
            (Some(0), Some(progress)) => Kept::Saving(progress),
            (Some(_), _) => Kept::Waiting,
            (None, _) if self.songs.iter().any(|song| song.video_id == video_id) => Kept::Yes,
            (None, _) => Kept::No,
        }
    }

    /// Ada lagu yang sudah bisa didengar tanpa internet.
    pub fn has_songs(&self) -> bool {
        self.songs.len() > self.waiting.len()
    }

    pub fn is_full(&self) -> bool {
        self.songs.len() >= LIMIT
    }

    /// Meminta `song` disimpan.
    pub fn ask(&mut self, song: Song) {
        if self.of(&song.video_id) == Kept::No {
            self.waiting.push(song.video_id.clone());
            self.songs.insert(0, song);
        }
    }

    /// Lagu yang disimpan berikutnya.
    pub fn next(&self) -> Option<&Song> {
        let next = self.waiting.first()?;
        self.songs.iter().find(|song| song.video_id == *next)
    }

    /// Lagu `video_id` sudah tersimpan.
    pub fn kept(&mut self, video_id: &str) {
        self.waiting.retain(|id| id != video_id);
    }

    pub fn remove(&mut self, video_id: &str) -> Option<Song> {
        self.waiting.retain(|id| id != video_id);
        let at = self.songs.iter().position(|song| song.video_id == video_id)?;
        Some(self.songs.remove(at))
    }

    /// Membatalkan semua yang belum tersimpan.
    pub fn stop_waiting(&mut self) {
        let waiting = std::mem::take(&mut self.waiting);
        self.songs.retain(|song| !waiting.contains(&song.video_id));
    }
}

/// Yang dilakukan sesudah sebuah penyimpanan berakhir.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    Kept,
    /// Lagu yang sama dicoba lagi nanti.
    Again,
    /// Lagunya tidak dicoba lagi.
    Dropped,
    /// Tidak ada lagu yang bisa ditulis ke folder datanya.
    NoRoom,
}

/// Giliran menyimpan: satu lagu sekali jalan, dengan jeda di antaranya.
#[derive(Debug)]
pub struct Turns {
    running: Option<Arc<Saving>>,
    /// Nomor penyimpanan yang terakhir. Hasil nomor lain dilewati.
    number: u64,
    /// Kapan lagu berikutnya boleh diambil.
    due: Instant,
    /// Berapa kali lagu ini gagal, dan berapa di antaranya ditolak YouTube.
    failures: u32,
    refusals: u32,
}

impl Turns {
    /// Lagu pertama boleh diambil mulai `due`.
    pub fn starting(due: Instant) -> Turns {
        Turns { running: None, number: 0, due, failures: 0, refusals: 0 }
    }

    /// Sisa jeda sebelum lagu berikutnya boleh diambil. Kosong selama masih ada
    /// yang diambil.
    pub fn wait(&self, now: Instant) -> Option<Duration> {
        self.running.is_none().then(|| self.due.saturating_duration_since(now))
    }

    pub fn progress(&self) -> Option<f32> {
        self.running.as_ref().map(|saving| saving.fraction())
    }

    pub fn start(&mut self) -> (u64, Arc<Saving>) {
        self.number += 1;
        let saving = Arc::new(Saving::default());
        self.running = Some(Arc::clone(&saving));
        (self.number, saving)
    }

    /// Menghentikan yang sedang diambil, supaya lagu sesudahnya mendapat
    /// giliran.
    pub fn stop(&mut self, now: Instant) {
        if let Some(saving) = self.running.take() {
            saving.stop();
        }
        self.due = self.due.min(now + BETWEEN);
        (self.failures, self.refusals) = (0, 0);
    }

    /// Lagu yang menunggu internet langsung dicoba lagi.
    pub fn hurry(&mut self, now: Instant) {
        self.due = self.due.min(now);
        self.failures = 0;
    }

    /// Penyimpanan nomor `number` berakhir. Kosong kalau penyimpanan itu sudah
    /// dihentikan.
    pub fn ended(&mut self, number: u64, outcome: Result<(), Trouble>, now: Instant) -> Option<Verdict> {
        if number != self.number {
            return None;
        }
        self.running.take()?;
        let verdict = match outcome {
            Ok(()) => Verdict::Kept,
            Err(Trouble::Offline | Trouble::Cut) => Verdict::Again,
            Err(Trouble::Refused) if self.refusals + 1 < REFUSALS => {
                self.refusals += 1;
                Verdict::Again
            }
            Err(Trouble::Refused | Trouble::Never) => Verdict::Dropped,
            Err(Trouble::Disk) => Verdict::NoRoom,
        };
        if outcome == Err(Trouble::Offline) {
            self.due = now + UNREACHED;
        } else if verdict == Verdict::Again {
            self.due = now + (RETRY * 2u32.pow(self.failures.min(8))).min(LONGEST);
            self.failures += 1;
        } else {
            self.due = now + BETWEEN;
            (self.failures, self.refusals) = (0, 0);
        }
        Some(verdict)
    }
}

/// Berkas-berkas lagu offline. Dibaca juga dari utas pemutar dan utas gambar.
pub struct Files {
    store: Store,
    /// Kunci berkas lagunya. Kosong sebelum ada lagu yang disimpan, dan kalau
    /// kuncinya milik komputer atau akun Windows lain.
    key: OnceLock<Key>,
    making_key: Mutex<()>,
}

impl Files {
    /// Lagu offline di folder data `store`.
    pub fn open(store: &Store) -> Files {
        let store = store.inside(FOLDER);
        let key = OnceLock::new();
        let sealed = store.folder().and_then(|folder| fs::read(folder.join(KEY)).ok());
        if let Some(found) = sealed.and_then(|sealed| Key::try_from(vault::unprotect(&sealed).ok()?).ok()) {
            let _ = key.set(found);
        }
        let files = Files { store, key, making_key: Mutex::new(()) };
        // Sisa penyimpanan yang terputus karena aplikasinya ditutup.
        files.clear(|_, kind| kind == UNFINISHED);
        files
    }

    /// Daftar lagunya, tanpa lagu yang berkasnya tidak bisa dibuka lagi.
    pub fn load(&self) -> Offline {
        let mut offline: Offline = self.store.load(LIST);
        let readable = self.key.get().is_some();
        offline.songs.retain(|song| {
            offline.waiting.contains(&song.video_id)
                || readable && self.path(&song.video_id, SONG).is_some_and(|path| path.is_file())
        });
        offline.waiting.retain(|id| offline.songs.iter().any(|song| song.video_id == *id));
        offline
    }

    pub fn save(&self, offline: &Offline) {
        // Kalau gagal, lagu yang baru diminta hanya tidak diingat lain kali.
        let _ = self.store.save(LIST, offline);
    }

    /// Lagu `video_id` yang siap diputar, kalau tersimpan.
    pub fn song(&self, video_id: &str) -> Option<Loaded> {
        let audio = offline::load(&self.path(video_id, SONG)?, self.key.get()?).ok()?;
        let loudness_db = audio.contents.loudness_db();
        Some(Loaded { source: offline::source(audio).ok()?, progress: None, loudness_db })
    }

    /// Lirik lagu `video_id`, kalau tersimpan.
    pub fn lyrics(&self, video_id: &str) -> Option<Found> {
        serde_json::from_slice(&fs::read(self.path(video_id, LYRICS)?).ok()?).ok()
    }

    /// Gambar di `url`: sampul yang tersimpan kalau cukup besar, selain itu
    /// dari `fetch`. Kalau `fetch` gagal, sampul yang tersimpan tetap dipakai.
    pub fn picture(&self, url: &str, fetch: impl FnOnce(&str) -> Result<Vec<u8>, String>) -> Result<Vec<u8>, String> {
        let kept = || fs::read(self.path(&images::name_of(url), COVER)?).ok();
        let large = images::side_of(url).is_some_and(|side| side > offline::COVER);
        if let Some(bytes) = (!large).then(kept).flatten() {
            return Ok(bytes);
        }
        fetch(url).or_else(|err| kept().ok_or(err))
    }

    /// Mengambil `song` dan menyimpannya bersama gambar di `covers` dan
    /// liriknya. `lyrics` lirik yang sudah ada. Menunggu jaringan.
    pub fn keep(
        &self,
        engine: &Engine,
        song: &Song,
        covers: &[String],
        lyrics: Option<Found>,
        saving: &Saving,
    ) -> Result<(), Trouble> {
        let audio = thread::scope(|scope| {
            scope.spawn(|| covers.iter().for_each(|url| self.keep_cover(engine, url)));
            engine.download(&song.video_id, saving)
        })
        .map_err(|err| saving.trouble(err))?;
        self.put(&song.video_id, &audio)?;
        // Tanpa lirik pun lagunya sudah bisa didengar.
        let length = Some(audio.contents.duration()).filter(|length| !length.is_zero());
        let found = lyrics.or_else(|| engine.lyrics(song, length).ok().flatten());
        if let Some(bytes) = found.and_then(|found| serde_json::to_vec(&found).ok()) {
            self.write(&song.video_id, LYRICS, &bytes);
        }
        Ok(())
    }

    /// Menyimpan gambar di `url`, kalau belum tersimpan. Menunggu jaringan.
    pub fn keep_cover(&self, engine: &Engine, url: &str) {
        let name = images::name_of(url);
        if self.path(&name, COVER).is_none_or(|path| path.is_file()) {
            return;
        }
        let addresses = images::addresses(url, offline::COVER);
        if let Some(bytes) = addresses.iter().find_map(|address| engine.fetch_image(address).ok()) {
            self.write(&name, COVER, &bytes);
        }
    }

    /// Mengunci dan menulis `audio` lagu `video_id`.
    pub fn put(&self, video_id: &str, audio: &Audio) -> Result<(), Trouble> {
        let path = self.path(video_id, SONG).ok_or(Trouble::Disk)?;
        offline::save(&path, self.new_or_old_key()?, audio).map(|_| ()).map_err(|_| Trouble::Disk)
    }

    /// Menghapus berkas yang bukan milik `songs` atau gambar di `covers`.
    pub fn tidy(&self, songs: &[Song], covers: &[String]) {
        if self.key.get().is_none() {
            return;
        }
        let names = songs.iter().flat_map(|song| [SONG, LYRICS].map(|kind| file(&song.video_id, kind)));
        let names: HashSet<String> = names.chain(covers.iter().map(|url| file(&images::name_of(url), COVER))).collect();
        self.clear(|name, kind| [SONG, LYRICS, COVER].contains(&kind) && !names.contains(name));
    }

    /// Menghapus berkas yang nama dan akhirannya cocok dengan `unwanted`.
    fn clear(&self, unwanted: impl Fn(&str, &str) -> bool) {
        let Some(entries) = self.store.folder().and_then(|folder| fs::read_dir(folder).ok()) else { return };
        for entry in entries.flatten() {
            let name = entry.file_name();
            let Some((name, (_, kind))) = name.to_str().and_then(|name| Some((name, name.rsplit_once('.')?))) else {
                continue;
            };
            if unwanted(name, kind) {
                let _ = fs::remove_file(entry.path());
            }
        }
    }

    /// Kunci berkas lagunya, dibuat kalau belum ada.
    fn new_or_old_key(&self) -> Result<&Key, Trouble> {
        let _alone = self.making_key.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(key) = self.key.get() {
            return Ok(key);
        }
        let folder = self.store.folder().ok_or(Trouble::Disk)?;
        let key = offline::new_key().map_err(|_| Trouble::Disk)?;
        let sealed = vault::protect(&key).map_err(|_| Trouble::Disk)?;
        self.store.write(folder, KEY, &sealed, true).map_err(|_| Trouble::Disk)?;
        Ok(self.key.get_or_init(|| key))
    }

    fn path(&self, what: &str, kind: &str) -> Option<PathBuf> {
        Some(self.store.folder()?.join(file(what, kind)))
    }

    fn write(&self, what: &str, kind: &str, bytes: &[u8]) {
        if let Some(folder) = self.store.folder() {
            let _ = self.store.write(folder, &file(what, kind), bytes, false);
        }
    }
}

/// Nama berkas berjenis `kind` milik `what`.
fn file(what: &str, kind: &str) -> String {
    format!("{}.{kind}", offline::file_name(what))
}

#[cfg(test)]
mod tests {
    use bftx_musik_core::lyrics::{Lyrics, Source};
    use bftx_musik_core::offline::Contents;

    use super::*;

    const COVER_URL: &str = "https://lh3.googleusercontent.com/sampul=w120-h120-l90-rj";

    fn song(id: &str) -> Song {
        Song {
            video_id: id.to_owned(),
            title: format!("Lagu {id}"),
            artists: Vec::new(),
            album: None,
            duration_secs: Some(180),
            thumbnail: Some(COVER_URL.to_owned()),
            explicit: false,
        }
    }

    fn list(ids: &[&str]) -> Offline {
        let mut offline = Offline::default();
        ids.iter().for_each(|id| offline.ask(song(id)));
        offline
    }

    #[test]
    fn songs_are_kept_in_the_order_they_were_asked() {
        let mut offline = list(&["satu", "dua", "dua", "tiga"]);
        let shown = |offline: &Offline| offline.songs.iter().map(|song| song.video_id.clone()).collect::<Vec<_>>();
        assert_eq!(shown(&offline), ["tiga", "dua", "satu"]);
        assert_eq!(offline.next().unwrap().video_id, "satu");
        assert!(!offline.has_songs());

        offline.progress = Some(0.25);
        assert_eq!(["satu", "dua", "lain"].map(|id| offline.of(id)), [Kept::Saving(0.25), Kept::Waiting, Kept::No]);
        offline.kept("satu");
        offline.progress = None;
        assert_eq!((offline.of("satu"), offline.next().unwrap().video_id.as_str()), (Kept::Yes, "dua"));
        assert!(offline.has_songs());
        assert_eq!(shown(&offline), ["tiga", "dua", "satu"], "urutannya tidak berubah");

        offline.remove("tiga");
        offline.stop_waiting();
        assert_eq!((shown(&offline), offline.next()), (vec!["satu".to_owned()], None));
        assert!(offline.remove("satu").is_some() && offline.remove("satu").is_none());
    }

    #[test]
    fn there_is_a_limit() {
        let ids: Vec<String> = (0..LIMIT).map(|number| number.to_string()).collect();
        let mut offline = list(&ids.iter().map(String::as_str).collect::<Vec<_>>());
        assert!(offline.is_full());
        offline.remove("7");
        assert!(!offline.is_full());
    }

    #[test]
    fn failed_songs_wait_longer_each_time() {
        let now = Instant::now();
        let mut turns = Turns::starting(now);
        let mut fail = |trouble: Trouble| {
            let (number, _) = turns.start();
            assert_eq!(turns.wait(now), None, "satu lagu sekali jalan");
            let verdict = turns.ended(number, Err(trouble), now).unwrap();
            (verdict, turns.wait(now).unwrap().as_secs())
        };
        let waits: Vec<_> = (0..6).map(|_| fail(Trouble::Cut)).collect();
        assert_eq!(waits, [30, 60, 120, 240, 300, 300].map(|seconds| (Verdict::Again, seconds)));
        // Tanpa internet lagunya menunggu terus, dan jedanya tetap pendek.
        assert_eq!([(); 4].map(|()| fail(Trouble::Offline)), [(Verdict::Again, 10); 4]);
        assert_eq!(fail(Trouble::Cut), (Verdict::Again, 300));
        assert_eq!(fail(Trouble::Never), (Verdict::Dropped, 2));
        // Yang ditolak YouTube dicoba tiga kali.
        let refused = [(); 4].map(|()| fail(Trouble::Refused));
        let expected = [(Verdict::Again, 30), (Verdict::Again, 60), (Verdict::Dropped, 2), (Verdict::Again, 30)];
        assert_eq!(refused, expected);
        assert_eq!(fail(Trouble::Disk), (Verdict::NoRoom, 2));
    }

    #[test]
    fn a_stopped_song_is_not_waited_for() {
        let now = Instant::now();
        let mut turns = Turns::starting(now + Duration::from_secs(9));
        assert_eq!(turns.wait(now), Some(Duration::from_secs(9)));
        turns.hurry(now);
        assert_eq!(turns.wait(now), Some(Duration::ZERO));

        let (first, _) = turns.start();
        assert_eq!(turns.progress(), Some(0.0));
        turns.stop(now);
        assert_eq!((turns.progress(), turns.wait(now)), (None, Some(Duration::ZERO)));
        assert_eq!(turns.ended(first, Ok(()), now), None);
        let (second, _) = turns.start();
        assert_eq!(turns.ended(first, Ok(()), now), None, "hasil yang lama terlambat datang");
        assert_eq!(turns.ended(second, Ok(()), now), Some(Verdict::Kept));
        assert_eq!(turns.wait(now), Some(BETWEEN));
    }

    /// Simpanan di folder kosong, dihapus saat dilepas.
    #[cfg(windows)]
    struct Folder(Store);

    #[cfg(windows)]
    impl Folder {
        fn new(name: &str) -> Folder {
            let folder = std::env::temp_dir().join(format!("bftx-musik-offline-{name}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&folder);
            Folder(Store::at(folder))
        }

        fn files(&self) -> Vec<String> {
            let folder = self.0.folder().unwrap().join(FOLDER);
            let mut names: Vec<String> = fs::read_dir(folder)
                .into_iter()
                .flatten()
                .map(|entry| entry.unwrap().file_name().into_string().unwrap())
                .collect();
            names.sort();
            names
        }
    }

    #[cfg(windows)]
    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(self.0.folder().unwrap());
        }
    }

    #[cfg(windows)]
    fn audio() -> Audio {
        Audio { contents: Contents { length: 1, loudness: None, segments: Vec::new() }, data: vec![7; 100] }
    }

    #[cfg(windows)]
    #[test]
    fn songs_are_still_there_next_time() {
        let folder = Folder::new("lagi");
        let files = Files::open(&folder.0);
        assert_eq!(files.load(), Offline::default());
        assert!(folder.files().is_empty(), "belum ada apa-apa sebelum tombolnya dipakai");

        let mut offline = list(&["satu", "dua", "tiga"]);
        for id in ["satu", "dua"] {
            files.put(id, &audio()).unwrap();
            offline.kept(id);
        }
        files.save(&offline);
        let again = Files::open(&folder.0);
        assert_eq!(again.load(), offline, "termasuk yang masih menunggu");
        let path = again.path("dua", SONG).unwrap();
        assert_eq!(offline::load(&path, again.key.get().unwrap()).unwrap(), audio());

        // Sisa penyimpanan yang terputus tidak menumpuk.
        fs::write(path.with_extension("3.tmp"), b"separuh").unwrap();
        assert_eq!(Files::open(&folder.0).load(), offline);
        assert_eq!(folder.files().len(), 4, "daftar, kunci, dan dua lagu");

        // Berkas yang dihapus dari luar aplikasi keluar dari daftarnya.
        fs::remove_file(path).unwrap();
        offline.remove("dua");
        assert_eq!(Files::open(&folder.0).load(), offline);
    }

    #[cfg(windows)]
    #[test]
    fn songs_from_another_computer_are_not_listed() {
        let folder = Folder::new("asing");
        let files = Files::open(&folder.0);
        files.put("satu", &audio()).unwrap();
        let mut offline = list(&["satu", "dua"]);
        offline.kept("satu");
        files.save(&offline);
        let key = folder.0.folder().unwrap().join(FOLDER).join(KEY);
        fs::write(&key, b"kunci komputer lain").unwrap();

        let moved = Files::open(&folder.0);
        offline.remove("satu");
        assert_eq!(moved.load(), offline, "yang belum tersimpan masih bisa disimpan di sini");
        // Berkasnya dibiarkan sampai kuncinya diganti.
        moved.tidy(&offline.songs, &[]);
        assert!(moved.path("satu", SONG).unwrap().is_file());
        moved.put("dua", &audio()).unwrap();
        moved.tidy(&offline.songs, &[]);
        assert!(!moved.path("satu", SONG).unwrap().exists());
        assert!(Files::open(&folder.0).key.get() == moved.key.get());
    }

    #[cfg(windows)]
    #[test]
    fn only_files_of_kept_songs_stay() {
        let folder = Folder::new("rapi");
        let files = Files::open(&folder.0);
        let other = "https://lh3.googleusercontent.com/lain=w120-h120-l90-rj";
        for id in ["satu", "dua"] {
            files.put(id, &audio()).unwrap();
            files.write(id, LYRICS, b"{}");
        }
        for url in [COVER_URL, other] {
            files.write(&images::name_of(url), COVER, b"gambar");
        }
        files.save(&list(&["satu"]));
        files.tidy(&[song("satu")], &[COVER_URL.to_owned()]);
        let mut expected = vec![file("satu", SONG), file("satu", LYRICS), file(&images::name_of(COVER_URL), COVER)];
        expected.extend([LIST, KEY].map(str::to_owned));
        expected.sort();
        assert_eq!(folder.files(), expected);
    }

    #[cfg(windows)]
    #[test]
    fn covers_and_lyrics_come_from_the_folder() {
        let folder = Folder::new("sampul");
        let files = Files::open(&folder.0);
        let offline = |_: &str| Err("tidak ada internet".to_owned());
        let sized = |pixels: u32| images::sized(COVER_URL, pixels);
        assert!(files.picture(COVER_URL, offline).is_err());
        files.write(&images::name_of(COVER_URL), COVER, b"tersimpan");
        assert_eq!(files.picture(&sized(192), |_| panic!("tidak perlu internet")).unwrap(), b"tersimpan");
        // Yang lebih besar dari sampul tersimpan diambil dari internet dulu.
        let large = sized(offline::COVER + 64);
        assert_eq!(files.picture(&large, |_| Ok(b"besar".to_vec())).unwrap(), b"besar");
        assert_eq!(files.picture(&large, offline).unwrap(), b"tersimpan");

        let found = Found { lyrics: Lyrics::Plain(vec!["baris karangan".to_owned()]), source: Source::Lrclib };
        assert_eq!(files.lyrics("satu"), None);
        files.write("satu", LYRICS, &serde_json::to_vec(&found).unwrap());
        assert_eq!(files.lyrics("satu"), Some(found));
    }

    #[test]
    fn nothing_is_kept_without_a_data_folder() {
        let files = Files::open(&Store::nowhere());
        assert_eq!(files.load(), Offline::default());
        assert!(files.song("satu").is_none() && files.lyrics("satu").is_none());
        let audio = Audio { contents: Contents { length: 1, loudness: None, segments: Vec::new() }, data: vec![7] };
        assert_eq!(files.put("satu", &audio), Err(Trouble::Disk));
    }
}
