# BFTX Musik

Pemutar YouTube Music untuk desktop, ditulis dengan Rust. Tanpa akun dan tanpa login Google.

Status per 21 Desember 2026: mesin dan jendela pertama sudah jadi. Di jendela itu lagu bisa dicari, diputar, dijeda, dilompati, dan diatur volumenya, dan lagu berikutnya di daftar hasil diputar sendiri. Build tanpa peringatan dan 55 uji otomatis lulus. Tiga uji lain, yang butuh perangkat suara atau internet, juga lulus saat dijalankan pada tanggal itu. Sampul album, lirik, perpustakaan, tombol media, dan ikon baki belum ada.

Ada satu masalah besar yang belum punya jalan keluar: pada sebagian sesi, YouTube hanya melayani kira-kira satu menit pertama tiap lagu. Rinciannya ada di bagian Batasan.

## Isi repo

| Letak | Isi |
| --- | --- |
| `crates/core` | Mesin: pencarian, alamat audio, unduh, dekode, keluaran suara, dan pengendali pemutar. |
| `crates/app` | Jendela aplikasi `bftx-musik`. |
| `crates/cli` | Alat baris perintah `bftx-musik-cli` untuk mencoba mesin tanpa jendela. |
| `crates/core/tests/data` | Contoh jawaban YouTube untuk uji otomatis. Alamat asli, IP, dan token pelacaknya sudah dibuang. |
| `crates/app/assets/font` | Font Plus Jakarta Sans dan Geist Mono, beserta teks lisensinya. |
| `tools/` | Tempat `yt-dlp.exe` untuk jalur cadangan. Tidak ikut masuk git. |

Modul di `crates/core/src`:

| Modul | Tugas |
| --- | --- |
| `innertube` | Bicara dengan YouTube: pencarian lagu dan alamat audio. |
| `ytdlp` | Jalur cadangan untuk alamat audio lewat program yt-dlp. |
| `stream` | Mengunduh audio per potongan sambil lagu diputar. |
| `decode` | Mengubah AAC menjadi sampel suara. |
| `output` | Mengirim sampel ke perangkat suara. |
| `player` | Pengendali pemutar: antrean, lagu berikutnya, jeda, lompat, volume. |
| `model`, `error`, `http` | Bentuk data, galat, dan pengaturan HTTP. |

Modul di `crates/app/src`:

| Modul | Tugas |
| --- | --- |
| `lib` | `App` menyambungkan tampilan ke mesin. Pencarian berjalan di utas sendiri. |
| `view` | Menggambar jendela dari keadaan yang diberikan, lalu mengembalikan apa yang diminta pengguna. Tidak menyentuh jaringan atau suara. |
| `widgets` | Tombol bulat dan batang geser untuk posisi dan volume. |
| `theme` | Warna, font, dan gaya BFTX. |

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

## Membuka jendela

```powershell
cargo run -p bftx-musik-app
```

Build dev ikut membuka jendela konsol. Build rilis tidak:

```powershell
cargo run -p bftx-musik-app --release
```

Ketik judul lagu atau nama penyanyi, lalu tekan Enter. Klik satu baris untuk memutarnya. Daftar hasil menjadi antrean: setelah lagu itu habis, baris berikutnya diputar, sampai baris terakhir. Tombol lagu sebelumnya mengulang lagu dari awal kalau lagu sudah berjalan lebih dari 3 detik.

Semua tombol bisa dipakai dari papan ketik. Tab berpindah antar tombol dan baris, Enter memilih, panah kiri dan kanan menggeser batang yang sedang dipilih (5 detik untuk posisi, 5 persen untuk volume).

Kalau lagu gagal, baris kedua di panel bawah menjelaskannya: "Lagu ini tidak bisa diputar." (alamat audio atau unduhan awal gagal), "Lagu berhenti sebelum selesai." (unduhan atau dekode putus di tengah, termasuk penolakan 403 di bagian Batasan), atau "Perangkat suara tidak bisa dibuka.". Arahkan kursor ke kalimat itu untuk membaca keterangan dari mesin. Setelah gagal, pemutar tidak pindah sendiri ke lagu berikutnya.

## Membangun dan menguji

```powershell
cargo build
```

```powershell
cargo test
```

`cargo test` menjalankan 55 uji. Tidak ada yang memakai jaringan atau mengeluarkan suara. Uji di `crates/app/tests/tampilan.rs` menggambar jendela lewat pustaka uji egui_kittest, tanpa membuka jendela.

Empat pemeriksaan lain hanya jalan kalau diminta. Semuanya senyap: volume dinolkan sebelum lagu pertama.

Pengendali pemutar dengan perangkat suara yang sebenarnya. Butuh berkas M4A yang lebih panjang dari dua menit:

```powershell
$env:BFTX_MUSIK_UJI_AUDIO = "D:\letak\lagu.m4a"; cargo test -p bftx-musik-core --test pemutar -- --ignored
```

Potret tujuh keadaan jendela ke berkas PNG:

```powershell
$env:BFTX_MUSIK_POTRET = "D:\letak\potret"; cargo test -p bftx-musik-app --test tampilan -- --ignored
```

Alur nyata lewat aplikasi yang sebenarnya, yaitu cari di YouTube, putar, jeda, lompat, dan lagu berikutnya. Butuh internet dan perangkat suara:

```powershell
cargo test -p bftx-musik-app --test alur -- --ignored --nocapture
```

Jendela yang sebenarnya, digambar kartu grafis dengan font sistem komputer itu. Jendelanya dibuka di luar layar, tanpa mengambil fokus, lalu dipotret dan ditutup. Potretnya juga memuat contoh aksara Jepang, Korea, Arab, dan lainnya, supaya terlihat aksara mana yang bisa ditampilkan:

```powershell
cargo run -p bftx-musik-app --example jendela -- D:\letak\potret
```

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

Angka waktu di butir 1 dan 2 diukur pada 21 Desember 2026 dengan alat baris perintah di repo ini. Tiap angka berasal dari program yang baru dijalankan, jadi sudah termasuk membuka koneksi.

1. Pencarian. Permintaan ke `music.youtube.com/youtubei/v1/search` sebagai klien web YouTube Music, disaring ke lagu saja. 20 lagu dalam 0,5 sampai 0,7 detik.
2. Alamat audio. Permintaan ke `www.youtube.com/youtubei/v1/player` sebagai klien visionOS. Jawaban pertama menolak dengan `LOGIN_REQUIRED`, tetapi membawa `visitorData`. Permintaan diulang sekali dengan nilai itu, lalu YouTube memberi alamat audio yang bisa langsung dipakai. Dua permintaan itu selesai dalam 0,3 sampai 0,5 detik. Alamat berlaku kira-kira 6 jam. Suara siap diputar 0,2 sampai 0,7 detik setelah alamat didapat, dan satu lagu 3 menit selesai terunduh dan terdekode dalam 1,2 sampai 1,4 detik.
3. Format. Yang dipilih itag 140: AAC-LC sekitar 128 kbps di dalam MP4. HE-AAC (itag 139) dan Opus (249 sampai 251) belum bisa didekode oleh pustaka yang dipakai.
4. Unduh. Setiap permintaan ke server audio wajib membawa header `Range`. Tanpa header itu server memperlambat unduhan sampai sekitar 16 KB per 30 detik. Potongan pertama 128 KiB supaya suara cepat keluar, potongan berikutnya 512 KiB, dan unduhan tidak berjalan lebih dari 8 MiB di depan posisi putar.
5. Dekode. Memakai symphonia 0.6 secara langsung. Dekoder bawaan rodio 0.23 tidak dipakai karena masih membawa symphonia 0.5, yang membaca seluruh berkas MP4 dulu sebelum mulai memutar.
6. Suara. rodio, hanya untuk keluaran ke perangkat suara.
7. Cadangan. Kalau jalur langsung gagal dan `yt-dlp` tersedia, alamat diminta lewat yt-dlp. Sekitar 3 detik per lagu. Mesin mencari `yt-dlp.exe` di variabel lingkungan `BFTX_MUSIK_YTDLP`, lalu di sebelah program, lalu di folder `tools/`, lalu di PATH.
8. Pengendali pemutar. Satu utas memegang perangkat suara dan antrean. Jendela hanya mengirim perintah dan membaca keadaan terakhir, jadi jendela tidak pernah menunggu jaringan atau suara. Alamat audio diminta di utas lain, dan jawaban yang sudah disusul permintaan baru dibuang. Tiap lagu mendapat pemutar rodio sendiri, karena rodio hanya membaca jumlah kanal dan laju sampel di awal sumber. Lompatan dijalankan lewat utas bantu, supaya tombol lain tetap bekerja selama unduhan mengejar posisi tujuan. Nilai di batang volume dikuadratkan sebelum dipakai, supaya separuh bawah batang tidak terasa terlalu keras.
9. Jendela. Digambar dengan egui lewat eframe dan wgpu. Font Plus Jakarta Sans dan Geist Mono ditanam di program, dan aksara lain memakai font sistem. Diukur lewat jendela pada 21 Desember 2026, dua kali jalan: 20 hasil cari dalam 1,0 detik, suara siap 1,2 sampai 1,6 detik setelah baris diklik (sudah termasuk meminta alamat audio), lompat ke tengah lagu berjalan lagi dalam 0,8 sampai 1,6 detik, dan lagu berikutnya siap dalam 0,3 sampai 1,4 detik.

## Batasan yang sudah diketahui

- Pada sebagian sesi, server audio hanya melayani bagian awal tiap lagu dan menjawab 403 untuk sisanya. Permintaan sampai byte ke-704 KiB dilayani, permintaan yang melewati 1.152 KiB ditolak. Batas pastinya belum diukur, kemungkinan 1 MiB atau sekitar satu menit audio. Diukur 21 Desember 2026: 6 dari 16 sesi baru kena, lagu pendek maupun panjang. Sesi yang kena membawa angka `52227522` di parameter `fexp` alamat audionya, dan token `spc` sepanjang 66 huruf, bukan 60. Tanda itu menempel pada `visitorData`: sesi yang sama selalu kena atau selalu bebas. Mesin ini mengunduh 128 KiB lalu potongan 512 KiB, jadi lagu berhenti di 640 KiB (sekitar 40 detik) dengan galat `server menjawab 403 untuk berkas audio`. Di jendela, keterangannya "Lagu berhenti sebelum selesai.". Alamat dari yt-dlp kena aturan yang sama.

  Ini uji coba YouTube untuk mewajibkan token bukti keaslian klien (PO token) pada klien visionOS. Polanya sama dengan yang dicatat yt-dlp di kode sumbernya untuk klien `android_vr`: sejak Juli 2026 sebagian permintaan diminta token, dan sejak 17 Agustus 2026 semuanya ditolak. Belum ada jalan keluarnya di repo ini.
- Seluruh lagu ditampung di memori. Lagu 3 menit sekitar 3 MB, jadi aman. Berkas di atas 1 GiB ditolak. Rekaman berjam-jam (ratusan MB) nanti perlu ditulis ke berkas.
- Lompat jauh ke depan pada rekaman panjang masih lambat, karena symphonia menelusuri bagian berkas satu per satu dan semua yang dilewati ikut terunduh. Diukur pada rekaman 23 menit (21,8 MB): lompat dari awal ke menit 21:40 butuh 7 detik. Selama itu tidak ada suara. Di alat baris perintah, perintah lain ikut menunggu. Di jendela, tombol lain tetap bekerja. Jalan keluarnya pembaca MP4 sendiri yang memakai tabel `sidx`.
- Dekode dan pembacaan jaringan berjalan di utas suara milik rodio. Kalau jaringan macet, utas itu ikut menunggu (paling lama 40 detik) dan suara diam. Jendela tetap bisa dipakai selama itu. Jalan keluarnya memindahkan dekode ke utas sendiri dengan penyangga sampel.
- Lompatan yang gagal tidak dilaporkan di jendela. Posisi hanya kembali ke tempat lagu sebenarnya berada.
- Perangkat suara yang dicabut atau diganti saat aplikasi berjalan belum ditangani dan belum diuji.
- Antrean hanya berisi daftar hasil pencarian tempat lagu diklik. Belum bisa menambah, menghapus, atau mengurutkan lagu.
- Volume dan ukuran jendela tidak diingat. Volume selalu mulai dari 70 persen.
- Jendela belum punya ikon sendiri, jadi yang tampil ikon bawaan egui. Pintasan papan ketik seperti spasi untuk jeda juga belum ada.
- Sampel hasil dekode bisa melewati 1,0 pada lagu yang keras (puncak 1,3 pada satu lagu uji). Belum ada pembatas.
- TLS memakai penyedia kripto ring, yang oleh rustls ditandai usang sejak 0.23.48 karena tidak punya pertukaran kunci pasca-kuantum. Penggantinya, aws-lc-rs, butuh NASM untuk dibangun di Windows.
- Alamat audio kedaluwarsa setelah kira-kira 6 jam. Lagu yang dijeda lebih lama dari itu perlu alamat baru, dan itu belum dibuat.
- Kekerasan suara antar lagu belum disamakan. Datanya sudah terbaca (`loudness_db`).
- Belum ada sampul album, tanda lagu eksplisit, penyimpanan lagu, lirik, perpustakaan, tombol media, ikon baki, dan pemutar mini.

## Aturan saat menguji

- Uji yang dijalankan otomatis tidak boleh mengeluarkan suara. Di alat baris perintah pakai `periksa` atau `putar --volume 0`. Di uji yang memakai pengendali pemutar, nolkan volume sebelum lagu pertama.
- Berkas audio hasil uji tidak boleh masuk repo. `.gitignore` sudah menolak `*.m4a`, `*.webm`, `*.opus`, dan `*.wav`.
- Alamat audio memuat IP publik pemintanya. Jangan ditempel ke catatan, isu, atau commit. `alamat --json` mencetak alamat itu.

## Asal kode

Semua kode di repo ini ditulis sendiri. Angka pengenal klien visionOS dibaca dari kode sumber yt-dlp, yang dilepas ke domain publik (Unlicense). Tidak ada kode dari Aeri (ytm-rs) atau rustypipe, yang keduanya berlisensi GPL-3.0.

Font Plus Jakarta Sans dan Geist Mono berlisensi SIL Open Font License 1.1. Teks lisensinya ada di `crates/app/assets/font`.

Lisensi proyek ini belum ditentukan.
