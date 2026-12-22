//! Menanam ikon dan keterangan versi ke `bftx-musik.exe` di Windows.
//!
//! Keterangannya (nama BFTX Musik, versi, dan nama berkas) dibaca Explorer dan
//! Windows, misalnya untuk nama aplikasi di kontrol media. Berkas sumber daya
//! dibuat dengan `rc.exe` dari Windows SDK. Kalau `rc.exe` tidak ditemukan,
//! build tetap jalan tanpa ikon dan keterangan, dengan sebuah peringatan.
//! Variabel lingkungan `RC` bisa menunjuk `rc.exe` yang lain.

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=assets/bftx-musik.ico");
    println!("cargo:rerun-if-env-changed=RC");

    let windows = env::var("CARGO_CFG_TARGET_OS").is_ok_and(|os| os == "windows");
    let msvc = env::var("CARGO_CFG_TARGET_ENV").is_ok_and(|target| target == "msvc");
    if !(windows && msvc) {
        return;
    }
    let Some(compiler) = resource_compiler() else {
        println!("cargo:warning=rc.exe tidak ditemukan, bftx-musik.exe dibangun tanpa ikon dan keterangan versi");
        return;
    };

    let manifest = PathBuf::from(env::var("CARGO_MANIFEST_DIR").expect("Cargo mengisi CARGO_MANIFEST_DIR"));
    let out = PathBuf::from(env::var("OUT_DIR").expect("Cargo mengisi OUT_DIR"));
    let icon = manifest.join("assets").join("bftx-musik.ico");
    if !icon.is_file() {
        println!(
            "cargo:warning=assets/bftx-musik.ico belum ada, buat dengan: cargo run -p bftx-musik-app --example ikon"
        );
        return;
    }
    let version = env::var("CARGO_PKG_VERSION").expect("Cargo mengisi CARGO_PKG_VERSION");
    let script = out.join("bftx-musik.rc");
    let compiled = out.join("bftx-musik.res");
    fs::write(&script, resource_script(&icon, &version)).expect("berkas .rc bisa ditulis");

    let status = Command::new(&compiler)
        .args(["/nologo", "/fo"])
        .arg(&compiled)
        .arg(&script)
        .status()
        .expect("rc.exe bisa dijalankan");
    assert!(status.success(), "rc.exe gagal membuat {}", compiled.display());
    // Hanya program utama yang diberi ikon, bukan contoh dan uji.
    println!("cargo:rustc-link-arg-bin=bftx-musik={}", compiled.display());
}

/// Isi berkas .rc: ikon program dan keterangan versinya. Angka-angkanya
/// ditulis langsung supaya tidak butuh berkas kepala dari Windows SDK. Nomor
/// ikonnya sama dengan `ICON` di `src/identity.rs`.
fn resource_script(icon: &Path, version: &str) -> String {
    let parts: Vec<u16> = version.split(['.', '-']).filter_map(|part| part.parse().ok()).take(3).collect();
    let number = |index: usize| parts.get(index).copied().unwrap_or(0);
    let numeric = format!("{},{},{},0", number(0), number(1), number(2));
    let icon = icon.display().to_string().replace('\\', "\\\\");
    format!(
        r#"2 ICON "{icon}"

1 VERSIONINFO
FILEVERSION {numeric}
PRODUCTVERSION {numeric}
FILEFLAGSMASK 0x3fL
FILEFLAGS 0x0L
FILEOS 0x40004L
FILETYPE 0x1L
FILESUBTYPE 0x0L
BEGIN
    BLOCK "StringFileInfo"
    BEGIN
        BLOCK "042104b0"
        BEGIN
            VALUE "CompanyName", "BFTX"
            VALUE "FileDescription", "BFTX Musik"
            VALUE "FileVersion", "{version}"
            VALUE "InternalName", "bftx-musik"
            VALUE "OriginalFilename", "bftx-musik.exe"
            VALUE "ProductName", "BFTX Musik"
            VALUE "ProductVersion", "{version}"
        END
    END
    BLOCK "VarFileInfo"
    BEGIN
        VALUE "Translation", 0x0421, 1200
    END
END
"#
    )
}

/// `rc.exe` dari variabel `RC`, dari PATH, atau dari Windows SDK terbaru di
/// letak bawaannya.
fn resource_compiler() -> Option<PathBuf> {
    if let Some(chosen) = env::var_os("RC").map(PathBuf::from).filter(|path| path.is_file()) {
        return Some(chosen);
    }
    if let Some(found) = env::var_os("PATH")
        .into_iter()
        .flat_map(|path| env::split_paths(&path).collect::<Vec<_>>())
        .map(|folder| folder.join("rc.exe"))
        .find(|candidate| candidate.is_file())
    {
        return Some(found);
    }
    let kits = env::var_os("ProgramFiles(x86)").map(PathBuf::from)?.join("Windows Kits").join("10").join("bin");
    let mut versions: Vec<PathBuf> = fs::read_dir(&kits).ok()?.flatten().map(|entry| entry.path()).collect();
    versions.sort();
    versions.into_iter().rev().map(|folder| folder.join("x64").join("rc.exe")).find(|candidate| candidate.is_file())
}
