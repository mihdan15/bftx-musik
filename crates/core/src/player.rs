//! Pengendali pemutar. Menerima perintah dari antarmuka, memuat lagu di utas
//! lain, menjalankan antrean, dan menyiarkan keadaannya.
//!
//! Antarmuka tidak pernah menunggu jaringan atau perangkat suara. Ia mengirim
//! perintah lewat [`Player`] dan membaca [`Snapshot`].
//!
//! Lagu berikutnya dimuat selagi lagu sekarang diputar, jadi pergantian lagu
//! tidak menunggu jaringan. Yang diunduh lebih dulu hanya awal lagunya.

use std::io;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use crate::Engine;
use crate::decode::AudioSource;
use crate::equalizer::{self, FLAT, Gains};
use crate::error::{Error, Result};
use crate::guard;
use crate::model::Song;
use crate::output::{Output, PendingSeek};
use crate::queue::{Queue, Repeat};
use crate::stream::Progress;

/// Jarak antar pemeriksaan saat ada yang berjalan: posisi putar, akhir lagu,
/// kemajuan unduhan, hasil lompatan.
const TICK: Duration = Duration::from_millis(100);
/// Jarak antar kabar selagi yang berubah hanya posisi lagu dan unduhannya.
/// Isi [`Snapshot`] tetap diperbarui tiap [`TICK`].
const PROGRESS_EVERY: Duration = Duration::from_millis(500);
/// Tombol "sebelumnya" mengulang lagu dari awal kalau lagu sudah berjalan
/// lebih lama dari ini.
const RESTART_AFTER: Duration = Duration::from_secs(3);
/// Lagu yang gagal dimuat karena jaringan dicoba lagi, seluruhnya paling banyak
/// sekian kali. Percobaan baru tidak dimulai setelah [`LOAD_WITHIN`].
const LOAD_TRIES: u32 = 3;
const LOAD_WITHIN: Duration = Duration::from_secs(20);
/// Jeda sebelum mencoba lagi, berlipat dua tiap kali.
const LOAD_PAUSE: Duration = Duration::from_millis(400);
/// Lagu berikutnya disiapkan setelah lagu sekarang selesai diunduh, atau
/// setelah diputar selama ini.
const PREPARE_AFTER: Duration = Duration::from_secs(15);
/// Lagu yang disiapkan lebih dari sejam lalu dimuat ulang. Alamat audio hanya
/// berlaku beberapa jam.
const PREPARED_LASTS: Duration = Duration::from_secs(3600);
/// Volume saat aplikasi pertama dibuka.
pub const DEFAULT_VOLUME: f32 = 0.7;
/// Nama utas pengendali. Kalau utas ini berhenti, pemutar tidak menjalankan
/// perintah apa pun lagi.
pub const THREAD: &str = "bftx-musik-pemutar";

/// Lagu yang sudah siap diputar.
pub struct Loaded {
    pub source: AudioSource,
    /// Kemajuan unduhan. Kosong untuk berkas yang sudah ada di komputer.
    pub progress: Option<Progress>,
    /// Selisih kenyaringan lagu terhadap acuan YouTube, dalam dB, kalau
    /// diketahui. Dipakai untuk menyamakan kekerasan antar lagu.
    pub loudness_db: Option<f32>,
}

/// Cara mencari lagu serupa untuk diputar setelah antrean habis. Dijalankan di
/// utas tersendiri, jadi boleh menunggu jaringan.
pub type MoreLoader = Arc<dyn Fn(&Song) -> Result<Vec<Song>> + Send + Sync>;

/// Cara mengubah sebuah lagu menjadi audio yang siap diputar. Dijalankan di
/// utas tersendiri, jadi boleh menunggu jaringan.
pub type Loader = Arc<dyn Fn(&Song) -> Result<Loaded> + Send + Sync>;

/// Apa yang sedang dikerjakan pemutar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    /// Belum ada lagu, atau lagu terakhir sudah selesai atau gagal.
    Idle,
    /// Alamat dan awal berkas lagu sedang diambil.
    Loading,
    Playing,
    Paused,
}

/// Bagian mana yang gagal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TroubleKind {
    /// Lagu tidak bisa dimuat.
    Load,
    /// Lagu berhenti sebelum selesai.
    Cut,
    /// Perangkat suara tidak bisa dibuka.
    Device,
}

/// Kenapa lagu terakhir tidak diputar sampai selesai.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Trouble {
    pub kind: TroubleKind,
    /// Pesan dari mesin, untuk yang ingin tahu sebab persisnya.
    pub detail: String,
}

/// Keadaan pemutar pada satu saat.
#[derive(Debug, Clone, PartialEq)]
pub struct Snapshot {
    pub status: Status,
    /// Lagu yang sedang dimuat, diputar, atau dijeda. Saat pemutar diam, ini
    /// lagu yang terakhir diputar.
    pub song: Option<Song>,
    /// Urutan lagu itu di antrean, dihitung dari 0.
    pub index: usize,
    /// Jumlah lagu di antrean.
    pub queue_len: usize,
    /// Lagu-lagu antrean dalam urutan putar, termasuk lagu serupa yang
    /// ditambahkan putar otomatis.
    pub queue: Arc<Vec<Song>>,
    /// Antrean sedang diacak.
    pub shuffle: bool,
    pub repeat: Repeat,
    pub position: Duration,
    pub duration: Option<Duration>,
    /// Bagian berkas yang sudah terunduh, 0.0 sampai 1.0.
    pub downloaded: f32,
    /// Volume, 0.0 (senyap) sampai 1.0 (penuh).
    pub volume: f32,
    pub trouble: Option<Trouble>,
    /// Pemutar berhenti setelah lagu yang sedang diputar selesai.
    pub stop_after_current: bool,
}

impl Default for Snapshot {
    /// Pemutar yang baru dinyalakan: diam, tanpa lagu.
    fn default() -> Snapshot {
        Snapshot {
            status: Status::Idle,
            song: None,
            index: 0,
            queue_len: 0,
            queue: Arc::new(Vec::new()),
            shuffle: false,
            repeat: Repeat::Off,
            position: Duration::ZERO,
            duration: None,
            downloaded: 0.0,
            volume: DEFAULT_VOLUME,
            trouble: None,
            stop_after_current: false,
        }
    }
}

impl Snapshot {
    pub fn has_next(&self) -> bool {
        self.index + 1 < self.queue_len
    }

    pub fn has_previous(&self) -> bool {
        self.index > 0
    }

    /// Benar kalau bedanya dari `before` hanya lagu yang berjalan sebentar dan
    /// unduhannya.
    fn only_moved_on(&self, before: &Snapshot) -> bool {
        let step = self.position.checked_sub(before.position);
        step.is_some_and(|step| step < Duration::from_secs(1))
            && *before == Snapshot { position: before.position, downloaded: before.downloaded, ..self.clone() }
    }
}

/// Yang berubah di pemutar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Change {
    /// Lagu, antrean, tombol, atau letak lompatannya berganti.
    State,
    /// Lagunya berjalan atau unduhannya bertambah. Dikabarkan paling sering dua
    /// kali sedetik.
    Progress,
}

enum Command {
    Play { queue: Vec<Song>, index: usize },
    Prepare(Song),
    TogglePause,
    Seek(Duration),
    SetVolume(f32),
    Next,
    Previous,
    JumpTo(usize),
    SetShuffle(bool),
    SetRepeat(Repeat),
    SetAutoplay(bool),
    SetNormalize(bool),
    SetEqualizer(Gains),
    PlayNext(Song),
    Enqueue(Song),
    Move { from: usize, to: usize },
    Remove(usize),
    ClearUpcoming,
    StopAfterCurrent(bool),
    Restore { queue: Vec<Song>, index: usize, position: Duration },
    Shutdown,
}

enum Message {
    Command(Command),
    /// Hasil kerja utas pemuat untuk [`Job`] nomor `number`.
    Loaded {
        number: u64,
        outcome: Result<Loaded>,
    },
    /// Lagu serupa untuk lagu `for_id`, dari utas pencari.
    More {
        for_id: String,
        outcome: Result<Vec<Song>>,
    },
}

/// Lagu yang sedang dimuat di utas lain.
struct Job {
    number: u64,
    id: String,
    /// Hasilnya tidak ditunggu lagi, jadi tidak perlu dicoba ulang.
    dropped: Arc<AtomicBool>,
}

impl Drop for Job {
    fn drop(&mut self) {
        self.dropped.store(true, Ordering::Relaxed);
    }
}

/// Lagu yang disiapkan sebelum diputar.
enum Prepared {
    Loading(Job),
    Ready {
        id: String,
        loaded: Loaded,
        since: Instant,
    },
    /// Gagal disiapkan. Tidak dicoba lagi sampai lagunya benar-benar diputar.
    Failed(String),
}

impl Prepared {
    fn id(&self) -> &str {
        match self {
            Prepared::Loading(job) => &job.id,
            Prepared::Ready { id, .. } | Prepared::Failed(id) => id,
        }
    }

    /// Lagu `id` sedang atau sudah dimuat.
    fn holds(&self, id: &str) -> bool {
        self.id() == id && !matches!(self, Prepared::Failed(_))
    }
}

/// Pegangan ke pemutar. Semua fungsinya langsung kembali; pekerjaannya
/// dijalankan utas pengendali.
pub struct Player {
    messages: Sender<Message>,
    shared: Arc<Mutex<Published>>,
}

impl Player {
    /// Menyalakan pemutar yang mengambil lagu dari YouTube lewat `engine`.
    pub fn for_engine(engine: Arc<Engine>, on_change: impl Fn(Change) + Send + 'static) -> Player {
        Player::with_saved(engine, |_| None, on_change)
    }

    /// Seperti [`Player::for_engine`], dengan lagu-lagu yang tersimpan di
    /// komputer. Lagu yang ada di `saved` diputar dari sana, tanpa internet.
    pub fn with_saved(
        engine: Arc<Engine>,
        saved: impl Fn(&Song) -> Option<Loaded> + Send + Sync + 'static,
        on_change: impl Fn(Change) + Send + 'static,
    ) -> Player {
        let radio = Arc::clone(&engine);
        let loader: Loader = Arc::new(move |song: &Song| {
            if let Some(loaded) = saved(song) {
                return Ok(loaded);
            }
            let resolved = engine.resolve(&song.video_id)?;
            let (source, progress) = engine.open_audio(&resolved)?;
            Ok(Loaded { source, progress: Some(progress), loudness_db: resolved.format.loudness_db })
        });
        let more: MoreLoader = Arc::new(move |song: &Song| radio.radio(&song.video_id));
        Player::start_with(loader, Some(more), on_change)
    }

    /// Menyalakan pemutar tanpa putar otomatis. `on_change` dipanggil dari
    /// utas pengendali setiap keadaannya berubah, misalnya untuk meminta
    /// jendela digambar ulang.
    pub fn start(loader: Loader, on_change: impl Fn(Change) + Send + 'static) -> Player {
        Player::start_with(loader, None, on_change)
    }

    /// Menyalakan pemutar. `more` mencari lagu serupa untuk putar otomatis.
    pub fn start_with(loader: Loader, more: Option<MoreLoader>, on_change: impl Fn(Change) + Send + 'static) -> Player {
        let (messages, inbox) = mpsc::channel();
        let shared = Arc::new(Mutex::new(Published::default()));

        // Pengendali dibuat di dalam utasnya sendiri, karena perangkat suara
        // tidak boleh berpindah utas. Kalau utasnya gagal dibuat, perintah
        // tidak dijalankan dan keadaannya tetap diam. Itu hanya terjadi saat
        // sistem kehabisan sumber daya.
        let (for_loaders, for_snapshots) = (messages.clone(), Arc::clone(&shared));
        let _ = thread::Builder::new().name(THREAD.to_owned()).spawn(move || {
            let seed = SystemTime::now().duration_since(UNIX_EPOCH).map_or(1, |time| time.as_nanos() as u64);
            Controller {
                loader,
                more,
                inbox,
                messages: for_loaders,
                shared: for_snapshots,
                on_change: Box::new(on_change),
                announced: Instant::now(),
                owed: false,
                jobs: 0,
                job: None,
                next: None,
                pressed: None,
                output: None,
                queue: Queue::new(seed),
                shown: Arc::new(Vec::new()),
                repeat: Repeat::Off,
                autoplay: false,
                normalize: false,
                equalizer: FLAT,
                loudness_db: None,
                extending: None,
                extended_for: None,
                ended_waiting: false,
                reloaded: None,
                resume: None,
                status: Status::Idle,
                progress: None,
                seek: None,
                queued_seek: None,
                abandoned: Vec::new(),
                ended_at: None,
                volume: DEFAULT_VOLUME,
                trouble: None,
                stop_after_current: false,
            }
            .run();
        });

        Player { messages, shared }
    }

    /// Keadaan pemutar saat ini. Selama lagunya berjalan, posisinya maju terus
    /// di antara dua pengukuran, jadi yang bergerak mengikutinya mulus.
    pub fn snapshot(&self) -> Snapshot {
        let published = lock(&self.shared);
        let mut snapshot = published.snapshot.clone();
        if let Some(measured) = published.measured {
            let passed = measured.elapsed().min(2 * TICK);
            let end = snapshot.duration.unwrap_or(Duration::MAX).max(snapshot.position);
            snapshot.position = snapshot.position.saturating_add(passed).min(end);
        }
        snapshot
    }

    /// Mengganti antrean dengan `queue` dan memutar lagu ke-`index`. Lagu
    /// sesudahnya menyusul otomatis.
    pub fn play(&self, queue: Vec<Song>, index: usize) {
        self.send(Command::Play { queue, index });
    }

    /// Mulai memuat `song` tanpa memutarnya, misalnya selagi tombol tetikus
    /// masih ditekan di lagu itu. Kalau lagu itu kemudian diputar, muatannya
    /// dipakai. Hanya lagu terakhir yang disiapkan begini yang disimpan.
    pub fn prepare(&self, song: Song) {
        self.send(Command::Prepare(song));
    }

    /// Menjeda atau melanjutkan. Saat pemutar diam, lagu terakhir diputar
    /// lagi dari awal.
    pub fn toggle_pause(&self) {
        self.send(Command::TogglePause);
    }

    pub fn seek(&self, position: Duration) {
        self.send(Command::Seek(position));
    }

    /// Mengatur volume, 0.0 sampai 1.0.
    pub fn set_volume(&self, volume: f32) {
        self.send(Command::SetVolume(volume));
    }

    pub fn next(&self) {
        self.send(Command::Next);
    }

    /// Kembali ke lagu sebelumnya. Kalau lagu sudah berjalan lebih dari tiga
    /// detik, lagu itu yang diulang dari awal.
    pub fn previous(&self) {
        self.send(Command::Previous);
    }

    /// Memutar lagu ke-`position` dalam urutan antrean sekarang, tanpa
    /// mengganti antreannya.
    pub fn jump_to(&self, position: usize) {
        self.send(Command::JumpTo(position));
    }

    /// Mengacak antrean atau mengembalikan urutan aslinya.
    pub fn set_shuffle(&self, on: bool) {
        self.send(Command::SetShuffle(on));
    }

    pub fn set_repeat(&self, repeat: Repeat) {
        self.send(Command::SetRepeat(repeat));
    }

    /// Menyalakan putar otomatis: setelah antrean habis, lagu serupa dicari
    /// dan diputar. Hanya bekerja kalau pemutar dinyalakan dengan pencari lagu
    /// serupa, dan selama antrean tidak diulang.
    pub fn set_autoplay(&self, on: bool) {
        self.send(Command::SetAutoplay(on));
    }

    /// Menyamakan kekerasan antar lagu: lagu yang lebih nyaring dari acuan
    /// YouTube dipelankan sebanyak selisihnya.
    pub fn set_normalize(&self, on: bool) {
        self.send(Command::SetNormalize(on));
    }

    /// Mengatur equalizer: penguatan tiap pita dalam dB. [`FLAT`] berarti
    /// suara tidak diubah.
    pub fn set_equalizer(&self, gains: Gains) {
        self.send(Command::SetEqualizer(gains));
    }

    /// Memutar `song` sesudah lagu yang sedang diputar. Kalau antrean masih
    /// kosong, lagu itu langsung diputar.
    pub fn play_next(&self, song: Song) {
        self.send(Command::PlayNext(song));
    }

    /// Menambahkan `song` di belakang antrean, kecuali kalau sudah ada. Kalau
    /// antrean masih kosong, lagu itu langsung diputar.
    pub fn enqueue(&self, song: Song) {
        self.send(Command::Enqueue(song));
    }

    /// Memindahkan lagu ke-`from` ke urutan ke-`to` dalam urutan putar. Lagu
    /// yang sedang diputar tidak berganti.
    pub fn move_song(&self, from: usize, to: usize) {
        self.send(Command::Move { from, to });
    }

    /// Menghapus lagu ke-`position` dalam urutan putar. Lagu yang sedang
    /// diputar tidak bisa dihapus.
    pub fn remove(&self, position: usize) {
        self.send(Command::Remove(position));
    }

    /// Menghapus semua lagu sesudah lagu yang sedang diputar.
    pub fn clear_upcoming(&self) {
        self.send(Command::ClearUpcoming);
    }

    /// Berhenti setelah lagu yang sedang diputar selesai. Antrean pindah ke
    /// lagu berikutnya, jadi tombol putar melanjutkan dari sana.
    pub fn stop_after_current(&self, on: bool) {
        self.send(Command::StopAfterCurrent(on));
    }

    /// Mengisi antrean tanpa memutar, untuk melanjutkan sesi terakhir. Tombol
    /// putar memulai lagu ke-`index` dari `position`. Tidak berlaku kalau
    /// pemutar sudah memegang antrean.
    pub fn restore(&self, queue: Vec<Song>, index: usize, position: Duration) {
        self.send(Command::Restore { queue, index, position });
    }

    fn send(&self, command: Command) {
        let _ = self.messages.send(Message::Command(command));
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        self.send(Command::Shutdown);
    }
}

/// Hasil `work`. Panik di dalamnya menjadi galat biasa, supaya pemutar tidak
/// menunggu jawaban yang tidak akan datang.
fn answered<T>(work: impl FnOnce() -> Result<T>) -> Result<T> {
    guard::catch(work).unwrap_or_else(|| Err(Error::Decode("pemuatnya berhenti mendadak".to_owned())))
}

/// Hasil `load`, yang diulang kalau gagalnya karena jaringan dan hasilnya
/// masih ditunggu.
fn patiently<T>(load: impl Fn() -> Result<T>, wanted: impl Fn() -> bool) -> Result<T> {
    let started = Instant::now();
    let mut pause = LOAD_PAUSE;
    for _ in 1..LOAD_TRIES {
        match load() {
            Err(err) if err.may_pass() && started.elapsed() < LOAD_WITHIN => {
                thread::sleep(pause);
                if !wanted() {
                    return Err(err);
                }
            }
            outcome => return outcome,
        }
        pause *= 2;
    }
    load()
}

/// Keadaan terakhir yang diterbitkan pengendali.
#[derive(Default)]
struct Published {
    snapshot: Snapshot,
    /// Kapan posisinya diukur, selama lagunya benar-benar maju. Kosong kalau
    /// lagunya dijeda, sedang melompat, atau tertahan menunggu unduhan.
    measured: Option<Instant>,
}

fn lock(shared: &Mutex<Published>) -> MutexGuard<'_, Published> {
    shared.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Kekuatan sinyal untuk posisi penggeser volume. Telinga mendengar kekerasan
/// secara logaritmik, jadi penggeser yang lurus terasa hampir tidak berubah di
/// separuh atasnya. Kuadrat membuat tiap geseran terasa setara.
fn gain(volume: f32) -> f32 {
    let volume = volume.clamp(0.0, 1.0);
    volume * volume
}

/// Keadaan di utas pengendali.
struct Controller {
    loader: Loader,
    /// Pencari lagu serupa untuk putar otomatis.
    more: Option<MoreLoader>,
    inbox: Receiver<Message>,
    /// Untuk utas pemuat mengirim hasilnya.
    messages: Sender<Message>,
    shared: Arc<Mutex<Published>>,
    on_change: Box<dyn Fn(Change) + Send>,
    /// Kapan perubahan terakhir dikabarkan.
    announced: Instant,
    /// Posisi lagu atau unduhannya berubah tapi belum dikabarkan.
    owed: bool,
    /// Nomor muatan terakhir.
    jobs: u64,
    /// Lagu yang diputar begitu selesai dimuat.
    job: Option<Job>,
    /// Lagu berikutnya.
    next: Option<Prepared>,
    /// Lagu yang disiapkan lewat [`Player::prepare`].
    pressed: Option<Prepared>,
    /// Perangkat suara. Dibuka selagi lagu pertama dimuat, dan tidak pernah
    /// berpindah utas.
    output: Option<Output>,
    queue: Queue,
    /// Salinan lagu-lagu antrean untuk keadaan yang disiarkan. Dibuat ulang
    /// hanya saat antreannya berubah.
    shown: Arc<Vec<Song>>,
    repeat: Repeat,
    autoplay: bool,
    normalize: bool,
    equalizer: Gains,
    /// Kenyaringan lagu yang sedang diputar menurut YouTube.
    loudness_db: Option<f32>,
    /// Lagu yang lagu serupanya sedang dicari.
    extending: Option<String>,
    /// Lagu terakhir yang lagu serupanya sudah dicari, supaya tidak dicari
    /// dua kali.
    extended_for: Option<String>,
    /// Antrean habis selagi lagu serupa masih dicari. Begitu lagunya datang,
    /// pemutaran berlanjut.
    ended_waiting: bool,
    /// Lagu yang sudah dimuat ulang setelah server menolak sisa berkasnya.
    reloaded: Option<String>,
    /// Lagu yang dimuat ulang itu dan posisi untuk melanjutkannya.
    resume: Option<(String, Duration)>,
    status: Status,
    /// Unduhan lagu yang sedang diputar.
    progress: Option<Progress>,
    /// Lompatan yang sedang berjalan.
    seek: Option<PendingSeek>,
    /// Lompatan yang diminta saat lompatan lain masih berjalan. Hanya yang
    /// terakhir yang dijalankan.
    queued_seek: Option<Duration>,
    /// Lompatan pada lagu yang sudah ditinggalkan. Tetap diperiksa sampai
    /// selesai, supaya utas pembantunya tidak tertinggal.
    abandoned: Vec<PendingSeek>,
    /// Posisi akhir lagu yang selesai atau terputus, untuk ditampilkan selagi
    /// pemutar diam.
    ended_at: Option<Duration>,
    volume: f32,
    trouble: Option<Trouble>,
    stop_after_current: bool,
}

impl Controller {
    fn run(mut self) {
        loop {
            let message = if self.needs_tick() {
                match self.inbox.recv_timeout(TICK) {
                    Ok(message) => Some(message),
                    Err(RecvTimeoutError::Timeout) => None,
                    Err(RecvTimeoutError::Disconnected) => break,
                }
            } else {
                match self.inbox.recv() {
                    Ok(message) => Some(message),
                    Err(_) => break,
                }
            };

            match message {
                Some(Message::Command(Command::Shutdown)) => break,
                Some(Message::Command(command)) => self.handle(command),
                Some(Message::Loaded { number, outcome }) => self.loaded(number, outcome),
                Some(Message::More { for_id, outcome }) => self.extended(&for_id, outcome),
                None => {}
            }
            self.tick();
            self.publish();
        }
        self.halt();
    }

    /// Benar kalau ada yang perlu diperiksa berkala.
    fn needs_tick(&self) -> bool {
        let downloading = self
            .progress
            .as_ref()
            .is_some_and(|progress| progress.downloaded_bytes() < progress.total_bytes() && progress.error().is_none());
        self.status == Status::Playing || self.seek.is_some() || !self.abandoned.is_empty() || downloading || self.owed
    }

    fn handle(&mut self, command: Command) {
        match command {
            Command::Play { queue, index } => {
                self.resume = None;
                if self.queue.replace(queue, index) {
                    // Lagu serupa yang masih dicari untuk antrean lama dibuang.
                    self.extending = None;
                    self.extended_for = None;
                    self.queue_changed();
                    self.start_current();
                }
            }
            Command::Prepare(song) => self.press(song),
            Command::TogglePause => match self.status {
                Status::Playing => {
                    if let Some(output) = &self.output {
                        output.pause();
                        self.status = Status::Paused;
                    }
                }
                Status::Paused => {
                    if let Some(output) = &self.output {
                        output.resume();
                        self.status = Status::Playing;
                    }
                }
                Status::Idle => {
                    if !self.queue.is_empty() {
                        self.start_current();
                    }
                }
                Status::Loading => {}
            },
            Command::Seek(position) => self.seek_to(position),
            Command::SetVolume(volume) => {
                self.volume = volume.clamp(0.0, 1.0);
                self.apply_volume();
            }
            Command::Next => {
                self.resume = None;
                if self.queue.advance(self.repeat == Repeat::All) {
                    self.start_current();
                }
            }
            Command::Previous => {
                self.resume = None;
                let playing = matches!(self.status, Status::Playing | Status::Paused);
                if playing && (self.queue.index() == 0 || self.position() > RESTART_AFTER) {
                    self.seek_to(Duration::ZERO);
                } else if self.queue.retreat() || (!self.queue.is_empty() && self.status == Status::Idle) {
                    self.start_current();
                }
            }
            Command::JumpTo(position) => {
                self.resume = None;
                if self.queue.jump(position) {
                    self.start_current();
                }
            }
            Command::SetShuffle(on) => {
                self.queue.set_shuffle(on);
                self.queue_changed();
                self.maybe_extend();
            }
            Command::SetRepeat(repeat) => {
                self.repeat = repeat;
                self.maybe_extend();
            }
            Command::SetAutoplay(on) => {
                self.autoplay = on;
                self.maybe_extend();
            }
            Command::SetNormalize(on) => {
                self.normalize = on;
                self.apply_volume();
            }
            Command::SetEqualizer(gains) => {
                self.equalizer = equalizer::clamped(gains);
                if let Some(output) = &self.output {
                    output.set_equalizer(self.equalizer);
                }
                self.apply_volume();
            }
            Command::PlayNext(song) | Command::Enqueue(song) if self.queue.is_empty() => {
                self.resume = None;
                if self.queue.replace(vec![song], 0) {
                    self.queue_changed();
                    self.start_current();
                }
            }
            Command::PlayNext(song) => {
                if self.queue.insert_next(song) {
                    self.queue_changed();
                }
            }
            Command::Enqueue(song) => {
                if self.queue.append(vec![song]) > 0 {
                    self.queue_changed();
                }
            }
            Command::Move { from, to } => {
                if self.queue.move_song(from, to) {
                    self.queue_changed();
                    self.maybe_extend();
                }
            }
            Command::Remove(position) => {
                if self.queue.remove(position) {
                    self.queue_changed();
                    self.maybe_extend();
                }
            }
            Command::ClearUpcoming => {
                if self.queue.clear_upcoming() > 0 {
                    self.queue_changed();
                }
                // Lagu serupa tidak langsung mengisi lagi antrean yang baru
                // dikosongkan.
                self.extending = None;
                self.extended_for = self.queue.current().map(|song| song.video_id.clone());
            }
            Command::StopAfterCurrent(on) => self.stop_after_current = on,
            Command::Restore { queue, index, position } => {
                if self.status != Status::Idle || !self.queue.is_empty() || !self.queue.replace(queue, index) {
                    return;
                }
                self.queue_changed();
                if let Some(song) = self.queue.current()
                    && !position.is_zero()
                {
                    self.resume = Some((song.video_id.clone(), position));
                    self.ended_at = Some(position);
                }
            }
            Command::Shutdown => {}
        }
    }

    /// Menghentikan lagu yang sedang berjalan dan mulai memuat lagu yang
    /// sekarang ditunjuk antrean.
    fn start_current(&mut self) {
        self.halt();
        self.ended_waiting = false;
        let Some(song) = self.queue.current().cloned() else {
            self.status = Status::Idle;
            return;
        };
        if self.reloaded.as_deref() != Some(song.video_id.as_str()) {
            self.reloaded = None;
        }
        self.status = Status::Loading;
        self.trouble = None;
        self.ended_at = None;
        self.maybe_extend();

        let prepared = [self.pressed.take(), self.next.take()];
        match prepared.into_iter().flatten().find(|prepared| prepared.id() == song.video_id) {
            Some(Prepared::Ready { loaded, since, .. })
                if since.elapsed() < PREPARED_LASTS
                    && loaded.progress.as_ref().is_none_or(|progress| progress.error().is_none()) =>
            {
                return self.begin(loaded);
            }
            Some(Prepared::Loading(job)) => self.job = Some(job),
            _ => match self.load(song) {
                Ok(job) => self.job = Some(job),
                Err(err) => return self.fail(TroubleKind::Load, err.to_string()),
            },
        }
        // Membuka perangkat suara makan waktu sekitar 150 milidetik. Kalau
        // gagal, dicoba lagi saat lagunya siap.
        let _ = self.open_output();
    }

    /// Memuat `song` di utas lain. Hasilnya datang sebagai
    /// [`Message::Loaded`].
    fn load(&mut self, song: Song) -> io::Result<Job> {
        self.jobs += 1;
        let job = Job { number: self.jobs, id: song.video_id.clone(), dropped: Arc::default() };
        let (number, dropped) = (job.number, Arc::clone(&job.dropped));
        let (loader, messages) = (Arc::clone(&self.loader), self.messages.clone());
        thread::Builder::new().name("bftx-musik-muat".to_owned()).spawn(move || {
            let outcome = patiently(|| answered(|| loader(&song)), || !dropped.load(Ordering::Relaxed));
            let _ = messages.send(Message::Loaded { number, outcome });
        })?;
        Ok(job)
    }

    /// Mulai menyiapkan `song` tanpa memutarnya.
    fn prepared(&mut self, song: Song) -> Prepared {
        let id = song.video_id.clone();
        self.load(song).map_or(Prepared::Failed(id), Prepared::Loading)
    }

    /// Menyiapkan `song`, kecuali kalau sudah disiapkan atau sedang diputar.
    fn press(&mut self, song: Song) {
        let playing =
            self.status != Status::Idle && self.queue.current().is_some_and(|now| now.video_id == song.video_id);
        let held = [&self.pressed, &self.next].into_iter().flatten().any(|prepared| prepared.holds(&song.video_id));
        if !playing && !held {
            self.pressed = Some(self.prepared(song));
        }
    }

    /// Menyiapkan lagu sesudah lagu yang sedang diputar, begitu lagu sekarang
    /// tidak butuh jaringan lagi.
    fn prepare_next(&mut self) {
        if self.status != Status::Playing || self.stop_after_current {
            return;
        }
        let next = match self.repeat {
            Repeat::One => self.queue.current(),
            repeat => self.queue.upcoming(repeat == Repeat::All),
        };
        let Some(next) = next else { return };
        if self.next.as_ref().is_some_and(|prepared| prepared.id() == next.video_id) {
            return;
        }
        let downloaded =
            self.progress.as_ref().is_none_or(|progress| progress.downloaded_bytes() >= progress.total_bytes());
        if downloaded || self.position() >= PREPARE_AFTER {
            let next = next.clone();
            self.next = Some(self.prepared(next));
        }
    }

    fn loaded(&mut self, number: u64, outcome: Result<Loaded>) {
        if self.job.as_ref().is_some_and(|job| job.number == number) {
            self.job = None;
            return match outcome {
                Ok(loaded) => self.begin(loaded),
                Err(err) => self.fail(TroubleKind::Load, err.to_string()),
            };
        }
        for slot in [&mut self.pressed, &mut self.next] {
            if let Some(Prepared::Loading(job)) = slot
                && job.number == number
            {
                let id = job.id.clone();
                *slot = Some(match outcome {
                    Ok(loaded) => Prepared::Ready { id, loaded, since: Instant::now() },
                    Err(_) => Prepared::Failed(id),
                });
                return;
            }
        }
        // Pengguna sudah memilih lagu lain. Hasil ini dibuang; unduhannya
        // berhenti sendiri saat sumbernya dilepas.
    }

    /// Membuka perangkat suara, kalau belum.
    fn open_output(&mut self) -> Result<()> {
        if self.output.is_none() {
            let output = Output::open()?;
            output.set_equalizer(self.equalizer);
            self.output = Some(output);
        }
        Ok(())
    }

    /// Memutar lagu yang sudah dimuat.
    fn begin(&mut self, loaded: Loaded) {
        if let Err(err) = self.open_output() {
            return self.fail(TroubleKind::Device, err.to_string());
        }
        self.loudness_db = loaded.loudness_db;
        self.apply_volume();
        if let Some(output) = &mut self.output {
            if let Some(progress) = &loaded.progress {
                progress.take_all();
            }
            output.play(loaded.source);
            self.progress = loaded.progress;
            self.status = Status::Playing;
        }
        // Lagu yang dimuat ulang setelah terputus dilanjutkan dari posisinya.
        if let Some((id, at)) = self.resume.take()
            && self.queue.current().is_some_and(|song| song.video_id == id)
            && !at.is_zero()
        {
            self.seek_to(at);
        }
    }

    fn seek_to(&mut self, position: Duration) {
        if !matches!(self.status, Status::Playing | Status::Paused) {
            return;
        }
        if self.seek.is_some() {
            self.queued_seek = Some(position);
            return;
        }
        // Gagal di sini berarti lagunya baru saja berakhir. Pemeriksaan
        // berkala yang menanganinya.
        if let Some(output) = &self.output {
            self.seek = output.begin_seek(position).ok();
        }
    }

    /// Pemeriksaan berkala: hasil lompatan dan akhir lagu.
    fn tick(&mut self) {
        self.abandoned.retain_mut(|seek| seek.poll(Duration::ZERO).is_none());

        if let Some(seek) = &mut self.seek {
            // Lompatan yang gagal tidak dilaporkan sendiri. Kalau lagunya ikut
            // mati, sebabnya terbaca di bawah saat lagu berakhir.
            if seek.poll(Duration::ZERO).is_some() {
                self.seek = None;
                if let Some(position) = self.queued_seek.take() {
                    self.seek_to(position);
                }
            }
        }

        let finished = self.status == Status::Playing
            && self.seek.is_none()
            && self.output.as_ref().is_some_and(Output::is_finished);
        if !finished {
            return self.prepare_next();
        }

        let download_error = self.progress.as_ref().and_then(Progress::error);
        let decode_error = self.output.as_ref().and_then(Output::failure);
        match download_error.or(decode_error) {
            Some(detail) if detail.contains("403") && self.reload_after_cut() => {}
            Some(detail) => self.fail(TroubleKind::Cut, detail),
            // Berhenti di akhir lagu: antrean pindah ke lagu berikutnya tanpa
            // memutarnya.
            None if self.stop_after_current => {
                self.stop_after_current = false;
                let moved = self.repeat != Repeat::One && self.queue.advance(self.repeat == Repeat::All);
                self.ended_at = if moved { None } else { self.output.as_ref().and_then(Output::duration) };
                self.halt();
                self.status = Status::Idle;
            }
            None if self.repeat == Repeat::One => self.start_current(),
            None if self.queue.advance(self.repeat == Repeat::All) => self.start_current(),
            None => {
                self.ended_at = self.output.as_ref().and_then(Output::duration);
                self.halt();
                self.status = Status::Idle;
                self.ended_waiting = self.extending.is_some();
            }
        }
    }

    /// Kekuatan sinyal untuk volume sekarang, dipelankan sebanyak selisih
    /// kenyaringan lagu kalau penyamaan kekerasan menyala. Lagu yang lebih
    /// pelan dari acuan tidak dikeraskan, sama seperti di YouTube.
    ///
    /// Pita equalizer yang dinaikkan bisa membuat suara melewati batas dan
    /// pecah. Kekuatannya dibatasi supaya itu tidak terjadi.
    fn level(&self) -> f32 {
        let damping = match self.loudness_db {
            Some(db) if self.normalize && db > 0.0 => 10f32.powf(-db / 20.0),
            _ => 1.0,
        };
        (gain(self.volume) * damping).min(1.0 / equalizer::peak(&self.equalizer))
    }

    fn apply_volume(&mut self) {
        let level = self.level();
        if let Some(output) = &mut self.output {
            output.set_volume(level);
        }
    }

    /// Membuat ulang salinan antrean yang disiarkan.
    fn queue_changed(&mut self) {
        self.shown = Arc::new(self.queue.songs().to_vec());
    }

    /// Mulai mencari lagu serupa kalau lagu yang sedang diputar adalah lagu
    /// terakhir, putar otomatis menyala, dan antrean tidak diulang.
    fn maybe_extend(&mut self) {
        let Some(more) = self.more.clone() else { return };
        let Some(song) = self.queue.current().cloned() else { return };
        let wanted = self.autoplay
            && self.repeat == Repeat::Off
            && self.queue.is_last()
            && self.extending.is_none()
            && self.extended_for.as_deref() != Some(song.video_id.as_str());
        if !wanted {
            return;
        }
        self.extending = Some(song.video_id.clone());
        let messages = self.messages.clone();
        let spawned = thread::Builder::new().name("bftx-musik-lagu-serupa".to_owned()).spawn(move || {
            let outcome = answered(|| more(&song));
            let _ = messages.send(Message::More { for_id: song.video_id, outcome });
        });
        if spawned.is_err() {
            self.extending = None;
        }
    }

    /// Lagu serupa sudah datang. Lagu yang belum ada di antrean ditambahkan
    /// di belakang. Kalau antrean sudah habis selagi menunggu, pemutaran
    /// berlanjut ke lagu tambahan pertama.
    fn extended(&mut self, for_id: &str, outcome: Result<Vec<Song>>) {
        if self.extending.as_deref() != Some(for_id) {
            return;
        }
        self.extending = None;
        self.extended_for = Some(for_id.to_owned());
        let waiting = std::mem::take(&mut self.ended_waiting);
        let Ok(songs) = outcome else { return };
        if !self.autoplay || self.queue.append(songs) == 0 {
            return;
        }
        self.queue_changed();
        if waiting && self.status == Status::Idle && self.queue.advance(false) {
            self.start_current();
        }
    }

    /// Memuat ulang lagu yang terputus karena server menolak sisa berkas
    /// utuhnya (403), sekali per lagu, lalu melanjutkannya dari posisi
    /// terakhir. Mesin sudah menandai sesinya terpotong, jadi pemuatan ulang
    /// memakai versi HLS. Benar kalau lagunya dimuat ulang.
    fn reload_after_cut(&mut self) -> bool {
        let Some(id) = self.queue.current().map(|song| song.video_id.clone()) else { return false };
        if self.reloaded.as_deref() == Some(id.as_str()) {
            return false;
        }
        let at = self.position();
        self.reloaded = Some(id.clone());
        self.resume = Some((id, at));
        // Lagu berikutnya yang sudah disiapkan bisa kena potongan yang sama.
        self.next = None;
        self.start_current();
        true
    }

    /// Menghentikan lagu dan mencatat sebabnya.
    fn fail(&mut self, kind: TroubleKind, detail: String) {
        self.resume = None;
        self.ended_at = Some(self.position());
        self.halt();
        self.status = Status::Idle;
        self.trouble = Some(Trouble { kind, detail });
    }

    /// Menghentikan lagu yang sedang berjalan, kalau ada.
    fn halt(&mut self) {
        self.job = None;
        // Unduhan dibatalkan sebelum pemutaran dihentikan, supaya utas suara
        // yang sedang menunggu data langsung terbebas.
        if let Some(progress) = self.progress.take() {
            progress.cancel();
        }
        if let Some(output) = &self.output {
            output.stop();
        }
        if let Some(seek) = self.seek.take() {
            self.abandoned.push(seek);
        }
        self.queued_seek = None;
    }

    fn position(&self) -> Duration {
        match (&self.seek, &self.output, self.status) {
            // Selagi lompatan berjalan, posisi yang dituju yang ditampilkan.
            (Some(seek), _, _) => self.queued_seek.unwrap_or(seek.position()),
            (None, Some(output), Status::Playing | Status::Paused) => output.position(),
            _ => self.ended_at.unwrap_or(Duration::ZERO),
        }
    }

    fn publish(&mut self) {
        let song = self.queue.current().cloned();
        let playing = matches!(self.status, Status::Playing | Status::Paused);
        let stated = song.as_ref().and_then(|song| song.duration_secs).map(|secs| Duration::from_secs(u64::from(secs)));
        let duration = match (&self.output, playing) {
            (Some(output), true) => output.duration().or(stated),
            _ => stated,
        };
        let downloaded = match (&self.progress, playing) {
            (Some(progress), _) => (progress.downloaded_bytes() as f64 / progress.total_bytes().max(1) as f64) as f32,
            // Berkas di komputer sudah lengkap sejak awal.
            (None, true) => 1.0,
            (None, false) => 0.0,
        };
        let snapshot = Snapshot {
            status: self.status,
            song,
            index: self.queue.index(),
            queue_len: self.queue.len(),
            queue: Arc::clone(&self.shown),
            shuffle: self.queue.is_shuffled(),
            repeat: self.repeat,
            position: self.position(),
            duration,
            downloaded,
            volume: self.volume,
            trouble: self.trouble.clone(),
            stop_after_current: self.stop_after_current,
        };

        let mut shared = lock(&self.shared);
        let before = &shared.snapshot;
        let changed = *before != snapshot;
        let flows = changed && snapshot.only_moved_on(before);
        let advances = self.status == Status::Playing && self.seek.is_none() && snapshot.position > before.position;
        *shared = Published { snapshot, measured: advances.then(Instant::now) };
        drop(shared);
        if changed && !flows {
            self.announce(Change::State);
            return;
        }
        self.owed |= flows;
        if self.owed && self.announced.elapsed() >= PROGRESS_EVERY {
            self.announce(Change::Progress);
        }
    }

    fn announce(&mut self, change: Change) {
        self.owed = false;
        self.announced = Instant::now();
        (self.on_change)(change);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_panicking_loader_still_answers() {
        assert_eq!(answered(|| Ok(7)).unwrap(), 7);
        assert!(matches!(answered(|| -> Result<u32> { panic!("dibuat panik") }), Err(Error::Decode(_))));
    }

    #[test]
    fn network_failures_are_tried_again() {
        let tries = std::cell::Cell::new(0);
        let load = |outcomes: fn(u32) -> Result<u32>| {
            tries.set(0);
            patiently(
                || {
                    tries.set(tries.get() + 1);
                    outcomes(tries.get())
                },
                || true,
            )
        };
        let lost = || Error::Network("putus".to_owned());
        assert_eq!(
            load(|count| if count < 3 { Err(Error::Network("putus".to_owned())) } else { Ok(count) }).unwrap(),
            3
        );
        assert!(load(|_| Err(Error::Network("putus".to_owned()))).is_err());
        assert_eq!(tries.get(), LOAD_TRIES);
        // Lagu yang memang tidak bisa diputar tidak dicoba lagi.
        assert!(load(|_| Err(Error::NoAudioFormat)).is_err());
        assert_eq!(tries.get(), 1);
        // Begitu juga lagu yang sudah ditinggalkan.
        tries.set(0);
        let dropped = patiently(
            || {
                tries.set(tries.get() + 1);
                Err::<(), _>(lost())
            },
            || false,
        );
        assert!(dropped.is_err());
        assert_eq!(tries.get(), 1);
    }

    #[test]
    fn volume_curve() {
        assert_eq!(gain(0.0), 0.0);
        assert_eq!(gain(1.0), 1.0);
        assert_eq!(gain(0.5), 0.25);
        assert_eq!(gain(-1.0), 0.0);
        assert_eq!(gain(7.0), 1.0);
    }

    #[test]
    fn a_waiting_queue_is_rearranged() {
        let loader: Loader = Arc::new(|_| panic!("tidak ada yang diputar"));
        let player = Player::start(loader, |_| {});
        let song = |id: &str| Song {
            video_id: id.to_owned(),
            title: id.to_owned(),
            artists: Vec::new(),
            album: None,
            duration_secs: Some(180),
            thumbnail: None,
            explicit: false,
        };
        player.restore(["a", "b", "c", "d"].map(song).to_vec(), 1, Duration::from_secs(30));
        player.move_song(0, 9);
        player.move_song(3, 0);
        let started = Instant::now();
        let now = loop {
            let now = player.snapshot();
            if now.index == 2 {
                break now;
            }
            assert!(started.elapsed() < Duration::from_secs(5), "antreannya tidak berubah: {now:?}");
            thread::sleep(Duration::from_millis(5));
        };
        assert_eq!(now.queue.iter().map(|song| song.video_id.as_str()).collect::<String>(), "dabc");
        assert_eq!(now.song.map(|song| song.video_id).as_deref(), Some("b"));
        assert_eq!((now.status, now.position), (Status::Idle, Duration::from_secs(30)), "lagunya tidak terganggu");
    }

    #[test]
    fn a_song_that_moves_on_is_told_from_a_change() {
        let before = Snapshot { status: Status::Playing, position: Duration::from_secs(10), ..Snapshot::default() };
        let after = |millis: u64| Snapshot { position: Duration::from_millis(millis), ..before.clone() };
        assert!(after(10_100).only_moved_on(&before));
        assert!(Snapshot { downloaded: 0.5, ..after(10_100) }.only_moved_on(&before));
        // Lompatan maju, lompatan mundur, dan jeda dikabarkan saat itu juga.
        assert!(!after(40_000).only_moved_on(&before));
        assert!(!after(9_900).only_moved_on(&before));
        assert!(!Snapshot { status: Status::Paused, ..after(10_100) }.only_moved_on(&before));
        assert!(!Snapshot { volume: 0.1, ..after(10_100) }.only_moved_on(&before));
    }

    #[test]
    fn neighbours_in_queue() {
        let mut snapshot = Snapshot::default();
        assert!(!snapshot.has_next() && !snapshot.has_previous());
        snapshot.queue_len = 3;
        assert!(snapshot.has_next() && !snapshot.has_previous());
        snapshot.index = 2;
        assert!(!snapshot.has_next() && snapshot.has_previous());
    }
}
