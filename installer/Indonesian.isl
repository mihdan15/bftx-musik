; Teks Inno Setup 6.5 ke atas dalam bahasa Indonesia, dengan urutan yang sama
; seperti Default.isl bawaannya. Teks khusus BFTX Musik ada di bftx-musik.iss.

[LangOptions]
LanguageName=Bahasa Indonesia
LanguageID=$0421
LanguageCodePage=1252

[Messages]

; *** Judul jendela
SetupAppTitle=Pemasang
SetupWindowTitle=Pasang %1
UninstallAppTitle=Hapus Aplikasi
UninstallAppFullTitle=Hapus %1

; *** Judul kotak pesan
InformationTitle=Informasi
ConfirmTitle=Konfirmasi
ErrorTitle=Kesalahan

; *** Sebelum pemasangnya terbuka
SetupLdrStartupMessage=%1 akan dipasang di komputer ini. Lanjutkan?
LdrCannotCreateTemp=Berkas sementara tidak bisa dibuat. Pemasangan dibatalkan
LdrCannotExecTemp=Berkas di folder sementara tidak bisa dijalankan. Pemasangan dibatalkan
HelpTextNote=

; *** Kesalahan saat mulai
LastErrorMessage=%1.%n%nKesalahan %2: %3
SetupFileMissing=Berkas %1 tidak ada di folder pemasang. Perbaiki masalahnya atau ambil lagi pemasangnya.
SetupFileCorrupt=Berkas pemasang rusak. Ambil lagi pemasangnya.
SetupFileCorruptOrWrongVer=Berkas pemasang rusak, atau tidak cocok dengan versi pemasang ini. Perbaiki masalahnya atau ambil lagi pemasangnya.
InvalidParameter=Ada parameter yang tidak dikenal di baris perintah:%n%n%1
SetupAlreadyRunning=Pemasang sudah terbuka.
WindowsVersionNotSupported=Program ini tidak mendukung versi Windows di komputer ini.
WindowsServicePackRequired=Program ini butuh %1 Service Pack %2 atau yang lebih baru.
NotOnThisPlatform=Program ini tidak bisa dijalankan di %1.
OnlyOnThisPlatform=Program ini harus dijalankan di %1.
OnlyOnTheseArchitectures=Program ini hanya bisa dipasang di Windows untuk jenis prosesor ini:%n%n%1
WinVersionTooLowError=Program ini butuh %1 versi %2 atau yang lebih baru.
WinVersionTooHighError=Program ini tidak bisa dipasang di %1 versi %2 atau yang lebih baru.
AdminPrivilegesRequired=Anda harus masuk sebagai administrator untuk memasang program ini.
PowerUserPrivilegesRequired=Anda harus masuk sebagai administrator atau anggota grup Power Users untuk memasang program ini.
SetupAppRunningError=%1 sedang berjalan.%n%nTutup semua jendelanya sekarang, lalu klik OK untuk melanjutkan, atau Batal untuk keluar.
UninstallAppRunningError=%1 sedang berjalan.%n%nTutup semua jendelanya sekarang, lalu klik OK untuk melanjutkan, atau Batal untuk keluar.

; *** Pertanyaan saat mulai
PrivilegesRequiredOverrideTitle=Pilih Cara Memasang
PrivilegesRequiredOverrideInstruction=Pilih cara memasang
PrivilegesRequiredOverrideText1=%1 bisa dipasang untuk semua pengguna (butuh izin administrator), atau hanya untuk Anda.
PrivilegesRequiredOverrideText2=%1 bisa dipasang hanya untuk Anda, atau untuk semua pengguna (butuh izin administrator).
PrivilegesRequiredOverrideAllUsers=Pasang untuk &semua pengguna
PrivilegesRequiredOverrideAllUsersRecommended=Pasang untuk &semua pengguna (disarankan)
PrivilegesRequiredOverrideCurrentUser=Pasang hanya untuk s&aya
PrivilegesRequiredOverrideCurrentUserRecommended=Pasang hanya untuk s&aya (disarankan)

; *** Kesalahan umum
ErrorCreatingDir=Folder "%1" tidak bisa dibuat
ErrorTooManyFilesInDir=Berkas tidak bisa dibuat di folder "%1" karena isinya sudah terlalu banyak

; *** Teks umum pemasang
ExitSetupTitle=Batalkan Pemasangan
ExitSetupMessage=Pemasangan belum selesai. Kalau keluar sekarang, programnya tidak terpasang.%n%nPemasangnya bisa dijalankan lagi lain kali.%n%nKeluar dari pemasang?
AboutSetupMenuItem=&Tentang Pemasang...
AboutSetupTitle=Tentang Pemasang
AboutSetupMessage=%1 %2%n%3%n%nSitus %1:%n%4
AboutSetupNote=
TranslatorNote=

; *** Tombol
ButtonBack=< &Kembali
ButtonNext=&Lanjut >
ButtonInstall=&Pasang
ButtonOK=OK
ButtonCancel=Batal
ButtonYes=&Ya
ButtonYesToAll=Ya untuk &Semua
ButtonNo=&Tidak
ButtonNoToAll=T&idak untuk Semua
ButtonFinish=&Selesai
ButtonBrowse=&Telusuri...
ButtonWizardBrowse=&Telusuri...
ButtonNewFolder=&Buat Folder Baru

; *** Pilihan bahasa
SelectLanguageTitle=Pilih Bahasa Pemasang
SelectLanguageLabel=Pilih bahasa untuk pemasangan ini.

; *** Teks umum halaman pemasang
ClickNext=Klik Lanjut untuk melanjutkan, atau Batal untuk keluar.
BeveledLabel=
BrowseDialogTitle=Pilih Folder
BrowseDialogLabel=Pilih folder di daftar ini, lalu klik OK.
NewFolderName=Folder Baru

; *** Halaman pembuka
WelcomeLabel1=Pasang [name]
WelcomeLabel2=[name/ver] akan dipasang di komputer ini.%n%nSebaiknya tutup semua aplikasi lain sebelum melanjutkan.

; *** Halaman kata sandi
WizardPassword=Kata Sandi
PasswordLabel1=Pemasangan ini dilindungi kata sandi.
PasswordLabel3=Tulis kata sandinya, lalu klik Lanjut. Huruf besar dan kecil dibedakan.
PasswordEditLabel=&Kata sandi:
IncorrectPassword=Kata sandinya salah. Coba lagi.

; *** Halaman lisensi
WizardLicense=Perjanjian Lisensi
LicenseLabel=Baca informasi penting ini sebelum melanjutkan.
LicenseLabel3=Baca perjanjian lisensi ini. Anda harus menyetujui isinya sebelum melanjutkan pemasangan.
LicenseAccepted=Saya &setuju
LicenseNotAccepted=Saya &tidak setuju

; *** Halaman informasi
WizardInfoBefore=Informasi
InfoBeforeLabel=Baca informasi penting ini sebelum melanjutkan.
InfoBeforeClickLabel=Kalau sudah siap, klik Lanjut.
WizardInfoAfter=Informasi
InfoAfterLabel=Baca informasi penting ini sebelum melanjutkan.
InfoAfterClickLabel=Kalau sudah siap, klik Lanjut.

; *** Halaman data pengguna
WizardUserInfo=Data Pengguna
UserInfoDesc=Isi data Anda.
UserInfoName=&Nama pengguna:
UserInfoOrg=&Organisasi:
UserInfoSerial=Nomor &seri:
UserInfoNameRequired=Nama harus diisi.

; *** Halaman folder
WizardSelectDir=Pilih Folder
SelectDirDesc=Di mana [name] akan dipasang?
SelectDirLabel3=[name] akan dipasang di folder ini.
SelectDirBrowseLabel=Klik Lanjut untuk melanjutkan. Untuk memilih folder lain, klik Telusuri.
DiskSpaceGBLabel=Butuh ruang kosong setidaknya [gb] GB.
DiskSpaceMBLabel=Butuh ruang kosong setidaknya [mb] MB.
CannotInstallToNetworkDrive=Program tidak bisa dipasang di drive jaringan.
CannotInstallToUNCPath=Program tidak bisa dipasang di alamat UNC.
InvalidPath=Tulis alamat lengkap dengan huruf drive, misalnya:%n%nC:\Aplikasi%n%natau alamat UNC seperti:%n%n\\server\folder
InvalidDrive=Drive atau folder jaringan itu tidak ada atau tidak bisa dibuka. Pilih yang lain.
DiskSpaceWarningTitle=Ruang Kosong Tidak Cukup
DiskSpaceWarning=Pemasangan butuh ruang kosong setidaknya %1 KB, tetapi drive yang dipilih hanya punya %2 KB.%n%nTetap lanjutkan?
DirNameTooLong=Nama atau alamat foldernya terlalu panjang.
InvalidDirName=Nama foldernya tidak bisa dipakai.
BadDirName32=Nama folder tidak boleh berisi karakter ini:%n%n%1
DirExistsTitle=Folder Sudah Ada
DirExists=Folder ini sudah ada:%n%n%1%n%nTetap pasang di folder itu?
DirDoesntExistTitle=Folder Belum Ada
DirDoesntExist=Folder ini belum ada:%n%n%1%n%nBuat foldernya?

; *** Halaman komponen
WizardSelectComponents=Pilih Komponen
SelectComponentsDesc=Komponen mana yang dipasang?
SelectComponentsLabel2=Centang komponen yang ingin dipasang, dan hapus centang yang tidak. Klik Lanjut kalau sudah siap.
FullInstallation=Pemasangan lengkap
CompactInstallation=Pemasangan ringkas
CustomInstallation=Pemasangan pilihan sendiri
NoUninstallWarningTitle=Komponen Sudah Ada
NoUninstallWarning=Komponen ini sudah terpasang di komputer ini:%n%n%1%n%nMenghapus centangnya tidak akan menghapus komponennya.%n%nTetap lanjutkan?
ComponentSize1=%1 KB
ComponentSize2=%1 MB
ComponentsDiskSpaceGBLabel=Pilihan ini butuh ruang setidaknya [gb] GB.
ComponentsDiskSpaceMBLabel=Pilihan ini butuh ruang setidaknya [mb] MB.

; *** Halaman tugas tambahan
WizardSelectTasks=Pilih Tugas Tambahan
SelectTasksDesc=Tugas tambahan mana yang dikerjakan?
SelectTasksLabel2=Pilih tugas tambahan yang dikerjakan selama memasang [name], lalu klik Lanjut.

; *** Halaman folder menu Start
WizardSelectProgramGroup=Pilih Folder Menu Start
SelectStartMenuFolderDesc=Di mana pintasan programnya dibuat?
SelectStartMenuFolderLabel3=Pintasan programnya akan dibuat di folder menu Start ini.
SelectStartMenuFolderBrowseLabel=Klik Lanjut untuk melanjutkan. Untuk memilih folder lain, klik Telusuri.
MustEnterGroupName=Nama folder harus diisi.
GroupNameTooLong=Nama atau alamat foldernya terlalu panjang.
InvalidGroupName=Nama foldernya tidak bisa dipakai.
BadGroupName=Nama folder tidak boleh berisi karakter ini:%n%n%1
NoProgramGroupCheck2=&Jangan buat folder di menu Start

; *** Halaman siap memasang
WizardReady=Siap Memasang
ReadyLabel1=[name] siap dipasang di komputer ini.
ReadyLabel2a=Klik Pasang untuk melanjutkan, atau Kembali untuk memeriksa atau mengubah pilihan.
ReadyLabel2b=Klik Pasang untuk melanjutkan.
ReadyMemoUserInfo=Data pengguna:
ReadyMemoDir=Folder:
ReadyMemoType=Jenis pemasangan:
ReadyMemoComponents=Komponen yang dipilih:
ReadyMemoGroup=Folder menu Start:
ReadyMemoTasks=Tugas tambahan:

; *** Mengunduh berkas
DownloadingLabel2=Mengunduh berkas...
ButtonStopDownload=&Hentikan unduhan
StopDownload=Hentikan unduhannya?
ErrorDownloadAborted=Unduhan dihentikan
ErrorDownloadFailed=Unduhan gagal: %1 %2
ErrorDownloadSizeFailed=Ukuran berkas tidak bisa dibaca: %1 %2
ErrorProgress=Kemajuannya tidak cocok: %1 dari %2
ErrorFileSize=Ukuran berkasnya tidak cocok: seharusnya %1, ternyata %2

; *** Membuka arsip
ExtractingLabel=Mengekstrak berkas...
ButtonStopExtraction=&Hentikan
StopExtraction=Hentikan ekstraksinya?
ErrorExtractionAborted=Ekstraksi dihentikan
ErrorExtractionFailed=Ekstraksi gagal: %1

; *** Kesalahan arsip
ArchiveIncorrectPassword=Kata sandinya salah
ArchiveIsCorrupted=Arsipnya rusak
ArchiveUnsupportedFormat=Jenis arsipnya tidak didukung

; *** Halaman persiapan
WizardPreparing=Bersiap Memasang
PreparingDesc=Pemasang sedang bersiap memasang [name] di komputer ini.
PreviousInstallNotCompleted=Pemasangan atau penghapusan program sebelumnya belum selesai. Nyalakan ulang komputer untuk menyelesaikannya.%n%nSesudah itu, jalankan pemasang ini lagi untuk memasang [name].
CannotContinue=Pemasangan tidak bisa dilanjutkan. Klik Batal untuk keluar.
ApplicationsFound=Aplikasi ini sedang memakai berkas yang harus diperbarui. Sebaiknya biarkan pemasang menutupnya secara otomatis.
ApplicationsFound2=Aplikasi ini sedang memakai berkas yang harus diperbarui. Sebaiknya biarkan pemasang menutupnya secara otomatis. Sesudah selesai, pemasang akan mencoba membukanya lagi.
CloseApplications=&Tutup aplikasinya secara otomatis
DontCloseApplications=&Jangan tutup aplikasinya
ErrorCloseApplications=Tidak semua aplikasi bisa ditutup secara otomatis. Sebaiknya tutup semua aplikasi yang memakai berkas yang harus diperbarui sebelum melanjutkan.
PrepareToInstallNeedsRestart=Komputer harus dinyalakan ulang. Sesudah itu, jalankan pemasang ini lagi untuk memasang [name].%n%nNyalakan ulang sekarang?

; *** Halaman pemasangan
WizardInstalling=Memasang
InstallingLabel=Tunggu sampai [name] selesai dipasang di komputer ini.

; *** Halaman selesai
FinishedHeadingLabel=[name] sudah terpasang
FinishedLabelNoIcons=[name] selesai dipasang di komputer ini.
FinishedLabel=[name] selesai dipasang di komputer ini. Aplikasinya bisa dibuka lewat pintasan yang dibuat.
ClickFinish=Klik Selesai untuk keluar.
FinishedRestartLabel=Untuk menyelesaikan pemasangan [name], komputer harus dinyalakan ulang. Nyalakan ulang sekarang?
FinishedRestartMessage=Untuk menyelesaikan pemasangan [name], komputer harus dinyalakan ulang.%n%nNyalakan ulang sekarang?
ShowReadmeCheck=Ya, saya ingin membaca berkas README
YesRadio=&Ya, nyalakan ulang sekarang
NoRadio=&Tidak, saya nyalakan ulang nanti
RunEntryExec=Jalankan %1
RunEntryShellExec=Buka %1

; *** Disk berikutnya
ChangeDiskTitle=Pemasang Butuh Disk Berikutnya
SelectDiskLabel2=Masukkan Disk %1, lalu klik OK.%n%nKalau berkasnya ada di folder selain yang tertulis di bawah, tulis alamatnya atau klik Telusuri.
PathLabel=&Alamat:
FileNotInDir2=Berkas "%1" tidak ada di "%2". Masukkan disk yang benar atau pilih folder lain.
SelectDirectoryLabel=Pilih letak disk berikutnya.

; *** Pertanyaan saat memasang
SetupAborted=Pemasangan tidak selesai.%n%nPerbaiki masalahnya, lalu jalankan pemasang lagi.
AbortRetryIgnoreSelectAction=Pilih tindakan
AbortRetryIgnoreRetry=&Coba lagi
AbortRetryIgnoreIgnore=&Abaikan kesalahannya dan lanjutkan
AbortRetryIgnoreCancel=Batalkan pemasangan
RetryCancelSelectAction=Pilih tindakan
RetryCancelRetry=&Coba lagi
RetryCancelCancel=Batal

; *** Keadaan pemasangan
StatusClosingApplications=Menutup aplikasi...
StatusCreateDirs=Membuat folder...
StatusExtractFiles=Mengekstrak berkas...
StatusDownloadFiles=Mengunduh berkas...
StatusCreateIcons=Membuat pintasan...
StatusCreateIniEntries=Menulis isi berkas INI...
StatusCreateRegistryEntries=Menulis ke registry...
StatusRegisterFiles=Mendaftarkan berkas...
StatusSavingUninstall=Menyimpan catatan untuk penghapusan...
StatusRunProgram=Menyelesaikan pemasangan...
StatusRestartingApplications=Membuka lagi aplikasi...
StatusRollback=Mengembalikan perubahan...

; *** Kesalahan dari Windows
ErrorInternal2=Kesalahan di pemasang: %1
ErrorFunctionFailedNoCode=%1 gagal
ErrorFunctionFailed=%1 gagal; kode %2
ErrorFunctionFailedWithMessage=%1 gagal; kode %2.%n%3
ErrorExecutingProgram=Berkas ini tidak bisa dijalankan:%n%1

; *** Kesalahan registry
ErrorRegOpenKey=Kunci registry ini tidak bisa dibuka:%n%1\%2
ErrorRegCreateKey=Kunci registry ini tidak bisa dibuat:%n%1\%2
ErrorRegWriteKey=Kunci registry ini tidak bisa ditulis:%n%1\%2

; *** Kesalahan berkas INI
ErrorIniEntry=Isi berkas INI "%1" tidak bisa ditulis.

; *** Kesalahan menyalin berkas
FileAbortRetryIgnoreSkipNotRecommended=&Lewati berkas ini (tidak disarankan)
FileAbortRetryIgnoreIgnoreNotRecommended=&Abaikan kesalahannya dan lanjutkan (tidak disarankan)
SourceIsCorrupted=Berkas sumbernya rusak
SourceDoesntExist=Berkas sumber "%1" tidak ada
SourceVerificationFailed=Berkas sumber tidak lolos pemeriksaan: %1
VerificationSignatureDoesntExist=Berkas tanda tangan "%1" tidak ada
VerificationSignatureInvalid=Berkas tanda tangan "%1" tidak sah
VerificationKeyNotFound=Berkas tanda tangan "%1" memakai kunci yang tidak dikenal
VerificationFileNameIncorrect=Nama berkasnya tidak cocok
VerificationFileTagIncorrect=Tag berkasnya tidak cocok
VerificationFileSizeIncorrect=Ukuran berkasnya tidak cocok
VerificationFileHashIncorrect=Hash berkasnya tidak cocok
ExistingFileReadOnly2=Berkas yang sudah ada tidak bisa diganti karena ditandai hanya baca.
ExistingFileReadOnlyRetry=&Hapus tanda hanya baca dan coba lagi
ExistingFileReadOnlyKeepExisting=&Biarkan berkas yang sudah ada
ErrorReadingExistingDest=Ada kesalahan saat membaca berkas yang sudah ada:
FileExistsSelectAction=Pilih tindakan
FileExists2=Berkasnya sudah ada.
FileExistsOverwriteExisting=&Timpa berkas yang sudah ada
FileExistsKeepExisting=&Biarkan berkas yang sudah ada
FileExistsOverwriteOrKeepAll=&Lakukan juga untuk bentrokan berikutnya
ExistingFileNewerSelectAction=Pilih tindakan
ExistingFileNewer2=Berkas yang sudah ada lebih baru daripada yang akan dipasang.
ExistingFileNewerOverwriteExisting=&Timpa berkas yang sudah ada
ExistingFileNewerKeepExisting=&Biarkan berkas yang sudah ada (disarankan)
ExistingFileNewerOverwriteOrKeepAll=&Lakukan juga untuk bentrokan berikutnya
ErrorChangingAttr=Ada kesalahan saat mengubah atribut berkas yang sudah ada:
ErrorCreatingTemp=Ada kesalahan saat membuat berkas di folder tujuan:
ErrorReadingSource=Ada kesalahan saat membaca berkas sumber:
ErrorCopying=Ada kesalahan saat menyalin berkas:
ErrorDownloading=Ada kesalahan saat mengunduh berkas:
ErrorExtracting=Ada kesalahan saat mengekstrak arsip:
ErrorReplacingExistingFile=Ada kesalahan saat mengganti berkas yang sudah ada:
ErrorRestartReplace=RestartReplace gagal:
ErrorRenamingTemp=Ada kesalahan saat mengganti nama berkas di folder tujuan:
ErrorRegisterServer=DLL/OCX ini tidak bisa didaftarkan: %1
ErrorRegSvr32Failed=RegSvr32 gagal dengan kode %1
ErrorRegisterTypeLib=Pustaka tipe ini tidak bisa didaftarkan: %1

; *** Tanda di daftar aplikasi Windows
UninstallDisplayNameMark=%1 (%2)
UninstallDisplayNameMarks=%1 (%2, %3)
UninstallDisplayNameMark32Bit=32-bit
UninstallDisplayNameMark64Bit=64-bit
UninstallDisplayNameMarkAllUsers=Semua pengguna
UninstallDisplayNameMarkCurrentUser=Pengguna ini

; *** Kesalahan sesudah memasang
ErrorOpeningReadme=Ada kesalahan saat membuka berkas README.
ErrorRestartingComputer=Komputer tidak bisa dinyalakan ulang dari sini. Nyalakan ulang sendiri.

; *** Penghapusan
UninstallNotFound=Berkas "%1" tidak ada. Program tidak bisa dihapus.
UninstallOpenError=Berkas "%1" tidak bisa dibuka. Program tidak bisa dihapus
UninstallUnsupportedVer=Bentuk catatan "%1" tidak dikenal versi penghapus ini. Program tidak bisa dihapus
UninstallUnknownEntry=Ada isi yang tidak dikenal (%1) di catatan penghapusan
ConfirmUninstall=Hapus %1 dan semua komponennya dari komputer ini?
UninstallOnlyOnWin64=Program ini hanya bisa dihapus di Windows 64-bit.
OnlyAdminCanUninstall=Program ini hanya bisa dihapus pengguna dengan izin administrator.
UninstallStatusLabel=Tunggu sampai %1 selesai dihapus dari komputer ini.
UninstalledAll=%1 sudah dihapus dari komputer ini.
UninstalledMost=%1 selesai dihapus.%n%nAda bagian yang tidak bisa dihapus. Bagian itu bisa dihapus sendiri.
UninstalledAndNeedsRestart=Untuk menyelesaikan penghapusan %1, komputer harus dinyalakan ulang.%n%nNyalakan ulang sekarang?
UninstallDataCorrupted=Berkas "%1" rusak. Program tidak bisa dihapus

; *** Keadaan penghapusan
ConfirmDeleteSharedFileTitle=Hapus Berkas Bersama?
ConfirmDeleteSharedFile2=Menurut Windows, berkas bersama ini tidak dipakai program lain lagi. Hapus berkasnya?%n%nKalau masih ada program yang memakainya, program itu bisa tidak berjalan dengan benar. Kalau ragu, pilih Tidak. Membiarkan berkasnya tidak berbahaya.
SharedFileNameLabel=Nama berkas:
SharedFileLocationLabel=Letak:
WizardUninstalling=Keadaan Penghapusan
StatusUninstalling=Menghapus %1...

; *** Alasan menahan Windows dimatikan
ShutdownBlockReasonInstallingApp=Sedang memasang %1.
ShutdownBlockReasonUninstallingApp=Sedang menghapus %1.

[CustomMessages]

NameAndVersion=%1 versi %2
AdditionalIcons=Pintasan tambahan:
CreateDesktopIcon=Buat pintasan di &desktop
CreateQuickLaunchIcon=Buat pintasan di &Quick Launch
ProgramOnTheWeb=%1 di web
UninstallProgram=Hapus %1
LaunchProgram=Buka %1
AssocFileExtension=&Hubungkan %1 dengan berkas berakhiran %2
AssocingFileExtension=Menghubungkan %1 dengan berkas berakhiran %2...
AutoStartProgramGroupDescription=Saat Windows menyala:
AutoStartProgram=Buka %1 secara otomatis
AddonHostProgramNotFound=%1 tidak ada di folder yang dipilih.%n%nTetap lanjutkan?
