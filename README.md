# BFTX Musik

Pemutar YouTube Music untuk desktop, ditulis dengan Rust. Tanpa akun dan tanpa login Google.

Status per 21 Desember 2026: yang ada baru mesinnya (pencarian, alamat audio, unduh, dekode, keluaran suara) dan alat baris perintah untuk mencobanya. Build dan 42 uji otomatis lulus. Uji langsung ke YouTube juga jalan: mencari, meminta alamat audio, memutar, melompat, dan menjeda. Jendela aplikasinya belum dibuat.

Ada satu masalah besar yang belum punya jalan keluar: pada sebagian sesi, YouTube hanya melayani kira-kira satu menit pertama tiap lagu. Rinciannya ada di bagian Batasan.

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

Angka waktu di bawah diukur pada 21 Desember 2026 dengan alat baris perintah di repo ini. Tiap angka berasal dari program yang baru dijalankan, jadi sudah termasuk membuka koneksi.

1. Pencarian. Permintaan ke `music.youtube.com/youtubei/v1/search` sebagai klien web YouTube Music, disaring ke lagu saja. 20 lagu dalam 0,5 sampai 0,7 detik.
2. Alamat audio. Permintaan ke `www.youtube.com/youtubei/v1/player` sebagai klien visionOS. Jawaban pertama menolak dengan `LOGIN_REQUIRED`, tetapi membawa `visitorData`. Permintaan diulang sekali dengan nilai itu, lalu YouTube memberi alamat audio yang bisa langsung dipakai. Dua permintaan itu selesai dalam 0,3 sampai 0,5 detik. Alamat berlaku kira-kira 6 jam. Suara siap diputar 0,2 sampai 0,6 detik setelah alamat didapat, dan satu lagu 3 menit selesai terunduh dan terdekode dalam 1,2 sampai 1,4 detik.
3. Format. Yang dipilih itag 140: AAC-LC sekitar 128 kbps di dalam MP4. HE-AAC (itag 139) dan Opus (249 sampai 251) belum bisa didekode oleh pustaka yang dipakai.
4. Unduh. Setiap permintaan ke server audio wajib membawa header `Range`. Tanpa header itu server memperlambat unduhan sampai sekitar 16 KB per 30 detik. Potongan pertama 128 KiB supaya suara cepat keluar, potongan berikutnya 512 KiB, dan unduhan tidak berjalan lebih dari 8 MiB di depan posisi putar.
5. Dekode. Memakai symphonia 0.6 secara langsung. Dekoder bawaan rodio 0.23 tidak dipakai karena masih membawa symphonia 0.5, yang membaca seluruh berkas MP4 dulu sebelum mulai memutar.
6. Suara. rodio, hanya untuk keluaran ke perangkat suara.
7. Cadangan. Kalau jalur langsung gagal dan `yt-dlp` tersedia, alamat diminta lewat yt-dlp. Sekitar 3 detik per lagu. Mesin mencari `yt-dlp.exe` di variabel lingkungan `BFTX_MUSIK_YTDLP`, lalu di sebelah program, lalu di folder `tools/`, lalu di PATH.

## Batasan yang sudah diketahui

- Pada sebagian sesi, server audio hanya melayani bagian awal tiap lagu dan menjawab 403 untuk sisanya. Permintaan sampai byte ke-704 KiB dilayani, permintaan yang melewati 1.152 KiB ditolak. Batas pastinya belum diukur, kemungkinan 1 MiB atau sekitar satu menit audio. Diukur 21 Desember 2026: 6 dari 16 sesi baru kena, lagu pendek maupun panjang. Sesi yang kena membawa angka `52227522` di parameter `fexp` alamat audionya, dan token `spc` sepanjang 66 huruf, bukan 60. Tanda itu menempel pada `visitorData`: sesi yang sama selalu kena atau selalu bebas. Mesin ini mengunduh 128 KiB lalu potongan 512 KiB, jadi lagu berhenti di 640 KiB (sekitar 40 detik) dengan galat `server menjawab 403 untuk berkas audio`. Alamat dari yt-dlp kena aturan yang sama.

  Ini uji coba YouTube untuk mewajibkan token bukti keaslian klien (PO token) pada klien visionOS. Polanya sama dengan yang dicatat yt-dlp di kode sumbernya untuk klien `android_vr`: sejak Juli 2026 sebagian permintaan diminta token, dan sejak 17 Agustus 2026 semuanya ditolak. Belum ada jalan keluarnya di repo ini.
- Seluruh lagu ditampung di memori. Lagu 3 menit sekitar 3 MB, jadi aman. Berkas di atas 1 GiB ditolak. Rekaman berjam-jam (ratusan MB) nanti perlu ditulis ke berkas.
- Lompat jauh ke depan pada rekaman panjang masih lambat, karena symphonia menelusuri bagian berkas satu per satu dan semua yang dilewati ikut terunduh. Diukur pada rekaman 23 menit (21,8 MB): lompat dari awal ke menit 21:40 butuh 7 detik. Selama itu tidak ada suara, dan perintah lain menunggu. Jalan keluarnya pembaca MP4 sendiri yang memakai tabel `sidx`.
- Dekode dan pembacaan jaringan berjalan di utas suara milik rodio. Kalau jaringan macet, utas itu ikut menunggu (paling lama 40 detik) dan suara diam. Untuk jendela aplikasi, dekode perlu dipindah ke utas sendiri dengan penyangga sampel.
- Antrean lebih dari satu lagu belum didukung. `current_span_len` mengembalikan `None`, jadi rodio tidak membaca ulang jumlah kanal dan laju sampel saat lagu berganti.
- Sampel hasil dekode bisa melewati 1,0 pada lagu yang keras (puncak 1,3 pada satu lagu uji). Belum ada pembatas.
- TLS memakai penyedia kripto ring, yang oleh rustls ditandai usang sejak 0.23.48 karena tidak punya pertukaran kunci pasca-kuantum. Penggantinya, aws-lc-rs, butuh NASM untuk dibangun di Windows.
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
