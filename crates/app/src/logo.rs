//! Ikon BFTX Musik: burung kutilang yang sedang berkicau.
//!
//! Kepalanya hitam berjambul dan bulu di bawah ekornya kuning, seperti
//! kutilang Jawa. Sayapnya separuh piringan hitam dengan alur dan labelnya.
//!
//! Gambarnya disimpan sebagai jalur, jadi selalu digambar pas untuk ukuran
//! piksel yang diminta. Jalur yang sama dipakai `web/ikon.svg` dan ikon
//! Android, dan uji di bawah memeriksa supaya ketiganya tidak berbeda. Berkas
//! gambar yang dibuat dari sini (ikon exe, ikon PNG situs, dan gambar di
//! jendela pemasang Windows) ditulis ulang dengan contoh `ikon`.

use egui::{Color32, IconData};
use vello_cpu::color::{AlphaColor, Srgb};
use vello_cpu::kurbo::{Affine, BezPath, Point, Rect, RoundedRect, Shape, Vec2};
use vello_cpu::peniko::ImageAlphaType;
use vello_cpu::{Pixmap, RenderContext, RenderSettings, Resources};

/// Warna petak ikon. Tidak ikut berganti dengan tema.
pub const PINK: Color32 = Color32::from_rgb(0xEC, 0x48, 0x99);
const INK: Color32 = Color32::from_rgb(0x0D, 0x10, 0x27);
const CREAM: Color32 = Color32::from_rgb(0xFF, 0xF3, 0xE6);
const YELLOW: Color32 = Color32::from_rgb(0xFF, 0xB0, 0x20);

/// Petak pink di belakang burungnya, dan jari-jari sudutnya.
const TILE: Rect = Rect::new(20.0, 10.0, 256.0, 246.0);
const CORNER: f64 = 54.0;
/// Titik tengah mata.
const EYE: Point = Point::new(170.0, 74.0);
/// Tepi kiri dan kanan [`tall`] dalam satuan jalur, lalu dasarnya, yang
/// memotong ekornya.
const TALL: [f64; 3] = [14.0, 252.0, 300.0];

/// Ikon sampai sebesar ini memakai gambar sederhana: tanpa alur piringan,
/// dengan mata dan label yang lebih besar.
const SIMPLE_UP_TO: usize = 40;

type Part = (&'static str, Color32);

/// Bagian yang sama di semua ukuran, dari yang paling belakang.
const BIRD: [Part; 7] = [
    // Ekor. Ujungnya di luar petak, jadi selalu terpotong tepi petak.
    ("M80 182L0.7 360H42.8L120 187Z", INK),
    // Dada.
    ("M122 92L192 90C202 108 203 126 199 146C193 180 170 206 138 214L84 196Z", CREAM),
    // Bulu di bawah ekor.
    ("M80 192C82 210 96 218 114 218C132 218 148 213 161 204C146 184 114 172 84 180Z", YELLOW),
    // Kepala dan jambul.
    ("M117.8 97C117 78 109 58 94 44C118 49 130 45 150 45C176 45 196 63 198 95C168 89 140 91 124 98Z", INK),
    // Paruh atas dan bawah.
    ("M178 73L236 48L198 95Z", INK),
    ("M197 97L230 112L187 117Z", INK),
    // Sayap.
    ("M120.4 91.19A60 60 0 0 1 71.6 200.81Z", INK),
];

/// Alur piringan, label, dan mata. Separuh labelnya jatuh di petak yang sama
/// pinknya, supaya tidak ada garis tipis di tepi sayap.
const DETAILED: [Part; 4] = [
    ("M134.5 115.85A48.9 48.9 0 0 1 87.11 194.09L87.8 190.35A45.1 45.1 0 0 0 131.51 118.19Z", CREAM),
    ("M124.32 123.93A35.9 35.9 0 0 1 89.54 181.31L90.22 177.58A32.1 32.1 0 0 0 121.32 126.27Z", CREAM),
    ("M77 146A19 19 0 0 1 115 146A19 19 0 0 1 77 146Z", PINK),
    ("M163.5 74A6.5 6.5 0 0 1 176.5 74A6.5 6.5 0 0 1 163.5 74Z", CREAM),
];

/// Label dan mata untuk ukuran kecil.
const SIMPLE: [Part; 2] =
    [("M75 146A21 21 0 0 1 117 146A21 21 0 0 1 75 146Z", PINK), ("M161 74A9 9 0 0 1 179 74A9 9 0 0 1 161 74Z", CREAM)];

/// Ikon selebar `side` piksel. Petaknya bersudut bulat, dan di luarnya bening.
pub fn icon(side: usize) -> IconData {
    // Tepi petaknya jatuh di batas piksel. Ikon terkecil tanpa tepi bening,
    // supaya burungnya sebesar mungkin.
    let margin = if side <= 20 { 0.0 } else { (side as f64 / 26.0).round() };
    draw(side, margin, CORNER, side <= SIMPLE_UP_TO)
}

/// Ikon selebar `side` piksel yang pinknya penuh sampai tepi, untuk sistem yang
/// membulatkan sudutnya sendiri.
pub fn full_icon(side: usize) -> IconData {
    draw(side, 0.0, 0.0, side <= SIMPLE_UP_TO)
}

/// Gambar tegak seukuran `width` kali `height` piksel untuk sisi kiri jendela
/// pemasang Windows. Burungnya besar di atas pink penuh.
pub fn tall(width: usize, height: usize) -> IconData {
    let [left, right, bottom] = TALL;
    let scale = width as f64 / (right - left);
    let fit = Affine::translate((-left * scale, height as f64 - bottom * scale)) * Affine::scale(scale);
    let all = Rect::new(left, bottom - height as f64 / scale, right, bottom);
    compose([width, height], fit, Vec2::ZERO, all, 0.0, &DETAILED)
}

fn draw(side: usize, margin: f64, corner: f64, simple: bool) -> IconData {
    let (details, eye): (&[Part], f64) = if simple { (&SIMPLE, 18.0) } else { (&DETAILED, 13.0) };
    let scale = (side as f64 - 2.0 * margin) / TILE.width();
    let fit = Affine::translate((margin, margin)) * Affine::scale(scale) * Affine::translate(-TILE.origin().to_vec2());
    compose([side, side], fit, to_whole_pixels(fit * EYE, eye * scale), TILE, corner, details)
}

/// Burung di atas petak pink `tile` bersudut `corner`, di gambar seukuran
/// `size` piksel. `fit` mengubah satuan jalur menjadi piksel, dan `nudge`
/// menggeser burungnya saja.
fn compose(size: [usize; 2], fit: Affine, nudge: Vec2, tile: Rect, corner: f64, details: &[Part]) -> IconData {
    let [width, height] = size.map(|side| u16::try_from(side).expect("sisi gambar muat di 16 bit"));
    // Di utas ini saja. Gambarnya sekecil ini tidak perlu dibagi.
    let mut context = RenderContext::new_with(width, height, RenderSettings { num_threads: 0, ..Default::default() });
    context.set_transform(fit);
    // Burungnya digambar di petak penuh dulu, baru semuanya dipotong sekali
    // menurut petaknya. Kalau tiap bagian dipotong sendiri, tepinya menebal.
    context.push_clip_layer(&RoundedRect::from_rect(tile, corner).to_path(0.05));
    paint(&mut context, &tile.to_path(0.05), PINK);
    context.set_transform(Affine::translate(nudge) * fit);
    for (path, color) in BIRD.iter().chain(details) {
        paint(&mut context, &BezPath::from_svg(path).expect("jalur ikon bisa dibaca"), *color);
    }
    context.pop_layer();
    context.flush();

    let mut pixels = Pixmap::new(width, height);
    context.render(&mut pixels, &mut Resources::new());
    let mut rgba = pixels.take_rgba8(ImageAlphaType::Alpha);
    // Piksel yang bening pun pink. Kalau ikonnya dikecilkan lagi tanpa
    // memperhitungkan beningnya, warna hitam di sana menggelapkan sudutnya.
    for pixel in rgba.as_chunks_mut::<4>().0.iter_mut().filter(|pixel| pixel[3] == 0) {
        *pixel = [PINK.r(), PINK.g(), PINK.b(), 0];
    }
    IconData { rgba, width: width.into(), height: height.into() }
}

/// Geseran kurang dari sepiksel supaya mata selebar `wide` piksel di `at`
/// mengisi piksel yang utuh. Di ikon kecil matanya hanya satu atau dua piksel,
/// dan tanpa geseran ini warnanya pudar.
fn to_whole_pixels(at: Point, wide: f64) -> Vec2 {
    // Yang lebarnya genap berpusat di batas piksel, yang ganjil di tengahnya.
    let center = if (wide as u32).is_multiple_of(2) { 0.0 } else { 0.5 };
    let shift = |at: f64| (at - center).round() + center - at;
    Vec2::new(shift(at.x), shift(at.y))
}

fn paint(context: &mut RenderContext, path: &BezPath, color: Color32) {
    context.set_paint(AlphaColor::<Srgb>::from_rgba8(color.r(), color.g(), color.b(), color.a()));
    context.fill_path(path);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pixel(icon: &IconData, x: usize, y: usize) -> Color32 {
        let at = (y * icon.width as usize + x) * 4;
        let [r, g, b, a] = icon.rgba[at..at + 4].try_into().expect("empat angka");
        Color32::from_rgba_unmultiplied(r, g, b, a)
    }

    #[test]
    fn the_bird_sits_on_a_pink_tile() {
        let icon = icon(256);
        assert_eq!((icon.width, icon.height), (256, 256));
        assert_eq!(icon.rgba.len(), 256 * 256 * 4);
        assert_eq!(pixel(&icon, 0, 0), Color32::TRANSPARENT, "sudutnya tembus pandang");
        // Di ukuran ini satu satuan jalur sama dengan satu piksel, dan petaknya
        // mulai 10 piksel dari tepi.
        let at = |x: usize, y: usize| pixel(&icon, x - 10, y);
        // Kiri atas dan kanan bawah sama pink, tanpa gradasi.
        assert_eq!(at(44, 44), PINK);
        assert_eq!(at(222, 212), PINK);
        assert_eq!(at(140, 60), INK, "kepala");
        assert_eq!(at(170, 74), CREAM, "mata");
        assert_eq!(at(180, 140), CREAM, "dada");
        assert_eq!(at(140, 206), YELLOW, "bulu di bawah ekor");
        assert_eq!(at(104, 146), PINK, "label piringan");
    }

    #[test]
    fn every_size_is_drawn_for_its_pixels() {
        for side in [16, 20, 24, 30, 32, 36, 38, 40, 48, 60, 64, 70, 96] {
            let icon = icon(side);
            assert_eq!(icon.rgba.len(), side * side * 4);
            // Tepi petaknya tidak punya piksel yang setengah bening.
            for along in 0..side {
                for found in [pixel(&icon, along, side / 2), pixel(&icon, side / 2, along)] {
                    assert!(matches!(found.a(), 0 | 255), "tepi ikon {side} setengah bening");
                }
            }
            // Matanya terang, bukan abu-abu.
            let brightest =
                (0..side).flat_map(|x| (0..side * 2 / 5).map(move |y| (x, y))).map(|(x, y)| pixel(&icon, x, y));
            let brightest = brightest.map(|found| found.g()).max().unwrap_or_default();
            assert!(brightest > 170, "mata ikon {side} hanya seterang {brightest}");
        }
        // Yang penuh tidak punya bagian bening sama sekali.
        assert!(full_icon(180).rgba.as_chunks::<4>().0.iter().all(|pixel| pixel[3] == 255));
    }

    #[test]
    fn the_tall_picture_is_full_of_pink() {
        // Dua piksel per satuan jalur, dengan dasar di 300.
        let icon = tall(476, 910);
        assert_eq!((icon.width, icon.height), (476, 910));
        assert!(icon.rgba.as_chunks::<4>().0.iter().all(|pixel| pixel[3] == 255));
        let at = |x: usize, y: usize| pixel(&icon, (x - 14) * 2, 910 - (300 - y) * 2);
        for (x, y) in [(0, 0), (475, 0), (475, 909)] {
            assert_eq!(pixel(&icon, x, y), PINK, "pojok {x}, {y}");
        }
        assert_eq!(at(170, 74), CREAM, "mata");
        assert_eq!(at(140, 60), INK, "kepala");
        assert_eq!(at(47, 299), INK, "ekornya sampai tepi bawah");
    }

    /// Situs dan Android memakai jalur yang sama dengan aplikasi ini.
    #[test]
    fn the_site_and_android_use_the_same_bird() {
        let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../../");
        let read = |path: &str| std::fs::read_to_string(format!("{root}{path}")).expect("berkas ikonnya ada");
        let site = read("web/ikon.svg");
        for (path, _) in BIRD.iter().chain(&DETAILED).chain(&SIMPLE) {
            assert!(site.contains(path), "web/ikon.svg belum memakai {path}");
        }
        let android = read("android/app/src/main/res/drawable/ic_launcher_foreground.xml");
        for (path, _) in BIRD.iter().chain(&DETAILED) {
            assert!(android.contains(path), "ikon Android belum memakai {path}");
        }
    }
}
