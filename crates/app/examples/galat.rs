//! Memeriksa aplikasi yang gagal atau dibuka dua kali, dengan jendela
//! sungguhan di luar layar.
//!
//! `gambar`, `pemutar`, `akses`, dan `grafis` membuat aplikasinya gagal dua
//! detik setelah terbuka: panik saat menggambar, panik di utas pemutar, akses
//! memori yang salah, dan kartu grafis yang terputus. Yang terakhir memutus
//! kartu grafis untuk program ini saja, seperti saat drivernya diperbarui.
//! Pesan dan catatannya dicetak.
//!
//! `dua` menyembunyikan jendelanya ke baki, membuka aplikasinya sekali lagi,
//! dan memeriksa bahwa jendela yang pertama tampil lagi. Fokus papan ketik
//! berpindah sebentar ke jendela itu. `macet` membuka aplikasinya sekali lagi
//! selagi yang pertama tidak menanggapi.
//!
//! ```text
//! cargo run -p bftx-musik-app --example galat -- [gambar|pemutar|akses|grafis|dua|macet]
//! ```
//!
//! Tanpa pilihan, semuanya diperiksa bergantian. Datanya di folder sementara,
//! dengan volume 0.

use std::process::ExitCode;

#[cfg(not(windows))]
fn main() -> ExitCode {
    eprintln!("Hanya ada di Windows.");
    ExitCode::FAILURE
}

#[cfg(windows)]
fn main() -> ExitCode {
    windows_check::main()
}

#[cfg(windows)]
mod windows_check {
    use std::fs;
    use std::hint::black_box;
    use std::path::PathBuf;
    use std::process::{Child, Command, ExitCode};
    use std::thread;
    use std::time::{Duration, Instant};

    use bftx_musik_app::store::{Settings, Store};
    use bftx_musik_app::tray::{TrayCommand, menu_id};
    use bftx_musik_app::{App, crash};
    use bftx_musik_core::player;
    use eframe::{egui, wgpu};
    use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
    use windows::Win32::Graphics::Direct3D12::ID3D12Device5;
    use windows::Win32::UI::WindowsAndMessaging::{
        FindWindowExW, GetWindowThreadProcessId, IsWindowVisible, PostMessageW, WM_CLOSE, WM_COMMAND,
    };
    use windows::core::{Interface as _, PCWSTR, w};

    /// Yang dijalankan program ini sebagai aplikasinya.
    const ROLE: &str = "BFTX_MUSIK_CONTOH_GALAT";
    const FAILURES: [&str; 4] = ["gambar", "pemutar", "akses", "grafis"];
    const TWICE: &str = "dua";
    const STUCK: &str = "macet";
    /// Aplikasinya dibuat gagal selama ini setelah terbuka.
    const BEFORE: Duration = Duration::from_secs(2);
    const LIMIT: Duration = Duration::from_secs(20);

    pub fn main() -> ExitCode {
        if let Some(code) = crash::run_if_asked() {
            return code;
        }
        if let Ok(role) = std::env::var(ROLE) {
            return act(role);
        }
        let asked: Vec<String> = std::env::args().skip(1).collect();
        let known = FAILURES.into_iter().chain([TWICE, STUCK]);
        let checks: Vec<&str> =
            known.filter(|known| asked.is_empty() || asked.iter().any(|one| one == known)).collect();
        let mut ok = !checks.is_empty();
        for check in checks {
            let folder = std::env::temp_dir().join(format!("bftx-musik-contoh-galat-{}", std::process::id()));
            println!("== {check}");
            let outcome = match check {
                TWICE => twice(&folder),
                STUCK => stuck(&folder),
                _ => failure(check, &folder),
            };
            match outcome {
                Ok(report) => println!("{report}\n"),
                Err(problem) => {
                    println!("GAGAL: {problem}\n");
                    ok = false;
                }
            }
            let _ = fs::remove_dir_all(&folder);
        }
        if ok { ExitCode::SUCCESS } else { ExitCode::FAILURE }
    }

    /// Aplikasi yang dibuat gagal dengan cara `how`.
    struct Failing {
        app: App,
        how: String,
        opened: Instant,
    }

    impl eframe::App for Failing {
        fn logic(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
            self.app.logic(ctx, frame);
            if self.how == "jalan" {
                return;
            }
            ctx.request_repaint_after(Duration::from_millis(100));
            if self.opened.elapsed() < BEFORE {
                return;
            }
            match self.how.as_str() {
                "pemutar" => {
                    let broken = || panic!("utas pemutar dibuat gagal");
                    let _ = thread::Builder::new().name(player::THREAD.to_owned()).spawn(broken);
                    self.opened = Instant::now();
                }
                STUCK => thread::sleep(2 * LIMIT),
                "akses" => {
                    // Alamat 16 tidak pernah boleh dibaca. Itu yang diperiksa.
                    let nowhere = black_box(16_usize) as *const u8;
                    black_box(unsafe { nowhere.read_volatile() });
                }
                "grafis" => {
                    let state = frame.wgpu_render_state().expect("jendelanya memakai wgpu");
                    // Aman: hanya perangkat milik program ini yang dilepas.
                    unsafe {
                        let device = state.device.as_hal::<wgpu::hal::api::Dx12>().expect("jendelanya memakai DX12");
                        device.raw_device().cast::<ID3D12Device5>().expect("Windows 10 1903 ke atas").RemoveDevice();
                    }
                }
                _ => {}
            }
        }

        fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
            self.app.ui(ui, frame);
            if self.how == "gambar" && self.opened.elapsed() >= BEFORE {
                panic!("penggambarnya dibuat gagal");
            }
        }

        fn clear_color(&self, visuals: &egui::Visuals) -> [f32; 4] {
            self.app.clear_color(visuals)
        }

        fn on_exit(&mut self) {
            self.app.on_exit();
        }
    }

    fn act(how: String) -> ExitCode {
        let outcome = bftx_musik_app::run_as(
            Store::locate(),
            |options| {
                // Di luar layar, tanpa fokus, tanpa tombol di bilah tugas.
                let viewport = std::mem::take(&mut options.viewport);
                options.viewport = viewport.with_position([-20000.0, -20000.0]).with_active(false).with_taskbar(false);
            },
            |app| Box::new(Failing { app, how, opened: Instant::now() }),
        );
        if outcome.is_ok() { ExitCode::SUCCESS } else { ExitCode::FAILURE }
    }

    /// Menjalankan program ini sebagai aplikasi di `folder`.
    fn start(role: &str, folder: &PathBuf) -> Result<Child, String> {
        let settings = Settings { volume: 0.0, tray_hint_shown: true, start_menu: Some(false), ..Settings::default() };
        Store::at(folder.clone()).save_settings(&settings)?;
        let program = std::env::current_exe().map_err(|err| err.to_string())?;
        let mut command = Command::new(program);
        command.env(ROLE, role).env("BFTX_MUSIK_DATA", folder).env("BFTX_MUSIK_PESAN", folder.join("pesan.txt"));
        command.spawn().map_err(|err| err.to_string())
    }

    /// Kode keluar `app`.
    fn code_of(mut app: Child) -> Result<u32, String> {
        let ended = wait_for(|| app.try_wait().ok().flatten());
        let _ = app.kill();
        ended.and_then(|status| status.code()).map(|code| code as u32).ok_or("aplikasinya tidak berakhir".to_owned())
    }

    fn wait_for<T>(mut ready: impl FnMut() -> Option<T>) -> Option<T> {
        let until = Instant::now() + LIMIT;
        loop {
            match ready() {
                None if Instant::now() < until => thread::sleep(Duration::from_millis(50)),
                outcome => return outcome,
            }
        }
    }

    fn failure(how: &str, folder: &PathBuf) -> Result<String, String> {
        let code = code_of(start(how, folder)?)?;
        let read = |name: &str| fs::read_to_string(folder.join(name)).ok().filter(|content| content.ends_with('\n'));
        let message = wait_for(|| read("pesan.txt")).ok_or("tidak ada pesan")?;
        let log = read("galat.txt").ok_or("tidak ada catatan")?;
        let start: Vec<&str> = log.lines().take(10).collect();
        Ok(format!("kode keluar 0x{code:X}\n--- pesan\n{message}--- catatan\n{}\n...", start.join("\n")))
    }

    fn twice(folder: &PathBuf) -> Result<String, String> {
        let first = start("jalan", folder)?;
        let id = first.id();
        let outcome = twice_with(id, folder);
        if let Some(tray) = window_of(id, w!("BftxMusikIkonBaki")) {
            post(tray, WM_COMMAND, menu_id(TrayCommand::Quit));
        }
        let code = code_of(first)?;
        let report = outcome?;
        if code != 0 {
            return Err(format!("yang pertama berakhir dengan kode 0x{code:X}"));
        }
        Ok(report)
    }

    fn twice_with(first: u32, folder: &PathBuf) -> Result<String, String> {
        let main = w!("Window Class");
        let window =
            wait_for(|| window_of(first, main).filter(|window| visible(*window))).ok_or("tidak ada jendela")?;
        wait_for(|| window_of(first, w!("BftxMusikIkonBaki"))).ok_or("tidak ada ikon baki")?;
        post(window, WM_CLOSE, 0);
        wait_for(|| (!visible(window)).then_some(())).ok_or("jendelanya tidak disembunyikan ke baki")?;

        let asked = Instant::now();
        let code = code_of(start("jalan", folder)?)?;
        let took = asked.elapsed();
        if code != 0 || !visible(window) {
            return Err(format!("yang kedua berakhir dengan kode {code}, jendela tampil: {}", visible(window)));
        }
        Ok(format!("yang kedua menutup diri dalam {} ms, jendela yang pertama tampil lagi", took.as_millis()))
    }

    fn stuck(folder: &PathBuf) -> Result<String, String> {
        let mut first = start(STUCK, folder)?;
        thread::sleep(2 * BEFORE);
        let second = start("jalan", folder).and_then(code_of);
        let _ = first.kill().and_then(|()| first.wait());
        let message = fs::read_to_string(folder.join("pesan.txt")).unwrap_or_default();
        match second? {
            0 if message.contains("tidak menanggapi") => Ok(format!("--- pesan yang kedua\n{message}")),
            code => Err(format!("yang kedua berakhir dengan kode {code}, pesannya: {message}")),
        }
    }

    fn visible(window: HWND) -> bool {
        // Aman: hanya membaca keadaan jendela.
        unsafe { IsWindowVisible(window) }.as_bool()
    }

    fn post(window: HWND, message: u32, with: usize) {
        // Aman: jendela milik proses yang dijalankan contoh ini.
        unsafe {
            let _ = PostMessageW(Some(window), message, WPARAM(with), LPARAM(0));
        }
    }

    /// Jendela berkelas `class` milik proses `id`.
    fn window_of(id: u32, class: PCWSTR) -> Option<HWND> {
        let mut after = None;
        loop {
            // Aman: hanya mencari jendela menurut nama kelasnya.
            let window = unsafe { FindWindowExW(None, after, class, None) }.ok()?;
            let mut owner = 0;
            // Aman: `owner` hidup selama panggilan ini.
            unsafe { GetWindowThreadProcessId(window, Some(&mut owner)) };
            if owner == id {
                return Some(window);
            }
            after = Some(window);
        }
    }
}
