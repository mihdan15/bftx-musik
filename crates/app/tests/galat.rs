//! Uji aplikasi yang dibuka dua kali, gagal dibuka, dan berhenti mendadak,
//! memakai proses sungguhan.
//!
//! Sebagian memakai `bftx-musik.exe` hasil build ini. Selebihnya memakai
//! program uji ini sendiri sebagai aplikasi yang gagal: ia dijalankan lagi
//! dengan `BFTX_MUSIK_UJI_GALAT` berisi macam kegagalannya, dan sekali lagi
//! oleh kode yang diuji untuk menampilkan pesannya. Program ini juga menjadi
//! jendela masuk Google tiruan. Karena itu ia punya `main` sendiri.
//!
//! Tidak ada jendela yang tampil. Datanya di folder sementara, dan pesannya
//! ditulis ke berkas lewat `BFTX_MUSIK_PESAN`.

#[cfg(not(windows))]
fn main() {}

#[cfg(windows)]
fn main() -> std::process::ExitCode {
    windows_check::main()
}

#[cfg(windows)]
mod windows_check {
    use std::fs::{self, File, OpenOptions};
    use std::hint::black_box;
    use std::io::Write as _;
    use std::os::windows::fs::OpenOptionsExt as _;
    use std::path::{Path, PathBuf};
    use std::process::{Command, ExitCode, Stdio};
    use std::thread;
    use std::time::{Duration, Instant};

    use bftx_musik_app::crash;
    use bftx_musik_app::login::{self, SignIn};
    use bftx_musik_app::store::Store;
    use bftx_musik_core::{guard, player};
    use windows::Win32::Foundation::{HANDLE, WAIT_OBJECT_0};
    use windows::Win32::Storage::FileSystem::FILE_SHARE_READ;
    use windows::Win32::System::Threading::{CreateEventW, SetEvent, WaitForSingleObject};
    use windows::core::HSTRING;

    /// Macam kegagalan yang dijalankan program ini.
    const SCENARIO: &str = "BFTX_MUSIK_UJI_GALAT";
    /// Membuat kartu grafisnya dianggap tidak bisa dipakai, jadi jendelanya
    /// gagal dibuka.
    const NO_GRAPHICS: &str = "BFTX_MUSIK_TANPA_GRAFIS";
    /// Batas waktu tiap proses.
    const LIMIT: Duration = Duration::from_secs(30);
    /// Selama ini jawaban ditunggu sebelum pesannya muncul.
    const SILENCE: Duration = Duration::from_secs(8);

    const CHECKS: [(&str, fn()); 9] = [
        ("the_running_app_is_shown", the_running_app_is_shown),
        ("an_older_app_is_replaced", an_older_app_is_replaced),
        ("a_silent_app_is_explained", a_silent_app_is_explained),
        ("a_window_that_cannot_open_is_explained", a_window_that_cannot_open_is_explained),
        ("every_message_has_a_way_on", every_message_has_a_way_on),
        ("panics_that_stop_the_app_are_explained", panics_that_stop_the_app_are_explained),
        ("other_panics_are_only_logged", other_panics_are_only_logged),
        ("windows_faults_are_explained", windows_faults_are_explained),
        ("sign_ins_that_stop_are_explained", sign_ins_that_stop_are_explained),
    ];

    pub fn main() -> ExitCode {
        if let Some(code) = crash::run_if_asked() {
            return code;
        }
        let mut args = std::env::args_os().skip(1);
        if args.next().is_some_and(|arg| arg == login::FLAG) {
            return pretend_to_sign_in(&PathBuf::from(args.next().unwrap()));
        }
        if let Ok(scenario) = std::env::var(SCENARIO) {
            fail(&scenario);
            return ExitCode::SUCCESS;
        }
        let mut failed = 0;
        for (name, check) in CHECKS.map(|(name, check)| (name, thread::spawn(check))) {
            let ok = check.join().is_ok();
            println!("test {name} ... {}", if ok { "ok" } else { "FAILED" });
            failed += usize::from(!ok);
        }
        println!("test result: {} passed; {failed} failed", CHECKS.len() - failed);
        if failed == 0 { ExitCode::SUCCESS } else { ExitCode::FAILURE }
    }

    fn the_running_app_is_shown() {
        let folder = Folder::new("tampil");
        let running = Running::hold(&folder, "99.0.0");
        let second = folder.start(Command::new(env!("CARGO_BIN_EXE_bftx-musik")));
        assert!(running.asked("buka", LIMIT), "yang berjalan diminta menampilkan jendelanya");
        running.answer();
        assert_eq!(second.code(), 0);
        assert!(!running.asked("keluar", Duration::ZERO), "yang berjalan tidak diminta keluar");
        assert_eq!(folder.read("pesan.txt"), "", "tidak ada pesan");
        assert_eq!(folder.read("galat.txt"), "", "tidak ada galat");
    }

    fn an_older_app_is_replaced() {
        let folder = Folder::new("ganti");
        let running = Running::hold(&folder, "0.0.1");
        // Tanpa kartu grafis yang bisa dipakai, yang baru gagal dibuka setelah
        // mendapat giliran. Itu cukup untuk melihat bahwa ia lanjut.
        let mut second = Command::new(env!("CARGO_BIN_EXE_bftx-musik"));
        second.env(NO_GRAPHICS, "1");
        let second = folder.start(second);
        assert!(running.asked("keluar", LIMIT), "yang lama diminta keluar");
        thread::sleep(Duration::from_millis(500));
        assert_eq!(folder.read("galat.txt"), "", "yang baru menunggu yang lama selesai");
        drop(running);
        assert_ne!(second.code(), 0);
        assert!(folder.read_when_there("pesan.txt").starts_with("BFTX Musik tidak bisa dibuka\n"));
    }

    fn a_silent_app_is_explained() {
        let folder = Folder::new("diam");
        let running = Running::hold(&folder, "99.0.0");
        let started = Instant::now();
        let second = folder.start(Command::new(env!("CARGO_BIN_EXE_bftx-musik")));
        assert_eq!(second.code(), 0, "pesannya ditutup, jadi yang baru tidak dibuka");
        assert!(started.elapsed() >= SILENCE);
        assert!(running.asked("buka", Duration::ZERO));
        let message = folder.read("pesan.txt");
        assert!(message.starts_with("BFTX Musik sudah terbuka, tetapi tidak menanggapi\n"), "{message}");
        assert!(message.ends_with("[Tutup paksa dan buka lagi] [Batal]\n"), "{message}");
    }

    fn a_window_that_cannot_open_is_explained() {
        let folder = Folder::new("grafis");
        let mut app = Command::new(env!("CARGO_BIN_EXE_bftx-musik"));
        app.env(NO_GRAPHICS, "1");
        assert_ne!(folder.start(app).code(), 0);
        let message = folder.read_when_there("pesan.txt");
        assert!(message.starts_with("BFTX Musik tidak bisa dibuka\nKartu grafis"), "{message}");
        assert!(message.ends_with("[Coba lagi] [Lihat catatan] [Tutup]\n"), "{message}");
        let log = folder.read("galat.txt");
        assert!(log.contains(&format!("BFTX Musik {} (", env!("CARGO_PKG_VERSION"))), "{log}");
        assert!(log.contains("\nTidak bisa dibuka\n"), "{log}");
        assert_eq!(folder.read("berjalan.json"), "", "foldernya dilepas lagi");
    }

    fn every_message_has_a_way_on() {
        let folder = Folder::new("pesan");
        for (word, title, again) in [
            ("tanpa-grafis", "BFTX Musik tidak bisa dibuka", "Coba lagi"),
            ("tidak-terbuka", "BFTX Musik tidak bisa dibuka", "Coba lagi"),
            ("berhenti", "BFTX Musik berhenti mendadak", "Buka lagi"),
            ("grafis-terputus", "BFTX Musik berhenti karena kartu grafisnya terputus", "Buka lagi"),
        ] {
            for (log, buttons) in [(None, "[Tutup]"), (Some("galat.txt"), "[Lihat catatan] [Tutup]")] {
                let _ = fs::remove_file(folder.0.join("pesan.txt"));
                let mut app = Command::new(env!("CARGO_BIN_EXE_bftx-musik"));
                app.args([crash::FLAG, word]).args(log);
                assert_eq!(folder.start(app).code(), 0);
                let message = folder.read("pesan.txt");
                assert!(message.starts_with(&format!("{title}\n")), "{message}");
                assert!(message.ends_with(&format!("\n[{again}] {buttons}\n")), "{message}");
                assert_eq!(message.contains("dicatat"), log.is_some() && word != "grafis-terputus", "{message}");
            }
        }
        let mut app = Command::new(env!("CARGO_BIN_EXE_bftx-musik"));
        app.args([crash::FLAG, "entah"]);
        assert_ne!(folder.start(app).code(), 0, "macam yang tidak dikenal tidak membuka aplikasinya");
    }

    fn panics_that_stop_the_app_are_explained() {
        for (scenario, thread) in [("panik", "main"), ("panik-pemutar", player::THREAD)] {
            let folder = Folder::new(scenario);
            assert_eq!(folder.fail(scenario), 101);
            let log = folder.read("galat.txt");
            assert!(log.contains(&format!("\nBerhenti mendadak di utas {thread}\ngagal memuat [alamat]\n")), "{log}");
            assert!(log.contains("tests/galat.rs:") && log.contains(".exe+0x"), "letak dan jejaknya:\n{log}");
            assert!(!log.contains("203.0.113.7"), "{log}");
            assert!(folder.read_when_there("pesan.txt").starts_with("BFTX Musik berhenti mendadak\n"));
        }
        let folder = Folder::new("panik-awal");
        assert_eq!(folder.fail("panik-awal"), 101);
        assert!(folder.read_when_there("pesan.txt").starts_with("BFTX Musik tidak bisa dibuka\n"));
    }

    fn other_panics_are_only_logged() {
        let folder = Folder::new("panik-muat");
        assert_eq!(folder.fail("panik-muat"), 0, "aplikasinya tetap jalan");
        let log = folder.read("galat.txt");
        for thread in ["bftx-musik-muat", player::THREAD, "main"] {
            assert!(log.contains(&format!("\nGalat di utas {thread}\ngagal memuat [alamat]\n")), "{log}");
        }

        let closing = Folder::new("panik-tutup");
        assert_eq!(closing.fail("panik-tutup"), 101);
        assert!(closing.read("galat.txt").contains("\nBerhenti mendadak di utas main\n"));

        // Pesan yang seharusnya tidak ada diberi waktu untuk muncul.
        thread::sleep(Duration::from_secs(3));
        assert_eq!(folder.read("pesan.txt") + &closing.read("pesan.txt"), "");
    }

    fn windows_faults_are_explained() {
        for (scenario, code, cause) in [
            ("akses", 0xC000_0005_u32, "akses memori yang salah (0xC0000005) di "),
            ("tumpukan", 0xC000_00FD, "tumpukan utasnya habis (0xC00000FD) di "),
        ] {
            let folder = Folder::new(scenario);
            assert_eq!(folder.fail(scenario) as u32, code, "{scenario}");
            let log = folder.read("galat.txt");
            assert!(log.contains(&format!("\nBerhenti mendadak di utas bftx-musik-uji\n{cause}")), "{log}");
            assert!(log.contains(".exe+0x"), "{log}");
            assert!(folder.read_when_there("pesan.txt").starts_with("BFTX Musik berhenti mendadak\n"));
        }
    }

    fn sign_ins_that_stop_are_explained() {
        let folder = Folder::new("masuk");
        let sign_in = |scenario: &str| {
            let temporary = folder.0.join(scenario);
            fs::create_dir(&temporary).unwrap();
            let outcome = login::sign_in_with(&std::env::current_exe().unwrap(), &temporary);
            (outcome, temporary)
        };
        let failure = |scenario: &str| match sign_in(scenario).0 {
            SignIn::Failed(detail) => detail,
            SignIn::Signed(_) => panic!("{scenario} dianggap berhasil"),
            SignIn::Cancelled => panic!("{scenario} dianggap dibatalkan"),
        };

        let (outcome, temporary) = sign_in("sesi");
        let profiles = || fs::read_dir(&temporary).unwrap().count();
        let SignIn::Signed(session) = outcome else { panic!("sesinya tidak diterima") };
        assert!(session.is_complete());
        assert_eq!(profiles(), 1, "hasilnya dipakai sebelum jendelanya selesai menutup diri");
        let until = Instant::now() + LIMIT;
        while profiles() > 0 {
            assert!(Instant::now() < until, "folder profilnya tertinggal");
            thread::sleep(Duration::from_millis(50));
        }

        assert!(matches!(sign_in("tutup").0, SignIn::Cancelled));
        assert_eq!(failure("gagal"), "WebView2 tidak bisa dibuka.");
        assert_eq!(failure("tanpa-sesi"), "Google tidak memberi sesi YouTube untuk akun ini.");
        assert_eq!(failure("mati"), login::STOPPED);
        assert_eq!(failure("panik"), login::STOPPED);

        // Aplikasinya tetap jalan, dan sebabnya ada di catatan.
        assert_eq!(folder.fail("jendela-masuk"), 0);
        let log = folder.read("galat.txt");
        for cause in ["prosesnya berakhir tanpa hasil (exit code: 3)", "urutannya di luar daftar"] {
            assert!(log.contains(&format!("\nJendela masuk Google berhenti mendadak\n{cause}\n")), "{log}");
        }
        assert_eq!(folder.read("pesan.txt"), "", "tidak ada pesan");
    }

    /// Jendela masuk tiruan. Cara berakhirnya ditentukan nama folder tempat
    /// folder profilnya dibuat.
    fn pretend_to_sign_in(profile: &Path) -> ExitCode {
        let scenario = profile.parent().and_then(Path::file_name).and_then(|name| name.to_str()).unwrap();
        match scenario {
            "sesi" => {
                println!("catatan dari pustaka lain");
                println!(r#"BFTX-SESI [["SAPISID","rekaan"],["LOGIN_INFO","rekaan"]]"#);
                // WebView2 yang belum selesai menutup diri.
                thread::sleep(Duration::from_secs(2));
            }
            "tutup" => println!("BFTX-TUTUP"),
            "gagal" => println!("BFTX-GALAT WebView2 tidak bisa dibuka."),
            "tanpa-sesi" => println!(r#"BFTX-SESI [["PREF","hl=id"]]"#),
            "mati" => return ExitCode::from(3),
            "panik" => println!("BFTX-PANIK urutannya di luar daftar"),
            unknown => panic!("tidak ada jendela masuk {unknown}"),
        }
        ExitCode::SUCCESS
    }

    /// Menjalankan kegagalan `scenario` di proses ini.
    fn fail(scenario: &str) {
        crash::watch(&Store::locate());
        if scenario != "panik-awal" {
            crash::opened();
        }
        match scenario {
            "panik" | "panik-awal" => broken(),
            "panik-tutup" => {
                crash::closing();
                broken();
            }
            "panik-pemutar" => {
                let _ = named(player::THREAD, broken).join();
                thread::sleep(LIMIT);
            }
            "panik-muat" => {
                assert!(named("bftx-musik-muat", broken).join().is_err());
                // Yang ditangkap tidak mengakhiri aplikasi, di utas mana pun.
                named(player::THREAD, || assert!(guard::catch(broken).is_none())).join().unwrap();
                assert!(guard::catch(broken).is_none());
            }
            "akses" => {
                let _ = named("bftx-musik-uji", || {
                    // Alamat 16 tidak pernah boleh dibaca. Itu yang diuji.
                    let nowhere = black_box(16_usize) as *const u8;
                    black_box(unsafe { nowhere.read_volatile() });
                })
                .join();
            }
            "tumpukan" => {
                let _ = named("bftx-musik-uji", || {
                    black_box(deeper(0));
                })
                .join();
            }
            "jendela-masuk" => {
                let data = PathBuf::from(std::env::var_os("BFTX_MUSIK_DATA").unwrap());
                for window in ["mati", "panik"] {
                    let temporary = data.join("catatan").join(window);
                    fs::create_dir_all(&temporary).unwrap();
                    let outcome = login::sign_in_with(&std::env::current_exe().unwrap(), &temporary);
                    assert!(matches!(outcome, SignIn::Failed(detail) if detail == login::STOPPED));
                }
            }
            unknown => panic!("tidak ada kegagalan {unknown}"),
        }
    }

    fn broken() {
        panic!("gagal memuat https://rr1.contoh.test/putar?ip=203.0.113.7&n=1");
    }

    #[allow(unconditional_recursion)]
    fn deeper(level: u64) -> u64 {
        let used = black_box([level; 64]);
        deeper(level + 1) + used[level as usize % 64]
    }

    fn named(name: &str, work: impl FnOnce() + Send + 'static) -> thread::JoinHandle<()> {
        thread::Builder::new().name(name.to_owned()).spawn(work).unwrap()
    }

    /// Folder data sementara, dihapus di akhir ujinya.
    struct Folder(PathBuf);

    impl Folder {
        fn new(name: &str) -> Folder {
            let folder = std::env::temp_dir().join(format!("bftx-musik-uji-galat-{name}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&folder);
            fs::create_dir_all(&folder).unwrap();
            fs::write(folder.join("pengaturan.json"), r#"{"start_menu": false, "volume": 0}"#).unwrap();
            Folder(folder)
        }

        /// Isi berkas `name`. Kosong kalau berkasnya tidak ada.
        fn read(&self, name: &str) -> String {
            fs::read_to_string(self.0.join(name)).unwrap_or_default()
        }

        /// Isi berkas `name`, yang ditulis proses lain sebentar lagi.
        fn read_when_there(&self, name: &str) -> String {
            let until = Instant::now() + LIMIT;
            loop {
                let content = self.read(name);
                if content.ends_with("]\n") || Instant::now() > until {
                    return content;
                }
                thread::sleep(Duration::from_millis(50));
            }
        }

        /// Menjalankan `command` dengan folder data ini.
        fn start(&self, mut command: Command) -> Started {
            command.env("BFTX_MUSIK_DATA", &self.0).env("BFTX_MUSIK_PESAN", self.0.join("pesan.txt"));
            command.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
            Started(command.spawn().unwrap())
        }

        /// Kode keluar program ini setelah gagal dengan cara `scenario`.
        fn fail(&self, scenario: &str) -> i32 {
            let mut command = Command::new(std::env::current_exe().unwrap());
            command.env(SCENARIO, scenario);
            self.start(command).code()
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    /// Proses yang dijalankan uji ini. Diakhiri paksa kalau ujinya gagal.
    struct Started(std::process::Child);

    impl Started {
        fn code(mut self) -> i32 {
            let until = Instant::now() + LIMIT;
            while Instant::now() < until {
                if let Some(status) = self.0.try_wait().unwrap() {
                    return status.code().unwrap();
                }
                thread::sleep(Duration::from_millis(20));
            }
            panic!("prosesnya tidak berakhir dalam {LIMIT:?}");
        }
    }

    impl Drop for Started {
        fn drop(&mut self) {
            let _ = self.0.kill();
        }
    }

    /// Aplikasi berversi `version` yang seolah-olah sedang berjalan: berkas
    /// pegangan dan event-nya ditulis ulang di sini, terpisah dari `single`.
    struct Running {
        _file: File,
        events: [(&'static str, HANDLE); 3],
    }

    impl Running {
        fn hold(folder: &Folder, version: &str) -> Running {
            let name = format!("BFTX.Musik.Uji.{}", folder.0.file_name().unwrap().display());
            let events = [("buka", false), ("keluar", false), ("tampil", true)].map(|(part, stays)| {
                // Aman: hanya membuat event bernama. Ditutup bersama proses ini.
                let event =
                    unsafe { CreateEventW(None, stays, false, &HSTRING::from(format!("Local\\{name}.{part}"))) };
                (part, event.unwrap())
            });
            let mut file = OpenOptions::new()
                .write(true)
                .create(true)
                .truncate(true)
                .share_mode(FILE_SHARE_READ.0)
                .open(folder.0.join("berjalan.json"))
                .unwrap();
            let pid = std::process::id();
            write!(file, r#"{{"pid":{pid},"version":"{version}","built":1,"line":"{name}"}}"#).unwrap();
            Running { _file: file, events }
        }

        fn event(&self, part: &str) -> HANDLE {
            self.events.iter().find(|(known, _)| *known == part).unwrap().1
        }

        /// Benar kalau ada yang meminta `part` dalam `wait`.
        fn asked(&self, part: &str, wait: Duration) -> bool {
            // Aman: event-nya tidak pernah ditutup.
            unsafe { WaitForSingleObject(self.event(part), wait.as_millis() as u32) == WAIT_OBJECT_0 }
        }

        fn answer(&self) {
            // Aman: event-nya tidak pernah ditutup.
            unsafe { SetEvent(self.event("tampil")) }.unwrap();
        }
    }
}
