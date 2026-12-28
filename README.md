# BFTX Musik

Pemutar YouTube Music untuk Windows dan Android, ditulis dengan Rust dan Kotlin. Bisa dipakai tanpa akun. Kalau mau, masuk dengan akun Google untuk membuka playlist, album, penyanyi yang diikuti, dan riwayat YouTube Music sendiri.

Versi terbaru: 0.8.0, 28 Desember 2026.

## Unduh

Unduh di [musik.bftx.site](https://musik.bftx.site) atau di halaman [Releases](https://github.com/mihdan15/bftx-musik/releases).

Windows 10 dan 11 64-bit:

- `bftx-musik-0.8.0-windows-x64-installer.exe`: dipasang tanpa izin administrator, dengan pintasan di menu Start dan desktop, dan bisa dihapus lewat Pengaturan Windows. Koleksi dan pengaturan disimpan di `%APPDATA%\BFTX Musik`.
- `bftx-musik-0.8.0-windows-x64-portabel.zip`: ekstrak, lalu jalankan `bftx-musik.exe`. Koleksi dan pengaturan disimpan di folder `data` di sebelah exe, jadi bisa dibawa di flashdisk.

Kalau sebelumnya memakai ZIP biasa, pasang installernya. Folder datanya sama, jadi koleksinya tetap ada.

Android 8.0 ke atas, pilih satu sesuai prosesor HP:

- `bftx-musik-0.8.0-android-arm64.apk`: hampir semua HP.
- `bftx-musik-0.8.0-android-armv7.apk`: HP lama atau HP 32 bit. Pakai ini kalau APK arm64 ditolak.
- `bftx-musik-0.8.0-android-x86_64.apk`: emulator dan sebagian Chromebook.

Aplikasi Windows tidak butuh Visual C++ Redistributable. Installer dan exe-nya belum ditandatangani sertifikat penerbit, jadi Windows SmartScreen bisa memperingatkan saat pertama dibuka. Di luar mode portabel, aplikasi membuat pintasan BFTX Musik di menu Start supaya kontrol media Windows mengenali namanya. Pintasan itu bisa dimatikan di Pengaturan. APK dipasang dari luar Play Store, jadi Android meminta izin untuk sumber itu. Pembaruan bisa dipasang di atas versi lama tanpa kehilangan koleksi. `SHA256SUMS.txt` berisi sidik SHA-256 semua berkas rilis.

## Fitur

- Beranda dengan spanduk dan rak bersampul, pencarian lagu, album, penyanyi, dan playlist, dan halaman album, playlist, dan penyanyi. Beranda tanpa akun dimulai dengan lagu internasional, dan bisa diganti ke lagu lokal di Pengaturan.
- Halaman Jelajahi berisi suasana dan jenis musik, album dan singel baru, dan tangga lagu.
- Putar, jeda, lompat, acak, dan ulang. Setelah antrean habis, lagu serupa dari radio YouTube Music diputar sendiri, dan kekerasan suara antar lagu disamakan.
- Menu lagu untuk putar berikutnya, tambah ke antrean, radio lagu itu, buka album dan penyanyi, dan salin tautan. Lagu di antrean bisa digeser ke urutan lain atau dihapus.
- Halaman Sedang diputar dengan lirik bertimer dari LRCLIB, atau lirik YouTube Music kalau LRCLIB tidak punya, dan antreannya.
- Huruf liriknya menyala mengikuti nyanyian, dan memilih sebuah baris memutar lagu dari sana. Lirik bisa dibesarkan sampai mengisi layar HP, atau seluruh jendela di Windows (Ctrl+L).
- Terjemahan lirik ke 22 bahasa dan bacaan Latin untuk huruf Jepang, Korea, Arab, dan huruf lain, lewat Google Terjemahan. Yang dikirim hanya baris liriknya, tanpa judul lagu dan akun.
- Sembilan belas tema, termasuk tema terang, tema bergaya Spotify, Apple Music, dan YT Music, dan tema yang mengikuti warna sampul lagu. Warna aksennya bisa diganti.
- Equalizer 10 pita dengan 10 setelan siap pakai.
- Timer tidur, dan antrean terakhir yang kembali saat aplikasi dibuka lagi.
- Saran dan riwayat cari.
- Playlist buatan sendiri. Lagu ditambahkan satu per satu atau satu album sekaligus, dan urutannya bisa digeser.
- Koleksi di perangkat: lagu disukai, playlist buatan sendiri, album, playlist, dan penyanyi yang disimpan, dan riwayat putar.
- Masuk dengan akun Google dengan cara tidak resmi yang sama seperti Aeri, untuk membaca pustaka YouTube Music akun itu. Foto akunnya tampil di kanan atas. Kata sandi diketik di halaman Google sendiri, dan sesinya disimpan terenkripsi.
- Pemberitahuan di dalam aplikasi kalau ada versi baru. Bisa dimatikan di Pengaturan.
- Windows: mini player berupa kartu atau panel di tepi atas layar, tombol media di papan ketik, kontrol media Windows, ikon di baki sistem, dan mode portabel. Ctrl+M membuka mini player, dan pintasan lainnya ada di Pengaturan.
- Android: musik tetap berjalan saat layar mati atau aplikasi ditutup, dengan notifikasi pemutar dan tombol headset.

## Membangun

Versi Windows butuh Rust stable untuk `x86_64-pc-windows-msvc` dan Microsoft C++ Build Tools. Hasilnya `target\release\bftx-musik.exe`.

```powershell
cargo build --release -p bftx-musik-app
```

Installer-nya dibuat dari exe itu dengan [Inno Setup 7](https://jrsoftware.org/isinfo.php). Hasilnya di `target\installer`.

```powershell
.\installer\bangun.ps1
```

Versi Android butuh JDK 17, Android SDK 36 dengan NDK r29, Gradle 8.14, dan Rust dengan target Android serta cargo-ndk. Skrip `android\bangun.ps1` mencari alat itu di folder `.tools` di sebelah folder repo, lalu membangun satu APK rilis per jenis prosesor ke `android\app\build\outputs\apk\release`. APK ditandatangani dengan kunci yang disebut di `android\keystore.properties`, yang tidak masuk git. Tanpa berkas itu dipakai kunci debug.

```powershell
cd android; .\bangun.ps1
```

Uji otomatis, tanpa jaringan dan tanpa suara:

```powershell
cargo test
```

```powershell
cd android; .\bangun.ps1 ":app:testDebugUnitTest"
```

`cargo musik` menjalankan alat baris perintah untuk mencoba mesin tanpa jendela, misalnya `cargo musik cari hindia evaluasi`. Perintah lainnya antara lain `beranda`, `buka`, `saran`, `putar`, `lirik`, dan `serupa`.

## Cara kerja

- `crates/core` adalah mesinnya. Ia memakai API yang juga dipakai situs YouTube Music, meminta alamat audio sebagai klien visionOS, lalu di Windows mengunduh, mendekode dengan symphonia, dan memutar dengan rodio. Pada sesi yang dipotong YouTube setelah sekitar 1 MB, yang diputar versi HLS lagu yang sama.
- `crates/app` adalah jendela Windows. Isinya disusun dengan egui dan digambar lewat Direct3D 11.
- `android/` adalah aplikasi Android dengan Jetpack Compose dan Media3. Ia memakai mesin yang sama lewat `crates/android`, dan Media3 memutar daftar audio HLS-nya.
- `crates/cli` adalah alat baris perintah.
- `installer/` berisi skrip installer Windows dan terjemahan bahasa Indonesianya.
- `web/` adalah situs unduhannya, berkas statis tanpa langkah pembangunan. Gambar layarnya dibuat uji `potret` dengan lagu contoh.

## Lisensi

BFTX Musik berlisensi GNU GPL versi 3 atau yang lebih baru (GPL-3.0-or-later). Teksnya ada di `LICENSE`. Semua kode di repo ini ditulis sendiri, tanpa kode dari Aeri (ytm-rs) atau rustypipe. Angka pengenal klien visionOS dibaca dari kode sumber yt-dlp (Unlicense). Font Plus Jakarta Sans dan Geist Mono berlisensi SIL Open Font License 1.1, dan ikon tombol di versi Android digambar dari Material Icons (Apache License 2.0).
