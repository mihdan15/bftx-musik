//! Sampul dan foto untuk tampilan.
//!
//! Gambar diunduh dan dibuka di utas sendiri, jadi jendela tidak pernah
//! menunggu jaringan. Hanya gambar yang benar-benar digambar yang diminta,
//! dan gambar yang lama tidak dipakai dibuang supaya memori tetap kecil.
//!
//! Supaya sampul tetap tajam, gambar diunduh sekitar dua kali ukuran
//! tampilnya, lalu dikecilkan di sini dengan saringan Lanczos tepat ke ukuran
//! tampilnya dalam piksel layar. Kartu grafis tinggal menyalin tiap titik
//! gambar ke satu piksel. Kalau kartu grafis yang mengecilkan, ia memakai
//! saringan sederhana dan sampul kecil jadi lembek. Sampul yang memang sudah
//! besar diunduh sedikit di atas ukuran tampilnya saja.
//!
//! Berkas yang sudah diunduh disimpan sebentar, jadi sampul yang berubah
//! ukuran (misalnya saat jendela diubah ukurannya) tidak diunduh ulang.
//! Selama ukuran baru dibuat, ukuran lama yang masih ada tetap digambar.
//!
//! Tiap gambar yang dibuka juga dicatat warna utamanya, untuk cahaya dan latar
//! berwarna di sekitar sampul, dan terangnya, supaya tulisan di atas latar itu
//! tetap terbaca.

use std::collections::{HashMap, HashSet};
use std::io::Cursor;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Condvar, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use bftx_musik_core::images::{addresses, is_video_picture};
use bftx_musik_core::{guard, palette};
use egui::{self, Color32, ColorImage, TextureHandle, TextureId, TextureOptions, Vec2};
use image::imageops;
use image::{DynamicImage, RgbaImage};

use crate::scale::{self, Picture};

/// Mengambil isi berkas gambar dari alamatnya.
pub type Fetcher = Arc<dyn Fn(&str) -> Result<Vec<u8>, String> + Send + Sync>;

const WORKERS: usize = 4;
/// Batas memori untuk semua gambar yang sedang disimpan. Yang sedang tampil
/// tidak pernah dibuang. Yang lain hanya untuk kembali ke halaman sebelumnya,
/// dan cepat dibuat lagi dari berkasnya. Satu sampul besar bisa lebih dari 3 MB.
const BUDGET_BYTES: usize = 10 * 1024 * 1024;
/// Batas memori untuk berkas gambar yang sudah diunduh.
const SOURCE_BUDGET: usize = 6 * 1024 * 1024;
/// Batasnya selama jendelanya tidak tampil: cukup untuk satu halaman.
const SOURCES_AT_REST: usize = 2 * 1024 * 1024;
/// Jeda sebelum gambar yang gagal dicoba lagi.
const RETRY_AFTER: Duration = Duration::from_secs(20);
/// Gambar yang sudah tidak diminta selama bingkai sebanyak ini batal diunduh.
const STALE_FRAMES: u64 = 90;
/// Gambar diunduh sebesar ini kali ukuran tampilnya.
const FETCH_SCALE: f32 = 2.0;
/// Ukuran unduhan dibulatkan ke kelipatan ini, supaya ukuran tampil yang
/// hampir sama memakai berkas yang sama.
const FETCH_STEP: u32 = 64;
const MIN_FETCH: u32 = 128;
/// Mulai ukuran unduhan ini, sampul cukup diunduh sebesar `LARGE_SCALE` kali
/// ukuran tampilnya.
const LARGE_FETCH: u32 = 1024;
const LARGE_SCALE: f32 = 1.25;
const MAX_FETCH: u32 = 2048;
/// Sisi terpanjang sampul yang dibuat.
const MAX_SIDE: u32 = 1600;
/// Sisi terbesar berkas gambar yang mau dibuka.
const MAX_SOURCE_SIDE: u32 = 4096;
/// Lama gambar yang baru selesai dimuat memudar masuk, dalam detik.
const FADE_IN: f64 = 0.16;
/// Gambar kabur dibuat dari gambar sekecil ini, lalu direntangkan saat
/// digambar. Hasilnya tetap halus karena isinya sudah kabur.
const BLURRED_SOURCE: u32 = 96;
const BLURRED_SIDE: u32 = 48;
/// Warna utama dan sampul terakhir per gambar dicatat paling banyak sebanyak
/// ini, lalu catatannya dirapikan.
const COLORS_KEPT: usize = 4000;

/// Bentuk gambar yang disimpan.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Crop {
    /// Bagian tengahnya dipotong persegi.
    Square,
    /// Utuh, dengan perbandingan sisi aslinya.
    Whole,
    /// Persegi kecil yang dikaburkan, untuk latar berwarna.
    Blurred,
}

impl Crop {
    fn prefix(self) -> &'static str {
        match self {
            Crop::Square => "",
            Crop::Whole => "utuh:",
            Crop::Blurred => "kabur:",
        }
    }
}

pub struct Images {
    ctx: egui::Context,
    slots: HashMap<String, Slot>,
    /// Warna utama dan terang tiap gambar, menurut alamat yang diberikan
    /// pemanggil.
    tones: HashMap<String, Tone>,
    /// Sampul terakhir yang selesai dibuat untuk tiap gambar dan bentuk,
    /// untuk digambar selama ukuran lain masih dibuat.
    latest: HashMap<String, String>,
    shared: Arc<Shared>,
    finished: Receiver<Finished>,
    frame: u64,
    /// Waktu egui pada bingkai ini, dalam detik.
    now: f64,
    /// Ukuran gambarnya sedang berubah-ubah, lihat [`Images::hold`].
    held: bool,
    budget: usize,
}

/// Gambar yang siap digambar.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Shown {
    pub id: TextureId,
    /// 0 saat gambar baru selesai dimuat, naik ke 1 dalam sekejap, supaya
    /// gambar tidak muncul mendadak.
    pub opacity: f32,
    /// Ukuran teksturnya dalam piksel, untuk menghitung bagian yang mengisi
    /// sebuah bidang.
    pub size: Vec2,
}

/// Kesan warna sebuah gambar.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Tone {
    pub color: Color32,
    /// Terangnya, dari 0 (hitam) sampai 1 (putih). Diukur dari bagian yang
    /// terang, bukan rata-ratanya: seperlima gambarnya lebih terang daripada
    /// ini.
    pub light: f32,
}

enum Slot {
    Waiting { wanted: Arc<AtomicU64> },
    Ready { texture: TextureHandle, used: u64, since: f64 },
    Failed { at: Instant },
}

struct Job {
    key: String,
    /// Bentuk dan alamat dari pemanggil, tanpa ukuran.
    base: String,
    /// Alamat-alamat yang diunduh, dicoba berurutan: alamat pemanggil dengan
    /// ukuran unduhan, didahului versi besarnya kalau ada.
    addresses: Vec<String>,
    /// Alamat dari pemanggil, untuk mencatat warna utamanya.
    source: String,
    crop: Crop,
    /// Ukuran sampul yang dibuat, dalam piksel layar.
    target: [u32; 2],
    /// Bingkai terakhir yang meminta gambar ini.
    wanted: Arc<AtomicU64>,
}

struct Finished {
    key: String,
    base: String,
    source: String,
    outcome: Outcome,
}

enum Outcome {
    Image {
        image: ColorImage,
        tone: Tone,
    },
    Failed,
    /// Tidak jadi diunduh karena sudah tidak diminta.
    Skipped,
}

struct Shared {
    /// Tumpukan: yang terakhir diminta dikerjakan lebih dulu, karena itulah
    /// yang sedang terlihat.
    jobs: Mutex<Vec<Job>>,
    wake: Condvar,
    closed: AtomicBool,
    frame: AtomicU64,
    /// Berkas yang sudah diunduh, menurut alamat unduhannya.
    sources: Mutex<Sources>,
    /// Alamat yang ternyata tidak punya gambar, supaya tidak dicoba lagi tiap
    /// kali ukuran tampilnya berubah.
    missing: Mutex<HashSet<String>>,
}

impl Shared {
    /// Berkas gambar dari alamat pertama yang berhasil: yang sudah diunduh
    /// tadi, atau diunduh sekarang.
    fn file(&self, fetch: &Fetcher, addresses: &[String]) -> Result<Arc<Vec<u8>>, String> {
        let mut refused = Vec::new();
        let mut failure = "alamatnya tidak ada".to_owned();
        for address in addresses {
            if lock(&self.missing).contains(address) {
                continue;
            }
            let stored = lock(&self.sources).get(address);
            let file = match stored {
                Some(file) => Ok(file),
                None => fetch(address).map(|bytes| {
                    let file = Arc::new(bytes);
                    lock(&self.sources).put(address.clone(), Arc::clone(&file), SOURCE_BUDGET);
                    file
                }),
            };
            match file {
                Ok(file) => {
                    // Alamat berikutnya berhasil, jadi yang tadi gagal bukan
                    // karena jaringannya putus.
                    lock(&self.missing).extend(refused);
                    return Ok(file);
                }
                Err(err) => {
                    failure = err;
                    refused.push(address.clone());
                }
            }
        }
        Err(failure)
    }
}

/// Berkas gambar yang sudah diunduh. Yang paling lama tidak dipakai dibuang
/// lebih dulu kalau melewati batasnya.
#[derive(Default)]
struct Sources {
    files: HashMap<String, (Arc<Vec<u8>>, u64)>,
    bytes: usize,
    clock: u64,
}

impl Sources {
    fn get(&mut self, address: &str) -> Option<Arc<Vec<u8>>> {
        self.clock += 1;
        let clock = self.clock;
        self.files.get_mut(address).map(|(file, used)| {
            *used = clock;
            Arc::clone(file)
        })
    }

    fn put(&mut self, address: String, file: Arc<Vec<u8>>, budget: usize) {
        self.clock += 1;
        self.bytes += file.len();
        if let Some((old, _)) = self.files.insert(address, (file, self.clock)) {
            self.bytes -= old.len();
        }
        self.shrink(budget);
    }

    /// Membuang yang paling lama tidak dipakai sampai muat di `budget`.
    fn shrink(&mut self, budget: usize) {
        while self.bytes > budget && self.files.len() > 1 {
            let Some(oldest) = self.files.iter().min_by_key(|(_, (_, used))| *used).map(|(key, _)| key.clone()) else {
                break;
            };
            if let Some((file, _)) = self.files.remove(&oldest) {
                self.bytes -= file.len();
            }
        }
    }
}

impl Images {
    /// Penyimpan gambar dengan batas memori biasa.
    pub fn new(ctx: &egui::Context, fetch: Fetcher) -> Images {
        Images::with_budget(ctx, fetch, BUDGET_BYTES)
    }

    /// Seperti [`Images::new`], dengan batas memori sendiri.
    pub fn with_budget(ctx: &egui::Context, fetch: Fetcher, budget: usize) -> Images {
        let shared = Arc::new(Shared {
            jobs: Mutex::new(Vec::new()),
            wake: Condvar::new(),
            closed: AtomicBool::new(false),
            frame: AtomicU64::new(0),
            sources: Mutex::new(Sources::default()),
            missing: Mutex::new(HashSet::new()),
        });
        let (for_finished, finished) = mpsc::channel();
        for number in 0..WORKERS {
            let shared = Arc::clone(&shared);
            let fetch = Arc::clone(&fetch);
            let for_finished = for_finished.clone();
            let ctx = ctx.clone();
            // Kalau utas tidak bisa dibuat, gambar hanya tidak muncul.
            let _ = thread::Builder::new()
                .name(format!("bftx-musik-gambar-{number}"))
                .spawn(move || work(&shared, &fetch, &for_finished, &ctx));
        }
        Images {
            ctx: ctx.clone(),
            slots: HashMap::new(),
            tones: HashMap::new(),
            latest: HashMap::new(),
            shared,
            finished,
            frame: 0,
            now: 0.0,
            held: false,
            budget,
        }
    }

    /// Dipanggil sekali di awal tiap bingkai: menerima gambar yang sudah
    /// selesai dan membuang yang sudah lama tidak dipakai.
    pub fn begin_frame(&mut self) {
        self.frame += 1;
        self.now = self.ctx.input(|input| input.time);
        self.held = false;
        self.shared.frame.store(self.frame, Ordering::Relaxed);

        for Finished { key, base, source, outcome } in self.finished.try_iter() {
            match outcome {
                Outcome::Image { image, tone } => {
                    // Ukuran baru dari gambar yang sudah tampil langsung
                    // menggantikannya. Gambar yang baru pertama kali tampil
                    // memudar masuk.
                    let replacing = self
                        .latest
                        .get(&base)
                        .is_some_and(|shown| matches!(self.slots.get(shown), Some(Slot::Ready { .. })));
                    let since = if replacing { f64::NEG_INFINITY } else { self.now };
                    let texture = self.ctx.load_texture(key.clone(), image, TextureOptions::LINEAR);
                    self.slots.insert(key.clone(), Slot::Ready { texture, used: self.frame, since });
                    if self.tones.len() >= COLORS_KEPT {
                        self.tones.clear();
                    }
                    self.tones.insert(source, tone);
                    if self.latest.len() >= COLORS_KEPT {
                        let slots = &self.slots;
                        self.latest.retain(|_, shown| slots.contains_key(shown));
                    }
                    self.latest.insert(base, key);
                }
                Outcome::Failed => {
                    self.slots.insert(key, Slot::Failed { at: Instant::now() });
                }
                Outcome::Skipped => {
                    self.slots.remove(&key);
                }
            }
        }
        self.evict();
    }

    /// Gambar di `url`, dipotong persegi, untuk digambar selebar `points`.
    /// `None` selama gambarnya belum ada. Gambar yang belum ada langsung
    /// dimintakan.
    pub fn get(&mut self, url: &str, points: f32) -> Option<TextureId> {
        self.shown(url, points).map(|shown| shown.id)
    }

    /// Seperti [`Images::get`], dengan kepekatan untuk memudar masuk. Selama
    /// gambar masih memudar, bingkai berikutnya diminta. Sampulnya dibuat
    /// tepat selebar `points` dalam piksel layar.
    pub fn shown(&mut self, url: &str, points: f32) -> Option<Shown> {
        let side = pixels_of(points, self.ctx.pixels_per_point());
        self.request(url, Crop::Square, [side, side])
    }

    /// Gambar di `url` utuh, dengan perbandingan sisi aslinya, dibuat cukup
    /// besar untuk menutupi bidang seluas `area` tanpa dibesarkan lagi.
    pub fn whole(&mut self, url: &str, area: Vec2) -> Option<Shown> {
        let ppp = self.ctx.pixels_per_point();
        self.request(url, Crop::Whole, [pixels_of(area.x, ppp), pixels_of(area.y, ppp)])
    }

    /// Gambar di `url` yang dikecilkan dan dikaburkan, untuk latar berwarna.
    pub fn blurred(&mut self, url: &str) -> Option<Shown> {
        self.request(url, Crop::Blurred, [BLURRED_SIDE, BLURRED_SIDE])
    }

    /// Melepas semua gambar yang sudah jadi, selama jendelanya tidak tampil.
    /// Berkas yang terakhir dipakai tetap ada, jadi yang terlihat cepat dibuat
    /// lagi.
    pub fn rest(&mut self) {
        self.slots.retain(|_, slot| !matches!(slot, Slot::Ready { .. }));
        self.latest.clear();
        lock(&self.shared.sources).shrink(SOURCES_AT_REST);
    }

    /// Pada bingkai ini, gambar yang ukurannya belum ada memakai ukuran lain
    /// yang sudah siap. Untuk tata letak yang sedang bergerak: ukurannya
    /// berganti tiap bingkai, dan hanya ukuran terakhirnya yang perlu dibuat.
    pub fn hold(&mut self) {
        self.held = true;
    }

    /// Warna utama gambar di `url`, kalau gambar itu pernah selesai dimuat
    /// dalam bentuk apa pun.
    pub fn color(&self, url: &str) -> Option<Color32> {
        self.tones.get(url).map(|tone| tone.color)
    }

    /// Terang gambar di `url`, lihat [`Tone::light`].
    pub fn light(&self, url: &str) -> Option<f32> {
        self.tones.get(url).map(|tone| tone.light)
    }

    fn request(&mut self, url: &str, crop: Crop, target: [u32; 2]) -> Option<Shown> {
        let base = format!("{}{url}", crop.prefix());
        let key = format!("{}x{}|{base}", target[0], target[1]);
        match self.slots.get_mut(&key) {
            Some(Slot::Ready { texture, used, since }) => {
                *used = self.frame;
                let opacity = ((self.now - *since) / FADE_IN).clamp(0.0, 1.0) as f32;
                if opacity < 1.0 {
                    self.ctx.request_repaint();
                }
                return Some(Shown { id: texture.id(), opacity, size: texture.resolution_vec2() });
            }
            Some(Slot::Waiting { wanted }) => {
                wanted.store(self.frame, Ordering::Relaxed);
                return self.fallback(&base);
            }
            Some(Slot::Failed { at }) if at.elapsed() < RETRY_AFTER => return self.fallback(&base),
            Some(Slot::Failed { .. }) | None => {}
        }

        if self.held
            && let Some(shown) = self.fallback(&base)
        {
            return Some(shown);
        }
        let fetch = match crop {
            Crop::Blurred => BLURRED_SOURCE,
            // Gambar video melebar 16:9, jadi yang dihitung sisi pendeknya.
            Crop::Whole if is_video_picture(url) => fetch_side(target[1].max(target[0].saturating_mul(9).div_ceil(16))),
            Crop::Square | Crop::Whole => fetch_side(target[0].max(target[1])),
        };
        let addresses = addresses(url, fetch);
        let wanted = Arc::new(AtomicU64::new(self.frame));
        self.slots.insert(key.clone(), Slot::Waiting { wanted: Arc::clone(&wanted) });
        let job = Job { key, base: base.clone(), addresses, source: url.to_owned(), crop, target, wanted };
        lock(&self.shared.jobs).push(job);
        self.shared.wake.notify_one();
        self.fallback(&base)
    }

    /// Sampul lain dari gambar dan bentuk yang sama yang sudah siap, untuk
    /// digambar selama ukuran yang diminta masih dibuat.
    fn fallback(&mut self, base: &str) -> Option<Shown> {
        let key = self.latest.get(base)?;
        match self.slots.get_mut(key) {
            Some(Slot::Ready { texture, used, .. }) => {
                *used = self.frame;
                Some(Shown { id: texture.id(), opacity: 1.0, size: texture.resolution_vec2() })
            }
            _ => None,
        }
    }

    /// Jumlah gambar yang sedang disimpan dan memori yang dipakainya.
    pub fn usage(&self) -> (usize, usize) {
        let ready = self.slots.values().filter_map(|slot| match slot {
            Slot::Ready { texture, .. } => Some(texture.byte_size()),
            _ => None,
        });
        ready.fold((0, 0), |(count, bytes), size| (count + 1, bytes + size))
    }

    /// Jumlah gambar yang sudah diminta dan belum selesai dimuat.
    pub fn waiting(&self) -> usize {
        self.slots.values().filter(|slot| matches!(slot, Slot::Waiting { .. })).count()
    }

    fn evict(&mut self) {
        let (_, mut bytes) = self.usage();
        if bytes <= self.budget {
            return;
        }
        let mut idle: Vec<(u64, usize, String)> = self
            .slots
            .iter()
            .filter_map(|(key, slot)| match slot {
                // Yang dipakai di bingkai ini atau bingkai lalu tidak dibuang.
                Slot::Ready { texture, used, .. } if *used + 1 < self.frame => {
                    Some((*used, texture.byte_size(), key.clone()))
                }
                _ => None,
            })
            .collect();
        idle.sort_unstable();
        for (_, size, key) in idle {
            if bytes <= self.budget {
                break;
            }
            self.slots.remove(&key);
            bytes -= size;
        }
    }
}

impl Drop for Images {
    fn drop(&mut self) {
        self.shared.closed.store(true, Ordering::Relaxed);
        self.shared.wake.notify_all();
    }
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Lebar tampil `points` dalam piksel layar, dibulatkan.
fn pixels_of(points: f32, pixels_per_point: f32) -> u32 {
    let pixels = points * pixels_per_point;
    if pixels.is_finite() { pixels.round().clamp(1.0, MAX_SIDE as f32) as u32 } else { 1 }
}

/// Sisi berkas yang diunduh untuk sampul selebar `pixels` piksel.
fn fetch_side(pixels: u32) -> u32 {
    let times = |scale: f32| (pixels as f32 * scale).ceil() as u32;
    let wanted = times(FETCH_SCALE).min(LARGE_FETCH).max(times(LARGE_SCALE));
    wanted.div_ceil(FETCH_STEP).saturating_mul(FETCH_STEP).clamp(MIN_FETCH, MAX_FETCH)
}

fn work(shared: &Shared, fetch: &Fetcher, finished: &Sender<Finished>, ctx: &egui::Context) {
    loop {
        let job = {
            let mut jobs = lock(&shared.jobs);
            loop {
                if shared.closed.load(Ordering::Relaxed) {
                    return;
                }
                if let Some(job) = jobs.pop() {
                    break job;
                }
                jobs = shared.wake.wait(jobs).unwrap_or_else(|poisoned| poisoned.into_inner());
            }
        };

        let stale = job.wanted.load(Ordering::Relaxed) + STALE_FRAMES < shared.frame.load(Ordering::Relaxed);
        let outcome = if stale {
            Outcome::Skipped
        } else {
            let file = shared.file(fetch, &job.addresses);
            // Panik karena berkas yang rusak hanya menggagalkan gambar itu,
            // utasnya tetap jalan.
            let opened = file.and_then(|file| {
                guard::catch(|| open(&file, job.crop, job.target)).unwrap_or(Err("berkasnya rusak".to_owned()))
            });
            match opened {
                Ok((image, tone)) => Outcome::Image { image, tone },
                Err(_) => Outcome::Failed,
            }
        };
        if finished.send(Finished { key: job.key, base: job.base, source: job.source, outcome }).is_err() {
            return;
        }
        ctx.request_repaint();
    }
}

/// Membuka berkas gambar dan membentuknya sesuai `crop`, tepat seukuran
/// `target` piksel. Ikut dikembalikan kesan warnanya.
fn open(bytes: &[u8], crop: Crop, target: [u32; 2]) -> Result<(ColorImage, Tone), String> {
    let mut reader =
        image::ImageReader::new(Cursor::new(bytes)).with_guessed_format().map_err(|err| err.to_string())?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(MAX_SOURCE_SIDE);
    limits.max_image_height = Some(MAX_SOURCE_SIDE);
    limits.max_alloc = Some(96 * 1024 * 1024);
    reader.limits(limits);
    let decoded = reader.decode().map_err(|err| err.to_string())?;
    let (width, height) = (decoded.width() as usize, decoded.height() as usize);
    if width == 0 || height == 0 {
        return Err("gambar kosong".to_owned());
    }
    // Sampul hampir selalu berkas JPEG tanpa bagian yang bening, jadi biasanya
    // tidak perlu disalin ke bentuk lain.
    let converted;
    let (pixels, channels) = match &decoded {
        DynamicImage::ImageRgb8(image) => (image.as_raw(), 3),
        DynamicImage::ImageRgba8(image) => (image.as_raw(), 4),
        other => {
            converted = other.to_rgba8();
            (converted.as_raw(), 4)
        }
    };
    let picture = Picture { pixels, channels, width, height };
    let tone = tone_of(&picture);
    let [wide, tall] = target.map(|side| side.clamp(1, MAX_SIDE) as usize);
    let (size, pixels) = match crop {
        Crop::Square => ([wide, wide], scale::resized(&picture, picture.middle(), [wide, wide])),
        Crop::Whole => {
            // Seluruh gambar diubah ukurannya sampai menutupi bidang
            // sasaran. Kelebihannya dipotong saat digambar.
            let scale = (wide as f32 / width as f32).max(tall as f32 / height as f32);
            let size = [width, height]
                .map(|length| ((length as f32 * scale).round() as usize).clamp(1, MAX_SOURCE_SIDE as usize));
            (size, scale::resized(&picture, picture.whole(), size))
        }
        Crop::Blurred => {
            let small = scale::resized(&picture, picture.middle(), [BLURRED_SIDE as usize; 2]);
            let bytes = small.iter().flat_map(|color| color.to_srgba_unmultiplied()).collect();
            let small = RgbaImage::from_raw(BLURRED_SIDE, BLURRED_SIDE, bytes).ok_or("gambar kosong")?;
            let blurred = imageops::blur(&small, 3.0);
            let color = |pixel: &image::Rgba<u8>| {
                let [red, green, blue, alpha] = pixel.0;
                Color32::from_rgba_unmultiplied(red, green, blue, alpha)
            };
            ([BLURRED_SIDE as usize; 2], blurred.pixels().map(color).collect())
        }
    };
    Ok((ColorImage::new(size, pixels), tone))
}

/// Warna utama gambar (lihat [`palette::main_color`]) dan terangnya.
fn tone_of(picture: &Picture<'_>) -> Tone {
    let small = scale::averaged(picture, picture.whole(), palette::SAMPLE_SIDE as usize);
    let [red, green, blue] = palette::main_color(small.iter().copied());
    let mut lights: Vec<f32> = small
        .iter()
        .map(|pixel| {
            let [red, green, blue, _] = pixel.map(f32::from);
            (0.299 * red + 0.587 * green + 0.114 * blue) / 255.0
        })
        .collect();
    lights.sort_unstable_by(f32::total_cmp);
    let light = lights.get(lights.len() * 4 / 5).copied().unwrap_or(0.0);
    Tone { color: Color32::from_rgb(red, green, blue), light }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::AtomicUsize;

    use super::*;

    const COVER: &str = "https://lh3.googleusercontent.com/sampul=w120-h120-l90-rj";

    fn of(image: &RgbaImage) -> Picture<'_> {
        let (width, height) = image.dimensions();
        Picture { pixels: image.as_raw(), channels: 4, width: width as usize, height: height as usize }
    }

    /// Berkas PNG berwarna rata.
    fn png(width: u32, height: u32) -> Vec<u8> {
        let picture = image::RgbaImage::from_pixel(width, height, image::Rgba([200, 40, 90, 255]));
        let mut bytes = Vec::new();
        picture.write_to(&mut Cursor::new(&mut bytes), image::ImageFormat::Png).expect("PNG bisa ditulis");
        bytes
    }

    /// Pengambil gambar palsu yang mencatat alamat yang diminta.
    fn recording(asked: &Arc<Mutex<Vec<String>>>, answer: Result<Vec<u8>, String>) -> Fetcher {
        let asked = Arc::clone(asked);
        Arc::new(move |url: &str| {
            lock(&asked).push(url.to_owned());
            answer.clone()
        })
    }

    /// Menjalankan bingkai sampai sampul selebar `points` selesai dibuat,
    /// paling lama 5 detik. Konteks uji memakai satu piksel per titik.
    fn wait_for(images: &mut Images, url: &str, points: f32) -> Option<Shown> {
        let started = Instant::now();
        while started.elapsed() < Duration::from_secs(5) {
            images.begin_frame();
            if let Some(shown) = images.shown(url, points).filter(|shown| shown.size.x == points.round()) {
                return Some(shown);
            }
            thread::sleep(Duration::from_millis(5));
        }
        None
    }

    #[test]
    fn sizes_follow_the_screen() {
        // Sampul baris lagu, 44 titik, di layar berskala 125 persen.
        assert_eq!(pixels_of(44.0, 1.25), 55);
        assert_eq!(pixels_of(44.0, 1.0), 44);
        assert_eq!(pixels_of(f32::NAN, 1.0), 1);
        assert_eq!(pixels_of(5000.0, 2.0), MAX_SIDE);
        // Unduhannya sekitar dua kali ukuran itu, dalam kelipatan 64.
        assert_eq!(fetch_side(1), 128);
        assert_eq!(fetch_side(55), 128);
        assert_eq!(fetch_side(72), 192);
        assert_eq!(fetch_side(275), 576);
        // Sampul besar: tidak lagi dua kali, tetapi tetap di atas ukurannya.
        assert_eq!(fetch_side(512), 1024);
        assert_eq!(fetch_side(800), 1024);
        assert_eq!(fetch_side(900), 1152);
        assert_eq!(fetch_side(MAX_SIDE), 2048);
    }

    #[test]
    fn opens_crops_and_fits_exactly() {
        let sized = |crop: Crop, width: u32, height: u32, target: [u32; 2]| {
            let (image, _) = open(&png(width, height), crop, target).unwrap();
            [image.width(), image.height()]
        };
        // Melebar: bagian tengahnya dipotong persegi, lalu dikecilkan tepat.
        assert_eq!(sized(Crop::Square, 400, 100, [55, 55]), [55, 55]);
        // Lebih kecil dari yang diminta: dibesarkan sampai pas, warnanya tetap.
        let (small, _) = open(&png(40, 60), Crop::Square, [64, 64]).unwrap();
        assert_eq!([small.width(), small.height()], [64, 64]);
        let first: Vec<u8> = small.as_raw()[..4].to_vec();
        assert!(first.iter().zip([200u8, 40, 90, 255]).all(|(got, want)| got.abs_diff(want) <= 1), "{first:?}");
        // Utuh: perbandingan sisinya tetap, cukup besar untuk menutupi sasaran.
        assert_eq!(sized(Crop::Whole, 400, 100, [64, 64]), [256, 64]);
        assert_eq!(sized(Crop::Whole, 400, 100, [300, 50]), [300, 75]);
        assert_eq!(sized(Crop::Whole, 40, 60, [64, 64]), [64, 96]);
        // Kabur: selalu persegi kecil.
        assert_eq!(sized(Crop::Blurred, 400, 100, [48, 48]), [48, 48]);

        assert!(open(b"bukan gambar", Crop::Square, [64, 64]).is_err());
        assert!(open(&[], Crop::Square, [64, 64]).is_err());
    }

    #[test]
    fn shrinking_keeps_edges_sharp() {
        // Garis tegas putih dan hitam di tengah gambar 128 piksel.
        let mut picture = image::RgbaImage::from_pixel(128, 128, image::Rgba([0, 0, 0, 255]));
        for x in 64..128 {
            for y in 0..128 {
                picture.put_pixel(x, y, image::Rgba([255, 255, 255, 255]));
            }
        }
        let source = of(&picture);
        let small = scale::resized(&source, source.whole(), [55, 55]);
        // Lanczos membuat perpindahan gelap ke terang hanya selebar beberapa
        // piksel, jauh dari tepinya warnanya tetap pekat.
        let level = |x: usize| small[27 * 55 + x].r();
        assert!(level(20) < 10 && level(35) > 245, "{} {}", level(20), level(35));
        let blurry = (0..55).filter(|&x| (20..236).contains(&level(x))).count();
        assert!(blurry <= 3, "{blurry} piksel abu-abu di perbatasan");
    }

    #[test]
    fn main_color_is_vivid_enough_to_glow() {
        // Merah tua yang pekat tetap merah, dan dibuat lebih terang.
        let (_, Tone { color, .. }) = open(&png(32, 32), Crop::Square, [64, 64]).unwrap();
        assert!(color.r() > color.g() + 80 && color.r() > color.b(), "{color:?}");
        assert!(color.r() >= 140, "{color:?}");

        // Abu-abu menjadi abu-abu kebiruan yang terang.
        let gray = image::RgbaImage::from_pixel(16, 16, image::Rgba([30, 30, 30, 255]));
        let color = tone_of(&of(&gray)).color;
        assert!(color.b() > color.r() && color.b() >= 120, "{color:?}");

        // Sedikit warna pekat di atas latar abu-abu tetap terlihat.
        let mut picture = image::RgbaImage::from_pixel(24, 24, image::Rgba([90, 90, 90, 255]));
        for x in 0..24 {
            for y in 0..6 {
                picture.put_pixel(x, y, image::Rgba([20, 200, 60, 255]));
            }
        }
        let color = tone_of(&of(&picture)).color;
        assert!(color.g() > color.r() + 60 && color.g() > color.b() + 60, "{color:?}");
    }

    #[test]
    fn light_is_measured_on_the_bright_part() {
        let flat = |level: u8| image::RgbaImage::from_pixel(48, 48, image::Rgba([level, level, level, 255]));
        assert_eq!(tone_of(&of(&flat(0))).light, 0.0);
        assert_eq!(tone_of(&of(&flat(255))).light, 1.0);
        assert!((tone_of(&of(&flat(102))).light - 0.4).abs() < 0.01);
        // Separuh putih dan separuh hitam: tulisan di atasnya harus terbaca
        // juga di bagian yang putih.
        let mut halves = flat(0);
        for x in 24..48 {
            for y in 0..48 {
                halves.put_pixel(x, y, image::Rgba([255, 255, 255, 255]));
            }
        }
        assert_eq!(tone_of(&of(&halves)).light, 1.0);
        // Titik terang yang kecil di gambar gelap tidak dihitung.
        let mut dark = flat(20);
        for x in 0..12 {
            for y in 0..12 {
                dark.put_pixel(x, y, image::Rgba([255, 255, 255, 255]));
            }
        }
        assert!(tone_of(&of(&dark)).light < 0.1);
    }

    #[test]
    fn loads_once_and_fits_the_drawn_size() {
        let ctx = egui::Context::default();
        let asked = Arc::new(Mutex::new(Vec::new()));
        let mut images = Images::new(&ctx, recording(&asked, Ok(png(256, 256))));

        images.begin_frame();
        assert_eq!(images.get(COVER, 100.0), None, "belum ada sebelum diunduh");
        assert_eq!(images.color(COVER), None);
        let shown = wait_for(&mut images, COVER, 100.0).expect("gambar selesai dimuat");
        // Diunduh dua kali ukuran tampilnya, lalu dikecilkan tepat ke ukuran tampil.
        assert_eq!(*lock(&asked), ["https://lh3.googleusercontent.com/sampul=w256-h256-l90-rj"]);
        assert_eq!(shown.size, Vec2::splat(100.0));
        assert_eq!(images.usage(), (1, 100 * 100 * 4));
        // Warna utamanya tercatat menurut alamat dari pemanggil.
        assert!(images.color(COVER).is_some_and(|color| color.r() > color.g()));

        // Ukuran tampil lain: selama dibuat, sampul yang sudah ada yang
        // digambar, dan berkasnya tidak diunduh lagi.
        assert_eq!(images.get(COVER, 97.0), Some(shown.id));
        let smaller = wait_for(&mut images, COVER, 97.0).expect("ukuran kedua selesai dibuat");
        assert_ne!(smaller.id, shown.id);
        assert_eq!(smaller.opacity, 1.0, "ukuran baru langsung menggantikan, tanpa memudar lagi");
        assert_eq!(lock(&asked).len(), 1);

        // Jauh lebih besar: berkas yang lebih besar diunduh.
        wait_for(&mut images, COVER, 200.0).expect("ukuran besar selesai dibuat");
        assert_eq!(lock(&asked).len(), 2);
        assert_eq!(lock(&asked)[1], "https://lh3.googleusercontent.com/sampul=w448-h448-l90-rj");

        // Bentuk lain dari alamat yang sama juga gambar sendiri.
        let started = Instant::now();
        let blurred = loop {
            images.begin_frame();
            if let Some(shown) = images.blurred(COVER) {
                break shown;
            }
            assert!(started.elapsed() < Duration::from_secs(5), "gambar kabur selesai dimuat");
            thread::sleep(Duration::from_millis(5));
        };
        assert_eq!(blurred.size, Vec2::splat(48.0));
        assert_eq!(lock(&asked)[2], "https://lh3.googleusercontent.com/sampul=w96-h96-l90-rj");
    }

    #[test]
    fn large_video_pictures_fall_back_to_the_small_one() {
        const STILL: &str = "https://i.ytimg.com/vi/abcdefghijk/hqdefault.jpg?sqp=x";
        const LARGE: &str = "https://i.ytimg.com/vi/abcdefghijk/hq720.jpg";
        let ctx = egui::Context::default();
        let asked = Arc::new(Mutex::new(Vec::new()));
        let log = Arc::clone(&asked);
        let fetch: Fetcher = Arc::new(move |url: &str| {
            lock(&log).push(url.to_owned());
            if url == LARGE { Err("404".to_owned()) } else { Ok(png(400, 225)) }
        });
        let mut images = Images::new(&ctx, fetch);
        // Kecil: gambar yang disebut YouTube sudah cukup.
        wait_for(&mut images, STILL, 100.0).expect("sampul kecil");
        assert_eq!(*lock(&asked), [STILL]);
        // Besar: versi besarnya dicoba dulu, lalu yang kecil yang dipakai.
        wait_for(&mut images, STILL, 420.0).expect("sampul besar");
        assert_eq!(*lock(&asked), [STILL, LARGE], "yang kecil sudah pernah diunduh");
        // Yang tidak ada tidak dicoba lagi untuk ukuran lain.
        wait_for(&mut images, STILL, 400.0).expect("sampul besar lain");
        assert_eq!(lock(&asked).len(), 2);

        // Video yang punya versi besar.
        let asked = Arc::new(Mutex::new(Vec::new()));
        let mut images = Images::new(&ctx, recording(&asked, Ok(png(1280, 720))));
        wait_for(&mut images, STILL, 420.0).expect("sampul besar");
        assert_eq!(*lock(&asked), [LARGE]);
    }

    #[test]
    fn a_lost_connection_does_not_count_as_missing() {
        const STILL: &str = "https://i.ytimg.com/vi/abcdefghijk/hqdefault.jpg?sqp=x";
        let shared = Shared {
            jobs: Mutex::new(Vec::new()),
            wake: Condvar::new(),
            closed: AtomicBool::new(false),
            frame: AtomicU64::new(0),
            sources: Mutex::new(Sources::default()),
            missing: Mutex::new(HashSet::new()),
        };
        let addresses = addresses(STILL, 1024);
        let lost: Fetcher = Arc::new(|_: &str| Err("putus".to_owned()));
        assert_eq!(shared.file(&lost, &addresses).unwrap_err(), "putus");
        assert!(lock(&shared.missing).is_empty(), "semuanya gagal: jaringannya yang putus");
        let back: Fetcher = Arc::new(|url: &str| Ok(url.as_bytes().to_vec()));
        assert_eq!(*shared.file(&back, &addresses).unwrap(), addresses[0].as_bytes());
    }

    #[test]
    fn failed_image_is_not_asked_again_right_away() {
        let ctx = egui::Context::default();
        let asked = Arc::new(Mutex::new(Vec::new()));
        let mut images = Images::new(&ctx, recording(&asked, Err("putus".to_owned())));

        let started = Instant::now();
        while lock(&asked).is_empty() && started.elapsed() < Duration::from_secs(5) {
            images.begin_frame();
            assert_eq!(images.get(COVER, 100.0), None);
            thread::sleep(Duration::from_millis(5));
        }
        for _ in 0..20 {
            images.begin_frame();
            assert_eq!(images.get(COVER, 100.0), None);
            thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(lock(&asked).len(), 1, "gambar yang gagal tidak diminta berulang-ulang");
        assert_eq!(images.usage(), (0, 0));
    }

    #[test]
    fn old_images_are_dropped_over_budget() {
        let ctx = egui::Context::default();
        let fetched = Arc::new(AtomicUsize::new(0));
        let counter = Arc::clone(&fetched);
        let fetch: Fetcher = Arc::new(move |_: &str| {
            counter.fetch_add(1, Ordering::Relaxed);
            Ok(png(64, 64))
        });
        // Cukup untuk dua sampul 48 piksel, tidak untuk tiga.
        let mut images = Images::with_budget(&ctx, fetch, 2 * 48 * 48 * 4);

        let url = |name: &str| format!("https://lh3.googleusercontent.com/{name}=w60-h60");
        let first = wait_for(&mut images, &url("satu"), 48.0).expect("gambar pertama").id;
        wait_for(&mut images, &url("dua"), 48.0).expect("gambar kedua");
        wait_for(&mut images, &url("tiga"), 48.0).expect("gambar ketiga");
        // Beberapa bingkai tanpa gambar pertama: ia yang paling lama tidak dipakai.
        for _ in 0..3 {
            images.begin_frame();
            images.get(&url("dua"), 48.0);
            images.get(&url("tiga"), 48.0);
        }
        assert_eq!(images.usage(), (2, 2 * 48 * 48 * 4));
        assert_eq!(fetched.load(Ordering::Relaxed), 3);

        // Diminta lagi: dibuat ulang dari berkas yang sudah diunduh, dengan
        // tekstur baru.
        assert_eq!(images.get(&url("satu"), 48.0), None);
        let again = wait_for(&mut images, &url("satu"), 48.0).expect("gambar pertama dibuat ulang").id;
        assert_ne!(again, first);
        assert_eq!(fetched.load(Ordering::Relaxed), 3, "berkasnya tidak diunduh ulang");
    }

    #[test]
    fn pictures_are_made_again_after_a_rest() {
        let ctx = egui::Context::default();
        let asked = Arc::new(Mutex::new(Vec::new()));
        let mut images = Images::new(&ctx, recording(&asked, Ok(png(300, 300))));
        wait_for(&mut images, COVER, 100.0).expect("sampul");
        let color = images.color(COVER);
        images.rest();
        assert_eq!(images.usage(), (0, 0));
        assert!(color.is_some() && images.color(COVER) == color, "warnanya tetap diingat");
        wait_for(&mut images, COVER, 100.0).expect("sampul lagi");
        assert_eq!(lock(&asked).len(), 1, "dari berkas yang sudah diunduh");
    }

    #[test]
    fn downloaded_files_are_dropped_over_budget() {
        let mut sources = Sources::default();
        sources.put("a".to_owned(), Arc::new(vec![0; 60]), 100);
        sources.put("b".to_owned(), Arc::new(vec![0; 30]), 100);
        // A dipakai lagi, jadi B yang paling lama tidak dipakai.
        assert!(sources.get("a").is_some());
        sources.put("c".to_owned(), Arc::new(vec![0; 30]), 100);
        assert!(sources.get("b").is_none(), "yang paling lama tidak dipakai dibuang");
        assert!(sources.get("a").is_some() && sources.get("c").is_some());
        assert_eq!(sources.bytes, 90);
    }
}
