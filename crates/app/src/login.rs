//! Masuk dengan akun Google, dengan cara yang sama seperti Aeri: halaman
//! masuk Google sendiri dibuka di jendela WebView2 (mesin Edge bawaan
//! Windows), lalu kuki sesi youtube.com diambil setelah alur masuknya
//! selesai. Aplikasi ini tidak pernah melihat kata sandi.
//!
//! Alur itu berakhir di music.youtube.com, tetapi halamannya sendiri tidak
//! dibuka: begitu Google mengantar ke sana, kukinya dibaca dan jendelanya
//! ditutup. Halaman YouTube Music yang terbuka langsung mengganti sebagian
//! kuki sesinya, jadi kuki yang dibaca sesaat setelah halaman itu terbuka
//! bisa sudah diganti server dan tidak dikenali lagi.
//!
//! Jendela itu berjalan di proses anak, `bftx-musik.exe --masuk-google
//! <folder>`, karena satu proses tidak bisa menjalankan dua putaran jendela
//! winit. Proses anak menulis hasilnya sebagai satu baris ke keluaran
//! standarnya sebelum WebView2 ditutup. Kalau ia berakhir tanpa baris itu,
//! jendelanya berhenti mendadak. Masukan standarnya pipa yang dipegang
//! aplikasi; begitu pipa itu putus, aplikasinya sudah ditutup dan jendela
//! masuknya ikut ditutup.
//!
//! Folder profil WebView2-nya sementara dan dihapus setelah selesai. Di sana
//! juga ada kuki google.com, yang tidak dipakai dan tidak disimpan aplikasi
//! ini.

use std::fs::{self, File, OpenOptions};
use std::io::{self, BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitCode, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use bftx_musik_core::account::Session;

use crate::crash;

/// Penanda di baris perintah untuk proses anak.
pub const FLAG: &str = "--masuk-google";
/// Tambahan penanda untuk pemeriksaan: jendelanya dibuka di luar layar dan
/// selesai begitu halaman masuk Google termuat. Tidak ada yang disimpan.
pub const CHECK_FLAG: &str = "--uji";

/// Awal nama folder profil WebView2 di folder sementara Windows.
const PROFILE: &str = "bftx-musik-masuk-google";
/// Berkas di folder profil yang dipegang selama foldernya dipakai.
const MARK: &str = "dipakai";
/// Jendela masuk yang sudah memberi hasil ditunggu menutup diri selama ini,
/// lalu diakhiri.
const CLOSE_LIMIT: Duration = Duration::from_secs(15);

/// Keterangan untuk jendela masuk yang berhenti mendadak.
pub const STOPPED: &str = "Jendela masuknya berhenti mendadak.";

/// Hasil jendela masuk.
pub enum SignIn {
    /// Sesi yang didapat, belum diperiksa ke YouTube Music.
    Signed(Session),
    /// Jendelanya ditutup sebelum selesai masuk.
    Cancelled,
    /// Keterangan untuk pengguna, berupa kalimat.
    Failed(String),
}

/// Hasil yang ditulis proses anak, satu baris.
#[derive(Debug, PartialEq)]
enum Told {
    Session(Vec<(String, String)>),
    /// Jendelanya ditutup pengguna.
    Closed,
    /// Hasil pemeriksaan dengan `--uji`.
    Checked(String),
    /// Keterangan untuk pengguna, berupa kalimat.
    Failed(String),
    /// Programnya panik. Isinya untuk catatan galat.
    Crashed(String),
}

impl Told {
    const SESSION: &str = "BFTX-SESI ";
    const CLOSED: &str = "BFTX-TUTUP";
    const CHECKED: &str = "BFTX-UJI ";
    const FAILED: &str = "BFTX-GALAT ";
    const CRASHED: &str = "BFTX-PANIK ";

    #[cfg_attr(not(windows), allow(dead_code))]
    fn line(&self) -> String {
        match self {
            Told::Session(cookies) => {
                format!("{}{}", Told::SESSION, serde_json::to_string(cookies).unwrap_or_default())
            }
            Told::Closed => Told::CLOSED.to_owned(),
            Told::Checked(text) => format!("{}{}", Told::CHECKED, one_line(text)),
            Told::Failed(text) => format!("{}{}", Told::FAILED, one_line(text)),
            Told::Crashed(text) => format!("{}{}", Told::CRASHED, one_line(text)),
        }
    }

    /// Hasil di sebuah baris. `None` kalau bukan baris hasil.
    fn read(line: &str) -> Option<Told> {
        let line = line.trim_end();
        let after = |prefix: &str| line.strip_prefix(prefix).map(str::to_owned);
        if line == Told::CLOSED {
            return Some(Told::Closed);
        }
        after(Told::SESSION)
            .map(|json| Told::Session(serde_json::from_str(&json).unwrap_or_default()))
            .or_else(|| after(Told::CHECKED).map(Told::Checked))
            .or_else(|| after(Told::FAILED).map(Told::Failed))
            .or_else(|| after(Told::CRASHED).map(Told::Crashed))
    }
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
///
/// Fungsi ini kembali begitu hasilnya ada. WebView2 ditutup dan profilnya
/// dihapus sesudah itu.
pub fn sign_in() -> SignIn {
    match std::env::current_exe() {
        Ok(program) => sign_in_with(&program, &std::env::temp_dir()),
        Err(err) => SignIn::Failed(format!("Letak program ini tidak diketahui ({err}).")),
    }
}

/// Seperti [`sign_in`], dengan `program` sebagai proses anak dan `temporary`
/// sebagai tempat folder profilnya. Untuk pengujian.
pub fn sign_in_with(program: &Path, temporary: &Path) -> SignIn {
    let profile = match Profile::new(temporary) {
        Ok(profile) => profile,
        Err(err) => return SignIn::Failed(format!("Folder sementara untuk jendela masuk tidak bisa dibuat ({err}).")),
    };
    let mut child = match open_window(program, &profile.folder) {
        Ok(child) => child,
        Err(err) => {
            profile.remove();
            return SignIn::Failed(format!("Jendela masuknya tidak bisa dibuka ({err})."));
        }
    };
    let told = child.stdout.take().and_then(|out| {
        BufReader::new(out)
            .split(b'\n')
            .map_while(Result::ok)
            .find_map(|line| Told::read(&String::from_utf8_lossy(&line)))
    });
    let outcome = match told {
        Some(Told::Session(cookies)) => match Session::new(cookies) {
            Some(session) => SignIn::Signed(session),
            None => SignIn::Failed("Google tidak memberi sesi YouTube untuk akun ini.".to_owned()),
        },
        Some(Told::Closed | Told::Checked(_)) => SignIn::Cancelled,
        Some(Told::Failed(detail)) => SignIn::Failed(detail),
        Some(Told::Crashed(cause)) => stopped(&cause),
        None => stopped(&match child.wait() {
            Ok(status) => format!("prosesnya berakhir tanpa hasil ({status})"),
            Err(err) => format!("prosesnya tidak bisa ditunggu: {err}"),
        }),
    };
    let _ = thread::Builder::new().name("bftx-musik-tutup-masuk".to_owned()).spawn(move || {
        wait_until_closed(child);
        profile.remove();
    });
    outcome
}

/// Mencatat jendela masuk yang berhenti mendadak karena `cause`.
fn stopped(cause: &str) -> SignIn {
    crash::note("Jendela masuk Google berhenti mendadak", cause);
    SignIn::Failed(STOPPED.to_owned())
}

/// Menghapus folder profil sisa jendela masuk yang terputus, misalnya karena
/// komputernya dimatikan selagi jendela itu terbuka. Yang sedang dipakai
/// dibiarkan.
pub fn clean_leftovers() {
    let _ =
        thread::Builder::new().name("bftx-musik-bersih".to_owned()).spawn(|| remove_leftovers(&std::env::temp_dir()));
}

fn remove_leftovers(temporary: &Path) {
    for entry in fs::read_dir(temporary).into_iter().flatten().flatten() {
        let name = entry.file_name();
        let rest = name.to_str().and_then(|name| name.strip_prefix(PROFILE));
        // Versi 0.5.0 dan sebelumnya memakai nama itu tanpa nomor.
        if rest.is_some_and(|rest| rest.is_empty() || rest.starts_with('-')) && !in_use(&entry.path()) {
            remove_folder(&entry.path());
        }
    }
}

/// Folder profil untuk satu kali masuk.
struct Profile {
    folder: PathBuf,
    /// Dipegang selama foldernya dipakai, supaya aplikasi lain yang baru
    /// dibuka tidak menghapusnya.
    mark: File,
}

impl Profile {
    /// Folder baru di `temporary`. Tiap kali masuk memakai folder sendiri,
    /// karena WebView2 dari jendela sebelumnya bisa masih menutup diri.
    fn new(temporary: &Path) -> io::Result<Profile> {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        loop {
            let number = NEXT.fetch_add(1, Ordering::Relaxed);
            let folder = temporary.join(format!("{PROFILE}-{}-{number}", std::process::id()));
            match fs::create_dir(&folder) {
                Err(err) if err.kind() == io::ErrorKind::AlreadyExists => {}
                made => {
                    made?;
                    let mark = hold(&folder.join(MARK))?;
                    return Ok(Profile { folder, mark });
                }
            }
        }
    }

    fn remove(self) {
        drop(self.mark);
        remove_folder(&self.folder);
    }
}

/// Membuat `file` dan memegangnya. Selama itu program lain tidak bisa
/// membukanya.
fn hold(file: &Path) -> io::Result<File> {
    let mut options = OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(windows)]
    std::os::windows::fs::OpenOptionsExt::share_mode(&mut options, 0);
    options.open(file)
}

/// Benar kalau profil di `folder` masih dipegang aplikasi lain atau WebView2.
fn in_use(folder: &Path) -> bool {
    [folder.join(MARK), folder.join("EBWebView").join("lockfile")]
        .iter()
        .any(|file| OpenOptions::new().write(true).open(file).is_err_and(|err| err.kind() != io::ErrorKind::NotFound))
}

/// Menghapus folder profil. Proses WebView2 masih memegang berkasnya sesaat
/// setelah jendelanya tertutup, jadi dicoba beberapa kali.
fn remove_folder(folder: &Path) {
    for _ in 0..24 {
        if !folder.exists() || fs::remove_dir_all(folder).is_ok() {
            return;
        }
        thread::sleep(Duration::from_millis(250));
    }
}

/// Menjalankan `program` sebagai proses anak.
fn open_window(program: &Path, folder: &Path) -> io::Result<Child> {
    let mut command = Command::new(program);
    command.arg(FLAG).arg(folder);
    command.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // Tanpa jendela konsol, juga untuk build pengembangan.
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    command.spawn()
}

/// Menunggu proses anak selesai menutup diri.
fn wait_until_closed(mut child: Child) {
    // Tanda untuk jendela yang masih terbuka supaya menutup diri.
    drop(child.stdin.take());
    let started = Instant::now();
    while started.elapsed() < CLOSE_LIMIT {
        match child.try_wait() {
            Ok(None) => thread::sleep(Duration::from_millis(100)),
            _ => return,
        }
    }
    let _ = child.kill();
    let _ = child.wait();
}

/// Satu baris tanpa pindah baris, untuk keluaran proses anak.
fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Halaman masuk Google. Alamatnya sama dengan tombol Masuk di
/// music.youtube.com: setelah masuk, Google membuka youtube.com untuk
/// memasang kukinya, lalu music.youtube.com.
#[cfg_attr(not(windows), allow(dead_code))]
const SIGN_IN_URL: &str = "https://accounts.google.com/ServiceLogin?ltmpl=music&service=youtube&uilel=3&passive=true&continue=https%3A%2F%2Fwww.youtube.com%2Fsignin%3Faction_handle_signin%3Dtrue%26app%3Ddesktop%26hl%3Did%26next%3Dhttps%253A%252F%252Fmusic.youtube.com%252F&hl=id";

/// Halaman di jendela masuk, menurut perannya dalam alur masuk.
#[cfg_attr(not(windows), allow(dead_code))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Stop {
    /// Halaman masuk Google.
    Google,
    /// Ujung alurnya.
    Music,
    /// Beranda www.youtube.com. Google kadang berhenti di sini.
    YouTubeHome,
    /// Halaman lain: halaman antara yang meneruskan sendiri, pilihan kanal,
    /// atau pertanyaan lain dari Google yang dijawab pengguna.
    Other,
}

#[cfg_attr(not(windows), allow(dead_code))]
impl Stop {
    fn of(url: &str) -> Stop {
        let Some(rest) = url.strip_prefix("https://") else { return Stop::Other };
        let (host, rest) = rest.split_at(rest.find(['/', '?', '#']).unwrap_or(rest.len()));
        let path = rest.split(['?', '#']).next().unwrap_or("");
        match host {
            "accounts.google.com" => Stop::Google,
            "music.youtube.com" => Stop::Music,
            "www.youtube.com" | "youtube.com" if matches!(path, "" | "/") => Stop::YouTubeHome,
            _ => Stop::Other,
        }
    }
}

/// Pintu ke halaman YouTube Music.
#[cfg_attr(not(windows), allow(dead_code))]
#[derive(Default)]
struct Gate {
    open: std::cell::Cell<bool>,
}

#[cfg_attr(not(windows), allow(dead_code))]
impl Gate {
    /// Benar kalau `url` boleh dibuka. YouTube Music ditahan selama pintunya
    /// tertutup, dan pintunya tertutup lagi tiap kali alurnya mulai dari awal.
    fn lets(&self, url: &str) -> bool {
        match Stop::of(url) {
            Stop::Google => {
                self.open.set(false);
                true
            }
            Stop::Music => self.open.get(),
            Stop::YouTubeHome | Stop::Other => true,
        }
    }
}

#[cfg(windows)]
mod child {
    //! Jendela masuk di proses anak.

    use std::cell::Cell;
    use std::io::{Read, Write};
    use std::os::windows::io::AsRawHandle;
    use std::path::{Path, PathBuf};
    use std::process::ExitCode;
    use std::rc::Rc;
    use std::sync::mpsc::{self, RecvTimeoutError};
    use std::thread;
    use std::time::Duration;

    use bftx_musik_core::account::Session;
    use webview2_com::Microsoft::Web::WebView2::Win32::{
        COREWEBVIEW2_PROCESS_FAILED_KIND, COREWEBVIEW2_PROCESS_FAILED_KIND_BROWSER_PROCESS_EXITED,
        COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED, COREWEBVIEW2_WEB_ERROR_STATUS,
        COREWEBVIEW2_WEB_ERROR_STATUS_CERTIFICATE_COMMON_NAME_IS_INCORRECT,
        COREWEBVIEW2_WEB_ERROR_STATUS_CERTIFICATE_EXPIRED, COREWEBVIEW2_WEB_ERROR_STATUS_CERTIFICATE_IS_INVALID,
        COREWEBVIEW2_WEB_ERROR_STATUS_CERTIFICATE_REVOKED,
        COREWEBVIEW2_WEB_ERROR_STATUS_CLIENT_CERTIFICATE_CONTAINS_ERRORS,
        COREWEBVIEW2_WEB_ERROR_STATUS_OPERATION_CANCELED, COREWEBVIEW2_WEB_ERROR_STATUS_REDIRECT_FAILED,
        COREWEBVIEW2_WEB_ERROR_STATUS_VALID_AUTHENTICATION_CREDENTIALS_REQUIRED,
        COREWEBVIEW2_WEB_ERROR_STATUS_VALID_PROXY_AUTHENTICATION_REQUIRED, ICoreWebView2,
        ICoreWebView2NavigationCompletedEventArgs, ICoreWebView2NavigationCompletedEventArgs2,
    };
    use webview2_com::{
        NavigationCompletedEventHandler, NavigationStartingEventHandler, ProcessFailedEventHandler, take_pwstr,
    };
    use windows::Win32::Foundation::HANDLE;
    use windows::Win32::Storage::FileSystem::{FILE_TYPE_PIPE, GetFileType};
    use windows::core::{BOOL, Interface, PWSTR};
    use winit::application::ApplicationHandler;
    use winit::dpi::{LogicalSize, PhysicalPosition};
    use winit::event::WindowEvent;
    use winit::event_loop::{ActiveEventLoop, EventLoop, EventLoopProxy};
    use winit::platform::windows::WindowAttributesExtWindows;
    use winit::window::{Icon, Window, WindowId};
    use wry::{WebContext, WebView, WebViewBuilder, WebViewExtWindows};

    use super::{Gate, SIGN_IN_URL, Stop, Told, crash};

    /// Ujung alur masuk. Kuki yang diambil adalah kuki yang dikirim ke sini.
    const MUSIC: &str = "https://music.youtube.com/";
    /// Kalau kuki sesinya belum lengkap di ujung alurnya, YouTube Music
    /// dibuka dan kukinya diperiksa lagi sesering dan sebanyak ini.
    const LOOK_EVERY: Duration = Duration::from_millis(500);
    const LOOKS: u32 = 12;
    /// Beranda YouTube diteruskan ke YouTube Music setelah selama ini, supaya
    /// halamannya selesai memperbarui kukinya.
    const HOME_WAIT: Duration = Duration::from_secs(3);
    /// Jeda, dalam detik, sebelum halaman yang gagal dimuat dicoba lagi.
    /// Sesudah itu halamannya dibiarkan, supaya halaman yang selalu dianggap
    /// gagal tidak terus dimuat ulang selagi dipakai.
    const RETRY_WAITS: [u64; 7] = [1, 2, 4, 8, 15, 30, 60];
    /// Proses WebView2 yang berhenti dipulihkan paling banyak sekian kali.
    const REPAIRS: u32 = 4;
    /// WebView2 yang belum menjawab selama ini dianggap macet.
    const ANSWER_LIMIT: Duration = Duration::from_secs(20);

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
        /// Google mengantar ke YouTube Music. Halamannya tidak dibuka.
        Arrived,
        /// Sebuah halaman selesai dimuat di jendela utama WebView.
        Loaded(String),
        /// Halaman nomor sekian gagal dimuat karena sambungan atau servernya.
        Lost(u64),
        /// Proses WebView2 berhenti: seluruhnya, atau hanya yang menampilkan
        /// halamannya.
        Broken { whole: bool },
        /// Waktunya menjalankan yang dijadwalkan di halaman nomor sekian.
        Due(u64, Later),
        /// Aplikasi yang membuka jendela ini sudah ditutup.
        Alone,
        /// Jawaban pemeriksaan halaman masuk, berbentuk JSON dari `INSPECT`.
        Inspected(String),
        /// Saatnya memeriksa halaman masuk lagi.
        Recheck,
        /// Waktu pemeriksaan habis.
        TimedOut,
    }

    /// Yang bisa dijadwalkan.
    #[derive(Clone, Copy)]
    enum Later {
        /// Memuat ulang halamannya.
        Reload,
        /// Pergi ke YouTube Music.
        Enter,
        /// Memeriksa lagi kuki sesinya.
        Look,
        /// Membuat WebView yang baru.
        Rebuild,
    }

    /// Halaman yang sedang dibuka di jendela utama WebView.
    #[derive(Default)]
    struct Page {
        /// Naik tiap kali alamatnya berganti. Yang datang terlambat dari
        /// halaman sebelumnya dilewati.
        number: Cell<u64>,
        /// Nomor WebView2 untuk perpindahan ke halaman ini, nol kalau ditahan
        /// di pintunya. Pengalihan di tengahnya memakai nomor yang sama.
        navigation: Cell<u64>,
    }

    /// Keadaan jendela masuk. Urutan isiannya juga urutan penutupannya:
    /// WebView lebih dulu, lalu jendelanya.
    struct Login {
        webview: Option<WebView>,
        window: Option<Window>,
        context: Option<WebContext>,
        folder: PathBuf,
        gate: Rc<Gate>,
        page: Rc<Page>,
        /// Pemeriksaan kuki sejak YouTube Music dibuka.
        looks: u32,
        /// Percobaan ulang sejak halaman terakhir yang berhasil dimuat.
        retries: usize,
        /// Pemulihan proses WebView2 sejak jendelanya dibuka.
        repairs: u32,
        /// Sebab kuki terakhir kali tidak bisa dibaca.
        unread: Option<String>,
        check: bool,
        /// Pemeriksaan halaman masuk yang sudah dijalankan.
        rounds: u32,
        proxy: EventLoopProxy<Event>,
        told: bool,
        code: u8,
    }

    pub fn run(folder: &Path, check: bool) -> ExitCode {
        std::panic::set_hook(Box::new(|info| {
            let cause = info.payload_as_str().unwrap_or("panik tanpa keterangan");
            let place = info.location().map(|at| format!(" di {}:{}", crash::short_path(at.file()), at.line()));
            tell(&Told::Crashed(format!("{cause}{}", place.unwrap_or_default())));
        }));
        let event_loop = match EventLoop::<Event>::with_user_event().build() {
            Ok(event_loop) => event_loop,
            Err(err) => return failed(format!("Jendela masuknya tidak bisa dibuat ({err}).")),
        };
        let proxy = event_loop.create_proxy();
        if check {
            after(CHECK_TIMEOUT, proxy.clone(), Event::TimedOut);
        } else {
            watch_parent(proxy.clone());
        }
        let mut login = Login {
            webview: None,
            window: None,
            context: None,
            folder: folder.to_path_buf(),
            gate: Rc::default(),
            page: Rc::default(),
            looks: 0,
            retries: 0,
            repairs: 0,
            unread: None,
            check,
            rounds: 0,
            proxy,
            told: false,
            code: 1,
        };
        let ran = event_loop.run_app(&mut login);
        login.webview = None;
        login.window = None;
        match ran {
            Err(err) if !login.told => failed(format!("Jendela masuknya berhenti ({err}).")),
            _ => ExitCode::from(login.code),
        }
    }

    /// Menulis satu hasil ke keluaran standar. Aplikasi hanya membaca yang
    /// pertama.
    fn tell(told: &Told) {
        let mut out = std::io::stdout().lock();
        let _ = writeln!(out, "{}", told.line());
        let _ = out.flush();
    }

    fn failed(detail: String) -> ExitCode {
        tell(&Told::Failed(detail));
        ExitCode::from(2)
    }

    /// Mengirim `event` ke putaran jendela setelah `wait`.
    fn after(wait: Duration, proxy: EventLoopProxy<Event>, event: Event) {
        let _ = thread::Builder::new().name("bftx-musik-tunda".to_owned()).spawn(move || {
            thread::sleep(wait);
            let _ = proxy.send_event(event);
        });
    }

    /// Memberi tahu putaran jendela begitu aplikasi yang memegang ujung lain
    /// masukan standar ditutup. Versi 0.5.0 dan sebelumnya membuka jendela ini
    /// tanpa pipa, dan bisa masih berjalan setelah exe-nya diganti versi ini.
    fn watch_parent(proxy: EventLoopProxy<Event>) {
        // Aman: hanya menanyakan jenis masukannya.
        let kind = unsafe { GetFileType(HANDLE(std::io::stdin().as_raw_handle())) };
        if kind != FILE_TYPE_PIPE {
            return;
        }
        let _ = thread::Builder::new().name("bftx-musik-induk".to_owned()).spawn(move || {
            while matches!(std::io::stdin().read(&mut [0; 16]), Ok(1..)) {}
            let _ = proxy.send_event(Event::Alone);
        });
    }

    /// Menjalankan `work`, yang menunggu jawaban WebView2. Kalau WebView2
    /// macet, prosesnya diakhiri supaya jendelanya tidak ikut macet.
    fn answered<T>(work: impl FnOnce() -> T) -> T {
        let (finished, waiting) = mpsc::channel::<()>();
        let _ = thread::Builder::new().name("bftx-musik-batas".to_owned()).spawn(move || {
            if waiting.recv_timeout(ANSWER_LIMIT) == Err(RecvTimeoutError::Timeout) {
                tell(&Told::Failed("WebView2, mesin yang menampilkan halaman masuk, tidak menjawab.".to_owned()));
                std::process::exit(2);
            }
        });
        let answer = work();
        drop(finished);
        answer
    }

    impl ApplicationHandler<Event> for Login {
        fn resumed(&mut self, event_loop: &ActiveEventLoop) {
            if self.window.is_some() {
                return;
            }
            if let Err(detail) = self.open(event_loop) {
                self.finish(event_loop, Told::Failed(detail));
            }
        }

        fn window_event(&mut self, event_loop: &ActiveEventLoop, _window: WindowId, event: WindowEvent) {
            if matches!(event, WindowEvent::CloseRequested) {
                self.hide();
                // Masuknya bisa sudah selesai, tetapi Google masih menampilkan
                // halaman lain.
                let session = self.session().filter(|session| !self.check && session.is_complete());
                self.finish(event_loop, session.map_or(Told::Closed, told));
            }
        }

        fn user_event(&mut self, event_loop: &ActiveEventLoop, event: Event) {
            if self.told {
                return;
            }
            match event {
                Event::Arrived => self.arrived(event_loop),
                Event::Loaded(url) => self.loaded(event_loop, &url),
                Event::Lost(page) if page == self.page.number.get() => {
                    if let Some(&wait) = RETRY_WAITS.get(self.retries) {
                        self.retries += 1;
                        self.later(Duration::from_secs(wait), Later::Reload);
                    }
                }
                Event::Broken { whole } => self.repair(event_loop, whole),
                Event::Due(page, later) if page == self.page.number.get() => self.due(event_loop, later),
                Event::Lost(_) | Event::Due(..) => {}
                Event::Alone => self.finish(event_loop, Told::Closed),
                Event::Inspected(answer) => self.inspected(event_loop, &answer),
                Event::Recheck => self.inspect(event_loop),
                Event::TimedOut => {
                    let detail = "Halaman masuk Google tidak termuat dalam 60 detik.".to_owned();
                    self.finish(event_loop, Told::Failed(detail));
                }
            }
        }
    }

    /// Hasil untuk sesi yang didapat.
    fn told(session: Session) -> Told {
        Told::Session(session.cookies().to_vec())
    }

    impl Login {
        /// Melaporkan hasilnya, lalu menutup jendelanya. Laporannya lebih dulu,
        /// supaya tidak hilang kalau WebView2 bermasalah saat ditutup.
        fn finish(&mut self, event_loop: &ActiveEventLoop, told: Told) {
            if !self.told {
                self.told = true;
                self.code = match told {
                    Told::Session(_) | Told::Checked(_) => 0,
                    Told::Closed => 1,
                    Told::Failed(_) | Told::Crashed(_) => 2,
                };
                tell(&told);
            }
            self.hide();
            event_loop.exit();
        }

        fn hide(&self) {
            if let Some(window) = &self.window {
                window.set_visible(false);
            }
        }

        /// Menjadwalkan `later` untuk halaman yang sekarang.
        fn later(&self, wait: Duration, later: Later) {
            after(wait, self.proxy.clone(), Event::Due(self.page.number.get(), later));
        }

        fn due(&mut self, event_loop: &ActiveEventLoop, later: Later) {
            match later {
                Later::Reload => self.reload(),
                Later::Enter => self.go(|webview| webview.load_url(MUSIC)),
                Later::Look => self.look(event_loop),
                Later::Rebuild => self.rebuild(event_loop),
            }
        }

        /// Memuat ulang halamannya. Kalau belum ada halaman yang sempat
        /// tampil, masuknya dimulai dari awal.
        fn reload(&self) {
            self.go(|webview| match webview.url() {
                Ok(url) if url.starts_with("https:") => webview.reload(),
                _ => webview.load_url(SIGN_IN_URL),
            });
        }

        fn go(&self, to: impl FnOnce(&WebView) -> wry::Result<()>) {
            if let Some(webview) = &self.webview {
                // Yang gagal di sini diberitahukan lewat proses yang berhenti.
                let _ = to(webview);
            }
        }

        /// Sesi dari kuki yang sekarang dikirim ke YouTube Music. `None` kalau
        /// penggunanya belum masuk.
        fn session(&mut self) -> Option<Session> {
            let webview = self.webview.as_ref()?;
            match answered(|| webview.cookies_for_url(MUSIC)) {
                Ok(cookies) => {
                    self.unread = None;
                    let pair = |cookie: &wry::cookie::Cookie| (cookie.name().to_owned(), cookie.value().to_owned());
                    Session::new(cookies.iter().map(pair).collect())
                }
                Err(err) => {
                    self.unread = Some(err.to_string());
                    None
                }
            }
        }

        /// Google mengantar ke YouTube Music. Kalau kukinya sudah lengkap,
        /// masuknya selesai. Kalau belum, YouTube Music dibuka supaya
        /// melengkapinya, atau supaya pengguna yang belum masuk bisa masuk
        /// dari sana.
        fn arrived(&mut self, event_loop: &ActiveEventLoop) {
            match self.session().filter(Session::is_complete) {
                Some(session) => self.finish(event_loop, told(session)),
                None => {
                    self.gate.open.set(true);
                    self.looks = 0;
                    self.go(|webview| webview.load_url(MUSIC));
                }
            }
        }

        fn loaded(&mut self, event_loop: &ActiveEventLoop, url: &str) {
            self.retries = 0;
            if self.check {
                if Stop::of(url) == Stop::Google && self.rounds == 0 {
                    self.inspect(event_loop);
                }
                return;
            }
            match Stop::of(url) {
                Stop::Music => self.look(event_loop),
                Stop::YouTubeHome if self.session().is_some() => self.later(HOME_WAIT, Later::Enter),
                Stop::YouTubeHome | Stop::Google | Stop::Other => {}
            }
        }

        /// Memeriksa kuki sesinya selagi YouTube Music terbuka.
        fn look(&mut self, event_loop: &ActiveEventLoop) {
            let session = self.session();
            self.looks += 1;
            match session {
                Some(session) if session.is_complete() || self.looks >= LOOKS => {
                    self.finish(event_loop, told(session));
                }
                _ if self.looks < LOOKS => self.later(LOOK_EVERY, Later::Look),
                _ => {
                    if let Some(err) = self.unread.take() {
                        self.finish(event_loop, Told::Failed(format!("Kuki sesinya tidak bisa dibaca ({err}).")));
                    }
                    // Selain itu penggunanya belum masuk, dan jendelanya
                    // tetap terbuka.
                }
            }
        }

        /// Memulihkan halamannya setelah proses WebView2 berhenti.
        fn repair(&mut self, event_loop: &ActiveEventLoop, whole: bool) {
            self.repairs += 1;
            if self.repairs > REPAIRS {
                let detail = "WebView2, mesin yang menampilkan halaman masuk, berhenti berkali-kali.".to_owned();
                self.finish(event_loop, Told::Failed(detail));
            } else if whole {
                self.rebuild(event_loop);
            } else {
                self.reload();
            }
        }

        fn rebuild(&mut self, event_loop: &ActiveEventLoop) {
            self.webview = None;
            if let Err(detail) = self.show_page() {
                self.repairs += 1;
                if self.repairs > REPAIRS {
                    self.finish(event_loop, Told::Failed(detail));
                } else {
                    // Proses yang lama bisa masih melepas folder profilnya.
                    self.later(Duration::from_secs(1), Later::Rebuild);
                }
            }
        }

        /// Pemeriksaan: meminta isi halaman yang sedang tampil.
        fn inspect(&mut self, event_loop: &ActiveEventLoop) {
            let Some(webview) = &self.webview else { return };
            self.rounds += 1;
            let proxy = self.proxy.clone();
            let asked = webview.evaluate_script_with_callback(INSPECT, move |answer| {
                let _ = proxy.send_event(Event::Inspected(answer));
            });
            if let Err(err) = asked {
                self.finish(event_loop, Told::Failed(format!("Halaman masuk tidak bisa diperiksa ({err}).")));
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
                after(Duration::from_millis(500), self.proxy.clone(), Event::Recheck);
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
            let checked = format!(
                "{form} setelah {} kali periksa; halaman {path}, judul \"{title}\"; {cookies} kuki terbaca",
                self.rounds
            );
            self.finish(event_loop, Told::Checked(checked));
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
                .map_err(|err| format!("Jendela masuknya tidak bisa dibuat ({err})."))?;
            self.window = Some(window);
            self.show_page()
        }

        /// Membuat WebView di jendelanya, lalu membuka halaman masuk Google.
        fn show_page(&mut self) -> Result<(), String> {
            let Some(window) = &self.window else { return Ok(()) };
            let context = self.context.get_or_insert_with(|| WebContext::new(Some(self.folder.clone())));
            self.gate.open.set(false);
            let webview = WebViewBuilder::new_with_web_context(context).build(window).map_err(|err| {
                format!("WebView2 tidak bisa dibuka. Pasang WebView2 Runtime dari situs Microsoft. ({err})")
            })?;
            let shown = listen(&webview.webview(), &self.gate, &self.page, &self.proxy)
                .map_err(|err| err.to_string())
                .and_then(|()| webview.load_url(SIGN_IN_URL).map_err(|err| err.to_string()));
            shown.map_err(|err| format!("Halaman masuk Google tidak bisa dibuka ({err})."))?;
            self.webview = Some(webview);
            Ok(())
        }
    }

    /// Memasang pintunya, lalu meneruskan kabar halaman yang selesai atau
    /// gagal dimuat, dan proses WebView2 yang berhenti, ke putaran jendela.
    fn listen(
        webview: &ICoreWebView2,
        gate: &Rc<Gate>,
        page: &Rc<Page>,
        proxy: &EventLoopProxy<Event>,
    ) -> windows::core::Result<()> {
        let (gate, at, to) = (Rc::clone(gate), Rc::clone(page), proxy.clone());
        let starting = NavigationStartingEventHandler::create(Box::new(move |_, args| {
            let Some(args) = args else { return Ok(()) };
            let (mut url, mut navigation) = (PWSTR::null(), 0);
            // Aman: WebView2 mengisi keduanya, dan `take_pwstr` melepas
            // alamatnya.
            unsafe {
                args.NavigationId(&mut navigation)?;
                args.Uri(&mut url)?;
            }
            let lets = gate.lets(&take_pwstr(url));
            at.number.set(at.number.get() + 1);
            at.navigation.set(if lets { navigation } else { 0 });
            if !lets {
                // Aman: perpindahannya belum dimulai.
                unsafe { args.SetCancel(true)? };
                let _ = to.send_event(Event::Arrived);
            }
            Ok(())
        }));
        let (at, to) = (Rc::clone(page), proxy.clone());
        let loaded = NavigationCompletedEventHandler::create(Box::new(move |webview, args| {
            let (Some(webview), Some(args)) = (webview, args) else { return Ok(()) };
            let mut navigation = 0;
            // Aman: WebView2 hanya mengisi `navigation`.
            unsafe { args.NavigationId(&mut navigation)? };
            let event = match outcome(&args)? {
                Loading::Done => {
                    let mut url = PWSTR::null();
                    // Aman: WebView2 mengisi `url`, dan `take_pwstr` melepasnya.
                    unsafe { webview.Source(&mut url)? };
                    Event::Loaded(take_pwstr(url))
                }
                Loading::Lost if navigation == at.navigation.get() => Event::Lost(at.number.get()),
                // Yang gagal karena sudah diganti halaman lain tidak dicoba
                // lagi.
                Loading::Lost | Loading::Refused => return Ok(()),
            };
            let _ = to.send_event(event);
            Ok(())
        }));
        let to = proxy.clone();
        let broken = ProcessFailedEventHandler::create(Box::new(move |_, args| {
            let Some(args) = args else { return Ok(()) };
            let mut kind = COREWEBVIEW2_PROCESS_FAILED_KIND::default();
            // Aman: WebView2 hanya mengisi `kind`.
            unsafe { args.ProcessFailedKind(&mut kind)? };
            // Proses lain, misalnya untuk kartu grafis, dipulihkan WebView2
            // sendiri.
            let whole = kind == COREWEBVIEW2_PROCESS_FAILED_KIND_BROWSER_PROCESS_EXITED;
            if whole || kind == COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED {
                let _ = to.send_event(Event::Broken { whole });
            }
            Ok(())
        }));
        let mut token = 0;
        // Aman: dipanggil di utas jendela, tempat WebView ini dibuat.
        unsafe {
            webview.add_NavigationStarting(&starting, &mut token)?;
            webview.add_NavigationCompleted(&loaded, &mut token)?;
            webview.add_ProcessFailed(&broken, &mut token)
        }
    }

    enum Loading {
        Done,
        /// Sambungannya putus, juga di tengah halamannya, atau servernya
        /// sedang terganggu. Bisa dicoba lagi.
        Lost,
        /// Dibatalkan, ditolak servernya, atau sertifikatnya tidak dipercaya.
        /// Dicoba lagi pun sama, dan halamannya menampilkan keterangannya.
        Refused,
    }

    fn outcome(args: &ICoreWebView2NavigationCompletedEventArgs) -> windows::core::Result<Loading> {
        const SETTLED: [COREWEBVIEW2_WEB_ERROR_STATUS; 9] = [
            COREWEBVIEW2_WEB_ERROR_STATUS_CERTIFICATE_COMMON_NAME_IS_INCORRECT,
            COREWEBVIEW2_WEB_ERROR_STATUS_CERTIFICATE_EXPIRED,
            COREWEBVIEW2_WEB_ERROR_STATUS_CLIENT_CERTIFICATE_CONTAINS_ERRORS,
            COREWEBVIEW2_WEB_ERROR_STATUS_CERTIFICATE_REVOKED,
            COREWEBVIEW2_WEB_ERROR_STATUS_CERTIFICATE_IS_INVALID,
            COREWEBVIEW2_WEB_ERROR_STATUS_OPERATION_CANCELED,
            COREWEBVIEW2_WEB_ERROR_STATUS_REDIRECT_FAILED,
            COREWEBVIEW2_WEB_ERROR_STATUS_VALID_AUTHENTICATION_CREDENTIALS_REQUIRED,
            COREWEBVIEW2_WEB_ERROR_STATUS_VALID_PROXY_AUTHENTICATION_REQUIRED,
        ];
        let (mut done, mut status, mut code) = (BOOL::default(), COREWEBVIEW2_WEB_ERROR_STATUS::default(), 0);
        // Aman: WebView2 hanya mengisi ketiganya.
        unsafe {
            args.IsSuccess(&mut done)?;
            args.WebErrorStatus(&mut status)?;
            // Tidak ada di WebView2 yang lama.
            if let Ok(args) = args.cast::<ICoreWebView2NavigationCompletedEventArgs2>() {
                args.HttpStatusCode(&mut code)?;
            }
        }
        Ok(match done.as_bool() {
            true => Loading::Done,
            false if SETTLED.contains(&status) || (400..500).contains(&code) => Loading::Refused,
            // Halaman yang terpotong di tengah dilaporkan sebagai galat yang
            // tidak dikenal.
            false => Loading::Lost,
        })
    }

    fn icon() -> Option<Icon> {
        let icon = crate::logo::icon(64);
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
    fn outcomes_survive_the_pipe() {
        let cookies = vec![("SAPISID".to_owned(), "kunci/abc".to_owned()), ("PREF".to_owned(), "hl=id".to_owned())];
        for told in [
            Told::Session(cookies),
            Told::Closed,
            Told::Checked("kolom email tampil".to_owned()),
            Told::Failed("WebView2 tidak bisa dibuka.".to_owned()),
            Told::Crashed("urutannya di luar daftar".to_owned()),
        ] {
            let line = told.line();
            assert_eq!(Told::read(&line), Some(told), "{line}");
            assert!(Told::read(&format!("{line}\r")).is_some(), "{line} dengan akhiran Windows");
        }
        assert_eq!(Told::read("BFTX-SESI bukan json"), Some(Told::Session(Vec::new())));
        assert_eq!(Told::read("catatan dari pustaka lain"), None);
        assert_eq!(Told::read(""), None);
        assert_eq!(Told::Failed("satu\r\ndua  tiga\n".to_owned()).line(), "BFTX-GALAT satu dua tiga");
    }

    #[test]
    fn pages_on_the_way() {
        for (url, stop) in [
            ("https://accounts.google.com/v3/signin/identifier?continue=https://music.youtube.com/", Stop::Google),
            ("https://music.youtube.com", Stop::Music),
            ("https://music.youtube.com/?cbrd=1", Stop::Music),
            ("https://www.youtube.com/?app=desktop&hl=id", Stop::YouTubeHome),
            ("https://www.youtube.com#", Stop::YouTubeHome),
            ("https://www.youtube.com/signin?action_handle_signin=true", Stop::Other),
            ("https://www.youtube.com/channel_switcher", Stop::Other),
            ("https://accounts.youtube.com/accounts/SetSID", Stop::Other),
            ("http://music.youtube.com/", Stop::Other),
            ("https://music.youtube.com.contoh.net/", Stop::Other),
            ("https://contoh.net/?next=https://music.youtube.com/", Stop::Other),
            ("about:blank", Stop::Other),
        ] {
            assert_eq!(Stop::of(url), stop, "{url}");
        }
    }

    #[test]
    fn youtube_music_stays_behind_the_gate() {
        let gate = Gate::default();
        assert!(gate.lets(SIGN_IN_URL));
        assert!(gate.lets("https://accounts.youtube.com/accounts/SetSID"));
        assert!(gate.lets("https://www.youtube.com/signin?next=https%3A%2F%2Fmusic.youtube.com%2F"));
        assert!(!gate.lets("https://music.youtube.com/"), "kukinya dibaca sebelum halaman ini terbuka");
        gate.open.set(true);
        assert!(gate.lets("https://music.youtube.com/"));
        assert!(gate.lets("https://music.youtube.com/?cbrd=1"));
        // Pengguna memilih Masuk di YouTube Music: alurnya mulai lagi.
        assert!(gate.lets("https://accounts.google.com/ServiceLogin"));
        assert!(!gate.lets("https://music.youtube.com/"));
    }

    #[cfg(windows)]
    #[test]
    fn leftover_profiles_are_removed_unless_in_use() {
        let temporary = std::env::temp_dir().join(format!("bftx-musik-uji-profil-{}", std::process::id()));
        let _ = fs::remove_dir_all(&temporary);
        fs::create_dir_all(&temporary).unwrap();
        let make = |name: &str| {
            let folder = temporary.join(name);
            fs::create_dir_all(folder.join("EBWebView")).unwrap();
            folder
        };
        let old = make(PROFILE);
        let crashed = make(&format!("{PROFILE}-12-0"));
        fs::write(crashed.join(MARK), "").unwrap();
        let someone_elses = make("bftx-musik-masuk-googleapis");
        let closing = make(&format!("{PROFILE}-12-1"));
        let lock = hold(&closing.join("EBWebView").join("lockfile")).unwrap();
        let first = Profile::new(&temporary).unwrap();
        let second = Profile::new(&temporary).unwrap();
        assert_ne!(first.folder, second.folder);

        remove_leftovers(&temporary);
        assert!(!old.exists() && !crashed.exists());
        assert!(someone_elses.exists());
        assert!(closing.exists(), "WebView2-nya masih menutup diri");
        assert!(first.folder.exists() && second.folder.exists());

        drop(lock);
        let left = second.folder.clone();
        first.remove();
        second.remove();
        assert!(!left.exists());
        remove_leftovers(&temporary);
        assert!(!closing.exists());
        let _ = fs::remove_dir_all(&temporary);
    }
}
