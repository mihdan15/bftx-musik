//! Masuk dengan akun Google, dengan cara yang sama seperti Aeri: halaman
//! masuk Google sendiri dibuka di jendela WebView2 (mesin Edge bawaan
//! Windows), lalu kuki sesi youtube.com diambil setelah alur masuknya sampai
//! di music.youtube.com. Aplikasi ini tidak pernah melihat kata sandi.
//!
//! Jendela itu berjalan di proses anak, `bftx-musik.exe --masuk-google
//! <folder>`, karena satu proses tidak bisa menjalankan dua putaran jendela
//! winit. Proses anak menulis hasilnya sebagai satu baris ke keluaran
//! standarnya, yang dibaca proses induk lewat pipa.
//!
//! Folder profil WebView2-nya sementara dan dihapus setelah selesai. Di sana
//! juga ada kuki google.com, yang tidak dipakai dan tidak disimpan aplikasi
//! ini.

use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};
use std::time::Duration;

use bftx_musik_core::account::Session;

/// Penanda di baris perintah untuk proses anak.
pub const FLAG: &str = "--masuk-google";
/// Tambahan penanda untuk pemeriksaan: jendelanya dibuka di luar layar dan
/// selesai begitu halaman masuk Google termuat. Tidak ada yang disimpan.
pub const CHECK_FLAG: &str = "--uji";

/// Awalan baris hasil dari proses anak.
const SESSION_LINE: &str = "BFTX-SESI ";
#[cfg_attr(not(windows), allow(dead_code))]
const CHECK_LINE: &str = "BFTX-UJI ";
const ERROR_LINE: &str = "BFTX-GALAT ";

/// Halaman masuk Google. Alamatnya sama dengan tombol Masuk di
/// music.youtube.com: setelah masuk, Google membuka youtube.com untuk
/// memasang kukinya, lalu music.youtube.com.
#[cfg_attr(not(windows), allow(dead_code))]
const SIGN_IN_URL: &str = "https://accounts.google.com/ServiceLogin?ltmpl=music&service=youtube&uilel=3&passive=true&continue=https%3A%2F%2Fwww.youtube.com%2Fsignin%3Faction_handle_signin%3Dtrue%26app%3Ddesktop%26hl%3Did%26next%3Dhttps%253A%252F%252Fmusic.youtube.com%252F&hl=id";

/// Nama folder profil WebView2 sementara di folder sementara Windows.
const PROFILE: &str = "bftx-musik-masuk-google";

/// Hasil jendela masuk.
pub enum SignIn {
    Signed(Session),
    /// Jendelanya ditutup sebelum selesai masuk.
    Cancelled,
    /// Keterangan untuk pengguna.
    Failed(String),
}

/// Menjalankan jendela masuk kalau program ini dipanggil sebagai proses
/// anak. `None` kalau bukan.
pub fn run_if_asked() -> Option<ExitCode> {
    let mut args = std::env::args_os().skip(1);
    if args.next()?.to_str() != Some(FLAG) {
        return None;
    }
    let Some(folder) = args.next().map(PathBuf::from) else { return Some(ExitCode::FAILURE) };
    let check = args.next().is_some_and(|arg| arg.to_str() == Some(CHECK_FLAG));
    Some(child::run(&folder, check))
}

/// Membuka jendela masuk Google dan menunggu sampai pengguna selesai masuk
/// atau menutup jendelanya. Bisa lama, jadi dijalankan di utas tersendiri.
pub fn sign_in() -> SignIn {
    let folder = profile_folder();
    remove_profile(&folder);
    let output = run_child(&folder, false);
    remove_profile(&folder);
    match output {
        Ok(output) => read_outcome(&output),
        Err(detail) => SignIn::Failed(detail),
    }
}

/// Menghapus folder profil sisa jendela masuk yang terputus, misalnya karena
/// aplikasinya ditutup selagi jendela masuk masih terbuka.
pub fn clean_leftovers() {
    let folder = profile_folder();
    if folder.exists() {
        let _ = std::thread::Builder::new().name("bftx-musik-bersih".to_owned()).spawn(move || remove_profile(&folder));
    }
}

fn profile_folder() -> PathBuf {
    std::env::temp_dir().join(PROFILE)
}

/// Menghapus folder profil. Proses WebView2 masih memegang berkasnya sesaat
/// setelah jendelanya tertutup, jadi dicoba beberapa kali.
fn remove_profile(folder: &Path) {
    for _ in 0..24 {
        if !folder.exists() || std::fs::remove_dir_all(folder).is_ok() {
            return;
        }
        std::thread::sleep(Duration::from_millis(250));
    }
}

/// Menjalankan proses anak dan mengembalikan keluaran standarnya.
fn run_child(folder: &Path, check: bool) -> Result<String, String> {
    let program = std::env::current_exe().map_err(|err| format!("letak program tidak diketahui: {err}"))?;
    let mut command = Command::new(program);
    command.arg(FLAG).arg(folder);
    if check {
        command.arg(CHECK_FLAG);
    }
    command.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // Tanpa jendela konsol, juga untuk build pengembangan.
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    let output = command.output().map_err(|err| format!("jendela masuk tidak bisa dibuka: {err}"))?;
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

/// Membaca hasil dari keluaran proses anak. Tanpa baris hasil berarti
/// jendelanya ditutup.
fn read_outcome(output: &str) -> SignIn {
    for line in output.lines() {
        if let Some(json) = line.strip_prefix(SESSION_LINE) {
            let cookies: Vec<(String, String)> = serde_json::from_str(json).unwrap_or_default();
            return match Session::new(cookies) {
                Some(session) => SignIn::Signed(session),
                None => SignIn::Failed("Google tidak memberi sesi YouTube untuk akun ini.".to_owned()),
            };
        }
        if let Some(detail) = line.strip_prefix(ERROR_LINE) {
            return SignIn::Failed(detail.trim().to_owned());
        }
    }
    SignIn::Cancelled
}

/// Alamat HTTPS di youtube.com atau subdomainnya.
#[cfg_attr(not(windows), allow(dead_code))]
fn is_youtube(url: &str) -> bool {
    let Some(rest) = url.strip_prefix("https://") else { return false };
    let host = rest.split(['/', '?', '#']).next().unwrap_or("");
    host == "youtube.com" || host.ends_with(".youtube.com")
}

/// Satu baris tanpa pindah baris, untuk keluaran proses anak.
#[cfg_attr(not(windows), allow(dead_code))]
fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(windows)]
mod child {
    //! Jendela masuk di proses anak.

    use std::io::Write;
    use std::path::{Path, PathBuf};
    use std::process::ExitCode;
    use std::time::Duration;

    use bftx_musik_core::account::Session;
    use winit::application::ApplicationHandler;
    use winit::dpi::{LogicalSize, PhysicalPosition};
    use winit::event::WindowEvent;
    use winit::event_loop::{ActiveEventLoop, EventLoop, EventLoopProxy};
    use winit::platform::windows::WindowAttributesExtWindows;
    use winit::window::{Icon, Window, WindowId};
    use wry::{PageLoadEvent, WebContext, WebView, WebViewBuilder};

    use super::{CHECK_LINE, ERROR_LINE, SESSION_LINE, SIGN_IN_URL, is_youtube, one_line};

    /// Kuki yang diambil adalah kuki yang dikirim ke alamat ini.
    const MUSIC: &str = "https://music.youtube.com";
    /// Pemeriksaan dianggap gagal kalau halaman masuk belum termuat selama ini.
    const CHECK_TIMEOUT: Duration = Duration::from_secs(60);
    /// Halaman masuk Google menyusun formulirnya dengan JavaScript, jadi kolom
    /// email ditunggu sampai sekian kali pemeriksaan, berjarak setengah detik.
    const CHECK_ROUNDS: u32 = 20;
    /// Isi halaman yang dilaporkan pemeriksaan: alamat tanpa kueri, judul,
    /// dan ada tidaknya kolom email atau nomor telepon. Kolom itu bernama
    /// `identifier`; halaman lama memakai tipe `email`.
    const INSPECT: &str = "JSON.stringify({ path: location.host + location.pathname, title: document.title, \
        email: document.querySelector('input[name=identifier], input[type=email]') !== null })";

    enum Event {
        /// Sebuah halaman selesai dimuat di jendela utama WebView.
        Loaded(String),
        /// Jawaban pemeriksaan halaman masuk, berbentuk JSON dari `INSPECT`.
        Inspected(String),
        /// Saatnya memeriksa halaman masuk lagi.
        Recheck,
        /// Waktu pemeriksaan habis.
        TimedOut,
    }

    enum Outcome {
        Session(Vec<(String, String)>),
        Checked(String),
        Failed(String),
    }

    /// Keadaan jendela masuk. Urutan isiannya juga urutan penutupannya:
    /// WebView lebih dulu, lalu jendelanya.
    struct Login {
        webview: Option<WebView>,
        window: Option<Window>,
        context: Option<WebContext>,
        folder: PathBuf,
        check: bool,
        /// Pemeriksaan halaman masuk yang sudah dijalankan.
        rounds: u32,
        proxy: EventLoopProxy<Event>,
        outcome: Option<Outcome>,
    }

    pub fn run(folder: &Path, check: bool) -> ExitCode {
        let event_loop = match EventLoop::<Event>::with_user_event().build() {
            Ok(event_loop) => event_loop,
            Err(err) => return report(Some(Outcome::Failed(format!("Jendela masuk tidak bisa dibuat: {err}")))),
        };
        let proxy = event_loop.create_proxy();
        if check {
            let timer = proxy.clone();
            let _ = std::thread::Builder::new().name("bftx-musik-batas-uji".to_owned()).spawn(move || {
                std::thread::sleep(CHECK_TIMEOUT);
                let _ = timer.send_event(Event::TimedOut);
            });
        }
        let mut login = Login {
            webview: None,
            window: None,
            context: None,
            folder: folder.to_path_buf(),
            check,
            rounds: 0,
            proxy,
            outcome: None,
        };
        let ran = event_loop.run_app(&mut login);
        login.webview = None;
        login.window = None;
        let outcome = match (login.outcome.take(), ran) {
            (Some(outcome), _) => Some(outcome),
            (None, Err(err)) => Some(Outcome::Failed(format!("Jendela masuk berhenti: {err}"))),
            (None, Ok(())) => None,
        };
        report(outcome)
    }

    /// Menulis hasil ke keluaran standar. Tanpa hasil berarti jendelanya
    /// ditutup pengguna.
    fn report(outcome: Option<Outcome>) -> ExitCode {
        let (line, code) = match outcome {
            Some(Outcome::Session(cookies)) => {
                (Some(format!("{SESSION_LINE}{}", serde_json::to_string(&cookies).unwrap_or_default())), 0)
            }
            Some(Outcome::Checked(text)) => (Some(format!("{CHECK_LINE}{}", one_line(&text))), 0),
            Some(Outcome::Failed(text)) => (Some(format!("{ERROR_LINE}{}", one_line(&text))), 2),
            None => (None, 1),
        };
        if let Some(line) = line {
            let mut out = std::io::stdout().lock();
            let _ = writeln!(out, "{line}");
            let _ = out.flush();
        }
        ExitCode::from(code)
    }

    impl ApplicationHandler<Event> for Login {
        fn resumed(&mut self, event_loop: &ActiveEventLoop) {
            if self.window.is_some() {
                return;
            }
            if let Err(detail) = self.open(event_loop) {
                self.outcome = Some(Outcome::Failed(detail));
                event_loop.exit();
            }
        }

        fn window_event(&mut self, event_loop: &ActiveEventLoop, _window: WindowId, event: WindowEvent) {
            if matches!(event, WindowEvent::CloseRequested) {
                event_loop.exit();
            }
        }

        fn user_event(&mut self, event_loop: &ActiveEventLoop, event: Event) {
            let url = match event {
                Event::Loaded(url) => url,
                Event::Inspected(answer) => return self.inspected(event_loop, &answer),
                Event::Recheck => return self.inspect(event_loop),
                Event::TimedOut => {
                    self.outcome =
                        Some(Outcome::Failed("Halaman masuk Google tidak termuat dalam 60 detik.".to_owned()));
                    event_loop.exit();
                    return;
                }
            };
            let Some(webview) = &self.webview else { return };

            if self.check {
                if url.starts_with("https://accounts.google.com/") && self.rounds == 0 {
                    self.inspect(event_loop);
                }
                return;
            }

            // Alurnya berakhir di music.youtube.com. Halaman www.youtube.com
            // juga diperiksa, supaya pengguna tidak tertahan kalau Google
            // berhenti di sana. Kuki youtube.com berlaku untuk keduanya.
            if !is_youtube(&url) {
                return;
            }
            let cookies = match webview.cookies_for_url(MUSIC) {
                Ok(cookies) => cookies,
                Err(err) => {
                    self.outcome = Some(Outcome::Failed(format!("Kuki sesi tidak bisa dibaca: {err}")));
                    event_loop.exit();
                    return;
                }
            };
            let pairs: Vec<(String, String)> =
                cookies.iter().map(|cookie| (cookie.name().to_owned(), cookie.value().to_owned())).collect();
            // Tanpa kuki SAPISID pengguna belum masuk, misalnya karena
            // membuka music.youtube.com tanpa masuk. Jendelanya tetap terbuka.
            if Session::new(pairs.clone()).is_some() {
                self.outcome = Some(Outcome::Session(pairs));
                event_loop.exit();
            }
        }
    }

    impl Login {
        /// Pemeriksaan: meminta isi halaman yang sedang tampil.
        fn inspect(&mut self, event_loop: &ActiveEventLoop) {
            let Some(webview) = &self.webview else { return };
            self.rounds += 1;
            let proxy = self.proxy.clone();
            let asked = webview.evaluate_script_with_callback(INSPECT, move |answer| {
                let _ = proxy.send_event(Event::Inspected(answer));
            });
            if let Err(err) = asked {
                self.outcome = Some(Outcome::Failed(format!("Halaman masuk tidak bisa diperiksa: {err}")));
                event_loop.exit();
            }
        }

        /// Pemeriksaan: halaman masuk Google memeriksa peramban sebelum
        /// menampilkan formulirnya. Kolom email yang tampil berarti jendela ini
        /// diterima. Selama belum tampil, halamannya diperiksa lagi.
        fn inspected(&mut self, event_loop: &ActiveEventLoop, answer: &str) {
            // Hasil evaluate_script berupa JSON dari nilai skripnya, yang di
            // sini sudah berupa teks JSON.
            let text: String = serde_json::from_str(answer).unwrap_or_default();
            let page: serde_json::Value = serde_json::from_str(&text).unwrap_or_default();
            let email = page.get("email").and_then(serde_json::Value::as_bool).unwrap_or(false);
            if !email && self.rounds < CHECK_ROUNDS {
                let proxy = self.proxy.clone();
                let _ = std::thread::Builder::new().name("bftx-musik-periksa".to_owned()).spawn(move || {
                    std::thread::sleep(Duration::from_millis(500));
                    let _ = proxy.send_event(Event::Recheck);
                });
                return;
            }
            let cookies = self
                .webview
                .as_ref()
                .and_then(|webview| webview.cookies_for_url("https://accounts.google.com").ok())
                .map_or(0, |found| found.len());
            let path = page.get("path").and_then(serde_json::Value::as_str).unwrap_or("?");
            let title = page.get("title").and_then(serde_json::Value::as_str).unwrap_or("?");
            let form = if email { "kolom email tampil" } else { "kolom email tidak tampil" };
            self.outcome = Some(Outcome::Checked(format!(
                "{form} setelah {} kali periksa; halaman {path}, judul \"{title}\"; {cookies} kuki terbaca",
                self.rounds
            )));
            event_loop.exit();
        }

        fn open(&mut self, event_loop: &ActiveEventLoop) -> Result<(), String> {
            let mut attributes = Window::default_attributes()
                .with_title("Masuk dengan Google \u{00B7} BFTX Musik")
                .with_inner_size(LogicalSize::new(480.0, 720.0))
                .with_window_icon(icon());
            if self.check {
                // Di luar layar, tanpa tombol di bilah tugas, dan tanpa
                // mengambil fokus, supaya pemeriksaan tidak mengganggu.
                attributes = attributes
                    .with_position(PhysicalPosition::new(-32_000, -32_000))
                    .with_active(false)
                    .with_skip_taskbar(true);
            }
            let window = event_loop
                .create_window(attributes)
                .map_err(|err| format!("Jendela masuk tidak bisa dibuat: {err}"))?;
            let context = self.context.insert(WebContext::new(Some(self.folder.clone())));
            let proxy = self.proxy.clone();
            let webview = WebViewBuilder::new_with_web_context(context)
                .with_url(SIGN_IN_URL)
                .with_on_page_load_handler(move |event, url| {
                    if matches!(event, PageLoadEvent::Finished) {
                        let _ = proxy.send_event(Event::Loaded(url));
                    }
                })
                .build(&window)
                .map_err(|err| {
                    format!("WebView2 tidak bisa dibuka. Pasang WebView2 Runtime dari situs Microsoft. ({err})")
                })?;
            self.window = Some(window);
            self.webview = Some(webview);
            Ok(())
        }
    }

    fn icon() -> Option<Icon> {
        let icon = crate::theme::icon_sized(64);
        Icon::from_rgba(icon.rgba, icon.width, icon.height).ok()
    }
}

#[cfg(not(windows))]
mod child {
    use std::path::Path;
    use std::process::ExitCode;

    pub fn run(_folder: &Path, _check: bool) -> ExitCode {
        ExitCode::FAILURE
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_child_outcome() {
        let signed = read_outcome("BFTX-SESI [[\"SAPISID\",\"kunci/abc\"],[\"PREF\",\"hl=id\"]]\n");
        let SignIn::Signed(session) = signed else { panic!("seharusnya masuk") };
        assert_eq!(session.cookie_header(), "SAPISID=kunci/abc; PREF=hl=id");

        assert!(matches!(read_outcome(""), SignIn::Cancelled), "jendela ditutup");
        assert!(matches!(read_outcome("BFTX-SESI [[\"PREF\",\"hl=id\"]]"), SignIn::Failed(_)), "tanpa SAPISID");
        assert!(matches!(read_outcome("BFTX-SESI bukan json"), SignIn::Failed(_)));
        let SignIn::Failed(detail) = read_outcome("BFTX-GALAT WebView2 tidak bisa dibuka.\n") else {
            panic!("seharusnya gagal")
        };
        assert_eq!(detail, "WebView2 tidak bisa dibuka.");
    }

    #[test]
    fn only_youtube_pages_end_the_sign_in() {
        for url in ["https://music.youtube.com", "https://music.youtube.com/", "https://www.youtube.com/?app=desktop"] {
            assert!(is_youtube(url), "{url}");
        }
        for url in [
            "https://accounts.google.com/v3/signin/identifier",
            "http://music.youtube.com/",
            "https://youtube.com.contoh.net/",
            "https://contoh.net/?next=https://music.youtube.com",
        ] {
            assert!(!is_youtube(url), "{url}");
        }
    }

    #[test]
    fn child_lines_stay_on_one_line() {
        assert_eq!(one_line("satu\r\ndua  tiga\n"), "satu dua tiga");
    }
}
