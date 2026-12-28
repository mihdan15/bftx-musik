//! Simpanan di komputer pengguna: pengaturan, koleksi, playlist buatan
//! sendiri, dan sesi akun Google.
//!
//! Selain sesi akun, semuanya berkas JSON di folder data. Sesi akun disimpan
//! terenkripsi dengan DPAPI Windows (lihat [`crate::vault`]). Semuanya ditulis
//! lewat berkas sementara lalu diganti namanya, supaya berkas lama tidak rusak
//! kalau penulisan terputus.
//! Folder datanya:
//!
//! - isi variabel lingkungan `BFTX_MUSIK_DATA`, kalau diisi;
//! - folder `data` di sebelah program, kalau di sana ada berkas `portabel.txt`;
//! - selain itu `%APPDATA%\BFTX Musik`.
//!
//! Berkas yang tidak terbaca tidak ditimpa diam-diam: namanya diganti dengan
//! akhiran `.rusak`, lalu aplikasi mulai dari kosong.

use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;
use std::{fs, thread};

use bftx_musik_core::account;
use bftx_musik_core::equalizer::{self, Gains};
use bftx_musik_core::model::{Account, HomeMusic, Link, Song, Target};
use bftx_musik_core::palette;
use bftx_musik_core::queue::Repeat;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Deserializer, Serialize};

use crate::playlists::Playlists;

/// Nama folder data di `%APPDATA%`.
const FOLDER: &str = "BFTX Musik";
const SETTINGS: &str = "pengaturan.json";
const LIBRARY: &str = "koleksi.json";
/// Playlist buatan sendiri.
const PLAYLISTS: &str = "playlist.json";
/// Antrean dan posisi lagu saat aplikasi terakhir dipakai.
const SESSION: &str = "sesi.json";
/// Lagu antrean yang diingat paling banyak, di sekitar lagu yang diputar.
const SESSION_SONGS: usize = 500;
/// Kata kunci yang diingat di riwayat pencarian.
const SEARCHES_KEPT: usize = 10;
/// Sesi akun Google, terenkripsi.
const ACCOUNT: &str = "akun.bin";
/// Penanda mode portabel di sebelah program.
const PORTABLE_MARK: &str = "portabel.txt";
/// Lagu yang diingat di riwayat putar.
const HISTORY_KEPT: usize = 200;
/// Halaman yang diingat di daftar Baru dibuka.
const RECENT_KEPT: usize = 12;
/// Sampul album yang diingat.
const COVERS_KEPT: usize = 500;

/// Ukuran tulisan lirik.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum LyricsSize {
    Small,
    #[default]
    Medium,
    Large,
}

impl LyricsSize {
    pub const ALL: [(LyricsSize, &str); 3] =
        [(LyricsSize::Small, "Kecil"), (LyricsSize::Medium, "Sedang"), (LyricsSize::Large, "Besar")];

    /// Ukuran huruf baris lirik, dalam titik.
    pub fn points(self) -> f32 {
        match self {
            LyricsSize::Small => 19.0,
            LyricsSize::Medium => 24.0,
            LyricsSize::Large => 30.0,
        }
    }
}

/// Bentuk mini player.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum MiniLook {
    /// Jendelanya mengecil menjadi kartu.
    #[default]
    Card,
    /// Panel kecil yang menempel di tepi atas layar.
    Top,
}

impl MiniLook {
    pub const ALL: [(MiniLook, &str); 2] = [(MiniLook::Card, "Kartu"), (MiniLook::Top, "Panel atas")];
}

/// Nilai yang belum dikenal versi ini, misalnya sesudah kembali dari versi yang
/// lebih baru, dibaca sebagai nilai bawaan. Pengaturan yang lain tetap.
fn known<'de, D, T>(from: D) -> Result<T, D::Error>
where
    D: Deserializer<'de>,
    T: DeserializeOwned + Default,
{
    let value = serde_json::Value::deserialize(from)?;
    Ok(serde_json::from_value(value).unwrap_or_default())
}

/// Pengaturan yang diingat antar sesi.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// Volume, 0 sampai 1.
    pub volume: f32,
    /// Ukuran jendela terakhir saat tidak dibesarkan, dalam titik.
    pub window: Option<[f32; 2]>,
    /// Jendela terakhir ditutup dalam keadaan dibesarkan.
    pub maximized: bool,
    /// Antrean diacak.
    pub shuffle: bool,
    pub repeat: Repeat,
    /// Setelah antrean habis, lagu serupa diputar.
    pub autoplay: bool,
    /// Lagu yang lebih nyaring dari acuan YouTube dipelankan.
    pub normalize: bool,
    /// Tombol tutup menyembunyikan jendela ke baki sistem, dan musiknya tetap
    /// berjalan.
    pub close_to_tray: bool,
    /// Pemberitahuan pertama tentang baki sudah pernah tampil.
    pub tray_hint_shown: bool,
    /// Pintasan di menu Start, yang membuat Windows mengenali nama aplikasi
    /// ini. Kosong berarti pilihan bawaan: ada, kecuali dalam mode portabel.
    pub start_menu: Option<bool>,
    /// Pengenal tema, dari [`palette::THEMES`].
    pub theme: String,
    /// Pengenal warna aksen dari [`palette::ACCENTS`]. Kosong berarti aksen
    /// bawaan temanya.
    pub accent: Option<String>,
    /// Latar halaman Sedang diputar dan mini player berupa sampul kabur.
    /// Kalau mati, latarnya warna tema.
    pub blurred_backdrop: bool,
    /// Menu samping terbuka dengan nama halamannya. Kalau ditutup, yang
    /// tersisa hanya ikonnya.
    pub side_open: bool,
    /// Sampul lagu yang diputar tampil besar di dasar menu samping.
    pub side_cover: bool,
    /// Musik yang didahulukan di beranda selama belum masuk dengan akun Google.
    pub home_music: HomeMusic,
    /// Equalizer menyala.
    pub equalizer: bool,
    /// Penguatan tiap pita equalizer, dalam dB.
    pub gains: Gains,
    /// Terjemahan tampil di bawah tiap baris lirik.
    pub translate: bool,
    /// Kode bahasa tujuan terjemahan lirik.
    pub translate_to: String,
    /// Bacaan Latin tampil di bawah lirik beraksara lain.
    pub latin: bool,
    pub lyrics_size: LyricsSize,
    #[serde(deserialize_with = "known")]
    pub mini_look: MiniLook,
    /// Mini player tetap di atas jendela lain. Panel atas selalu begitu.
    pub mini_on_top: bool,
    /// Mini player menampilkan baris lirik yang sedang dinyanyikan.
    pub mini_lyrics: bool,
    /// Pojok kiri atas kartunya yang terakhir, dalam piksel layar.
    pub mini_corner: Option<[i32; 2]>,
    /// Letak tengah panel atas di sepanjang tepi atas layar, dari 0 sampai 1.
    pub mini_top: f32,
    /// Sekali sehari aplikasi memeriksa apakah ada versi baru.
    pub check_updates: bool,
    /// Saat versi baru terakhir diperiksa, dalam detik sejak 1970.
    pub update_checked: Option<u64>,
    /// Versi terbaru yang terakhir ditemukan.
    pub update_found: Option<String>,
    /// Versi yang terakhir dibuka, supaya yang baru diceritakan sekali sesudah
    /// diperbarui. Versi sebelum 0.8.0 belum mencatatnya.
    pub seen_version: Option<String>,
}

impl Default for Settings {
    fn default() -> Settings {
        Settings {
            volume: 0.7,
            window: None,
            maximized: false,
            shuffle: false,
            repeat: Repeat::Off,
            autoplay: true,
            normalize: true,
            close_to_tray: true,
            tray_hint_shown: false,
            start_menu: None,
            theme: palette::DEFAULT.to_owned(),
            accent: None,
            blurred_backdrop: true,
            side_open: true,
            side_cover: true,
            home_music: HomeMusic::World,
            equalizer: false,
            gains: equalizer::FLAT,
            translate: false,
            translate_to: "id".to_owned(),
            latin: false,
            lyrics_size: LyricsSize::Medium,
            mini_look: MiniLook::Card,
            mini_on_top: true,
            mini_lyrics: true,
            mini_corner: None,
            mini_top: 0.5,
            check_updates: true,
            update_checked: None,
            update_found: None,
            seen_version: None,
        }
    }
}

impl Settings {
    /// Penguatan yang dikirim ke pemutar: rata kalau equalizernya mati.
    pub fn applied_gains(&self) -> Gains {
        if self.equalizer { equalizer::clamped(self.gains) } else { equalizer::FLAT }
    }
}

/// Koleksi pengguna. Semua daftarnya urut dari yang terbaru.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Library {
    /// Lagu yang disukai.
    pub liked: Vec<Song>,
    /// Album, playlist, dan penyanyi yang disimpan.
    pub saved: Vec<Link>,
    /// Lagu yang pernah diputar, tanpa kembar.
    pub history: Vec<Song>,
    /// Halaman album, playlist, dan penyanyi yang baru dibuka.
    pub recent: Vec<Link>,
    /// Kata kunci yang baru dicari, tanpa kembar.
    pub searches: Vec<String>,
    /// Sampul album untuk lagu yang gambarnya cuplikan video, yang terbaru
    /// dicari lebih dulu.
    pub covers: Vec<FoundCover>,
}

/// Sampul album yang ketemu untuk sebuah lagu.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FoundCover {
    pub video_id: String,
    /// Alamat gambarnya.
    pub cover: String,
}

impl Library {
    /// Sampul album lagu `video_id`, kalau pernah ketemu.
    pub fn cover_of(&self, video_id: &str) -> Option<&str> {
        self.covers.iter().find(|found| found.video_id == video_id).map(|found| found.cover.as_str())
    }

    /// Mencatat sampul album lagu `video_id`.
    pub fn found_cover(&mut self, video_id: String, cover: String) {
        self.covers.retain(|found| found.video_id != video_id);
        self.covers.insert(0, FoundCover { video_id, cover });
        self.covers.truncate(COVERS_KEPT);
    }

    pub fn is_liked(&self, video_id: &str) -> bool {
        self.liked.iter().any(|song| song.video_id == video_id)
    }

    /// Menyukai lagu yang belum disukai, atau sebaliknya. Mengembalikan benar
    /// kalau lagunya sekarang disukai.
    pub fn toggle_like(&mut self, song: &Song) -> bool {
        let before = self.liked.len();
        self.liked.retain(|liked| liked.video_id != song.video_id);
        if self.liked.len() < before {
            return false;
        }
        self.liked.insert(0, song.clone());
        true
    }

    pub fn is_saved(&self, target: &Target) -> bool {
        self.saved.iter().any(|link| link.target == *target)
    }

    /// Menyimpan halaman yang belum disimpan, atau sebaliknya. Mengembalikan
    /// benar kalau halamannya sekarang tersimpan.
    pub fn toggle_save(&mut self, link: &Link) -> bool {
        let before = self.saved.len();
        self.saved.retain(|saved| saved.target != link.target);
        if self.saved.len() < before {
            return false;
        }
        self.saved.insert(0, link.clone());
        true
    }

    /// Mencatat lagu yang mulai diputar di urutan teratas riwayat.
    pub fn played(&mut self, song: &Song) {
        self.history.retain(|played| played.video_id != song.video_id);
        self.history.insert(0, song.clone());
        self.history.truncate(HISTORY_KEPT);
    }

    pub fn clear_history(&mut self) {
        self.history.clear();
    }

    /// Mencatat halaman yang baru dibuka di urutan teratas.
    pub fn opened(&mut self, link: Link) {
        self.recent.retain(|kept| kept.target != link.target);
        self.recent.insert(0, link);
        self.recent.truncate(RECENT_KEPT);
    }

    /// Mencatat kata kunci di urutan teratas riwayat pencarian. Kata kunci
    /// yang sama (huruf besar dan kecil tidak dibedakan) pindah ke atas.
    pub fn searched(&mut self, query: &str) {
        let query = query.trim();
        if query.is_empty() {
            return;
        }
        self.searches.retain(|kept| !kept.eq_ignore_ascii_case(query));
        self.searches.insert(0, query.to_owned());
        self.searches.truncate(SEARCHES_KEPT);
    }

    pub fn clear_searches(&mut self) {
        self.searches.clear();
    }

    /// Lagu-lagunya bisa ditampilkan di halaman Koleksi.
    pub fn is_empty(&self) -> bool {
        self.liked.is_empty() && self.saved.is_empty() && self.history.is_empty()
    }
}

/// Antrean yang dilanjutkan saat aplikasi dibuka lagi.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Session {
    /// Lagu-lagu antrean dalam urutan putar.
    pub queue: Vec<Song>,
    /// Lagu yang terakhir diputar.
    pub index: usize,
    /// Posisi di lagu itu, dalam detik.
    pub position: f64,
}

impl Session {
    /// Sesi dari antrean pemutar. Antrean yang sangat panjang dipotong di
    /// sekitar lagu yang diputar. Kosong kalau antreannya kosong.
    pub fn of(queue: &[Song], index: usize, position: std::time::Duration) -> Option<Session> {
        if index >= queue.len() {
            return None;
        }
        let start = index.saturating_sub(SESSION_SONGS / 2).min(queue.len().saturating_sub(SESSION_SONGS));
        let end = (start + SESSION_SONGS).min(queue.len());
        Some(Session { queue: queue[start..end].to_vec(), index: index - start, position: position.as_secs_f64() })
    }
}

/// Sesi akun Google yang diingat antar sesi aplikasi.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavedAccount {
    /// Kuki sesi untuk music.youtube.com.
    pub cookies: Vec<(String, String)>,
    /// Nama dan foto akun saat terakhir diperiksa, untuk ditampilkan sebelum
    /// YouTube sempat ditanya lagi.
    pub account: Account,
    /// YouTube terakhir kali tidak mengenali sesi ini. Penolakannya bisa
    /// sementara, jadi sesinya masih disimpan.
    #[serde(default)]
    pub rejected: bool,
}

impl SavedAccount {
    /// Sesi `session` yang dikenali YouTube.
    pub fn new(session: &account::Session, account: Account) -> SavedAccount {
        SavedAccount { cookies: session.cookies().to_vec(), account, rejected: false }
    }
}

impl std::fmt::Debug for SavedAccount {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "SavedAccount({} kuki, {:?})", self.cookies.len(), self.account.name)
    }
}

/// Tempat pengaturan dan koleksi disimpan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Store {
    /// Kosong kalau tidak ada folder yang bisa dipakai. Tidak ada yang
    /// disimpan dalam keadaan itu.
    folder: Option<PathBuf>,
    /// Folder datanya di sebelah program karena ada `portabel.txt`.
    portable: bool,
}

impl Store {
    /// Folder data menurut aturan di atas berkas ini.
    pub fn locate() -> Store {
        if let Some(folder) = std::env::var_os("BFTX_MUSIK_DATA").filter(|folder| !folder.is_empty()) {
            return Store::at(PathBuf::from(folder));
        }
        Store::for_program(&std::env::current_exe().unwrap_or_default())
    }

    /// Folder data yang dipakai program di `program`, kalau tidak ditentukan
    /// lewat variabel lingkungan.
    pub fn for_program(program: &Path) -> Store {
        if let Some(beside) = program.parent().filter(|folder| folder.join(PORTABLE_MARK).is_file()) {
            return Store { folder: Some(beside.join("data")), portable: true };
        }
        Store {
            folder: std::env::var_os("APPDATA").map(|appdata| PathBuf::from(appdata).join(FOLDER)),
            portable: false,
        }
    }

    pub fn at(folder: PathBuf) -> Store {
        Store { folder: Some(folder), portable: false }
    }

    /// Simpanan yang tidak menyimpan apa-apa.
    pub fn nowhere() -> Store {
        Store { folder: None, portable: false }
    }

    /// Simpanan di folder `name` di dalam folder ini.
    pub(crate) fn inside(&self, name: &str) -> Store {
        Store { folder: self.folder.as_ref().map(|folder| folder.join(name)), portable: self.portable }
    }

    /// Aplikasi berjalan dalam mode portabel.
    pub fn is_portable(&self) -> bool {
        self.portable
    }

    /// Pintasan menu Start dipakai: menurut pengaturan, atau bawaannya ada
    /// kecuali dalam mode portabel.
    pub fn wants_start_menu(&self, settings: &Settings) -> bool {
        settings.start_menu.unwrap_or(!self.portable)
    }

    pub fn folder(&self) -> Option<&Path> {
        self.folder.as_deref()
    }

    /// Foldernya sudah pernah dipakai aplikasi ini.
    pub fn was_used(&self) -> bool {
        let Some(folder) = &self.folder else { return false };
        [SETTINGS, LIBRARY, SESSION].iter().any(|name| folder.join(name).is_file())
    }

    pub fn load_settings(&self) -> Settings {
        self.load(SETTINGS)
    }

    pub fn load_library(&self) -> Library {
        self.load(LIBRARY)
    }

    pub fn save_settings(&self, settings: &Settings) -> Result<(), String> {
        self.save(SETTINGS, settings)
    }

    pub fn save_library(&self, library: &Library) -> Result<(), String> {
        self.save(LIBRARY, library)
    }

    /// Playlist buatan sendiri.
    pub fn load_playlists(&self) -> Playlists {
        self.load(PLAYLISTS)
    }

    pub fn save_playlists(&self, playlists: &Playlists) -> Result<(), String> {
        self.save(PLAYLISTS, playlists)
    }

    /// Antrean terakhir, kalau ada dan masih utuh.
    pub fn load_session(&self) -> Option<Session> {
        let folder = self.folder.as_ref()?;
        let bytes = fs::read(folder.join(SESSION)).ok()?;
        let session: Session = serde_json::from_slice(&bytes).ok()?;
        (session.index < session.queue.len() && session.position.is_finite() && session.position >= 0.0)
            .then_some(session)
    }

    pub fn save_session(&self, session: &Session) -> Result<(), String> {
        self.save(SESSION, session)
    }

    pub fn clear_session(&self) {
        if let Some(folder) = &self.folder {
            let _ = fs::remove_file(folder.join(SESSION));
        }
    }

    /// Sesi akun Google yang tersimpan. Kosong kalau belum pernah masuk,
    /// sudah keluar, atau berkasnya tidak bisa dibuka, misalnya karena
    /// folder datanya dibawa ke komputer atau akun Windows lain.
    pub fn load_account(&self) -> Option<SavedAccount> {
        let folder = self.folder.as_ref()?;
        let sealed = patiently(|| fs::read(folder.join(ACCOUNT))).ok()?;
        let plain = crate::vault::unprotect(&sealed).ok()?;
        serde_json::from_slice(&plain).ok()
    }

    /// Menyimpan sesi akun Google, terenkripsi.
    pub fn save_account(&self, saved: &SavedAccount) -> Result<(), String> {
        let Some(folder) = &self.folder else { return Ok(()) };
        let plain = serde_json::to_vec(saved).map_err(|err| err.to_string())?;
        let sealed = crate::vault::protect(&plain)?;
        self.write(folder, ACCOUNT, &sealed, true)
    }

    /// Menghapus sesi akun Google yang tersimpan.
    pub fn clear_account(&self) {
        if let Some(folder) = &self.folder {
            let _ = fs::remove_file(folder.join(ACCOUNT));
            let _ = fs::remove_file(folder.join(format!("{ACCOUNT}.tmp")));
        }
    }

    pub(crate) fn load<T: DeserializeOwned + Default>(&self, name: &str) -> T {
        let Some(folder) = &self.folder else { return T::default() };
        let path = folder.join(name);
        let Ok(bytes) = patiently(|| fs::read(&path)) else { return T::default() };
        match serde_json::from_slice(&bytes) {
            Ok(value) => value,
            Err(_) => {
                // Disisihkan supaya tidak tertimpa berkas kosong.
                let _ = fs::rename(&path, folder.join(format!("{name}.rusak")));
                T::default()
            }
        }
    }

    pub(crate) fn save<T: Serialize>(&self, name: &str, value: &T) -> Result<(), String> {
        let Some(folder) = &self.folder else { return Ok(()) };
        let bytes = serde_json::to_vec_pretty(value).map_err(|err| err.to_string())?;
        self.write(folder, name, &bytes, false)
    }

    /// Menulis berkas `name` lewat berkas sementara. Dengan `flush`, isinya
    /// ditunggu sampai ada di disk, supaya tetap utuh kalau komputernya mati
    /// mendadak.
    pub(crate) fn write(&self, folder: &Path, name: &str, bytes: &[u8], flush: bool) -> Result<(), String> {
        fs::create_dir_all(folder).map_err(|err| format!("{}: {err}", folder.display()))?;
        let path = folder.join(name);
        let temporary = folder.join(format!("{name}.tmp"));
        patiently(|| {
            let mut file = fs::File::create(&temporary)?;
            file.write_all(bytes)?;
            if flush { file.sync_all() } else { Ok(()) }
        })
        .map_err(|err| format!("{}: {err}", temporary.display()))?;
        patiently(|| fs::rename(&temporary, &path)).map_err(|err| format!("{}: {err}", path.display()))
    }
}

/// Hasil `work`. Berkas yang baru ditulis kadang sedang dibuka antivirus, jadi
/// yang gagal dicoba lagi setelah jeda sebentar.
fn patiently<T>(work: impl Fn() -> io::Result<T>) -> io::Result<T> {
    for wait in [20, 100] {
        match work() {
            Err(err) if err.kind() != io::ErrorKind::NotFound => thread::sleep(Duration::from_millis(wait)),
            done => return done,
        }
    }
    work()
}

#[cfg(test)]
mod tests {
    use bftx_musik_core::model::Named;

    use super::*;

    fn song(id: &str) -> Song {
        Song {
            video_id: id.to_owned(),
            title: format!("Lagu {id}"),
            artists: vec![Named { name: "Penyanyi".to_owned(), browse_id: Some("UCx".to_owned()) }],
            album: Some(Named { name: "Album".to_owned(), browse_id: None }),
            duration_secs: Some(200),
            thumbnail: Some("https://lh3.googleusercontent.com/a=w120-h120".to_owned()),
            explicit: false,
        }
    }

    fn link(id: &str) -> Link {
        Link {
            target: Target::Album(format!("MPREb_{id}")),
            title: format!("Album {id}"),
            subtitle: "Album".to_owned(),
            thumbnail: None,
        }
    }

    /// Folder kosong baru di folder sementara sistem.
    fn scratch(name: &str) -> PathBuf {
        let folder = std::env::temp_dir().join(format!("bftx-musik-uji-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        folder
    }

    #[test]
    fn likes_saves_and_history() {
        let mut library = Library::default();
        assert!(library.toggle_like(&song("a")));
        assert!(library.toggle_like(&song("b")));
        assert!(library.is_liked("a") && library.is_liked("b"));
        assert_eq!(library.liked[0].video_id, "b", "yang terbaru di atas");
        assert!(!library.toggle_like(&song("a")));
        assert!(!library.is_liked("a"));

        assert!(library.toggle_save(&link("x")));
        assert!(library.is_saved(&link("x").target));
        assert!(!library.toggle_save(&link("x")));
        assert!(library.saved.is_empty());

        for id in ["a", "b", "a"] {
            library.played(&song(id));
        }
        let ids: Vec<&str> = library.history.iter().map(|song| song.video_id.as_str()).collect();
        assert_eq!(ids, ["a", "b"], "lagu yang diputar lagi pindah ke atas, tanpa kembar");
        for number in 0..HISTORY_KEPT + 10 {
            library.played(&song(&number.to_string()));
        }
        assert_eq!(library.history.len(), HISTORY_KEPT);
        library.clear_history();
        assert!(library.history.is_empty());

        for number in 0..RECENT_KEPT + 3 {
            library.opened(link(&number.to_string()));
        }
        library.opened(link("5"));
        assert_eq!(library.recent.len(), RECENT_KEPT);
        assert_eq!(library.recent[0].title, "Album 5");

        for number in 0..COVERS_KEPT + 5 {
            library.found_cover(number.to_string(), format!("sampul {number}"));
        }
        library.found_cover("7".to_owned(), "sampul baru".to_owned());
        assert_eq!(library.covers.len(), COVERS_KEPT);
        assert_eq!((library.cover_of("7"), library.cover_of("0")), (Some("sampul baru"), None));
    }

    #[test]
    fn saves_and_loads_from_a_folder() {
        let folder = scratch("simpan");
        let store = Store::at(folder.clone());
        // Belum ada berkas: nilai bawaan.
        assert_eq!(store.load_settings(), Settings::default());
        assert_eq!(store.load_library(), Library::default());

        let settings = Settings {
            volume: 0.25,
            window: Some([1000.0, 700.0]),
            maximized: true,
            shuffle: true,
            repeat: Repeat::One,
            autoplay: false,
            normalize: false,
            close_to_tray: false,
            tray_hint_shown: true,
            start_menu: Some(false),
            theme: "laut".to_owned(),
            accent: Some("hijau".to_owned()),
            blurred_backdrop: false,
            home_music: HomeMusic::Local,
            side_open: false,
            side_cover: false,
            equalizer: true,
            gains: equalizer::PRESETS[1].1,
            translate: true,
            translate_to: "en".to_owned(),
            latin: true,
            lyrics_size: LyricsSize::Large,
            mini_look: MiniLook::Top,
            mini_on_top: false,
            mini_lyrics: false,
            mini_corner: Some([-40, 900]),
            mini_top: 0.25,
            check_updates: false,
            update_checked: Some(1_797_900_000),
            update_found: Some("9.9.9".to_owned()),
            seen_version: Some("0.8.0".to_owned()),
        };
        assert_eq!(settings.applied_gains(), equalizer::PRESETS[1].1);
        assert_eq!(Settings { equalizer: false, ..settings.clone() }.applied_gains(), equalizer::FLAT);
        let mut library = Library::default();
        library.toggle_like(&song("a"));
        library.toggle_save(&link("x"));
        library.played(&song("b"));
        library.found_cover("b".to_owned(), "https://contoh/sampul".to_owned());
        store.save_settings(&settings).unwrap();
        store.save_library(&library).unwrap();
        let mut playlists = Playlists::default();
        playlists.create("Kosong", &[]).unwrap();
        playlists.create("Pagi hari", &[song("a"), song("b")]).unwrap();
        assert_eq!(store.load_playlists(), Playlists::default());
        store.save_playlists(&playlists).unwrap();
        assert_eq!(store.load_settings(), settings);
        assert_eq!(store.load_library(), library);
        assert_eq!(store.load_playlists(), playlists);
        assert!(!folder.join("koleksi.json.tmp").exists(), "berkas sementara sudah diganti namanya");

        // Isian yang hilang memakai nilai bawaan, isian yang tidak dikenal dilewati.
        fs::write(folder.join(SETTINGS), r#"{"volume": 0.4, "tema": "gelap"}"#).unwrap();
        assert_eq!(store.load_settings(), Settings { volume: 0.4, ..Settings::default() });
        // Bentuk mini player dari versi yang lebih baru dibaca sebagai kartu.
        fs::write(folder.join(SETTINGS), r#"{"volume": 0.4, "mini_look": "Piringan"}"#).unwrap();
        assert_eq!(store.load_settings(), Settings { volume: 0.4, ..Settings::default() });
        fs::write(folder.join(SETTINGS), r#"{"mini_look": "Top"}"#).unwrap();
        assert_eq!(store.load_settings().mini_look, MiniLook::Top);

        // Berkas rusak disisihkan, tidak ditimpa.
        fs::write(folder.join(LIBRARY), "{ bukan json").unwrap();
        assert_eq!(store.load_library(), Library::default());
        assert!(folder.join("koleksi.json.rusak").exists());
        assert!(!folder.join(LIBRARY).exists());

        let _ = fs::remove_dir_all(&folder);
    }

    #[test]
    fn start_menu_follows_the_mode_unless_chosen() {
        let normal = Store::at(PathBuf::from("data"));
        let portable = Store { folder: Some(PathBuf::from("data")), portable: true };
        let unset = Settings::default();
        assert!(normal.wants_start_menu(&unset), "bawaannya ada");
        assert!(!portable.wants_start_menu(&unset), "mode portabel tidak meninggalkan jejak");
        assert!(portable.wants_start_menu(&Settings { start_menu: Some(true), ..Settings::default() }));
        assert!(!normal.wants_start_menu(&Settings { start_menu: Some(false), ..Settings::default() }));
        assert!(portable.is_portable() && !normal.is_portable());
    }

    #[test]
    fn searches_and_sessions() {
        let mut library = Library::default();
        for query in ["hindia", "tulus", " ", "Hindia"] {
            library.searched(query);
        }
        assert_eq!(library.searches, ["Hindia", "tulus"], "terbaru di atas, tanpa kembar");
        for number in 0..SEARCHES_KEPT + 5 {
            library.searched(&format!("kata {number}"));
        }
        assert_eq!(library.searches.len(), SEARCHES_KEPT);
        library.clear_searches();
        assert!(library.searches.is_empty());

        let folder = scratch("sesi");
        let store = Store::at(folder.clone());
        assert_eq!(store.load_session(), None);
        let songs: Vec<Song> = (0..3).map(|number| song(&format!("lagu{number:07}"))).collect();
        assert_eq!(Session::of(&songs, 3, std::time::Duration::ZERO), None, "urutan di luar antrean");
        let session = Session::of(&songs, 1, std::time::Duration::from_millis(61_500)).unwrap();
        store.save_session(&session).unwrap();
        assert_eq!(store.load_session(), Some(session));
        store.clear_session();
        assert_eq!(store.load_session(), None);

        // Antrean yang panjang dipotong di sekitar lagu yang diputar.
        let many: Vec<Song> = (0..SESSION_SONGS + 100).map(|number| song(&format!("x{number:010}"))).collect();
        let cut = Session::of(&many, SESSION_SONGS + 90, std::time::Duration::ZERO).unwrap();
        assert_eq!(cut.queue.len(), SESSION_SONGS);
        assert_eq!(cut.queue[cut.index], many[SESSION_SONGS + 90]);
        let _ = fs::remove_dir_all(&folder);
    }

    #[test]
    fn nowhere_keeps_nothing() {
        let store = Store::nowhere();
        store.save_settings(&Settings { volume: 0.1, ..Settings::default() }).unwrap();
        assert_eq!(store.load_settings(), Settings::default());
        assert_eq!(store.folder(), None);
        assert_eq!(store.load_account(), None);
    }

    #[cfg(windows)]
    #[test]
    fn account_is_saved_encrypted_and_cleared() {
        let folder = scratch("akun");
        let store = Store::at(folder.clone());
        assert_eq!(store.load_account(), None, "belum pernah masuk");

        let saved = SavedAccount {
            cookies: vec![("SAPISID".to_owned(), "nilai-rekaan-rahasia".to_owned())],
            account: Account { name: "Nama Rekaan".to_owned(), handle: None, photo: None },
            rejected: true,
        };
        store.save_account(&saved).unwrap();
        let on_disk = fs::read(folder.join(ACCOUNT)).unwrap();
        let secret = b"nilai-rekaan-rahasia";
        assert!(!on_disk.windows(secret.len()).any(|window| window == secret), "kuki tidak tersimpan apa adanya");
        assert_eq!(store.load_account(), Some(saved.clone()));
        assert!(!format!("{saved:?}").contains("nilai-rekaan"), "isi kuki tidak ikut tertulis di log");

        // Berkas dari versi 0.5.0 belum punya tanda ditolak.
        let old = br#"{"cookies": [["SAPISID", "nilai-rekaan-rahasia"]], "account": {"name": "Nama Rekaan"}}"#;
        fs::write(folder.join(ACCOUNT), crate::vault::protect(old).unwrap()).unwrap();
        assert_eq!(store.load_account(), Some(SavedAccount { rejected: false, ..saved.clone() }));

        // Berkas yang tidak bisa dibuka dianggap belum masuk.
        fs::write(folder.join(ACCOUNT), b"bukan data DPAPI").unwrap();
        assert_eq!(store.load_account(), None);

        store.save_account(&saved).unwrap();
        store.clear_account();
        assert!(!folder.join(ACCOUNT).exists());
        assert_eq!(store.load_account(), None);

        let _ = fs::remove_dir_all(&folder);
    }
}
