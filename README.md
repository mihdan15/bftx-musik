# BFTX Musik

Pemutar YouTube Music untuk Windows dan Android, ditulis dengan Rust dan Kotlin. Bisa dipakai tanpa akun. Kalau mau, masuk dengan akun Google untuk membuka playlist, album, penyanyi yang diikuti, dan riwayat YouTube Music sendiri.

Status per 22 Desember 2026, versi 0.3.0. Versi Windows: jendelanya gelap dengan satu warna aksen, pink, tanpa bilah judul Windows. Beranda dibuka dengan spanduk besar yang berganti sendiri, lalu rak-rak bersampul. Ada pencarian lagu, album, penyanyi, dan playlist dengan hasil teratas, halaman album, playlist, dan penyanyi, halaman Sedang diputar dengan lirik tersinkron dari LRCLIB atau lirik YouTube Music dan antreannya, halaman Koleksi, dan halaman Pengaturan. Lagu bisa diputar, dijeda, dilompati, diacak, dan diulang, juga lewat tombol media di papan ketik dan kontrol media Windows. Setelah antrean habis, lagu serupa dari radio YouTube Music diputar sendiri, dan kekerasan suara antar lagu disamakan. Tombol tutup menyembunyikan jendela ke baki sistem selama musik berjalan. Lagu yang disukai, album, playlist, dan penyanyi yang disimpan, riwayat putar, dan pengaturan disimpan di komputer. Aplikasi juga bisa masuk dengan akun Google dengan cara yang sama seperti Aeri, lalu menampilkan pustaka YouTube Music akun itu di Koleksi.

Versi Android ada sejak 0.2.0, dengan mesin Rust yang sama. Isinya Beranda dengan spanduk, Cari, halaman album, playlist, dan penyanyi, Koleksi, Pengaturan, masuk dengan akun Google, dan halaman Sedang diputar dengan lirik dan antrean. Musik tetap berjalan saat layar mati atau aplikasi ditutup, dengan notifikasi pemutar dan tombol headset. Rinciannya di bagian Versi Android.

Versi 0.3.0 menambah menu lagu (putar berikutnya, tambah ke antrean, radio lagu itu, buka album dan penyanyi, salin tautan), lagu yang bisa dihapus dari antrean, timer tidur, antrean terakhir yang kembali saat aplikasi dibuka lagi, saran serta riwayat cari, dan animasi pendek, di Windows dan Android. Sampul kecil di Windows juga lebih tajam. Di Windows semuanya lulus uji alur nyata pada 22 Desember 2026. Di Android fitur itu dicoba di emulator MuMu pada hari yang sama, kecuali animasinya, yang baru diperiksa lewat build dan uji Kotlin.

Build dan lint tanpa peringatan. 194 uji Rust dan 12 uji Kotlin lulus. Pemeriksaan yang butuh internet juga lulus pada tanggal itu: alur nyata, jendela sebenarnya, kontrol media dengan ikon baki, HLS di sesi yang terpotong, jendela masuk Google sampai kolom email, dan APK Android di emulator. Masuk sampai selesai dengan akun sungguhan belum diuji, di Windows maupun Android. Pemutar mini di Windows dan putar tanpa internet belum ada.

## Unduh

Semua berkas ada di halaman [Releases](https://github.com/mihdan15/bftx-musik/releases).

Untuk Windows 10 dan 11 64-bit ada dua pilihan:

- `bftx-musik-0.3.0-windows-x64.zip`: berisi satu berkas, `bftx-musik.exe`. Ekstrak lalu jalankan. Koleksi dan pengaturan disimpan di `%APPDATA%\BFTX Musik`.
- `bftx-musik-0.3.0-windows-x64-portabel.zip`: folder `BFTX Musik` berisi exe yang sama dan berkas `portabel.txt`. Koleksi dan pengaturan disimpan di folder `data` di sebelah exe, jadi folder itu bisa dibawa di flashdisk.

Untuk Android 8.0 ke atas, pilih satu APK sesuai prosesor HP:

- `bftx-musik-0.3.0-android-arm64.apk` (5,4 MB): hampir semua HP keluaran beberapa tahun terakhir.
- `bftx-musik-0.3.0-android-armv7.apk` (4,4 MB): HP lama atau HP murah dengan Android 32 bit, misalnya sebagian Android Go. Kalau APK arm64 ditolak saat dipasang, pakai yang ini.
- `bftx-musik-0.3.0-android-x86_64.apk` (5,8 MB): emulator Android di komputer dan sebagian Chromebook.

APK dipasang dari luar Play Store, jadi Android meminta izin memasang aplikasi dari sumber itu. Ketiganya ditandatangani dengan kunci yang sama. Pembaruan berikutnya bisa dipasang di atasnya tanpa kehilangan koleksi.

Tidak perlu dipasang, dan tidak butuh Visual C++ Redistributable. Saat pertama dibuka di luar mode portabel, BFTX Musik membuat pintasan "BFTX Musik" di menu Start, supaya Windows mengenali namanya. Pintasan itu bisa dimatikan di halaman Pengaturan. Exe-nya belum ditandatangani dengan sertifikat penerbit, jadi Windows SmartScreen bisa memperingatkan saat pertama dibuka, dan Smart App Control yang menyala bisa menolaknya. `SHA256SUMS.txt` di halaman rilis berisi sidik SHA-256 semua berkas rilis dan `bftx-musik.exe` di dalam zip, untuk memastikan unduhannya utuh.

Pada sebagian sesi, YouTube hanya melayani kira-kira 1 MB pertama berkas tiap lagu. Di sesi itu BFTX Musik memutar versi HLS lagu yang sama, yang segmennya tetap dilayani. Rinciannya ada di bagian Cara kerja mesin dan Batasan.

## Isi repo

| Letak | Isi |
| --- | --- |
| `crates/core` | Mesin: pencarian, alamat audio, unduh, dekode, keluaran suara, dan pengendali pemutar. |
| `crates/app` | Jendela aplikasi `bftx-musik`. |
| `crates/cli` | Alat baris perintah `bftx-musik-cli` untuk mencoba mesin tanpa jendela. |
| `crates/android` | Jembatan mesin untuk Android: satu fungsi JNI yang menerima perintah dan JSON, lalu menjawab JSON. |
| `android/` | Aplikasi Android: Kotlin, Jetpack Compose, dan Media3. |
| `crates/core/tests/data` | Contoh jawaban YouTube untuk uji otomatis. Alamat asli, IP, dan token pelacaknya sudah dibuang. |
| `crates/app/assets/font` | Font Plus Jakarta Sans dan Geist Mono, beserta teks lisensinya. |
| `crates/app/assets/bftx-musik.ico` | Ikon exe, dibuat dari gambar ikon di `theme` oleh contoh `ikon`. |
| `tools/` | Tempat `yt-dlp.exe` untuk jalur cadangan. Tidak ikut masuk git. |

Modul di `crates/core/src`:

| Modul | Tugas |
| --- | --- |
| `innertube` | Bicara dengan YouTube: beranda, pencarian, halaman album, playlist, dan penyanyi, lagu serupa, alamat audio, dan pustaka akun. |
| `account` | Sesi akun Google: kuki untuk youtube.com dan tanda tangan SAPISIDHASH untuk permintaan atas nama akun. |
| `images` | Mengunduh sampul dan foto dari server gambar YouTube, dan meminta ukuran yang pas. |
| `ytdlp` | Jalur cadangan untuk alamat audio lewat program yt-dlp. |
| `stream` | Mengunduh audio per potongan sambil lagu diputar. |
| `hls` | Versi HLS lagu: membaca daftar segmen, mengunduh segmen berurutan, dan menyambungnya menjadi satu aliran AAC. |
| `decode` | Mengubah AAC menjadi sampel suara. |
| `output` | Mengirim sampel ke perangkat suara. |
| `player` | Pengendali pemutar: antrean, lagu berikutnya, jeda, lompat, volume, putar otomatis, dan penyamaan kekerasan. |
| `queue` | Antrean dalam urutan putar: acak, ulang, pindah lagu, dan menambah lagu tanpa kembar. |
| `lyrics` | Lirik dari LRCLIB: mencari yang cocok dengan judul, penyanyi, album, dan panjang lagu, lalu membaca format LRC. Juga bentuk lirik dan asalnya. |
| `model`, `error`, `http` | Bentuk data, galat, dan pengaturan HTTP. |

Modul di `crates/app/src`:

| Modul | Tugas |
| --- | --- |
| `lib` | `App` menyambungkan tampilan ke mesin dan ke jendela. Beranda, pencarian, halaman, dan lirik diambil di utas sendiri, 24 halaman terakhir yang dibuka diingat, dan riwayat kembali dan maju dicatat. |
| `store` | Pengaturan dan koleksi di folder data: lagu disukai, halaman tersimpan, riwayat putar, dan halaman yang baru dibuka. Juga sesi akun Google, terenkripsi. |
| `login` | Jendela masuk Google di proses anak: halaman masuk Google di WebView2, lalu kuki sesi youtube.com diambil dan dikirim ke aplikasi lewat pipa. |
| `vault` | Enkripsi sesi akun dengan DPAPI Windows, jadi hanya terbuka di akun Windows dan komputer yang sama. |
| `media` | Kontrol media Windows: tombol media di papan ketik dan menu suara Windows. |
| `tray` | Ikon di baki sistem Windows dengan menunya. |
| `identity` | Pengenal aplikasi `BFTX.Musik` dan pintasan menu Start, supaya Windows mengenali nama BFTX Musik. |
| `view` | Menggambar bingkai jendela dari keadaan yang diberikan: bilah atas dengan tombol jendela, sisi kiri, lembar isi, dan bilah pemutar. Lalu mengembalikan apa yang diminta pengguna. Tidak menyentuh jaringan, suara, atau jendela. |
| `pages` | Isi tiap halaman: beranda dengan spanduknya, hasil cari, halaman album, playlist, dan penyanyi, Koleksi, Pengaturan, dan halaman Sedang diputar dengan lirik dan antrean. |
| `parts` | Bagian yang dipakai di banyak halaman: baris lagu, kartu, rak dengan empat bentuk, dan pesan gagal. |
| `images` | Sampul dan foto: diunduh di latar, dibentuk (persegi, utuh, atau kabur), dicatat warna utamanya, dan dibatasi 48 MiB di memori. |
| `paint` | Cat yang tidak ada di egui: bidang pink, gambar yang memudar ke latar, cahaya berwarna, dan batang yang naik turun. |
| `widgets` | Ikon, tombol, sakelar, sampul, dan batang geser untuk posisi dan volume. |
| `theme` | Warna, font, gaya, dan ikon jendela BFTX. |

## Menyiapkan

Butuh Rust stable untuk target `x86_64-pc-windows-msvc` dan Microsoft C++ Build Tools (MSVC dan Windows SDK). `rc.exe` dari Windows SDK dipakai untuk menanam ikon dan keterangan versi ke exe. Kalau tidak ditemukan, build tetap jalan tanpa keduanya, dengan sebuah peringatan. Variabel lingkungan `RC` bisa menunjuk `rc.exe` yang lain.

## Membuka jendela

```powershell
cargo run -p bftx-musik-app
```

Build dev ikut membuka jendela konsol. Build rilis tidak:

```powershell
cargo run -p bftx-musik-app --release
```

Hasil build rilis ada di `target\release\bftx-musik.exe`, sekitar 20 MB, lengkap dengan ikon BFTX Musik dan keterangan versinya (nama, versi, dan nama berkas yang dibaca Explorer). Exe itu berdiri sendiri: runtime C dari Visual C++ ditanam di dalamnya lewat pengaturan di `.cargo/config.toml`, jadi exe itu tidak butuh `VCRUNTIME140.dll` dan hanya memuat DLL bawaan Windows. Di komputer lain cukup Windows 10 atau 11 64-bit, tanpa Visual C++ Redistributable. Build Tools hanya dibutuhkan untuk membangunnya.

Kalau aplikasinya sedang terbuka saat dibangun ulang, yang berjalan tetap versi lama sampai aplikasinya ditutup lalu dibuka lagi.

Di Windows jendela digambar lewat DX12. Kalau di suatu komputer jendelanya tidak mau terbuka atau gambarnya rusak, coba penggambar lain dengan mengisi `WGPU_BACKEND` (`vulkan` atau `gl`) sebelum menjalankan:

```powershell
$env:WGPU_BACKEND = "vulkan"; cargo run -p bftx-musik-app --release
```

Jendelanya tanpa bilah judul Windows. Bilah atas aplikasi menggantikannya: seret bidang kosongnya untuk menggeser jendela, klik dua kali untuk membesarkan atau memulihkan, dan tombol kecilkan, besarkan, dan tutup ada di pojok kanan atas. Tepi dan sudut jendela bisa ditarik untuk mengubah ukurannya. Alt+F4 dan Win+Panah semestinya tetap bekerja karena dikerjakan Windows, tetapi belum dicoba dengan tangan. Judul lagu yang sedang diputar tampil di tombol bilah tugas dan di Alt+Tab.

Jendela terbuka di Beranda. Di atasnya ada spanduk besar berisi kartu pertama dari lima rak pertama, berganti tiap 8 detik. Selama ditunjuk spanduk tidak berganti, dan titik di pojoknya memilih kartu. Tombol Putar di spanduk memutar kartu itu, dan tombol Lihat membuka halamannya.

Di bawah spanduk ada rak-rak yang dikirim YouTube Music untuk pengunjung tanpa akun. Bentuknya mengikuti isinya: lagu tampil sebagai kolom berisi empat baris, video sebagai kartu lebar, sampai empat playlist sebagai ubin yang memenuhi baris, dan sisanya kartu bersampul. Tombol panah di kanan judul rak menggeser isinya. Klik lagu untuk memutarnya. Kartu album, playlist, dan penyanyi membuka halamannya, dan tombol putar yang muncul saat kartunya ditunjuk langsung memutar lagu-lagu di halaman itu. Di halaman album, playlist, dan penyanyi, tombol Putar memutar dari lagu pertama, dan klik satu baris memutar dari lagu itu.

Untuk mencari, ketik judul lagu, album, atau nama penyanyi di kolom cari, lalu tekan Enter. Mengklik kolom cari yang kosong menampilkan sepuluh pencarian terakhir. Selagi mengetik, pencarian terakhir yang cocok tampil di bawah kolom itu bersama saran dari YouTube Music. Panah bawah dan atas memilih saran, lalu Enter mencarinya, atau klik sarannya. Riwayat cari bisa dihapus dengan Hapus riwayat cari di bawah daftar itu. Kalau nama penyanyi atau judul album pertama cocok dengan kata kuncinya, ia tampil besar sebagai hasil teratas, dengan empat lagu di sampingnya. Kalau tidak, lima lagu pertama tampil selebar halaman. Tombol "Tampilkan semua lagu" membuka lagu sisanya. Di bawahnya ada rak Album, Penyanyi, dan Playlist.

Daftar tempat lagu diklik menjadi antrean: setelah lagu itu habis, lagu berikutnya di daftar diputar, sampai yang terakhir. Kalau yang diklik lagu di rak, antreannya semua lagu di rak itu. Halaman Sedang diputar menampilkan sampul besar lagu itu di atas latar warna sampulnya, dan antreannya di samping. Halaman itu terbuka dari sisi kiri, dari sampul atau judul lagu di bilah bawah, dan dari sampul besar di dasar sisi kiri. Lagu yang sedang diputar ditandai dengan latar pink dan batang yang naik turun di mana pun ia tampil. Tombol lagu sebelumnya mengulang lagu dari awal kalau lagu sudah berjalan lebih dari 3 detik.

Di kiri tombol lagu sebelumnya ada tombol acak, dan di kanan tombol lagu berikutnya ada tombol ulang. Tombol yang menyala berwarna pink dengan titik di bawahnya. Acak menaruh lagu yang sedang diputar di depan dan mengacak sisanya. Mematikannya mengembalikan urutan asli, mulai dari lagu yang sedang diputar. Tombol ulang berganti dari mati ke ulang semua, lalu ulang satu lagu, lalu mati lagi. Keduanya diingat setelah aplikasi ditutup. Klik lagu di tab Antrean memutar lagu itu tanpa mengganti antreannya.

Setelah lagu terakhir di antrean selesai, lagu-lagu serupa dari radio YouTube Music untuk lagu itu ditambahkan ke antrean dan diputar, kecuali antrean sedang diulang. Lagu serupa diminta begitu lagu terakhir mulai, jadi tidak ada jeda. Lagu yang sudah ada di antrean tidak ditambahkan lagi.

Tiap lagu punya menu. Klik kanan baris lagu, kartu lagu di rak, atau keterangan lagu di bilah bawah untuk membukanya, atau klik tombol tiga titik yang muncul saat baris lagu ditunjuk. Isinya:

- Putar berikutnya: lagu itu diputar sesudah lagu yang sedang diputar. Kalau lagunya sudah ada di antrean, ia dipindah ke sana. Selama acak menyala pun lagu itu tetap diputar berikutnya.
- Tambah ke antrean: lagu itu masuk di akhir antrean, kecuali sudah ada.
- Hapus dari antrean: hanya di tab Antrean, dan tidak untuk lagu yang sedang diputar.
- Putar radio lagu ini: antrean diganti dengan lagu itu, lalu lagu-lagu serupa dari radio YouTube Music, biasanya sekitar 50 lagu.
- Buka album dan Buka nama penyanyi, kalau YouTube Music menautkan halamannya. Paling banyak tiga penyanyi.
- Salin tautan: alamat lagu itu di music.youtube.com disalin.

Kalau antrean masih kosong, Putar berikutnya dan Tambah ke antrean langsung memutar lagu itu. Setelah memilih, keterangan singkat muncul di atas bilah bawah, misalnya "Lagu ditambahkan di akhir antrean.". Di atas daftar di tab Antrean tertulis berapa lagu lagi, dengan tombol Hapus lagu berikutnya yang menghapus semua lagu sesudah lagu yang sedang diputar. Sesudah itu putar otomatis tidak langsung mengisinya lagi: lagu itu selesai lalu pemutar berhenti. Nama penyanyi di bilah bawah dan di halaman Sedang diputar, dan nama album di halaman Sedang diputar, bisa diklik untuk membuka halamannya.

Tombol bulan di kiri pengeras suara memasang timer tidur: 15, 30, atau 45 menit, 1 jam, atau akhir lagu ini. Selama timer berjalan tombolnya pink, dan sisa waktunya tampil di sampingnya kalau jendelanya cukup lebar. Begitu waktunya habis musik dijeda. Timer akhir lagu menghentikan musik setelah lagu itu selesai, dan antrean menunggu di lagu berikutnya sampai tombol putar ditekan. Timer tidak diingat setelah aplikasi ditutup.

Gerakannya dibuat pendek, di bawah seperempat detik. Halaman dan tab Lirik atau Antrean yang baru dibuka memudar masuk sambil naik sedikit. Sorotan menu kiri bergeser ke halaman yang dibuka, latar baris yang ditunjuk muncul perlahan, tanda hati membesar sesaat saat diklik, lagu yang berganti di bilah bawah memudar masuk, dan keterangan singkat naik lalu memudar keluar. Kalau efek animasi dimatikan di pengaturan Windows (Aksesibilitas, Efek visual), semua gerakan itu ikut mati.

Saat aplikasi dibuka lagi, antrean terakhir dan lagu yang terakhir diputar kembali di bilah bawah, tanpa langsung diputar. Tombol putar melanjutkan lagu itu dari posisi terakhirnya. Sesinya disimpan saat lagu berganti, saat dijeda, saat aplikasi ditutup, dan tiap 20 detik selama lagu berjalan. Antrean yang lebih panjang dari 500 lagu disimpan 500 lagu di sekitar lagu yang diputar.

Halaman album, playlist, dan penyanyi yang dibuka tercatat di sisi kiri, di bawah Baru dibuka, yang terbaru di atas. Dua belas yang terakhir tetap diingat setelah aplikasi ditutup.

Tanda hati di baris lagu dan di bilah pemutar menyukai lagu itu. Di baris lagu tanda itu muncul saat barisnya ditunjuk, dan tetap terlihat kalau lagunya sudah disukai. Tombol Simpan di halaman album, playlist, dan penyanyi menyimpan halaman itu. Semuanya terkumpul di halaman Koleksi: lagu yang disukai, album dan playlist, penyanyi, dan lagu yang baru diputar. Tombol Putar lagu disukai memutar semua lagu yang disukai, mulai dari yang terbaru. Riwayat putar mencatat 200 lagu terakhir, tiap lagu sekali, dan bisa dikosongkan dengan tombol Hapus riwayat. Koleksi ini hanya ada di komputer itu dan tidak tersambung ke akun YouTube.

Halaman Sedang diputar punya dua tab, Lirik dan Antrean. Lirik dicari saat tab Lirik terbuka: lirik bertimer dari LRCLIB dulu, lalu lirik YouTube Music, lalu lirik tanpa waktu dari LRCLIB. Lirik yang punya waktu mengikuti lagu: baris yang sedang dinyanyikan terang dan digulir ke tengah, dan klik sebuah baris melompat ke bagian itu. Lirik tanpa waktu ditampilkan utuh, dengan keterangan bahwa liriknya tidak mengikuti lagu. Di bawah lirik tertulis asalnya, misalnya "Lirik dari YouTube Music. Sumber: Musixmatch". Kalau tidak ada lirik di mana pun, atau LRCLIB mencatat lagunya instrumental, halaman itu mengatakannya.

Lirik bertimer di LRCLIB diisi pengguna, dan waktunya dibuat untuk satu versi lagu. Kalau yang diputar versi lain, misalnya versi video klip dengan intro yang lebih panjang, barisnya maju atau mundur. Tombol Lebih cepat dan Lebih lambat di bawah lirik menggeser semua baris setengah detik, dan Kembalikan menghapus geserannya. Geseran itu hanya berlaku untuk lagu yang sedang diputar dan tidak disimpan. Kalau baris terakhir lirik jatuh sesudah lagu selesai, halaman itu memberi tahu bahwa waktunya dibuat untuk versi yang lebih panjang.

Tombol putar atau jeda, lagu berikutnya, dan lagu sebelumnya di papan ketik mengendalikan aplikasi ini, juga saat jendelanya tidak sedang dipilih atau tersembunyi di baki. Lagu yang diputar tampil dengan sampul, judul, penyanyi, dan albumnya di kontrol media Windows, yaitu menu yang muncul dari ikon suara di bilah tugas, dan tombol serta batang posisi di sana ikut bekerja. Windows juga menampilkan kontrol itu di layar kunci, tetapi yang itu belum dilihat langsung.

Tombol tutup menyembunyikan jendela ke baki sistem di dekat jam, dan musiknya tetap berjalan. Klik ikon pink di baki untuk membuka jendela lagi. Klik kanan ikon itu untuk menu Buka BFTX Musik, Putar atau Jeda, Lagu berikutnya, Lagu sebelumnya, dan Keluar. Pertama kali jendela disembunyikan, ikon baki memberi tahu bahwa aplikasinya masih berjalan. Di Windows 11 ikon baru bisa tersembunyi di balik tanda panah baki sampai dipindahkan pengguna.

Halaman Pengaturan, dari sisi kiri, berisi empat sakelar: putar lagu serupa setelah antrean habis, samakan kekerasan suara, tutup ke baki sistem, dan pintasan di menu Start. Tiga yang pertama menyala sejak awal. Kalau tutup ke baki dimatikan, ikon baki hilang dan tombol tutup menutup aplikasi. Pintasan di menu Start menyala sejak awal kecuali dalam mode portabel. Dari pintasan itulah Windows mengenali nama BFTX Musik, jadi kontrol media menulis "BFTX Musik", bukan "Unknown app". Perubahannya berlaku setelah aplikasi dibuka lagi. Di bawahnya ada letak folder data dengan tombol untuk membukanya di Explorer, versi aplikasi, dan tombol ke halaman GitHub ini.

Bagian pertama halaman Pengaturan adalah Akun Google. Tombol Masuk dengan Google membuka jendela kecil berisi halaman masuk Google sendiri, lewat WebView2, mesin Edge yang sudah ada di Windows. Masuk di sana seperti di peramban: email, kata sandi, dan verifikasi dua langkah ditangani Google, dan BFTX Musik tidak melihatnya. Begitu alurnya sampai di music.youtube.com, jendela itu tertutup sendiri. Sesudahnya halaman Koleksi menampilkan playlist YouTube Music akun itu (termasuk Lagu yang disukai), album yang disimpan, penyanyi yang diikuti, dan riwayat putar YouTube Music, dan beranda berisi rak untuk akun itu. Playlist pribadi bisa dibuka dan diputar seperti playlist lain. Pengaturan menampilkan nama dan foto akunnya, dengan tombol Keluar yang menghapus sesinya dari komputer ini. Pustaka akun hanya dibaca: menyukai lagu atau menyimpan halaman di BFTX Musik tetap tercatat di koleksi komputer ini, tidak di akun.

Pengaturan dan koleksi disimpan dalam tiga berkas JSON. `pengaturan.json` berisi volume, ukuran jendela, apakah jendela sedang dibesarkan, acak dan ulang, dan ketiga sakelar di halaman Pengaturan. `koleksi.json` berisi lagu disukai, halaman tersimpan, riwayat putar, daftar Baru dibuka, dan riwayat cari. `sesi.json` berisi antrean terakhir, lagu yang terakhir diputar, dan posisinya. Foldernya `%APPDATA%\BFTX Musik`. Kalau di sebelah `bftx-musik.exe` ada berkas `portabel.txt`, yang dipakai folder `data` di sebelah exe itu, jadi aplikasinya bisa dibawa di flashdisk bersama koleksinya. Variabel lingkungan `BFTX_MUSIK_DATA` mengganti keduanya. Berkas ditulis ke berkas sementara lalu diganti namanya, jadi berkas lama tidak rusak kalau penulisan terputus. Berkas yang tidak terbaca diberi akhiran `.rusak`, lalu aplikasi mulai dari kosong. Sesi akun Google disimpan di `akun.bin` di folder yang sama, dienkripsi dengan DPAPI Windows. Berkas itu hanya terbuka di akun Windows dan komputer yang membuatnya, dan dihapus saat Keluar.

Pintasan papan ketik dan tetikus:

| Tombol | Guna |
| --- | --- |
| Spasi | Jeda dan lanjut. Hanya saat tidak ada kolom atau tombol yang sedang dipilih. Saat baru dibuka kursor ada di kolom cari, jadi tekan Esc dulu. |
| Ctrl+F | Pindah ke kolom cari dan menampilkan pencarian terakhir. |
| Panah bawah dan atas | Memilih saran di bawah kolom cari. |
| Esc | Menutup daftar saran atau menu. |
| Alt+Panah Kiri, atau tombol kembali di tetikus | Kembali ke halaman sebelumnya. |
| Alt+Panah Kanan, atau tombol maju di tetikus | Maju lagi ke halaman yang tadi ditinggalkan. |
| Tab, Enter | Berpindah antar tombol, kartu, dan baris, lalu memilihnya. |
| Panah kiri dan kanan | Menggeser batang yang sedang dipilih: 5 detik untuk posisi, 5 persen untuk volume. |

Kalau lagu gagal, baris kedua di bilah bawah menjelaskannya: "Lagu ini tidak bisa diputar." (alamat audio atau unduhan awal gagal), "Lagu berhenti sebelum selesai." (unduhan atau dekode putus di tengah, termasuk penolakan 403 di bagian Batasan), atau "Perangkat suara tidak bisa dibuka.". Arahkan kursor ke kalimat itu untuk membaca keterangan dari mesin. Setelah gagal, pemutar tidak pindah sendiri ke lagu berikutnya.

## Versi Android

Aplikasi Android ada di folder `android/`. Tampilannya Jetpack Compose dengan warna dan huruf yang sama dengan versi Windows. Menu bawahnya Beranda, Cari, Koleksi, dan Pengaturan, dengan pemutar kecil di atasnya. Ketuk pemutar kecil itu untuk membuka halaman Sedang diputar: sampul besar, lirik, atau antrean, dengan batang posisi, acak, dan ulang. Lirik bertimer mengikuti lagu, baris yang diketuk melompat ke bagian itu, dan waktunya bisa digeser setengah detik seperti di Windows.

Tiap baris lagu punya tombol tiga titik yang membuka menu lagu, sama seperti di Windows. Menu itu juga terbuka dengan menekan baris atau kartu lagu agak lama. Di halaman Sedang diputar, tombol tiga titik di samping judul membuka menu lagu yang sedang diputar, tombol bulan memasang timer tidur, dan nama penyanyi membuka halaman penyanyi itu. Selama timer berjalan, sisa waktunya tertulis di bawah nama penyanyi. Tab Antrean mengikuti urutan putar dan menampilkan berapa lagu lagi, dengan tombol Hapus lagu berikutnya. Menyalakan acak menaruh lagu yang sedang diputar paling depan dan mengacak sisanya, sama seperti di Windows. Kolom cari menampilkan pencarian terakhir dan saran YouTube Music selama kolom itu dipakai. Saat aplikasi dibuka lagi, antrean dan posisi lagu terakhir kembali di pemutar kecil tanpa langsung diputar. Perpindahan halaman, tab, dan isi kolom cari memudar, halaman Sedang diputar naik dari bawah, pemutar kecil dan keterangan singkat muncul dan hilang perlahan, baris antrean bergeser ke tempat barunya, dan tanda hati membesar sesaat. Animasi ini belum dilihat di emulator, baru dibangun dan diuji lewat uji Kotlin.

Musik diputar layanan latar Media3, jadi tetap berjalan saat layar mati atau aplikasi ditutup. Notifikasi pemutar, kontrol di panel Android, dan tombol headset atau Bluetooth ikut bekerja. Lagu dijeda sendiri saat headset dicabut atau saat aplikasi lain mengambil alih suara. Setelah antrean habis, lagu serupa ditambahkan seperti di Windows, dan kekerasan suara disamakan. Koleksi dan pengaturan disimpan di folder milik aplikasi di HP.

Masuk dengan akun Google memakai cara yang sama dengan versi Windows: halaman masuk Google sendiri di WebView, lalu kuki youtube.com dibaca lewat CookieManager. Sesinya disimpan di `akun.bin`, dienkripsi AES-GCM dengan kunci di Android Keystore. Kunci itu tidak bisa dikeluarkan dari HP, dan `akun.bin` tidak ikut dicadangkan. Setelah kukinya diambil, semua kuki dan data situs di WebView dihapus, termasuk sesi google.com.

Cara kerjanya:

1. Mesin. `crates/android` dibangun dengan cargo-ndk untuk arm64-v8a, armeabi-v7a, dan x86_64 menjadi `libbftx_musik_android.so`. Bagian pemutar desktop (unduh, dekode, rodio) tidak ikut, karena fitur `playback` di `crates/core` dimatikan. Kotlin memanggil satu fungsi, `Native.call(perintah, argumen)`, dengan argumen dan jawaban berupa JSON. Bentuk datanya ada di `crates/android/src/dto.rs`.
2. Pemutaran. Media3 memutar daftar audio HLS (itag 234) dari jawaban klien visionOS, bukan berkas utuhnya, jadi potongan 1 MB di bagian Batasan tidak berlaku di Android. Lagu di antrean memakai alamat `bftx://hls/<id>`, dan alamat sebenarnya baru diminta ke mesin saat lagunya dimuat. Alamat yang ditolak server (403) diminta ulang sekali. Lagu tanpa daftar HLS diputar dari berkas utuhnya.
3. Jaringan. Alamat audio YouTube terikat ke alamat IP yang memintanya. Mesin meminta lewat ureq di Rust, sedangkan audionya diunduh Media3 lewat OkHttp. Supaya keduanya selalu memakai alamat yang sama, keduanya dibatasi ke IPv4. Sertifikat diperiksa dengan daftar Mozilla yang ikut di pustaka Rust (webpki-roots), karena pemeriksa sertifikat sistem butuh bagian Java tersendiri.
4. Ukuran. APK arm64 5,4 MB, armeabi-v7a 4,4 MB, dan x86_64 5,8 MB (versi 0.3.0). Pustaka Rust di dalamnya sekitar 2,6 MB untuk arm64.

Alat bangunnya ada di `..\..\.tools`: JDK 17, Android SDK 36, NDK r29, Gradle 8.14.3, dan Rust dengan target Android dan cargo-ndk. APK rilis:

```powershell
cd android; .\bangun.ps1
```

Hasilnya ada di `android\app\build\outputs\apk\release`, satu APK per jenis prosesor. Gradle membangun mesin Rust lebih dulu lewat tugas `rustAndroid`. Untuk uji cepat di emulator x86_64 cukup `.\bangun.ps1 ":app:assembleDebug -Pabi=x86_64"`. APK rilis ditandatangani dengan kunci yang disebut di `android\keystore.properties`, yang tidak masuk git. Tanpa berkas itu dipakai kunci debug.

Uji Kotlin (bentuk JSON, koleksi, riwayat cari, sesi terakhir, urutan putar saat antrean diubah, antrean radio, saran cari, ikon, ukuran gambar, baris lirik, dan kuki):

```powershell
cd android; .\bangun.ps1 ":app:testDebugUnitTest"
```

APK rilis arm64 dan x86_64 diuji 21 Desember 2026 di emulator MuMu (Android 15, x86_64 dengan penerjemah arm64). Yang dicoba:

- Beranda, cari, dan halaman album, playlist, dan penyanyi.
- Putar, jeda, lompat ke tengah lagu, lagu berikutnya, acak, ulang, pindah lagu di akhir lagu, dan lagu serupa sesudah antrean habis.
- Lirik bertimer dengan label sumber dan tombol geser, serta antrean.
- Putar di latar dengan notifikasi, dan tombol media headset dari latar.
- Koleksi yang tetap ada setelah aplikasi dimulai ulang.
- Mode pesawat: pesan tidak bisa terhubung, Koleksi tetap tampil, dan Coba lagi berhasil setelah internet kembali.
- Halaman masuk Google sampai kolom email, serta tampilan mendatar dan potret.

Belum diuji: HP sungguhan, APK armeabi-v7a (emulator itu tidak menjalankan arm 32 bit), masuk sampai selesai dengan akun, kontrol di layar kunci, dan Android 8 sampai 14.

Fitur 22 Desember 2026 dicoba pada hari itu di emulator yang sama dengan APK rilis x86_64, tanpa suara dan dipasang di atas 0.2.0 tanpa menghapus datanya:

- Menu lagu dari tombol tiga titik dan dari tekan lama, termasuk Buka album, Buka penyanyi, dan Salin tautan.
- Putar berikutnya saat antrean kosong (lagunya langsung diputar), saat antrean berisi, dan saat acak menyala.
- Hapus dari antrean, dan Hapus lagu berikutnya tanpa antrean terisi lagi oleh putar otomatis.
- Acak yang menaruh lagu yang sedang diputar paling depan, dan tab Antrean yang mengikuti urutan acak.
- Radio lagu yang sedang diputar.
- Timer akhir lagu yang berhenti tepat di akhir lagu, dan timer 15 menit yang menjeda musik setelah 15 menit.
- Saran cari, riwayat cari, dan Hapus riwayat cari.
- Sesi terakhir yang kembali setelah aplikasi dipasang ulang, lalu dilanjutkan dari posisinya.
- Nama penyanyi di halaman Sedang diputar yang membuka halaman penyanyi, dalam tampilan potret dan mendatar.

## Membangun dan menguji

```powershell
cargo build
```

```powershell
cargo test
```

`cargo test` menjalankan 178 uji. Tidak ada yang memakai jaringan, mengeluarkan suara, atau menyentuh pengaturan, koleksi, dan sesi akun pengguna. Uji akun memakai kuki dan nama karangan, dan tanda tangan SAPISIDHASH dibandingkan dengan angka yang dihitung terpisah dengan Node.js. Uji mesin membaca contoh jawaban YouTube di `crates/core/tests/data`. Uji di `crates/app/tests/tampilan.rs` menggambar jendela lewat pustaka uji egui_kittest, tanpa membuka jendela. Lirik di uji itu buatan sendiri, bukan lirik lagu sungguhan.

Format dan lint, keduanya harus bersih sebelum commit:

```powershell
cargo fmt --all -- --check
```

```powershell
cargo clippy --workspace --all-targets
```

Delapan pemeriksaan lain hanya jalan kalau diminta. Semuanya senyap: volume dinolkan sebelum lagu pertama. Yang membuka aplikasi memakai folder data sementara atau tidak menyimpan apa pun, jadi koleksi pengguna tidak tersentuh.

Pengendali pemutar dengan perangkat suara yang sebenarnya. Butuh berkas M4A yang lebih panjang dari dua menit:

```powershell
$env:BFTX_MUSIK_UJI_AUDIO = "D:\letak\lagu.m4a"; cargo test -p bftx-musik-core --test pemutar -- --ignored
```

Potret lima belas keadaan jendela dan ikonnya ke berkas PNG, termasuk seluruh beranda dengan kartu yang sedang ditunjuk, halaman Koleksi, halaman Pengaturan, dan halaman Sedang diputar dengan lirik buatan sendiri. Isinya data contoh dengan sampul buatan, jadi tidak butuh internet:

```powershell
$env:BFTX_MUSIK_POTRET = "D:\letak\potret"; cargo test -p bftx-musik-app --test tampilan -- --ignored
```

Alur nyata lewat aplikasi yang sebenarnya: beranda, cari, putar, jeda, lompat, lagu berikutnya, halaman album yang lalu disimpan, halaman penyanyi, halaman Sedang diputar dengan lirik dari LRCLIB, menyukai lagu dari bilah pemutar, daftar Baru dibuka, halaman Koleksi, antrean satu lagu yang bertambah dengan lagu serupa, dan isi `koleksi.json`, semuanya dengan data YouTube Music dan LRCLIB. Pengaturan dan koleksinya disimpan di folder sementara yang dihapus di akhir uji, dan ikon baki dimatikan supaya tidak muncul di baki. Dari liriknya hanya jenis dan jumlah barisnya yang dicetak. Butuh internet dan perangkat suara. Kalau `BFTX_MUSIK_POTRET` diisi, tiap halaman ikut dipotret dengan sampul aslinya. Halaman Sedang diputar dipotret di tab Antrean, tanpa lirik:

```powershell
cargo test -p bftx-musik-app --test alur -- --ignored --nocapture
```

Jendela yang sebenarnya, digambar kartu grafis dengan font sistem komputer itu. Jendelanya dibuka di luar layar, tanpa mengambil fokus dan tanpa tombol di bilah tugas, dengan ukuran awal dan koleksi kosong. Ia memuat beranda dari YouTube Music, mendaftar ke kontrol media Windows, memasang ikon baki, dipotret, lalu ditutup. Tidak ada lagu yang diputar, dan pengaturan serta koleksi pengguna tidak dibaca. Butuh internet:

```powershell
cargo run -p bftx-musik-app --example jendela -- D:\letak\potret
```

Dengan kata `aksara` di belakangnya, bagian bawah potret memuat contoh aksara Jepang, Korea, Arab, dan lainnya, serta emoji, supaya terlihat mana yang bisa ditampilkan komputer itu:

```powershell
cargo run -p bftx-musik-app --example jendela -- D:\letak\potret aksara
```

Kontrol media Windows dan ikon baki dengan jendela yang sebenarnya, juga di luar layar, dengan folder data sementara dan volume 0. Program ini memutar hasil pencarian tanpa suara. Dari utas lain ia bertindak seperti menu suara Windows: mencari sesi media miliknya sendiri, membaca judul, penyanyi, album, sampul, dan tombol yang aktif, lalu menekan jeda, putar, lagu berikutnya, geser ke detik 60, dan lagu sebelumnya, dan tiap kali menunggu sampai pemutarnya ikut berubah. Sesudah itu ia menekan tombol tutup dan memeriksa bahwa jendelanya tersembunyi dengan lagu tetap berjalan, bahwa tombol media tetap bekerja selama jendela tersembunyi, bahwa Jeda di menu ikon baki menjeda, dan bahwa Keluar di menu itu menutup aplikasinya. Sesi media aplikasi lain tidak disentuh. Selama kurang dari satu menit judul lagunya terlihat di menu suara Windows dan ikonnya di baki. Butuh internet:

```powershell
cargo run -p bftx-musik-app --example kontrol -- hindia evaluasi
```

Kalau sesinya kena penolakan 403 dari bagian Batasan, lompatan ke detik 60 menghentikan lagunya. Pemeriksa ini melaporkannya sebagai pembatasan YouTube, lalu memeriksa tombol lagu sebelumnya dari lagu yang sudah berhenti.

Nama aplikasi di kontrol media Windows. Program ini memakai pengenal uji `BFTX.Musik.Uji` dan pintasan uji "BFTX Musik Uji" di menu Start, menampilkan lagu contoh di kontrol media selama 30 detik tanpa suara, mencetak pengenal sesi medianya, lalu menghapus pintasannya. Selama 30 detik itu, nama di kontrol media harus "BFTX Musik Uji". Jalankan dari terminal biasa: program yang dijalankan dari dalam aplikasi yang membungkus folder data pengguna menulis pintasannya ke salinan pribadi, yang tidak terlihat oleh menu Start. Perintah `Get-StartApps BFTX` di PowerShell menunjukkan apakah menu Start sudah mengenal pintasannya:

```powershell
cargo run -p bftx-musik-app --example nama
```

Jendela masuk Google, tanpa akun. Program ini membuka jendela masuk di luar layar, tanpa tombol di bilah tugas dan tanpa mengambil fokus, menunggu halaman masuk Google termuat dan kolom emailnya tampil, mencetak satu baris hasil, lalu tertutup. Tidak ada yang disimpan. Folder yang diberikan menjadi folder profil WebView2 dan boleh dihapus setelahnya. Butuh internet:

```powershell
cargo build -p bftx-musik-app; .\target\debug\bftx-musik.exe --masuk-google D:\letak\profil-uji --uji
```

Ikon exe di `crates/app/assets/bftx-musik.ico` dibuat dari gambar ikon di `theme`. Kalau gambar ikonnya berubah, buat ulang berkas itu:

```powershell
cargo run -p bftx-musik-app --example ikon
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

```powershell
cargo musik lirik hindia evaluasi
```

```powershell
cargo musik serupa hindia evaluasi
```

```powershell
cargo musik hls hindia evaluasi
```

- `beranda` menampilkan rak-rak beranda dan lima kartu pertama tiap rak.
- `cari` menampilkan daftar lagu. Dengan `--jenis album`, `--jenis penyanyi`, atau `--jenis playlist`, yang dicari jenis itu, dan tiap baris membawa ID halamannya.
- `buka` membuka halaman album (ID berawalan `MPREb_`), playlist (`VL`), atau penyanyi (`UC`), lalu menampilkan judul, keterangan, lagu, dan raknya.
- `alamat` menampilkan format audio yang dipilih. Alamatnya sendiri tidak dicetak, kecuali dengan `--json`.
- `periksa` mengunduh dan mendekode seluruh lagu tanpa suara lewat jalur yang sama dengan jendela, lalu melaporkan jalurnya (berkas utuh atau HLS), panjang, dan kekerasannya. Bisa juga diberi letak berkas `.m4a`.
- `hls` memeriksa apakah berkas utuh lagu itu dipotong di sesi ini, lalu membuka versi HLS-nya, melompat maju ke tengah lagu dan mundur ke detik 10, dan mendekode seluruhnya tanpa suara. Tidak ada alamat yang dicetak.
- `putar` memutar lagu. Selama lagu berjalan, ketik `j` (jeda atau lanjut), `s 90` (lompat ke detik 90), `v 40` (volume), atau `q` (berhenti), lalu tekan Enter.
- `lirik` mencari lagu, lalu liriknya dengan urutan yang sama seperti di jendela, dan menampilkan sumber dan ringkasannya: tersinkron atau tidak, jumlah baris, dan rentang waktunya. Dengan `--ytm` hanya YouTube Music yang ditanya. Isi liriknya baru tampil dengan `--teks`. Perintah ini butuh kata kunci, bukan ID video.
- `serupa` menampilkan lagu-lagu dari radio YouTube Music untuk sebuah lagu, yaitu lagu yang dipakai putar otomatis.

`<lagu>` boleh berupa kata kunci atau ID video 11 karakter. Kata kunci memakai hasil pencarian pertama. Tambahkan `--ytdlp` untuk memaksa jalur cadangan. `--json` mengganti keluaran `beranda`, `cari`, `buka`, `alamat`, `periksa`, dan `serupa` dengan JSON.

## Cara kerja mesin

Angka waktu di butir 1 dan 5 diukur pada 21 Desember 2026 dengan alat baris perintah di repo ini. Tiap angka berasal dari program yang baru dijalankan, jadi sudah termasuk membuka koneksi.

1. Pencarian. Permintaan ke `music.youtube.com/youtubei/v1/search` sebagai klien web YouTube Music, satu permintaan per jenis. Lagu, album, dan penyanyi masing-masing satu. Playlist dua, yaitu playlist resmi dan playlist buatan pengguna, yang hasilnya digabung berselang-seling. Jendela mengirim kelimanya bersamaan. 20 lagu dalam 0,5 sampai 0,7 detik.
2. Beranda. Tiga permintaan `browse` bersamaan: beranda, jelajah, dan tangga lagu. Raknya diambil bergiliran dari ketiganya, rak berjudul sama dibuang, dan hasilnya paling banyak 10 rak berisi 20 kartu. Kalau umpan beranda memberi kurang dari lima rak, lanjutannya diminta, paling banyak dua kali. Permintaan lanjutan membawa pengenal pengunjung anonim dari jawaban pertama. Pengenal itu dipakai untuk lanjutan itu saja dan tidak disimpan.
3. Halaman. Album, playlist, dan penyanyi dibuka dengan satu permintaan `browse` yang membawa ID halamannya. Baris lagu di album mendapat sampul, nama album, dan penyanyi dari kepala halaman kalau barisnya sendiri tidak membawanya. Baris yang dibuat abu-abu oleh YouTube, yaitu lagu yang tidak bisa diputar, dilewati.
4. Gambar. Sampul dan foto hanya diambil lewat HTTPS dari server gambar YouTube (`googleusercontent.com`, `ggpht.com`, `ytimg.com`), paling besar 4 MiB per gambar. Server gambar Google menerima ukuran di ujung alamat. Di jendela, sampul diminta sekitar dua kali ukuran tampilnya dalam piksel layar, dalam kelipatan 64 piksel dari 128 sampai 1024, lalu dikecilkan di aplikasi dengan saringan Lanczos tepat ke ukuran tampilnya, dan diletakkan pas di piksel layar. Dengan begitu tiap titik gambar jatuh di satu piksel, dan sampul kecil tetap tajam di layar berskala 125 atau 150 persen. Kalau kartu grafis yang mengecilkan, saringannya sederhana dan sampul kecil jadi lembek. Berkas yang sudah diunduh disimpan paling banyak 24 MiB, jadi sampul yang berubah ukuran, misalnya saat jendela diubah ukurannya, dibuat ulang tanpa diunduh lagi, dan selama itu ukuran lamanya tetap digambar. Di jendela, empat gambar diunduh sekaligus dan yang paling baru diminta didahulukan, supaya gambar yang sedang terlihat tidak menunggu gambar yang sudah lewat. Gambar dibentuk sesuai pemakaiannya: dipotong persegi dari tengah untuk sampul, utuh untuk kartu video dan foto lebar penyanyi, atau dikecilkan ke 48 piksel lalu dikaburkan untuk latar spanduk, kepala halaman, dan halaman Sedang diputar. Gambar kabur itu direntangkan saat digambar, jadi latarnya murah. Tiap gambar juga dicatat warna utamanya, yaitu warna yang paling pekat, dibuat cukup terang untuk cahaya di bawah sampul dan bilah pemutar. Semua gambar disimpan di memori paling banyak 48 MiB. Kalau lebih, yang paling lama tidak digambar dibuang dulu.
5. Alamat audio. Permintaan ke `www.youtube.com/youtubei/v1/player` sebagai klien visionOS. Jawaban pertama menolak dengan `LOGIN_REQUIRED`, tetapi membawa `visitorData`. Permintaan diulang sekali dengan nilai itu, lalu YouTube memberi alamat audio yang bisa langsung dipakai. Dua permintaan itu selesai dalam 0,3 sampai 0,5 detik. Alamat berlaku kira-kira 6 jam. Suara siap diputar 0,2 sampai 0,7 detik setelah alamat didapat, dan satu lagu 3 menit selesai terunduh dan terdekode dalam 1,2 sampai 1,4 detik.
6. Format. Yang dipilih itag 140: AAC-LC sekitar 128 kbps di dalam MP4. HE-AAC (itag 139) dan Opus (249 sampai 251) belum bisa didekode oleh pustaka yang dipakai.
7. Unduh. Setiap permintaan ke server audio wajib membawa header `Range`. Tanpa header itu server memperlambat unduhan sampai sekitar 16 KB per 30 detik. Potongan pertama 128 KiB supaya suara cepat keluar, potongan berikutnya 512 KiB, dan unduhan tidak berjalan lebih dari 8 MiB di depan posisi putar.
8. Dekode. Memakai symphonia 0.6 secara langsung. Dekoder bawaan rodio 0.23 tidak dipakai karena masih membawa symphonia 0.5, yang membaca seluruh berkas MP4 dulu sebelum mulai memutar.
9. Suara. rodio, hanya untuk keluaran ke perangkat suara.
10. Cadangan. Kalau jalur langsung gagal dan `yt-dlp` tersedia, alamat diminta lewat yt-dlp. Sekitar 3 detik per lagu. Mesin mencari `yt-dlp.exe` di variabel lingkungan `BFTX_MUSIK_YTDLP`, lalu di sebelah program, lalu di folder `tools/`, lalu di PATH.
11. Pengendali pemutar. Satu utas memegang perangkat suara dan antrean. Jendela hanya mengirim perintah dan membaca keadaan terakhir, jadi jendela tidak pernah menunggu jaringan atau suara. Alamat audio diminta di utas lain, dan jawaban yang sudah disusul permintaan baru dibuang. Tiap lagu mendapat pemutar rodio sendiri, karena rodio hanya membaca jumlah kanal dan laju sampel di awal sumber. Lompatan dijalankan lewat utas bantu, supaya tombol lain tetap bekerja selama unduhan mengejar posisi tujuan. Nilai di batang volume dikuadratkan sebelum dipakai, supaya separuh bawah batang tidak terasa terlalu keras.
12. Jendela. Digambar dengan egui lewat eframe dan wgpu. Font Plus Jakarta Sans dan Geist Mono ditanam di program, dan aksara lain serta emoji memakai font sistem. Bilah judul Windows dimatikan. winit tetap memberi jendela itu gaya jendela biasa (`WS_CAPTION`, `WS_SIZEBOX`) dan hanya menyembunyikan bingkainya, jadi bayangan, Aero Snap, Win+Panah, dan Alt+F4 semestinya tetap dikerjakan Windows. Geser dan ubah ukuran jendela diserahkan ke Windows lewat perintah eframe saat bilah atas atau tepi jendela ditekan. Pudar gambar ke latar dan cahaya digambar dengan tekstur kecil yang direntangkan, jadi tiap efek hanya satu bidang. Batang yang naik turun untuk lagu yang sedang diputar meminta gambar baru sekitar 15 kali sedetik, hanya selama lagu berjalan dan tandanya terlihat. Di Windows penggambarnya hanya DX12, kartu grafis hemat daya didahulukan kalau komputernya punya dua, dan memori kartu grafis dipesan dalam blok kecil. Dengan bawaan eframe (semua penggambar dinyalakan, kartu grafis tercepat, blok besar) jendela rilis yang baru dibuka memakai sampai 334 MB memori. Dengan pengaturan ini 197 sampai 205 MB dengan tampilan baru, 206 sampai 222 MB setelah Koleksi, lirik, dan kontrol media ditambahkan (keduanya diukur tiga kali), dan 186 sampai 187 MB untuk versi 0.1.0 (diukur dua kali). Semuanya diukur pada 21 Desember 2026 di laptop dengan Intel UHD dan NVIDIA RTX 2050.

    Waktu berikut diukur dengan uji alur nyata pada 21 Desember 2026, tiga kali jalan. Beranda (10 rak, sekitar 140 kartu) dimuat dalam 0,7 sampai 0,8 detik, dan sampul yang terlihat selesai 0,9 sampai 1,0 detik setelah aplikasi dibuka. Hasil cari keempat jenis datang dalam 0,4 sampai 0,5 detik. Suara siap 0,8 sampai 1,1 detik setelah baris diklik, sudah termasuk meminta alamat audio. Lagu berikutnya siap dalam 0,5 sampai 0,8 detik, halaman album dalam 0,2 sampai 0,6 detik, dan halaman penyanyi dalam 0,3 detik. Lompat ke tengah lagu berjalan lagi dalam 0,8 detik pada satu kali jalan. Pada dua kali jalan lainnya sesinya kena penolakan 403 yang dijelaskan di bagian Batasan. Setelah satu alur itu, sampul yang tersimpan di memori 4 sampai 11 MB.
13. Lirik. Permintaan `GET lrclib.net/api/get` dengan judul, penyanyi pertama, album, dan panjang lagu dalam detik, dengan User-Agent `BFTX Musik v<versi>`. LRCLIB menerima selisih panjang 2 detik. Kalau jawabannya tidak bertimer, `api/search` dengan judul dan penyanyi, lalu dipilih yang panjangnya berselisih paling banyak 3 detik: yang bertimer didahulukan, lalu yang panjangnya paling dekat. Kalau LRCLIB tidak punya lirik bertimer, lirik YouTube Music diminta: permintaan `next` untuk lagu itu membawa ID halaman lirik (berawalan `MPLYt_`) kalau liriknya ada, lalu permintaan `browse` dengan ID itu memberi teks lirik tanpa waktu dan keterangan sumbernya (Musixmatch atau LyricFind). Diukur 21 Desember 2026: 0,26 sampai 0,43 detik untuk lirik YouTube Music. Jawaban paling besar 512 KiB. Format LRC dibaca sendiri: satu baris boleh punya beberapa waktu, `[offset:]` dipakai, tanda waktu per kata dibuang, dan barisnya diurutkan. Lirik 40 lagu terakhir diingat selama aplikasi terbuka. Diukur 21 Desember 2026: 0,35 sampai 0,48 detik per lagu, sudah termasuk membuka koneksi.
14. Simpanan. Volume dan ukuran jendela disimpan 2 detik setelah berhenti berubah, dan saat aplikasi ditutup. Koleksi disimpan setiap kali berubah. Lagu masuk riwayat putar saat mulai berjalan. Lagu dan halaman disimpan lengkap dengan judul, penyanyi, dan alamat sampulnya, jadi Koleksi bisa digambar tanpa bertanya ke YouTube.
15. Kontrol media. Begitu jendelanya ada, jendela itu didaftarkan ke `SystemMediaTransportControls` Windows lewat `ISystemMediaTransportControlsInterop::GetForWindow`. Tombol yang ditekan datang dari utas Windows dan diteruskan lewat saluran ke bingkai berikutnya. Judul, penyanyi, album, dan alamat sampul 300 piksel dikirim saat lagu berganti, dan Windows mengambil sampulnya sendiri. Keadaan putar dikirim saat berubah, dan posisi hanya saat lagu berganti atau melompat. Diukur 21 Desember 2026 dengan pemeriksa `kontrol`, lima kali jalan: jendela terdaftar dalam 0,05 sampai 0,1 detik, dan tombol dari Windows mengubah pemutar dalam 0,05 sampai 0,8 detik.
16. Lagu serupa. Permintaan `next` ke YouTube Music sebagai klien web, dengan ID lagu dan daftar putar `RDAMVM` ditambah ID itu, yaitu radio lagu itu. Jawabannya sekitar 50 lagu, dimulai dari lagu itu sendiri. Diukur 21 Desember 2026: 0,5 detik dengan alat baris perintah, dan di uji alur nyata 49 lagu bertambah ke antrean dalam 1 detik.
17. Antrean. Antrean disimpan dalam urutan putar. Acak memakai Fisher-Yates dengan pengacak xorshift yang diberi benih dari jam, dan urutan aslinya disimpan selama acak menyala. Lagu tambahan dari putar otomatis masuk ke urutan putar dan urutan asli sekaligus.
18. Penyamaan kekerasan. Jawaban alamat audio membawa `loudnessDb`, selisih kenyaringan lagu terhadap acuan YouTube. Lagu dengan selisih positif dikalikan `10^(-dB/20)` setelah volume, jadi lagu yang 6 dB lebih nyaring diputar setengah kekuatannya. Lagu yang lebih pelan dari acuan tidak dikeraskan, sama seperti di YouTube.
19. Ikon baki. Ikon dipasang lewat `Shell_NotifyIconW` dengan jendela tersembunyi miliknya sendiri di utas jendela aplikasi, jadi tidak ada utas atau pustaka tambahan. Klik dan pilihan menu diteruskan lewat saluran. Kalau Explorer dimulai ulang, ikonnya dipasang lagi. Selama jendela tersembunyi, eframe tidak menggambar, tetapi tetap menjalankan `App::logic` setiap ada permintaan gambar ulang, misalnya dari pemutar atau ikon baki. Riwayat putar, kontrol media, dan ikon baki diurus di sana.
20. HLS untuk sesi yang terpotong. Jawaban `player` klien visionOS membawa `hlsManifestUrl` selain alamat berkas utuh. Pada lagu pertama sebuah sesi, mesin meminta satu byte berkas utuh di posisi 1.200.000. Kalau ditolak dengan 403, sesi itu terpotong, dan semua lagunya dibuka lewat HLS. Daftar utama HLS memuat beberapa daftar audio, dan yang dipakai itag 234, AAC-LC kembaran itag 140. Itag 233 (HE-AAC) tidak bisa didekode symphonia. Tiap segmen berbentuk "packed audio" Apple: tanda ID3 berisi waktu, lalu bingkai AAC berformat ADTS. Segmen diunduh berurutan, tanda ID3-nya dibuang, dan sisanya disambung menjadi satu aliran ADTS di memori, lalu dibaca pembaca ADTS symphonia. Lompat maju menunggu segmen sampai posisi tujuan terunduh, dan lompat mundur membaca ulang dari awal aliran. Kalau berkas utuh baru ditolak di tengah lagu, pemutar memuat ulang lagu itu sekali lewat HLS dan melanjutkannya dari posisi terakhir. Diukur 21 Desember 2026 di sesi yang terpotong: lagu 3:17 (28 segmen) dan 4:02 (35 segmen) terdekode penuh dalam kurang dari 1 detik, segmen pertama siap dalam 0,44 sampai 0,51 detik, lompat maju ke tengah lagu 0,58 detik, dan lompat mundur 4 milidetik.
21. Nama di Windows. Sebelum jendela dibuat, proses ini memakai pengenal aplikasi `BFTX.Musik` lewat `SetCurrentProcessExplicitAppUserModelID`, dan di utas lain memastikan pintasan `BFTX Musik.lnk` di folder Programs menu Start menunjuk exe yang sedang berjalan dan membawa pengenal yang sama (sifat `System.AppUserModel.ID`). Windows mencocokkan sesi kontrol media dengan pintasan itu untuk nama dan ikonnya. Tanpa pintasan, pengenal itu tidak dipasang, karena jendela yang disematkan ke bilah tugas butuh pintasan untuk dibuka lagi.
22. Ikon dan keterangan exe. `crates/app/build.rs` menulis berkas `.rc` berisi ikon dan keterangan versi, mengubahnya dengan `rc.exe` dari Windows SDK, lalu menautkan hasilnya hanya ke `bftx-musik.exe`.
23. Akun Google. Jendela masuk berjalan di proses anak, `bftx-musik.exe --masuk-google <folder>`, karena satu proses tidak bisa menjalankan dua putaran jendela winit. Jendelanya jendela winit dengan WebView2 lewat pustaka wry, dan folder profilnya folder sementara yang dihapus setelah jendela tertutup. Halaman yang dibuka sama dengan tombol Masuk di music.youtube.com. Begitu sebuah halaman music.youtube.com selesai dimuat dan kuki `SAPISID` ada, kuki yang berlaku untuk `https://music.youtube.com` dibaca lewat pengelola kuki WebView2, termasuk yang HttpOnly, lalu dikirim ke proses induk sebagai satu baris lewat pipa. Kuki google.com tidak diambil. Proses induk memeriksa sesi itu dengan `account/account_menu`, yang sekaligus memberi nama dan foto akun, lalu menyimpannya. Permintaan ke `music.youtube.com/youtubei/v1` sebagai klien web sesudahnya membawa header `Cookie` dan `Authorization: SAPISIDHASH <waktu>_<SHA-1 dari waktu, SAPISID, dan https://music.youtube.com>`, seperti situs YouTube Music, ditambah SAPISID1PHASH dan SAPISID3PHASH kalau kukinya ada. Pustaka dibaca dari empat halaman `browse` yang diminta bersamaan: `FEmusic_liked_playlists`, `FEmusic_liked_albums`, `FEmusic_library_corpus_artists`, dan `FEmusic_history`. Tiga yang pertama diikuti lanjutannya sampai 8 halaman. Isinya dicari di seluruh jawaban, karena bentuk halaman pustaka sering berganti. Permintaan alamat audio (klien visionOS), gambar, dan LRCLIB tidak pernah membawa kuki. Kalau YouTube menjawab 401, sesinya dilepas, permintaan itu diulang tanpa akun, sesi yang tersimpan dihapus, dan aplikasi meminta pengguna masuk lagi. Diperiksa 21 Desember 2026 dengan jendela di luar layar: halaman masuk Google termuat dan kolom emailnya tampil dalam 2 sampai 4 detik.

## Batasan yang sudah diketahui

- Pada sebagian sesi, server audio hanya melayani bagian awal tiap lagu dan menjawab 403 untuk sisanya. Permintaan sampai byte ke-704 KiB dilayani, permintaan yang melewati 1.152 KiB ditolak. Batas pastinya belum diukur, kemungkinan 1 MiB atau sekitar satu menit audio. Diukur 21 Desember 2026: 6 dari 16 sesi baru kena, lagu pendek maupun panjang. Sesi yang kena membawa angka `52227522` di parameter `fexp` alamat audionya, dan token `spc` sepanjang 66 huruf, bukan 60. Tanda itu menempel pada `visitorData`: sesi yang sama selalu kena atau selalu bebas. Mesin ini mengunduh 128 KiB lalu potongan 512 KiB, jadi tanpa jalan lain lagu berhenti di 640 KiB (sekitar 40 detik) dengan galat `server menjawab 403 untuk berkas audio`. Alamat dari yt-dlp kena aturan yang sama.

  Segmen HLS lagu yang sama tidak dipotong, jadi di sesi yang terpotong mesin memutar versi HLS (lihat Cara kerja mesin). Keterangan "Lagu berhenti sebelum selesai." hanya muncul kalau versi HLS juga gagal, misalnya karena jawaban YouTube tidak membawanya. YouTube bisa sewaktu-waktu memotong HLS juga.

  Ini uji coba YouTube untuk mewajibkan token bukti keaslian klien (PO token) pada klien visionOS. Polanya sama dengan yang dicatat yt-dlp di kode sumbernya untuk klien `android_vr`: sejak Juli 2026 sebagian permintaan diminta token, dan sejak 17 Agustus 2026 semuanya ditolak. Repo ini tidak membuat token itu dan tidak mengakali pemeriksaannya. Versi HLS adalah format yang dikirim YouTube sendiri dalam jawaban yang sama.
- Seluruh lagu ditampung di memori. Lagu 3 menit sekitar 3 MB, jadi aman. Berkas di atas 1 GiB ditolak. Rekaman berjam-jam (ratusan MB) nanti perlu ditulis ke berkas.
- Lompat jauh ke depan pada rekaman panjang masih lambat, karena symphonia menelusuri bagian berkas satu per satu dan semua yang dilewati ikut terunduh. Diukur pada rekaman 23 menit (21,8 MB): lompat dari awal ke menit 21:40 butuh 7 detik. Selama itu tidak ada suara. Di alat baris perintah, perintah lain ikut menunggu. Di jendela, tombol lain tetap bekerja. Jalan keluarnya pembaca MP4 sendiri yang memakai tabel `sidx`.
- Dekode dan pembacaan jaringan berjalan di utas suara milik rodio. Kalau jaringan macet, utas itu ikut menunggu (paling lama 40 detik) dan suara diam. Jendela tetap bisa dipakai selama itu. Jalan keluarnya memindahkan dekode ke utas sendiri dengan penyangga sampel.
- Lompatan yang gagal tidak dilaporkan di jendela. Posisi hanya kembali ke tempat lagu sebenarnya berada.
- Perangkat suara yang dicabut atau diganti saat aplikasi berjalan belum ditangani dan belum diuji.
- Urutan antrean belum bisa diubah dengan menyeret. Sebuah lagu hanya bisa dipindah ke sesudah lagu yang sedang diputar, lewat Putar berikutnya.
- Saran cari dikirim YouTube Music untuk teks yang sedang diketik, jadi teks itu terkirim ke YouTube seperti kata kunci pencarian. Permintaannya dikirim setelah pengetikan berhenti 180 milidetik.
- Putar otomatis bergantung pada radio YouTube Music. Kalau permintaannya gagal, antrean berhenti seperti biasa dan tidak dicoba lagi untuk lagu yang sama.
- Membuka exe untuk kedua kali selagi aplikasinya tersembunyi di baki membuka jendela kedua, bukan jendela yang tersembunyi.
- Playlist hanya dibaca halaman pertamanya, paling banyak 100 lagu. Hasil cari juga hanya halaman pertama: 20 lagu, dan sampai kira-kira 20 album, penyanyi, dan playlist.
- Jumlah album di hasil cari bisa berbeda untuk kata kunci yang sama (5 sampai 6, atau 15 sampai 16), karena YouTube punya dua versi jawaban. Versi pendek isinya ada semua di versi panjang.
- Halaman penyanyi hanya memuat lima lagu teratas, dan durasinya tidak tampil karena YouTube tidak mengirimnya di halaman itu.
- Rak yang isinya tombol suasana, kuis selera, podcast, atau kanal pengguna dilewati.
- Gambar video tampil 16:9 di rak video. Di baris lagu, spanduk, dan bilah pemutar gambarnya dipotong persegi dari tengah, dan sampul playlist di ubin lebar dipotong melebar. Tulisan di tepi gambar bisa terpotong.
- Menu tata letak Windows 11 yang muncul saat kursor diam di atas tombol besarkan tidak muncul, karena tombol itu digambar aplikasi.
- Tepi untuk mengubah ukuran jendela selebar 5 titik di dalam jendela, bukan di luar seperti jendela biasa.
- Geser, ubah ukuran, besarkan, kecilkan, dan sudut bulat jendela baru diuji lewat perintah yang dikirim ke jendela. Belum dicoba dengan tangan di layar.
- Spanduk berisi kartu pertama dari lima rak pertama yang bukan rak video. Hasil teratas di pencarian dipilih dari kecocokan nama saja.
- Sebagian playlist tampil tanpa gambar, karena alamat gambar yang dikirim YouTube untuknya sudah mati (404).
- Judul rak dan nama playlist ditampilkan apa adanya dari YouTube, termasuk emoji. Emoji digambar dengan font sistem. Di Windows, bendera tampil sebagai dua huruf kode negaranya.
- Nama penyanyi dan album di baris lagu belum bisa diklik. Halamannya bisa dibuka dari menu lagu. Tanda lagu eksplisit sudah terbaca tetapi belum ditampilkan.
- Permintaan beranda, halaman, dan cari album, penyanyi, playlist tidak punya uji tanpa jaringan. Yang diuji tanpa jaringan adalah pembaca jawabannya. Uji alur nyata menjalankan semuanya.
- Sampel hasil dekode bisa melewati 1,0 pada lagu yang keras (puncak 1,3 pada satu lagu uji). Belum ada pembatas.
- TLS memakai penyedia kripto ring, yang oleh rustls ditandai usang sejak 0.23.48 karena tidak punya pertukaran kunci pasca-kuantum. Penggantinya, aws-lc-rs, butuh NASM untuk dibangun di Windows.
- Alamat audio kedaluwarsa setelah kira-kira 6 jam. Lagu yang dijeda lebih lama dari itu perlu alamat baru, dan itu belum dibuat.
- Lirik bertimer hanya dari LRCLIB. Kecocokannya ditentukan dari judul, penyanyi pertama, album, dan panjang lagu, jadi lagu yang judulnya di YouTube Music berbeda dari di LRCLIB bisa tidak ketemu, dan versi lagu yang berbeda bisa membuat barisnya tidak pas. Tanda instrumental diambil apa adanya dari LRCLIB. Waktu per kata tidak dipakai, hanya waktu per baris.
- LRCLIB meminta tiap aplikasi menyebut nama, versi, dan alamat situsnya di User-Agent. Yang dikirim nama dan versinya saja, `BFTX Musik v<versi>`.
- Lirik YouTube Music tidak punya waktu. Lirik bertimer YouTube Music hanya diberikan ke aplikasi ponselnya, jadi tidak dipakai.
- Dalam mode portabel pintasan menu Start tidak dibuat, kecuali dinyalakan di Pengaturan, jadi kontrol media Windows menulis "Unknown app".
- Lirik yang gagal dimuat tidak dicoba lagi sendiri. Tombol Coba lagi di halamannya memintanya ulang.
- Koleksi di komputer ini (lagu disukai, halaman tersimpan, riwayat) terpisah dari pustaka YouTube Music akun. Pustaka akun hanya dibaca. Memindahkan koleksi komputer ini ke komputer lain baru bisa dengan menyalin `koleksi.json`.
- Masuk dengan akun Google memakai cara tidak resmi yang sama dengan Aeri. YouTube tidak mengizinkan aplikasi pihak ketiga memakai sesi akun, jadi akun yang dipakai bisa saja dibatasi Google. Masuk sampai selesai dengan akun sungguhan belum diuji. Yang sudah diuji: halaman masuk Google termuat di jendela itu dan kolom emailnya tampil, pembaca jawaban pustaka dengan contoh buatan, dan penyimpanan terenkripsi.
- Google bisa sewaktu-waktu menolak jendela masuk tertanam seperti ini, dengan pesan bahwa browser atau aplikasi ini mungkin tidak aman. Repo ini tidak mengakali pemeriksaan itu.
- Keluar hanya menghapus sesi dari komputer ini. Sesinya di Google tetap berlaku sampai berakhir sendiri atau dihapus dari halaman Keamanan akun Google, di bagian perangkat.
- Akun merek (brand account) dan akun selain akun pertama di sesi itu belum didukung: permintaan selalu memakai `X-Goog-AuthUser: 0` tanpa `X-Goog-PageId`.
- Kuki sesi tidak diperbarui seperti di peramban. Kalau Google tidak lagi menerimanya, aplikasi meminta masuk lagi.
- Dalam mode portabel, folder data yang dibawa ke komputer atau akun Windows lain membuat aplikasi meminta masuk lagi, karena `akun.bin` hanya terbuka di tempat ia dibuat.
- Jendela masuk butuh WebView2 Runtime. Windows 11 sudah membawanya, Windows 10 lama mungkin belum.
- Riwayat YouTube Music dibaca halaman pertamanya saja, paling banyak 200 lagu. Playlist dan penyanyi dibaca sampai 8 halaman, sekitar 200 butir.
- Versi Android tidak ada di Play Store. Aplikasi yang memutar YouTube di luar pemutar resminya melanggar kebijakan Play, jadi APK-nya dibagikan lewat halaman rilis GitHub.
- Google mengumumkan pada 2025 bahwa mulai September 2026 HP Android bersertifikat di Indonesia hanya memasang aplikasi dari pengembang yang identitasnya sudah diverifikasi Google, termasuk APK yang dipasang di luar Play Store. Kalau aturan itu sudah berlaku di HP Anda, APK ini bisa ditolak saat dipasang.
- Di Android, tombol putar di headset tidak melanjutkan lagu terakhir kalau aplikasinya sudah dihentikan sistem.
- Kontrol media dan ikon baki hanya ada di Windows. Tombol media di papan ketik, kontrol di layar kunci, dan klik pada ikon baki belum dicoba dengan tangan. Yang sudah diuji adalah tombol yang dikirim lewat Windows dan pesan ke jendela ikon baki oleh pemeriksa `kontrol`. Bagaimana nama aplikasi tampil di menu suara Windows belum dilihat langsung.
- Belum ada penyimpanan lagu untuk didengar tanpa internet dan pemutar mini.

## Aturan saat menguji

- Uji yang dijalankan otomatis tidak boleh mengeluarkan suara. Di emulator atau HP uji, bisukan BFTX Musik dulu dengan `adb shell cmd appops set site.bftx.musik PLAY_AUDIO ignore` (kembalikan dengan `default`). Pemutarnya tetap berjalan, hanya suaranya yang dibisukan sistem. Di alat baris perintah pakai `periksa` atau `putar --volume 0`. Di uji yang memakai pengendali pemutar, nolkan volume sebelum lagu pertama.
- Berkas audio hasil uji tidak boleh masuk repo. `.gitignore` sudah menolak `*.m4a`, `*.webm`, `*.opus`, dan `*.wav`.
- Alamat audio memuat IP publik pemintanya. Jangan ditempel ke catatan, isu, atau commit. `alamat --json` mencetak alamat itu.
- Contoh jawaban YouTube yang disimpan untuk uji dipangkas dan dibersihkan dulu: tanpa `trackingParams`, `clickTrackingParams`, `visitorData`, `responseContext`, dan token lanjutan. Alamat gambar boleh tetap.

## Asal kode

Semua kode di repo ini ditulis sendiri. Angka pengenal klien visionOS dibaca dari kode sumber yt-dlp, yang dilepas ke domain publik (Unlicense). Tidak ada kode dari Aeri (ytm-rs) atau rustypipe, yang keduanya berlisensi GPL-3.0.

Font Plus Jakarta Sans dan Geist Mono berlisensi SIL Open Font License 1.1. Teks lisensinya ada di `crates/app/assets/font`, dan di APK ikut di `assets/lisensi`. Ikon di versi Android digambar dari jalur Material Icons (Apache License 2.0). Pustaka Android yang dipakai, yaitu Jetpack Compose, Media3, Coil, dan OkHttp, berlisensi Apache License 2.0.

BFTX Musik berlisensi GNU General Public License versi 3 atau yang lebih baru (GPL-3.0-or-later). Teksnya ada di `LICENSE`. Artinya siapa pun boleh memakai, mempelajari, mengubah, dan menyebarkan program ini, termasuk versi ubahannya, asalkan kode sumbernya ikut dibuka dengan lisensi yang sama.
