//! Sampul dan foto untuk tampilan.
//!
//! Gambar diunduh dan dibuka di utas sendiri, jadi jendela tidak pernah
//! menunggu jaringan. Hanya gambar yang benar-benar digambar yang diminta,
//! pada ukuran tampilnya, dan gambar yang lama tidak dipakai dibuang supaya
//! memori tetap kecil.

use std::collections::HashMap;
use std::io::Cursor;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Condvar, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use bftx_musik_core::images::covering;
use eframe::egui::{self, ColorImage, TextureHandle, TextureId, TextureOptions};
use image::imageops::{self, FilterType};

/// Mengambil isi berkas gambar dari alamatnya.
pub type Fetcher = Arc<dyn Fn(&str) -> Result<Vec<u8>, String> + Send + Sync>;

const WORKERS: usize = 4;
/// Batas memori untuk semua gambar yang sedang disimpan.
const BUDGET_BYTES: usize = 48 * 1024 * 1024;
/// Jeda sebelum gambar yang gagal dicoba lagi.
const RETRY_AFTER: Duration = Duration::from_secs(20);
/// Gambar yang sudah tidak diminta selama bingkai sebanyak ini batal diunduh.
const STALE_FRAMES: u64 = 90;
/// Sisi gambar dibulatkan ke kelipatan ini, supaya ukuran tampil yang hampir
/// sama memakai gambar yang sama.
const SIDE_STEP: u32 = 32;
const MIN_SIDE: u32 = 64;
const MAX_SIDE: u32 = 608;
/// Sisi terbesar berkas gambar yang mau dibuka.
const MAX_SOURCE_SIDE: u32 = 4096;
/// Lama gambar yang baru selesai dimuat memudar masuk, dalam detik.
const FADE_IN: f64 = 0.16;

pub struct Images {
    ctx: egui::Context,
    slots: HashMap<String, Slot>,
    shared: Arc<Shared>,
    finished: Receiver<Finished>,
    frame: u64,
    /// Waktu egui pada bingkai ini, dalam detik.
    now: f64,
    budget: usize,
}

/// Gambar yang siap digambar.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Shown {
    pub id: TextureId,
    /// 0 saat gambar baru selesai dimuat, naik ke 1 dalam sekejap, supaya
    /// gambar tidak muncul mendadak.
    pub opacity: f32,
}

enum Slot {
    Waiting { wanted: Arc<AtomicU64> },
    Ready { texture: TextureHandle, used: u64, since: f64 },
    Failed { at: Instant },
}

struct Job {
    key: String,
    side: u32,
    /// Bingkai terakhir yang meminta gambar ini.
    wanted: Arc<AtomicU64>,
}

struct Finished {
    key: String,
    outcome: Outcome,
}

enum Outcome {
    Image(ColorImage),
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
}

impl Images {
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
        Images { ctx: ctx.clone(), slots: HashMap::new(), shared, finished, frame: 0, now: 0.0, budget }
    }

    /// Dipanggil sekali di awal tiap bingkai: menerima gambar yang sudah
    /// selesai dan membuang yang sudah lama tidak dipakai.
    pub fn begin_frame(&mut self) {
        self.frame += 1;
        self.now = self.ctx.input(|input| input.time);
        self.shared.frame.store(self.frame, Ordering::Relaxed);

        for Finished { key, outcome } in self.finished.try_iter() {
            match outcome {
                Outcome::Image(image) => {
                    let texture = self.ctx.load_texture(key.clone(), image, TextureOptions::LINEAR);
                    self.slots.insert(key, Slot::Ready { texture, used: self.frame, since: self.now });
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
    /// gambar masih memudar, bingkai berikutnya diminta.
    pub fn shown(&mut self, url: &str, points: f32) -> Option<Shown> {
        let side = side_for(points * self.ctx.pixels_per_point());
        let key = covering(url, side);
        match self.slots.get_mut(&key) {
            Some(Slot::Ready { texture, used, since }) => {
                *used = self.frame;
                let opacity = ((self.now - *since) / FADE_IN).clamp(0.0, 1.0) as f32;
                if opacity < 1.0 {
                    self.ctx.request_repaint();
                }
                return Some(Shown { id: texture.id(), opacity });
            }
            Some(Slot::Waiting { wanted }) => {
                wanted.store(self.frame, Ordering::Relaxed);
                return None;
            }
            Some(Slot::Failed { at }) if at.elapsed() < RETRY_AFTER => return None,
            Some(Slot::Failed { .. }) | None => {}
        }

        let wanted = Arc::new(AtomicU64::new(self.frame));
        self.slots.insert(key.clone(), Slot::Waiting { wanted: Arc::clone(&wanted) });
        lock(&self.shared.jobs).push(Job { key, side, wanted });
        self.shared.wake.notify_one();
        None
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

/// Sisi gambar dalam piksel untuk lebar tampil `pixels`.
fn side_for(pixels: f32) -> u32 {
    let wanted = pixels.clamp(1.0, MAX_SIDE as f32).ceil() as u32;
    wanted.div_ceil(SIDE_STEP).saturating_mul(SIDE_STEP).clamp(MIN_SIDE, MAX_SIDE)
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
            match fetch(&job.key).and_then(|bytes| open(&bytes, job.side)) {
                Ok(image) => Outcome::Image(image),
                Err(_) => Outcome::Failed,
            }
        };
        if finished.send(Finished { key: job.key, outcome }).is_err() {
            return;
        }
        ctx.request_repaint();
    }
}

/// Membuka berkas gambar, memotong bagian tengahnya menjadi persegi, lalu
/// mengecilkannya sampai sisinya paling besar `side`.
fn open(bytes: &[u8], side: u32) -> Result<ColorImage, String> {
    let mut reader =
        image::ImageReader::new(Cursor::new(bytes)).with_guessed_format().map_err(|err| err.to_string())?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(MAX_SOURCE_SIDE);
    limits.max_image_height = Some(MAX_SOURCE_SIDE);
    limits.max_alloc = Some(96 * 1024 * 1024);
    reader.limits(limits);
    let picture = reader.decode().map_err(|err| err.to_string())?.into_rgba8();

    let (width, height) = picture.dimensions();
    let shorter = width.min(height);
    if shorter == 0 {
        return Err("gambar kosong".to_owned());
    }
    let square =
        imageops::crop_imm(&picture, (width - shorter) / 2, (height - shorter) / 2, shorter, shorter).to_image();
    let square = if shorter > side { imageops::resize(&square, side, side, FilterType::Triangle) } else { square };
    let size = [square.width() as usize, square.height() as usize];
    Ok(ColorImage::from_rgba_unmultiplied(size, square.as_raw()))
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::AtomicUsize;

    use super::*;

    const COVER: &str = "https://lh3.googleusercontent.com/sampul=w120-h120-l90-rj";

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

    /// Menjalankan bingkai sampai `get` memberi gambar, paling lama 5 detik.
    fn wait_for(images: &mut Images, url: &str, points: f32) -> Option<TextureId> {
        let started = Instant::now();
        while started.elapsed() < Duration::from_secs(5) {
            images.begin_frame();
            if let Some(texture) = images.get(url, points) {
                return Some(texture);
            }
            thread::sleep(Duration::from_millis(5));
        }
        None
    }

    #[test]
    fn side_follows_the_drawn_size() {
        assert_eq!(side_for(1.0), 64);
        assert_eq!(side_for(48.0), 64);
        assert_eq!(side_for(65.0), 96);
        assert_eq!(side_for(195.0), 224);
        assert_eq!(side_for(224.0), 224);
        assert_eq!(side_for(5000.0), 608);
        assert_eq!(side_for(f32::NAN), 64);
    }

    #[test]
    fn opens_crops_and_shrinks() {
        // Melebar: bagian tengahnya dipotong persegi, lalu dikecilkan.
        let wide = open(&png(400, 100), 64).unwrap();
        assert_eq!([wide.width(), wide.height()], [64, 64]);
        // Lebih kecil dari yang diminta: tidak dibesarkan.
        let small = open(&png(40, 60), 64).unwrap();
        assert_eq!([small.width(), small.height()], [40, 40]);
        assert_eq!(small.as_raw()[..4], [200, 40, 90, 255]);

        assert!(open(b"bukan gambar", 64).is_err());
        assert!(open(&[], 64).is_err());
    }

    #[test]
    fn loads_once_and_asks_for_the_drawn_size() {
        let ctx = egui::Context::default();
        let asked = Arc::new(Mutex::new(Vec::new()));
        let mut images = Images::new(&ctx, recording(&asked, Ok(png(256, 256))));

        images.begin_frame();
        assert_eq!(images.get(COVER, 100.0), None, "belum ada sebelum diunduh");
        let texture = wait_for(&mut images, COVER, 100.0).expect("gambar selesai dimuat");
        assert_eq!(images.get(COVER, 100.0), Some(texture));
        // 97 titik jatuh ke ukuran yang sama, jadi tidak diunduh lagi.
        assert_eq!(images.get(COVER, 97.0), Some(texture));
        assert_eq!(*lock(&asked), ["https://lh3.googleusercontent.com/sampul=w128-h128-l90-rj"]);
        assert_eq!(images.usage(), (1, 128 * 128 * 4));

        // Ukuran tampil lain memakai gambar lain.
        assert_eq!(images.get(COVER, 200.0), None);
        wait_for(&mut images, COVER, 200.0).expect("ukuran kedua selesai dimuat");
        assert_eq!(lock(&asked).len(), 2);
        assert_eq!(lock(&asked)[1], "https://lh3.googleusercontent.com/sampul=w224-h224-l90-rj");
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
        // Cukup untuk dua gambar 64 piksel, tidak untuk tiga.
        let mut images = Images::with_budget(&ctx, fetch, 2 * 64 * 64 * 4);

        let url = |name: &str| format!("https://lh3.googleusercontent.com/{name}=w60-h60");
        let first = wait_for(&mut images, &url("satu"), 48.0).expect("gambar pertama");
        wait_for(&mut images, &url("dua"), 48.0).expect("gambar kedua");
        wait_for(&mut images, &url("tiga"), 48.0).expect("gambar ketiga");
        // Beberapa bingkai tanpa gambar pertama: ia yang paling lama tidak dipakai.
        for _ in 0..3 {
            images.begin_frame();
            images.get(&url("dua"), 48.0);
            images.get(&url("tiga"), 48.0);
        }
        assert_eq!(images.usage(), (2, 2 * 64 * 64 * 4));
        assert_eq!(fetched.load(Ordering::Relaxed), 3);

        // Diminta lagi: dimuat ulang, dengan tekstur baru.
        assert_eq!(images.get(&url("satu"), 48.0), None);
        let again = wait_for(&mut images, &url("satu"), 48.0).expect("gambar pertama dimuat ulang");
        assert_ne!(again, first);
        assert_eq!(fetched.load(Ordering::Relaxed), 4);
    }
}
