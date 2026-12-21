# BFTX Musik

Pemutar YouTube Music untuk desktop, ditulis dengan Rust. Tanpa akun dan tanpa login Google.

Status per 21 Desember 2026: yang ada baru mesinnya (pencarian, alamat audio, unduh, dekode, keluaran suara) dan alat baris perintah untuk mencobanya. Kode ini belum pernah dikompilasi, karena Build Tools belum terpasang di laptop pengembang. Jendela aplikasinya belum dibuat.

## Isi repo

| Letak | Isi |
| --- | --- |
| `crates/core` | Mesin. Dipakai alat baris perintah sekarang, dan jendela aplikasi nanti. |
| `crates/cli` | Alat baris perintah `bftx-musik-cli` untuk mencoba mesin. |
| `crates/core/tests/data` | Contoh jawaban YouTube untuk uji otomatis. Alamat asli, IP, dan token pelacaknya sudah dibuang. |
| `tools/` | Tempat `yt-dlp.exe` untuk jalur cadangan. Tidak ikut masuk git. |

Modul di `crates/core/src`:

| Modul | Tugas |
| --- | --- |
| `innertube` | Bicara dengan YouTube: pencarian lagu dan alamat audio. |
| `ytdlp` | Jalur cadangan untuk alamat audio lewat program yt-dlp. |
| `stream` | Mengunduh audio per potongan sambil lagu diputar. |
| `decode` | Mengubah AAC menjadi sampel suara. |
| `output` | Mengirim sampel ke perangkat suara. |
| `model`, `error`, `http` | Bentuk data, galat, dan pengaturan HTTP. |

## Menyiapkan

Butuh Rust stable untuk target `x86_64-pc-windows-msvc` dan Microsoft C++ Build Tools (MSVC dan Windows SDK).

Di laptop pengembang, Rust terpasang di `D:\Mihdan\claude\bftx\.tools\rust` dan tidak didaftarkan ke PATH. Muat dulu di setiap jendela PowerShell baru:

```powershell
. D:\Mihdan\claude\bftx\.tools\rust\env.ps1
```

Di Git Bash:

```bash
source /d/Mihdan/claude/bftx/.tools/rust/env.sh
```

## Membangun dan menguji

```powershell
cargo build
```

```powershell
cargo test
```

Uji otomatis tidak memakai jaringan dan tidak mengeluarkan suara.

## Mencoba mesin

`cargo musik` adalah singkatan untuk menjalankan alat baris perintah (lihat `.cargo/config.toml`).

```powershell
cargo musik cari hindia evaluasi
```

```powershell
cargo musik alamat hindia evaluasi
```

```powershell
cargo musik periksa hindia evaluasi
```

```powershell
cargo musik putar hindia evaluasi --volume 40
```

- `cari` menampilkan daftar lagu.
- `alamat` menampilkan format audio yang dipilih. Alamatnya sendiri tidak dicetak, kecuali dengan `--json`.
- `periksa` mengunduh dan mendekode seluruh lagu tanpa suara, lalu melaporkan panjang dan kekerasannya. Bisa juga diberi letak berkas `.m4a`.
- `putar` memutar lagu. Selama lagu berjalan, ketik `j` (jeda atau lanjut), `s 90` (lompat ke detik 90), `v 40` (volume), atau `q` (berhenti), lalu tekan Enter.

`<lagu>` boleh berupa kata kunci atau ID video 11 karakter. Kata kunci memakai hasil pencarian pertama. Tambahkan `--ytdlp` untuk memaksa jalur cadangan.

## Cara kerja mesin

Angka waktu di bawah diukur pada 21 Desember 2026 dengan skrip uji coba, bukan dengan kode Rust di repo ini.

1. Pencarian. Permintaan ke `music.youtube.com/youtubei/v1/search` sebagai klien web YouTube Music, disaring ke lagu saja. Sekitar 0,3 sampai 0,5 detik.
2. Alamat audio. Permintaan ke `www.youtube.com/youtubei/v1/player` sebagai klien visionOS. Jawaban pertama menolak dengan `LOGIN_REQUIRED`, tetapi membawa `visitorData`. Permintaan diulang sekali dengan nilai itu, lalu YouTube memberi alamat audio yang bisa langsung dipakai. Setelah `visitorData` tersimpan, satu lagu butuh sekitar 0,1 detik. Alamat berlaku kira-kira 6 jam.
3. Format. Yang dipilih itag 140: AAC-LC sekitar 128 kbps di dalam MP4. HE-AAC (itag 139) dan Opus (249 sampai 251) belum bisa didekode oleh pustaka yang dipakai.
4. Unduh. Setiap permintaan ke server audio wajib membawa header `Range`. Tanpa header itu server memperlambat unduhan sampai sekitar 16 KB per 30 detik. Potongan pertama 128 KiB supaya suara cepat keluar, potongan berikutnya 512 KiB, dan unduhan tidak berjalan lebih dari 8 MiB di depan posisi putar.
5. Dekode. Memakai symphonia 0.6 secara langsung. Dekoder bawaan rodio 0.23 tidak dipakai karena masih membawa symphonia 0.5, yang membaca seluruh berkas MP4 dulu sebelum mulai memutar.
6. Suara. rodio, hanya untuk keluaran ke perangkat suara.
7. Cadangan. Kalau jalur langsung gagal dan `yt-dlp` tersedia, alamat diminta lewat yt-dlp. Sekitar 3 detik per lagu. Mesin mencari `yt-dlp.exe` di variabel lingkungan `BFTX_MUSIK_YTDLP`, lalu di sebelah program, lalu di folder `tools/`, lalu di PATH.

## Batasan yang sudah diketahui

- Seluruh lagu ditampung di memori. Lagu 3 menit sekitar 3 MB, jadi aman. Rekaman berjam-jam bisa lebih dari 100 MB dan nanti perlu batas atau ditulis ke berkas.
- Lompat jauh ke depan pada rekaman panjang masih lambat, karena symphonia menelusuri bagian berkas satu per satu. Jalan keluarnya pembaca MP4 sendiri yang memakai tabel `sidx`.
- Alamat audio kedaluwarsa setelah kira-kira 6 jam. Lagu yang dijeda lebih lama dari itu perlu alamat baru, dan itu belum dibuat.
- Kekerasan suara antar lagu belum disamakan. Datanya sudah terbaca (`loudness_db`).
- Belum ada antrean, penyimpanan lagu, lirik, dan perpustakaan.

## Aturan saat menguji

- Uji yang dijalankan otomatis tidak boleh mengeluarkan suara. Pakai `periksa`, atau `putar --volume 0`.
- Berkas audio hasil uji tidak boleh masuk repo. `.gitignore` sudah menolak `*.m4a`, `*.webm`, `*.opus`, dan `*.wav`.
- Alamat audio memuat IP publik pemintanya. Jangan ditempel ke catatan, isu, atau commit. `alamat --json` mencetak alamat itu.

## Asal kode

Semua kode di repo ini ditulis sendiri. Angka pengenal klien visionOS dibaca dari kode sumber yt-dlp, yang dilepas ke domain publik (Unlicense). Tidak ada kode dari Aeri (ytm-rs) atau rustypipe, yang keduanya berlisensi GPL-3.0.

Lisensi proyek ini belum ditentukan.
