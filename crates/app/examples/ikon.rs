//! Membuat berkas ikon Windows `assets/bftx-musik.ico` dari ikon yang digambar
//! di `theme`. Berkas itu ditanam ke `bftx-musik.exe` saat build, jadi Explorer
//! dan pintasan menampilkan ikon BFTX Musik. Jalankan lagi kalau gambar ikonnya
//! berubah:
//!
//! ```text
//! cargo run -p bftx-musik-app --example ikon
//! ```

use std::io::Cursor;
use std::path::PathBuf;
use std::process::ExitCode;

use bftx_musik_app::theme;

/// Ukuran yang dipakai Windows di Explorer, bilah tugas, dan baki, pada skala
/// layar 100 sampai 200 persen.
const SIZES: [usize; 9] = [16, 20, 24, 32, 40, 48, 64, 128, 256];

fn main() -> ExitCode {
    let target = std::env::args_os()
        .nth(1)
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets").join("bftx-musik.ico"));

    let mut pictures = Vec::new();
    for side in SIZES {
        let icon = theme::icon_sized(side);
        let Some(image) = image::RgbaImage::from_raw(icon.width, icon.height, icon.rgba) else {
            eprintln!("Ukuran ikon {side} tidak cocok dengan isinya.");
            return ExitCode::FAILURE;
        };
        let mut png = Vec::new();
        if let Err(err) = image.write_to(&mut Cursor::new(&mut png), image::ImageFormat::Png) {
            eprintln!("Ikon {side} tidak bisa dijadikan PNG: {err}");
            return ExitCode::FAILURE;
        }
        pictures.push((side, png));
    }

    // Berkas ICO: kepala, satu baris daftar per ukuran, lalu isi tiap gambar
    // dalam bentuk PNG.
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

    if let Err(err) = std::fs::write(&target, &ico) {
        eprintln!("{}: {err}", target.display());
        return ExitCode::FAILURE;
    }
    println!("{} ({} ukuran, {} KB)", target.display(), SIZES.len(), ico.len() / 1024);
    ExitCode::SUCCESS
}
