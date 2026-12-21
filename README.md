# BFTX Musik

Pemutar YouTube Music untuk desktop, ditulis dengan Rust. Tanpa akun dan tanpa login Google.

Status per 21 Desember 2026: mesin dan jendela sudah jadi. Jendelanya bertema gelap, dengan beranda berisi rak bersampul, pencarian lagu, album, penyanyi, dan playlist, halaman album, playlist, dan penyanyi, dan halaman antrean. Lagu bisa diputar, dijeda, dilompati, dan diatur volumenya, dan lagu berikutnya di antrean diputar sendiri. Build dan lint tanpa peringatan, dan 114 uji otomatis lulus. Tiga uji lain, yang butuh perangkat suara atau internet, juga lulus saat dijalankan pada tanggal itu. Lirik, perpustakaan, tombol media, dan ikon baki belum ada.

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
| `innertube` | Bicara dengan YouTube: beranda, pencarian, halaman album, playlist, dan penyanyi, dan alamat audio. |
| `images` | Mengunduh sampul dan foto dari server gambar YouTube, dan meminta ukuran yang pas. |
| `ytdlp` | Jalur cadangan untuk alamat audio lewat program yt-dlp. |
| `stream` | Mengunduh audio per potongan sambil lagu diputar. |
| `decode` | Mengubah AAC menjadi sampel suara. |
| `output` | Mengirim sampel ke perangkat suara. |
| `player` | Pengendali pemutar: antrean, lagu berikutnya, jeda, lompat, volume. |
| `model`, `error`, `http` | Bentuk data, galat, dan pengaturan HTTP. |

Modul di `crates/app/src`:

| Modul | Tugas |
| --- | --- |
| `lib` | `App` menyambungkan tampilan ke mesin. Beranda, pencarian, dan halaman diambil di utas sendiri, dan 24 halaman terakhir yang dibuka diingat. |
| `view` | Menggambar bingkai jendela (bilah kiri, bilah atas, bilah pemutar) dari keadaan yang diberikan, lalu mengembalikan apa yang diminta pengguna. Tidak menyentuh jaringan atau suara. |
| `pages` | Isi tiap halaman: beranda, hasil cari, halaman album, playlist, dan penyanyi, dan antrean. |
| `parts` | Bagian yang dipakai di banyak halaman: baris lagu, kartu, rak yang bisa digeser, dan pesan gagal. |
| `images` | Sampul dan foto: diunduh di latar, dipotong persegi, dan dibatasi 48 MiB di memori. |
| `widgets` | Ikon, tombol, dan batang geser untuk posisi dan volume. |
| `theme` | Warna, font, gaya, dan ikon jendela BFTX. |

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

Hasil build rilis ada di `target\release\bftx-musik.exe`, sekitar 19 MB.

Di Windows jendela digambar lewat DX12. Kalau di suatu komputer jendelanya tidak mau terbuka atau gambarnya rusak, coba penggambar lain dengan mengisi `WGPU_BACKEND` (`vulkan` atau `gl`) sebelum menjalankan:

```powershell
$env:WGPU_BACKEND = "vulkan"; cargo run -p bftx-musik-app --release
```

Jendela terbuka di Beranda. Isinya rak-rak yang dikirim YouTube Music untuk pengunjung tanpa akun: lagu, album, playlist, dan penyanyi. Tombol panah di kanan judul rak menggeser isinya. Klik kartu lagu untuk memutarnya. Kartu album, playlist, dan penyanyi membuka halamannya. Di halaman itu tombol Putar memutar dari lagu pertama, dan klik satu baris memutar dari lagu itu.

Untuk mencari, ketik judul lagu, album, atau nama penyanyi di kolom cari, lalu tekan Enter. Hasilnya lima lagu teratas, lalu rak Album, Penyanyi, dan Playlist. Tombol "Tampilkan semua lagu" membuka lagu sisanya.

Daftar tempat lagu diklik menjadi antrean: setelah lagu itu habis, lagu berikutnya di daftar diputar, sampai yang terakhir. Kalau yang diklik kartu di rak, antreannya semua kartu lagu di rak itu. Isi antrean ada di halaman Antrean, yang juga terbuka kalau sampul atau judul lagu di bilah bawah diklik. Tombol lagu sebelumnya mengulang lagu dari awal kalau lagu sudah berjalan lebih dari 3 detik.

Pintasan papan ketik:

| Tombol | Guna |
| --- | --- |
| Spasi | Jeda dan lanjut. Hanya saat tidak ada kolom atau tombol yang sedang dipilih. Saat baru dibuka kursor ada di kolom cari, jadi tekan Esc dulu. |
| Ctrl+F | Pindah ke kolom cari. |
| Alt+Panah Kiri, atau tombol kembali di mouse | Kembali ke halaman sebelumnya. |
| Tab, Enter | Berpindah antar tombol, kartu, dan baris, lalu memilihnya. |
| Panah kiri dan kanan | Menggeser batang yang sedang dipilih: 5 detik untuk posisi, 5 persen untuk volume. |

Judul jendela mengikuti lagu yang sedang diputar.

Kalau lagu gagal, baris kedua di bilah bawah menjelaskannya: "Lagu ini tidak bisa diputar." (alamat audio atau unduhan awal gagal), "Lagu berhenti sebelum selesai." (unduhan atau dekode putus di tengah, termasuk penolakan 403 di bagian Batasan), atau "Perangkat suara tidak bisa dibuka.". Arahkan kursor ke kalimat itu untuk membaca keterangan dari mesin. Setelah gagal, pemutar tidak pindah sendiri ke lagu berikutnya.

## Membangun dan menguji

```powershell
cargo build
```

```powershell
cargo test
```

`cargo test` menjalankan 114 uji. Tidak ada yang memakai jaringan atau mengeluarkan suara. Uji mesin membaca contoh jawaban YouTube di `crates/core/tests/data`. Uji di `crates/app/tests/tampilan.rs` menggambar jendela lewat pustaka uji egui_kittest, tanpa membuka jendela.

Format dan lint, keduanya harus bersih sebelum commit:

```powershell
cargo fmt --all -- --check
```

```powershell
cargo clippy --workspace --all-targets
```

Empat pemeriksaan lain hanya jalan kalau diminta. Semuanya senyap: volume dinolkan sebelum lagu pertama.

Pengendali pemutar dengan perangkat suara yang sebenarnya. Butuh berkas M4A yang lebih panjang dari dua menit:

```powershell
$env:BFTX_MUSIK_UJI_AUDIO = "D:\letak\lagu.m4a"; cargo test -p bftx-musik-core --test pemutar -- --ignored
```

Potret dua belas keadaan jendela dan ikonnya ke berkas PNG. Isinya data contoh dengan sampul buatan, jadi tidak butuh internet:

```powershell
$env:BFTX_MUSIK_POTRET = "D:\letak\potret"; cargo test -p bftx-musik-app --test tampilan -- --ignored
```

Alur nyata lewat aplikasi yang sebenarnya: beranda, cari, putar, jeda, lompat, lagu berikutnya, halaman album, halaman penyanyi, dan antrean, semuanya dengan data YouTube Music. Butuh internet dan perangkat suara. Kalau `BFTX_MUSIK_POTRET` diisi, tiap halaman ikut dipotret dengan sampul aslinya:

```powershell
cargo test -p bftx-musik-app --test alur -- --ignored --nocapture
```

Jendela yang sebenarnya, digambar kartu grafis dengan font sistem komputer itu. Jendelanya dibuka di luar layar, tanpa mengambil fokus dan tanpa tombol di bilah tugas. Ia memuat beranda dari YouTube Music, dipotret, lalu ditutup. Tidak ada lagu yang diputar. Butuh internet:

```powershell
cargo run -p bftx-musik-app --example jendela -- D:\letak\potret
```

Dengan kata `aksara` di belakangnya, bagian bawah potret memuat contoh aksara Jepang, Korea, Arab, dan lainnya, serta emoji, supaya terlihat mana yang bisa ditampilkan komputer itu:

```powershell
cargo run -p bftx-musik-app --example jendela -- D:\letak\potret aksara
```

## Mencoba mesin

`cargo musik` adalah singkatan untuk menjalankan alat baris perintah (lihat `.cargo/config.toml`).

```powershell
cargo musik beranda
```

```powershell
cargo musik cari hindia evaluasi
```

```powershell
cargo musik cari --jenis album hindia
```

```powershell
cargo musik buka UCzhVLh7xVyH3MpqO_KY6SYg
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

- `beranda` menampilkan rak-rak beranda dan lima kartu pertama tiap rak.
- `cari` menampilkan daftar lagu. Dengan `--jenis album`, `--jenis penyanyi`, atau `--jenis playlist`, yang dicari jenis itu, dan tiap baris membawa ID halamannya.
- `buka` membuka halaman album (ID berawalan `MPREb_`), playlist (`VL`), atau penyanyi (`UC`), lalu menampilkan judul, keterangan, lagu, dan raknya.
- `alamat` menampilkan format audio yang dipilih. Alamatnya sendiri tidak dicetak, kecuali dengan `--json`.
- `periksa` mengunduh dan mendekode seluruh lagu tanpa suara, lalu melaporkan panjang dan kekerasannya. Bisa juga diberi letak berkas `.m4a`.
- `putar` memutar lagu. Selama lagu berjalan, ketik `j` (jeda atau lanjut), `s 90` (lompat ke detik 90), `v 40` (volume), atau `q` (berhenti), lalu tekan Enter.

`<lagu>` boleh berupa kata kunci atau ID video 11 karakter. Kata kunci memakai hasil pencarian pertama. Tambahkan `--ytdlp` untuk memaksa jalur cadangan. `--json` mengganti keluaran `beranda`, `cari`, `buka`, `alamat`, dan `periksa` dengan JSON.

## Cara kerja mesin

Angka waktu di butir 1 dan 5 diukur pada 21 Desember 2026 dengan alat baris perintah di repo ini. Tiap angka berasal dari program yang baru dijalankan, jadi sudah termasuk membuka koneksi.

1. Pencarian. Permintaan ke `music.youtube.com/youtubei/v1/search` sebagai klien web YouTube Music, satu permintaan per jenis. Lagu, album, dan penyanyi masing-masing satu. Playlist dua, yaitu playlist resmi dan playlist buatan pengguna, yang hasilnya digabung berselang-seling. Jendela mengirim kelimanya bersamaan. 20 lagu dalam 0,5 sampai 0,7 detik.
2. Beranda. Tiga permintaan `browse` bersamaan: beranda, jelajah, dan tangga lagu. Raknya diambil bergiliran dari ketiganya, rak berjudul sama dibuang, dan hasilnya paling banyak 10 rak berisi 20 kartu. Kalau umpan beranda memberi kurang dari lima rak, lanjutannya diminta, paling banyak dua kali. Permintaan lanjutan membawa pengenal pengunjung anonim dari jawaban pertama. Pengenal itu dipakai untuk lanjutan itu saja dan tidak disimpan.
3. Halaman. Album, playlist, dan penyanyi dibuka dengan satu permintaan `browse` yang membawa ID halamannya. Baris lagu di album mendapat sampul, nama album, dan penyanyi dari kepala halaman kalau barisnya sendiri tidak membawanya. Baris yang dibuat abu-abu oleh YouTube, yaitu lagu yang tidak bisa diputar, dilewati.
4. Gambar. Sampul dan foto hanya diambil lewat HTTPS dari server gambar YouTube (`googleusercontent.com`, `ggpht.com`, `ytimg.com`), paling besar 4 MiB per gambar. Server gambar Google menerima ukuran di ujung alamat, jadi yang diminta hanya sebesar yang digambar, dalam kelipatan 32 piksel dari 64 sampai 608. Di jendela, empat gambar diunduh sekaligus dan yang paling baru diminta didahulukan, supaya gambar yang sedang terlihat tidak menunggu gambar yang sudah lewat. Gambar dipotong persegi dari tengah dan disimpan di memori paling banyak 48 MiB. Kalau lebih, yang paling lama tidak digambar dibuang dulu.
5. Alamat audio. Permintaan ke `www.youtube.com/youtubei/v1/player` sebagai klien visionOS. Jawaban pertama menolak dengan `LOGIN_REQUIRED`, tetapi membawa `visitorData`. Permintaan diulang sekali dengan nilai itu, lalu YouTube memberi alamat audio yang bisa langsung dipakai. Dua permintaan itu selesai dalam 0,3 sampai 0,5 detik. Alamat berlaku kira-kira 6 jam. Suara siap diputar 0,2 sampai 0,7 detik setelah alamat didapat, dan satu lagu 3 menit selesai terunduh dan terdekode dalam 1,2 sampai 1,4 detik.
6. Format. Yang dipilih itag 140: AAC-LC sekitar 128 kbps di dalam MP4. HE-AAC (itag 139) dan Opus (249 sampai 251) belum bisa didekode oleh pustaka yang dipakai.
7. Unduh. Setiap permintaan ke server audio wajib membawa header `Range`. Tanpa header itu server memperlambat unduhan sampai sekitar 16 KB per 30 detik. Potongan pertama 128 KiB supaya suara cepat keluar, potongan berikutnya 512 KiB, dan unduhan tidak berjalan lebih dari 8 MiB di depan posisi putar.
8. Dekode. Memakai symphonia 0.6 secara langsung. Dekoder bawaan rodio 0.23 tidak dipakai karena masih membawa symphonia 0.5, yang membaca seluruh berkas MP4 dulu sebelum mulai memutar.
9. Suara. rodio, hanya untuk keluaran ke perangkat suara.
10. Cadangan. Kalau jalur langsung gagal dan `yt-dlp` tersedia, alamat diminta lewat yt-dlp. Sekitar 3 detik per lagu. Mesin mencari `yt-dlp.exe` di variabel lingkungan `BFTX_MUSIK_YTDLP`, lalu di sebelah program, lalu di folder `tools/`, lalu di PATH.
11. Pengendali pemutar. Satu utas memegang perangkat suara dan antrean. Jendela hanya mengirim perintah dan membaca keadaan terakhir, jadi jendela tidak pernah menunggu jaringan atau suara. Alamat audio diminta di utas lain, dan jawaban yang sudah disusul permintaan baru dibuang. Tiap lagu mendapat pemutar rodio sendiri, karena rodio hanya membaca jumlah kanal dan laju sampel di awal sumber. Lompatan dijalankan lewat utas bantu, supaya tombol lain tetap bekerja selama unduhan mengejar posisi tujuan. Nilai di batang volume dikuadratkan sebelum dipakai, supaya separuh bawah batang tidak terasa terlalu keras.
12. Jendela. Digambar dengan egui lewat eframe dan wgpu. Font Plus Jakarta Sans dan Geist Mono ditanam di program, dan aksara lain serta emoji memakai font sistem. Di Windows penggambarnya hanya DX12, kartu grafis hemat daya didahulukan kalau komputernya punya dua, dan memori kartu grafis dipesan dalam blok kecil. Dengan bawaan eframe (semua penggambar dinyalakan, kartu grafis tercepat, blok besar) jendela rilis yang baru dibuka memakai sampai 334 MB memori. Dengan pengaturan ini 191 sampai 215 MB, diukur tiga kali pada 21 Desember 2026 di laptop dengan Intel UHD dan NVIDIA RTX 2050.

    Waktu berikut diukur dengan uji alur nyata pada 21 Desember 2026, tiga kali jalan. Beranda (10 rak, sekitar 140 kartu) dimuat dalam 0,7 sampai 0,8 detik, dan sampul yang terlihat selesai 0,9 sampai 1,0 detik setelah aplikasi dibuka. Hasil cari keempat jenis datang dalam 0,4 sampai 0,5 detik. Suara siap 0,8 sampai 1,1 detik setelah baris diklik, sudah termasuk meminta alamat audio. Lagu berikutnya siap dalam 0,5 sampai 0,8 detik, halaman album dalam 0,2 sampai 0,6 detik, dan halaman penyanyi dalam 0,3 detik. Lompat ke tengah lagu berjalan lagi dalam 0,8 detik pada satu kali jalan. Pada dua kali jalan lainnya sesinya kena penolakan 403 yang dijelaskan di bagian Batasan. Setelah satu alur itu, sampul yang tersimpan di memori 4 sampai 11 MB.

## Batasan yang sudah diketahui

- Pada sebagian sesi, server audio hanya melayani bagian awal tiap lagu dan menjawab 403 untuk sisanya. Permintaan sampai byte ke-704 KiB dilayani, permintaan yang melewati 1.152 KiB ditolak. Batas pastinya belum diukur, kemungkinan 1 MiB atau sekitar satu menit audio. Diukur 21 Desember 2026: 6 dari 16 sesi baru kena, lagu pendek maupun panjang. Sesi yang kena membawa angka `52227522` di parameter `fexp` alamat audionya, dan token `spc` sepanjang 66 huruf, bukan 60. Tanda itu menempel pada `visitorData`: sesi yang sama selalu kena atau selalu bebas. Mesin ini mengunduh 128 KiB lalu potongan 512 KiB, jadi lagu berhenti di 640 KiB (sekitar 40 detik) dengan galat `server menjawab 403 untuk berkas audio`. Di jendela, keterangannya "Lagu berhenti sebelum selesai.". Alamat dari yt-dlp kena aturan yang sama.

  Ini uji coba YouTube untuk mewajibkan token bukti keaslian klien (PO token) pada klien visionOS. Polanya sama dengan yang dicatat yt-dlp di kode sumbernya untuk klien `android_vr`: sejak Juli 2026 sebagian permintaan diminta token, dan sejak 17 Agustus 2026 semuanya ditolak. Belum ada jalan keluarnya di repo ini.
- Seluruh lagu ditampung di memori. Lagu 3 menit sekitar 3 MB, jadi aman. Berkas di atas 1 GiB ditolak. Rekaman berjam-jam (ratusan MB) nanti perlu ditulis ke berkas.
- Lompat jauh ke depan pada rekaman panjang masih lambat, karena symphonia menelusuri bagian berkas satu per satu dan semua yang dilewati ikut terunduh. Diukur pada rekaman 23 menit (21,8 MB): lompat dari awal ke menit 21:40 butuh 7 detik. Selama itu tidak ada suara. Di alat baris perintah, perintah lain ikut menunggu. Di jendela, tombol lain tetap bekerja. Jalan keluarnya pembaca MP4 sendiri yang memakai tabel `sidx`.
- Dekode dan pembacaan jaringan berjalan di utas suara milik rodio. Kalau jaringan macet, utas itu ikut menunggu (paling lama 40 detik) dan suara diam. Jendela tetap bisa dipakai selama itu. Jalan keluarnya memindahkan dekode ke utas sendiri dengan penyangga sampel.
- Lompatan yang gagal tidak dilaporkan di jendela. Posisi hanya kembali ke tempat lagu sebenarnya berada.
- Perangkat suara yang dicabut atau diganti saat aplikasi berjalan belum ditangani dan belum diuji.
- Antrean berisi daftar tempat lagu diklik: hasil cari, rak, atau halaman. Belum bisa menambah, menghapus, atau mengurutkan lagu.
- Playlist hanya dibaca halaman pertamanya, paling banyak 100 lagu. Hasil cari juga hanya halaman pertama: 20 lagu, dan sampai kira-kira 20 album, penyanyi, dan playlist.
- Jumlah album di hasil cari bisa berbeda untuk kata kunci yang sama (5 sampai 6, atau 15 sampai 16), karena YouTube punya dua versi jawaban. Versi pendek isinya ada semua di versi panjang.
- Halaman penyanyi hanya memuat lima lagu teratas, dan durasinya tidak tampil karena YouTube tidak mengirimnya di halaman itu.
- Rak yang isinya tombol suasana, kuis selera, podcast, atau kanal pengguna dilewati.
- Gambar video berbentuk melebar, lalu dipotong persegi dari tengah. Tulisan di tepi gambar bisa terpotong.
- Sebagian playlist tampil tanpa gambar, karena alamat gambar yang dikirim YouTube untuknya sudah mati (404).
- Judul rak dan nama playlist ditampilkan apa adanya dari YouTube, termasuk emoji. Emoji digambar dengan font sistem. Di Windows, bendera tampil sebagai dua huruf kode negaranya.
- Nama penyanyi dan album di baris lagu dan di bilah pemutar belum bisa diklik. Tanda lagu eksplisit sudah terbaca tetapi belum ditampilkan.
- Permintaan beranda, halaman, dan cari album, penyanyi, playlist tidak punya uji tanpa jaringan. Yang diuji tanpa jaringan adalah pembaca jawabannya. Uji alur nyata menjalankan semuanya.
- Volume dan ukuran jendela tidak diingat. Volume selalu mulai dari 70 persen.
- Ikon BFTX dipasang ke jendela saat aplikasi berjalan. Berkas `bftx-musik.exe` sendiri masih memakai ikon bawaan Windows di Explorer.
- Sampel hasil dekode bisa melewati 1,0 pada lagu yang keras (puncak 1,3 pada satu lagu uji). Belum ada pembatas.
- TLS memakai penyedia kripto ring, yang oleh rustls ditandai usang sejak 0.23.48 karena tidak punya pertukaran kunci pasca-kuantum. Penggantinya, aws-lc-rs, butuh NASM untuk dibangun di Windows.
- Alamat audio kedaluwarsa setelah kira-kira 6 jam. Lagu yang dijeda lebih lama dari itu perlu alamat baru, dan itu belum dibuat.
- Kekerasan suara antar lagu belum disamakan. Datanya sudah terbaca (`loudness_db`).
- Belum ada penyimpanan lagu, lirik, perpustakaan, tombol media, ikon baki, dan pemutar mini.

## Aturan saat menguji

- Uji yang dijalankan otomatis tidak boleh mengeluarkan suara. Di alat baris perintah pakai `periksa` atau `putar --volume 0`. Di uji yang memakai pengendali pemutar, nolkan volume sebelum lagu pertama.
- Berkas audio hasil uji tidak boleh masuk repo. `.gitignore` sudah menolak `*.m4a`, `*.webm`, `*.opus`, dan `*.wav`.
- Alamat audio memuat IP publik pemintanya. Jangan ditempel ke catatan, isu, atau commit. `alamat --json` mencetak alamat itu.
- Contoh jawaban YouTube yang disimpan untuk uji dipangkas dan dibersihkan dulu: tanpa `trackingParams`, `clickTrackingParams`, `visitorData`, `responseContext`, dan token lanjutan. Alamat gambar boleh tetap.

## Asal kode

Semua kode di repo ini ditulis sendiri. Angka pengenal klien visionOS dibaca dari kode sumber yt-dlp, yang dilepas ke domain publik (Unlicense). Tidak ada kode dari Aeri (ytm-rs) atau rustypipe, yang keduanya berlisensi GPL-3.0.

Font Plus Jakarta Sans dan Geist Mono berlisensi SIL Open Font License 1.1. Teks lisensinya ada di `crates/app/assets/font`.

Lisensi proyek ini belum ditentukan.
