//! Membuat berkas gambar ikon dari jalur di `logo`: ikon Windows
//! `assets/bftx-musik.ico`, yang ditanam ke `bftx-musik.exe` saat build, dan
//! dua ikon PNG untuk situs. Jalankan lagi kalau gambar ikonnya berubah:
//!
//! ```text
//! cargo run -p bftx-musik-app --example ikon
//! ```
//!
//! `web/ikon.svg` dan ikon Android berisi jalurnya sendiri, jadi keduanya
//! disunting dengan tangan.

use std::io::Cursor;
use std::path::PathBuf;
use std::process::ExitCode;

use bftx_musik_app::logo;
use eframe::egui::IconData;

/// Ukuran yang dipakai Windows di baki, bilah tugas, menu Start, dan Explorer,
/// pada skala layar 100 sampai 400 persen.
const SIZES: [usize; 14] = [16, 20, 24, 30, 32, 36, 40, 48, 60, 64, 72, 80, 96, 256];

fn main() -> ExitCode {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let site = root.join("../../web");
    let made = windows_icon().and_then(|ico| {
        Ok([
            (root.join("assets/bftx-musik.ico"), ico),
            (site.join("ikon-32.png"), png(logo::icon(32))?),
            // Untuk layar utama iPhone, yang membulatkan sudutnya sendiri.
            (site.join("ikon-180.png"), png(logo::full_icon(180))?),
        ])
    });
    let files = match made {
        Ok(files) => files,
        Err(err) => {
            eprintln!("Ikon tidak bisa dijadikan PNG: {err}");
            return ExitCode::FAILURE;
        }
    };
    for (path, bytes) in files {
        if let Err(err) = std::fs::write(&path, &bytes) {
            eprintln!("{}: {err}", path.display());
            return ExitCode::FAILURE;
        }
        println!("{} ({} byte)", path.display(), bytes.len());
    }
    ExitCode::SUCCESS
}

fn png(icon: IconData) -> image::ImageResult<Vec<u8>> {
    let picture = image::RgbaImage::from_raw(icon.width, icon.height, icon.rgba).expect("ukuran cocok dengan isinya");
    let mut bytes = Vec::new();
    picture.write_to(&mut Cursor::new(&mut bytes), image::ImageFormat::Png)?;
    Ok(bytes)
}

/// Isi berkas ICO: kepala, satu baris daftar per ukuran, lalu isi tiap gambar
/// dalam bentuk PNG.
fn windows_icon() -> image::ImageResult<Vec<u8>> {
    let pictures =
        SIZES.into_iter().map(|side| Ok((side, png(logo::icon(side))?))).collect::<image::ImageResult<Vec<_>>>()?;
    let mut ico = Vec::new();
    ico.extend(0u16.to_le_bytes());
    ico.extend(1u16.to_le_bytes());
    ico.extend((pictures.len() as u16).to_le_bytes());
    let mut offset = 6 + 16 * pictures.len();
    for (side, png) in &pictures {
        // Lebar dan tinggi 256 ditulis sebagai 0.
        let edge = if *side >= 256 { 0 } else { *side as u8 };
        ico.extend([edge, edge, 0, 0]);
        ico.extend(1u16.to_le_bytes());
        ico.extend(32u16.to_le_bytes());
        ico.extend((png.len() as u32).to_le_bytes());
        ico.extend((offset as u32).to_le_bytes());
        offset += png.len();
    }
    for (_, png) in &pictures {
        ico.extend(png);
    }
    Ok(ico)
}
