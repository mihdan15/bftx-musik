# BFTX Musik

Pemutar YouTube Music untuk Windows dan Android. Gratis, dan bisa dipakai tanpa akun.

Unduh dan lihat demonya di [musik.bftx.site](https://musik.bftx.site).

[![Demo BFTX Musik di Windows: memilih lagu di Beranda, membuka liriknya, menyalakan terjemahan, lalu membesarkannya](web/gambar/demo.webp)](https://musik.bftx.site)

<p align="center">
  <img src="web/gambar/hp-beranda.jpg" width="31%" alt="Beranda di Android">
  <img src="web/gambar/hp-lagu.jpg" width="31%" alt="Lagu yang sedang diputar di Android">
  <img src="web/gambar/hp-lirik.jpg" width="31%" alt="Lirik di Android, hurufnya menyala mengikuti nyanyian">
</p>

Lagu, sampul, dan lirik di semua gambar ini contoh buatan.

## Unduh

Semua berkas ada di [musik.bftx.site](https://musik.bftx.site) dan di halaman [Releases](https://github.com/mihdan15/bftx-musik/releases/latest).

Windows 10 dan 11, 64-bit:

- Installer: dipasang tanpa izin administrator, dengan pintasan di menu Start dan desktop.
- Portabel: ekstrak ZIP-nya, lalu jalankan `bftx-musik.exe`. Koleksi dan pengaturannya disimpan di sebelah exe, jadi bisa dibawa di flashdisk.

Android 8.0 ke atas:

- APK arm64: untuk hampir semua HP.
- APK armv7: untuk HP lama, atau kalau APK arm64 ditolak.
- APK x86_64: untuk emulator dan sebagian Chromebook.

Berkas untuk Windows belum ditandatangani sertifikat penerbit, jadi SmartScreen bisa memperingatkan saat pertama dibuka. Versi baru dipasang di atas versi lama, dan koleksinya tetap ada.

## Fitur

- Cari lagu, album, penyanyi, dan playlist, atau buka Jelajahi untuk melihat suasana, rilis baru, dan tangga lagu.
- Huruf liriknya menyala mengikuti nyanyian. Lirik bisa dibesarkan sampai mengisi layar, diterjemahkan ke 22 bahasa, dan diberi bacaan Latin.
- Lagu di antrean bisa digeser ke urutan lain. Setelah antrean habis, lagu yang mirip diputar sendiri.
- Tab Terkait berisi lagu yang mirip dengan lagu yang sedang diputar, penyanyi serupa, album, dan playlist.
- Playlist buatan sendiri, lagu disukai, album dan penyanyi yang disimpan, dan riwayat putar ada di perangkat, tanpa akun.
- Sembilan belas tema, termasuk yang mengikuti warna sampul lagu. Warna aksennya bisa diganti.
- Equalizer 10 pita, timer tidur, dan kekerasan suara yang disamakan antar lagu.
- Masuk dengan akun Google untuk membuka pustaka YouTube Music sendiri. Cara masuknya tidak resmi. Kata sandi diketik di halaman Google, dan sesinya disimpan terenkripsi di perangkat.
- Di Windows: mini player berupa kartu atau panel di tepi atas layar, tombol media di papan ketik, kontrol media Windows, dan ikon di baki sistem.
- Di Android: musik tetap berjalan saat layar mati, dengan notifikasi pemutar dan tombol headset.

Liriknya dari LRCLIB dan YouTube Music, terjemahannya dari Google Terjemahan.

## Membangun

Versi Windows butuh Rust stable untuk `x86_64-pc-windows-msvc` dan Microsoft C++ Build Tools. Hasilnya `target\release\bftx-musik.exe`.

```powershell
cargo build --release -p bftx-musik-app
```

Installer dibuat dari exe itu dengan [Inno Setup 7](https://jrsoftware.org/isinfo.php). Hasilnya di `target\installer`.

```powershell
.\installer\bangun.ps1
```

Versi Android butuh JDK 17, Android SDK 36 dengan NDK r29, Gradle 8.14, dan Rust dengan target Android serta cargo-ndk. Skripnya mencari alat itu di folder `.tools` di sebelah folder repo, lalu membuat satu APK per jenis prosesor di `android\app\build\outputs\apk\release`. APK ditandatangani dengan kunci yang disebut di `android\keystore.properties`, atau kunci debug kalau berkas itu tidak ada.

```powershell
cd android; .\bangun.ps1
```

Ujinya berjalan tanpa jaringan dan tanpa suara.

```powershell
cargo test
```

```powershell
cd android; .\bangun.ps1 ":app:testDebugUnitTest"
```

## Isi repo

- `crates/core`: mesinnya, dari mencari lagu dan lirik sampai memutarnya di Windows.
- `crates/app`: aplikasi Windows, disusun dengan egui dan digambar lewat Direct3D 11.
- `android`: aplikasi Android dengan Jetpack Compose dan Media3. Mesinnya sama, lewat `crates/android`.
- `crates/cli`: alat baris perintah untuk mencoba mesinnya, misalnya `cargo musik cari hindia evaluasi`.
- `installer`: skrip installer Windows.
- `web`: situs unduhannya.

## Lisensi

BFTX Musik berlisensi GNU GPL versi 3 atau yang lebih baru. Teksnya ada di `LICENSE`. Font Plus Jakarta Sans dan Geist Mono berlisensi SIL Open Font License 1.1, dan ikon tombol di versi Android dari Material Icons berlisensi Apache License 2.0.

BFTX Musik bukan aplikasi resmi YouTube atau Google.
