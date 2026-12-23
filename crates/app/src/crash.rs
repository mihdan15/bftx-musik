//! Pesan dan catatan kalau aplikasi gagal dibuka atau berhenti mendadak.
//!
//! Aplikasi ini tidak punya jendela konsol, jadi galat yang menghentikannya
//! tidak terlihat di mana pun. Di sini galat itu dicatat ke `galat.txt` di
//! folder data, lalu muncul pesan dengan tombol untuk membuka aplikasi lagi.
//! Catatannya tetap di komputer ini. Alamat web dan nama folder pengguna
//! dihapus dari isinya, supaya aman dilampirkan ke laporan.
//!
//! Yang dicatat: jendela yang tidak bisa dibuat, panik di kode Rust, galat
//! Windows seperti akses memori yang salah di driver kartu grafis, dan kartu
//! grafis yang terputus. Panik yang ditangkap, atau yang terjadi di utas yang
//! hanya memuat sesuatu, dicatat tanpa pesan karena aplikasinya tetap jalan.
//!
//! Pesannya ditampilkan proses baru, `bftx-musik.exe --galat <macam>
//! <letak catatan>`, supaya proses yang bermasalah langsung berakhir dan
//! melepas folder datanya.

use std::fs::{self, OpenOptions};
use std::io::Write as _;
use std::panic::PanicHookInfo;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard, OnceLock};
use std::thread::{self, ThreadId};

use bftx_musik_core::{guard, player, update};

use crate::dialog::{self, Message};
use crate::store::Store;
use crate::{single, tray, window};

/// Penanda di baris perintah untuk proses yang menampilkan pesan.
pub const FLAG: &str = "--galat";
/// Catatan di folder data.
pub const LOG: &str = "galat.txt";
/// Catatan yang lebih besar dari ini disisihkan, dan catatan baru dimulai.
const LOG_LIMIT: u64 = 256 * 1024;
/// Tempat melaporkan galat.
const REPORTS: &str = "github.com/mihdan15/bftx-musik/issues";
/// Musiknya berhenti kalau salah satu utas ini berhenti: pengendali pemutar,
/// dan utas suara milik cpal yang juga mendekode lagunya.
const ESSENTIAL: [&str; 2] = [player::THREAD, "cpal_wasapi_out"];
/// Panjang pesan galat yang dicatat, dalam huruf.
const CAUSE_LIMIT: usize = 4000;

/// Yang perlu diketahui saat ada galat.
struct Watch {
    /// Utas jendela.
    ui: ThreadId,
    /// Folder data.
    folder: Option<PathBuf>,
}

static WATCH: OnceLock<Watch> = OnceLock::new();
/// Bingkai pertama sudah tampil.
static OPENED: AtomicBool = AtomicBool::new(false);
/// Aplikasinya sedang ditutup.
static CLOSING: AtomicBool = AtomicBool::new(false);
/// Nama kartu grafis yang dipakai.
static GRAPHICS: OnceLock<String> = OnceLock::new();
/// Keterangan dari kartu grafis yang terputus.
static LOST: Mutex<Option<String>> = Mutex::new(None);

/// Macam kegagalan, yang menentukan isi pesannya.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    /// Jendelanya tidak bisa dibuat karena kartu grafisnya tidak bisa dipakai.
    NoGraphics,
    /// Gagal karena hal lain sebelum jendelanya tampil.
    NotOpened,
    /// Berhenti selagi dipakai.
    Stopped,
    /// Berhenti karena kartu grafisnya terputus.
    GraphicsLost,
}

impl Kind {
    /// Nama tiap macam di baris perintah.
    const WORDS: [(Kind, &str); 4] = [
        (Kind::NoGraphics, "tanpa-grafis"),
        (Kind::NotOpened, "tidak-terbuka"),
        (Kind::Stopped, "berhenti"),
        (Kind::GraphicsLost, "grafis-terputus"),
    ];

    fn word(self) -> &'static str {
        Kind::WORDS.iter().find(|(kind, _)| *kind == self).map_or("", |(_, word)| word)
    }

    fn from_word(word: &str) -> Option<Kind> {
        Kind::WORDS.iter().find(|(_, known)| *known == word).map(|(kind, _)| *kind)
    }

    /// Macam kegagalan pada saat ini, kalau sebabnya bukan jendela yang tidak
    /// bisa dibuat.
    fn now() -> Kind {
        if lost().is_some() {
            Kind::GraphicsLost
        } else if OPENED.load(Ordering::Relaxed) {
            Kind::Stopped
        } else {
            Kind::NotOpened
        }
    }

    fn title(self) -> &'static str {
        match self {
            Kind::NoGraphics | Kind::NotOpened => "BFTX Musik tidak bisa dibuka",
            Kind::Stopped => "BFTX Musik berhenti mendadak",
            Kind::GraphicsLost => "BFTX Musik berhenti karena kartu grafisnya terputus",
        }
    }

    fn text(self, logged: bool) -> String {
        let report = if logged {
            format!("Penyebabnya sudah dicatat. Kalau terulang, kirim catatannya lewat {REPORTS}.")
        } else {
            format!("Kalau terulang, laporkan lewat {REPORTS}.")
        };
        match self {
            Kind::NoGraphics => format!(
                "Kartu grafis komputer ini tidak bisa dipakai untuk menampilkan jendelanya. \
                 Perbarui driver kartu grafisnya, lalu coba lagi.\n\n{report}"
            ),
            Kind::NotOpened => report,
            Kind::Stopped => format!("Antrean terakhir muncul lagi saat dibuka.\n\n{report}"),
            Kind::GraphicsLost => "Ini terjadi kalau driver kartu grafis diperbarui atau dimulai ulang oleh Windows. \
                                   Antrean terakhir muncul lagi saat dibuka."
                .to_owned(),
        }
    }

    /// Tombol untuk membuka aplikasi lagi.
    fn again(self) -> &'static str {
        match self {
            Kind::NoGraphics | Kind::NotOpened => "Coba lagi",
            Kind::Stopped | Kind::GraphicsLost => "Buka lagi",
        }
    }
}

/// Menampilkan pesan galat kalau program ini dipanggil untuk itu. `None` kalau
/// bukan.
pub fn run_if_asked() -> Option<ExitCode> {
    let mut args = std::env::args_os().skip(1);
    if args.next()?.to_str() != Some(FLAG) {
        return None;
    }
    let Some(kind) = args.next().and_then(|word| Kind::from_word(word.to_str()?)) else {
        return Some(ExitCode::FAILURE);
    };
    let log = args.next().map(PathBuf::from);
    if explain(kind, log.as_deref())
        && let Ok(program) = std::env::current_exe()
    {
        let _ = Command::new(program).spawn();
    }
    Some(ExitCode::SUCCESS)
}

/// Menampilkan pesan untuk kegagalan `kind` dan menunggu jawabannya. Benar
/// kalau pengguna mau membuka aplikasinya lagi.
fn explain(kind: Kind, log: Option<&Path>) -> bool {
    let text = kind.text(log.is_some());
    let mut buttons = vec![kind.again()];
    if log.is_some() {
        buttons.push("Lihat catatan");
    }
    buttons.push("Tutup");
    let message = Message { title: kind.title(), text: &text, buttons: &buttons };
    let answer = dialog::tell_with(&message, None, |pressed| match log {
        Some(log) if pressed == 1 => {
            let _ = Command::new("explorer").arg(log).spawn();
            true
        }
        _ => false,
    });
    answer == Some(0)
}

/// Mulai mengawasi proses ini. Dipanggil sekali dari utas jendela, sebelum
/// jendelanya dibuat.
pub fn watch(store: &Store) {
    let watch = Watch { ui: thread::current().id(), folder: store.folder().map(Path::to_path_buf) };
    if WATCH.set(watch).is_err() {
        return;
    }
    let usual = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        usual(info);
        panicked(info);
    }));
    #[cfg(windows)]
    native::watch();
}

/// Mencatat kartu grafis yang dipakai jendelanya, untuk catatan galat.
pub fn uses_graphics(card: &str) {
    let _ = GRAPHICS.set(card.to_owned());
}

/// Mencatat bahwa kartu grafisnya terputus. Aplikasinya diakhiri di bingkai
/// berikutnya.
pub fn lose_graphics(detail: String) {
    *lost() = Some(detail);
}

/// Mencatat bahwa jendelanya sudah tampil. Galat sesudahnya disebut berhenti
/// mendadak, bukan tidak bisa dibuka.
pub fn opened() {
    OPENED.store(true, Ordering::Relaxed);
}

/// Mencatat bahwa aplikasinya sedang ditutup dan datanya sudah tersimpan. Galat
/// sesudahnya, misalnya dari driver saat jendelanya dilepas, hanya dicatat.
pub fn closing() {
    CLOSING.store(true, Ordering::Relaxed);
}

/// Mencatat kegagalan `what` karena `cause` yang tidak menghentikan
/// aplikasinya. Tanpa [`watch`] tidak ada yang dicatat.
pub fn note(what: &str, cause: &str) {
    if WATCH.get().is_some() {
        let failure = Failure { what: what.to_owned(), cause: cause.to_owned(), ..Failure::default() };
        write_log(&failure.entry());
    }
}

/// Kartu grafisnya terputus. Setelah itu jendelanya tidak bisa digambar lagi.
pub fn graphics_lost() -> bool {
    lost().is_some()
}

/// Mengakhiri aplikasi yang kartu grafisnya terputus, dengan pesan.
pub fn end_without_graphics() -> ! {
    let failure = Failure { what: "Berhenti".to_owned(), ..Failure::default() };
    let log = write_log(&failure.entry());
    finish(Kind::GraphicsLost, log.as_deref(), 1)
}

/// Mencatat jendela yang tidak bisa dibuka atau berhenti karena `err`, dan
/// menampilkan pesannya.
pub fn window_failed(err: &window::Error) {
    let kind = match (Kind::now(), err) {
        (Kind::NotOpened, window::Error::Graphics(_)) => Kind::NoGraphics,
        (kind, _) => kind,
    };
    let what = if kind == Kind::Stopped { "Berhenti" } else { "Tidak bisa dibuka" };
    let failure = Failure { what: what.to_owned(), cause: err.to_string(), ..Failure::default() };
    let log = write_log(&failure.entry());
    announce(kind, log.as_deref());
}

fn lost() -> MutexGuard<'static, Option<String>> {
    LOST.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Dipanggil tiap ada panik, di utas yang panik.
fn panicked(info: &PanicHookInfo) {
    let Some(watch) = WATCH.get() else { return };
    let thread = thread::current();
    let name = thread.name().unwrap_or("tanpa nama");
    let ends = !guard::catches() && (thread.id() == watch.ui || ESSENTIAL.contains(&name));
    let failure = Failure {
        what: format!("{} di utas {name}", if ends { "Berhenti mendadak" } else { "Galat" }),
        cause: info.payload_as_str().unwrap_or("panik tanpa keterangan").to_owned(),
        place: info.location().map(|at| format!("{}:{}:{}", short_path(at.file()), at.line(), at.column())),
        trace: trace(),
    };
    let log = write_log(&failure.entry());
    if ends {
        finish(Kind::now(), log.as_deref(), 101);
    }
}

/// Menampilkan pesannya, lalu mengakhiri proses ini seketika. Tidak ada yang
/// dirapikan selain ikon baki, karena keadaan programnya sudah tidak bisa
/// dipercaya.
fn finish(kind: Kind, log: Option<&Path>, code: u32) -> ! {
    static FINISHING: AtomicBool = AtomicBool::new(false);
    if !FINISHING.swap(true, Ordering::SeqCst) {
        if !CLOSING.load(Ordering::Relaxed) {
            announce(kind, log);
        }
        tray::remove_installed();
        #[cfg(windows)]
        native::end(code);
        #[cfg(not(windows))]
        std::process::exit(code as i32);
    }
    // Utas lain sedang mengakhiri proses ini.
    loop {
        thread::park();
    }
}

/// Menampilkan pesan lewat proses baru, atau dari sini kalau proses baru
/// tidak bisa dibuat.
fn announce(kind: Kind, log: Option<&Path>) {
    let started = std::env::current_exe().and_then(|program| {
        let mut command = Command::new(program);
        command.arg(FLAG).arg(kind.word()).args(log);
        command.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn()
    });
    match started {
        Ok(process) => single::processes::let_forward(process.id()),
        Err(_) => {
            explain(kind, log);
        }
    }
}

/// Satu kegagalan untuk dicatat.
#[derive(Default)]
struct Failure {
    /// Yang terjadi, dan di utas mana.
    what: String,
    cause: String,
    /// Baris kode yang panik.
    place: Option<String>,
    /// Jejak panggilan fungsinya, dari yang terdalam.
    trace: Vec<String>,
}

impl Failure {
    /// Kegagalan ini sebagai satu catatan, diakhiri baris kosong.
    fn entry(&self) -> String {
        let mut lines = vec![
            format!("{}, BFTX Musik {} ({:08X}), {}", now(), update::RUNNING, single::built(), system()),
            self.what.clone(),
        ];
        lines.extend(Some(clean(&self.cause)).filter(|cause| !cause.is_empty()));
        lines.extend(self.place.clone());
        lines.extend(lost().as_ref().map(|detail| format!("Kartu grafis terputus: {}", clean(detail))));
        lines.extend(GRAPHICS.get().map(|card| format!("Kartu grafis: {card}")));
        lines.extend(self.trace.iter().map(|at| format!("  {at}")));
        lines.join("\n") + "\n\n"
    }
}

/// Menambahkan `entry` ke catatan di folder data, atau ke folder sementara
/// kalau folder data tidak bisa ditulisi. Mengembalikan letak catatannya.
fn write_log(entry: &str) -> Option<PathBuf> {
    let beside_data = WATCH.get().and_then(|watch| watch.folder.as_ref()).map(|folder| folder.join(LOG));
    let spare = std::env::temp_dir().join(format!("bftx-musik-{LOG}"));
    beside_data.into_iter().chain([spare]).find(|file| append(file, entry).is_ok())
}

fn append(file: &Path, entry: &str) -> std::io::Result<()> {
    if let Some(folder) = file.parent() {
        fs::create_dir_all(folder)?;
    }
    if fs::metadata(file).is_ok_and(|known| known.len() > LOG_LIMIT) {
        let _ = fs::rename(file, file.with_extension("lama.txt"));
    }
    OpenOptions::new().append(true).create(true).open(file)?.write_all(entry.as_bytes())
}

/// Pesan galat tanpa alamat web dan tanpa nama folder pengguna, dipotong kalau
/// panjang sekali. Alamat lagu dari YouTube memuat alamat IP pengguna.
fn clean(text: &str) -> String {
    let mut kept = String::new();
    let mut rest = text.trim();
    while let Some(start) = ["https://", "http://"].iter().filter_map(|scheme| rest.find(scheme)).min() {
        kept.push_str(&rest[..start]);
        kept.push_str("[alamat]");
        let address = &rest[start..];
        let end = address.find(|letter: char| letter.is_whitespace() || "\"'<>`".contains(letter));
        rest = &address[end.unwrap_or(address.len())..];
    }
    kept.push_str(rest);
    if let Ok(home) = std::env::var("USERPROFILE")
        && !home.is_empty()
    {
        for home in [home.replace('\\', "\\\\"), home] {
            kept = kept.replace(&home, "%USERPROFILE%");
        }
    }
    kept.chars().take(CAUSE_LIMIT).collect()
}

/// Letak berkas sumber tanpa folder tempat pustakanya disimpan saat program
/// ini dibangun: `winit-0.30.13/src/window.rs`.
pub(crate) fn short_path(file: &str) -> String {
    let parts: Vec<&str> = file.split(['/', '\\']).collect();
    let library = parts.iter().position(|part| part.starts_with("index.crates.io-"));
    parts[library.map_or(0, |at| at + 1)..].join("/")
}

#[cfg(windows)]
use native::{now, system, trace};

#[cfg(not(windows))]
fn now() -> String {
    let since = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default();
    format!("detik {}", since.as_secs())
}

#[cfg(not(windows))]
fn system() -> String {
    std::env::consts::OS.to_owned()
}

#[cfg(not(windows))]
fn trace() -> Vec<String> {
    Vec::new()
}

#[cfg(windows)]
mod native {
    //! Galat Windows yang bukan panik, jejak panggilan, dan keterangan sistem.

    use std::ffi::c_void;
    use std::path::Path;
    use std::ptr::null_mut;
    use std::sync::atomic::{AtomicBool, AtomicPtr, AtomicU32, AtomicUsize, Ordering};
    use std::thread;

    use windows::Wdk::System::SystemServices::RtlGetVersion;
    use windows::Win32::Foundation::{CloseHandle, EXCEPTION_ACCESS_VIOLATION, EXCEPTION_STACK_OVERFLOW, HANDLE};
    use windows::Win32::Foundation::{HLOCAL, HMODULE, LocalFree};
    use windows::Win32::System::Diagnostics::Debug::{
        EXCEPTION_POINTERS, RtlCaptureStackBackTrace, SetUnhandledExceptionFilter,
    };
    use windows::Win32::System::LibraryLoader::{
        GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS, GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT, GetModuleFileNameW,
        GetModuleHandleExW,
    };
    use windows::Win32::System::SystemInformation::{GetLocalTime, OSVERSIONINFOW};
    use windows::Win32::System::Threading::{
        CreateEventW, GetCurrentProcess, GetCurrentThreadId, GetThreadDescription, INFINITE, OpenThread, SetEvent,
        Sleep, THREAD_QUERY_LIMITED_INFORMATION, TerminateProcess, WaitForSingleObject,
    };
    use windows::core::PCWSTR;

    use super::{Failure, Kind, finish, write_log};

    /// Panggilan yang dicatat paling banyak.
    const DEPTH: usize = 48;
    /// Kalau pencatatnya belum selesai setelah sekian milidetik, prosesnya
    /// tetap diakhiri.
    const GRACE: u32 = 10_000;

    /// Galat Windows yang menghentikan proses ini. Diisi di utas yang galat,
    /// dibaca utas pencatat.
    struct Fault {
        code: AtomicU32,
        address: AtomicUsize,
        thread: AtomicU32,
        trace: [AtomicUsize; DEPTH],
    }

    static FAULT: Fault = Fault {
        code: AtomicU32::new(0),
        address: AtomicUsize::new(0),
        thread: AtomicU32::new(0),
        trace: [const { AtomicUsize::new(0) }; DEPTH],
    };
    /// Event yang membangunkan utas pencatat.
    static ALARM: AtomicPtr<c_void> = AtomicPtr::new(null_mut());
    /// Nomor utas jendela. Namanya bisa diganti driver kartu grafis.
    static MAIN: AtomicU32 = AtomicU32::new(0);

    /// Memasang penangkap galat Windows. Pencatatnya utas tersendiri, karena
    /// utas yang galat bisa kehabisan tumpukan atau sedang mengunci memori.
    pub fn watch() {
        // Aman: event tanpa nama milik proses ini, dan tidak pernah ditutup.
        let Ok(alarm) = (unsafe { CreateEventW(None, true, false, None) }) else { return };
        ALARM.store(alarm.0, Ordering::SeqCst);
        // Aman: hanya bertanya nomor utas ini.
        MAIN.store(unsafe { GetCurrentThreadId() }, Ordering::SeqCst);
        let waiting = thread::Builder::new().name("bftx-musik-pencatat".to_owned()).spawn(|| {
            // Aman: event-nya hidup selama proses ini.
            unsafe { WaitForSingleObject(HANDLE(ALARM.load(Ordering::SeqCst)), INFINITE) };
            report();
        });
        if waiting.is_ok() {
            // Aman: `faulted` memenuhi bentuk yang diminta Windows.
            unsafe { SetUnhandledExceptionFilter(Some(faulted)) };
        }
    }

    /// Dipanggil Windows di utas yang galat, kalau tidak ada yang menangani
    /// galatnya. Di sini tidak ada memori yang dipesan.
    unsafe extern "system" fn faulted(info: *const EXCEPTION_POINTERS) -> i32 {
        static FAULTED: AtomicBool = AtomicBool::new(false);
        // Aman: Windows mengisi `info` dengan galat yang sedang terjadi.
        unsafe {
            let record = &*(*info).ExceptionRecord;
            let code = record.ExceptionCode.0 as u32;
            if !FAULTED.swap(true, Ordering::SeqCst) {
                FAULT.code.store(code, Ordering::SeqCst);
                FAULT.address.store(record.ExceptionAddress as usize, Ordering::SeqCst);
                FAULT.thread.store(GetCurrentThreadId(), Ordering::SeqCst);
                let mut frames = [null_mut(); DEPTH];
                RtlCaptureStackBackTrace(0, &mut frames, None);
                for (slot, frame) in FAULT.trace.iter().zip(frames) {
                    slot.store(frame as usize, Ordering::SeqCst);
                }
                let _ = SetEvent(HANDLE(ALARM.load(Ordering::SeqCst)));
            }
            // Utas pencatat mengakhiri proses ini setelah selesai.
            Sleep(GRACE);
            end(code);
            1
        }
    }

    /// Mencatat galat Windows, di utas pencatat.
    fn report() {
        let code = FAULT.code.load(Ordering::SeqCst);
        let known = if code == EXCEPTION_ACCESS_VIOLATION.0 as u32 {
            "akses memori yang salah"
        } else if code == EXCEPTION_STACK_OVERFLOW.0 as u32 {
            "tumpukan utasnya habis"
        } else {
            "galat Windows"
        };
        let trace: Vec<usize> = FAULT.trace.iter().map(|slot| slot.load(Ordering::SeqCst)).collect();
        let failure = Failure {
            what: format!("Berhenti mendadak di utas {}", thread_name(FAULT.thread.load(Ordering::SeqCst))),
            cause: format!("{known} (0x{code:08X}) di {}", place(FAULT.address.load(Ordering::SeqCst))),
            place: None,
            trace: places(&trace),
        };
        let log = write_log(&failure.entry());
        finish(Kind::now(), log.as_deref(), code);
    }

    /// Mengakhiri proses ini tanpa merapikan apa pun.
    pub fn end(code: u32) {
        // Aman: tidak ada kode lain yang jalan setelah ini.
        unsafe {
            let _ = TerminateProcess(GetCurrentProcess(), code);
        }
    }

    /// Nama utas `id`, seperti yang diberikan saat utasnya dibuat.
    fn thread_name(id: u32) -> String {
        if id == MAIN.load(Ordering::SeqCst) {
            return "main".to_owned();
        }
        // Aman: pegangan dan teksnya dilepas di sini.
        let name = unsafe {
            OpenThread(THREAD_QUERY_LIMITED_INFORMATION, false, id).ok().and_then(|thread| {
                let name = GetThreadDescription(thread).ok().and_then(|text| {
                    let name = text.to_string().ok();
                    LocalFree(Some(HLOCAL(text.0.cast())));
                    name
                });
                let _ = CloseHandle(thread);
                name
            })
        };
        name.filter(|name| !name.is_empty()).unwrap_or_else(|| "tanpa nama".to_owned())
    }

    /// Jejak panggilan utas ini.
    pub fn trace() -> Vec<String> {
        let mut frames = [null_mut(); DEPTH];
        // Aman: jumlah yang ditulis tidak lebih dari panjang `frames`.
        unsafe { RtlCaptureStackBackTrace(0, &mut frames, None) };
        places(&frames.map(|frame| frame as usize))
    }

    fn places(trace: &[usize]) -> Vec<String> {
        trace.iter().take_while(|address| **address != 0).map(|address| place(*address)).collect()
    }

    /// Letak `address` di program atau pustakanya: `bftx-musik.exe+0x1A2B`.
    /// Dengan berkas .pdb dari rilis yang sama, angka itu menunjuk baris
    /// kodenya.
    fn place(address: usize) -> String {
        let flags = GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT;
        let mut module = HMODULE::default();
        let mut path = [0u16; 512];
        // Aman: `address` hanya dibandingkan dengan letak pustaka yang dimuat.
        let length = unsafe {
            if GetModuleHandleExW(flags, PCWSTR(address as *const u16), &mut module).is_err() {
                return format!("0x{address:X}");
            }
            GetModuleFileNameW(Some(module), &mut path)
        };
        let path = String::from_utf16_lossy(&path[..length as usize]);
        let name = Path::new(&path).file_name().map_or("?".into(), |name| name.to_string_lossy());
        format!("{name}+0x{:X}", address - module.0 as usize)
    }

    /// Jam komputer.
    pub fn now() -> String {
        // Aman: hanya membaca jam.
        let at = unsafe { GetLocalTime() };
        format!("{}-{:02}-{:02} {:02}:{:02}:{:02}", at.wYear, at.wMonth, at.wDay, at.wHour, at.wMinute, at.wSecond)
    }

    /// Versi Windows.
    pub fn system() -> String {
        let mut version =
            OSVERSIONINFOW { dwOSVersionInfoSize: size_of::<OSVERSIONINFOW>() as u32, ..Default::default() };
        // Aman: ukuran strukturnya sudah diisi.
        let _ = unsafe { RtlGetVersion(&mut version) };
        format!("Windows {}.{}.{}", version.dwMajorVersion, version.dwMinorVersion, version.dwBuildNumber)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kinds_survive_the_command_line() {
        for (kind, word) in Kind::WORDS {
            assert_eq!(kind.word(), word);
            assert_eq!(Kind::from_word(word), Some(kind));
        }
        assert_eq!(Kind::from_word("entah"), None);
    }

    #[test]
    fn addresses_and_the_home_folder_stay_out_of_the_log() {
        let text = "gagal membuka https://rr1.contoh.test/putar?ip=203.0.113.7&n=1 dan http://a.test/x, \"https://b.test/y\" juga";
        assert_eq!(clean(text), "gagal membuka [alamat] dan [alamat] \"[alamat]\" juga");
        assert_eq!(clean("  biasa saja\n"), "biasa saja");
        assert_eq!(clean(&"a".repeat(CAUSE_LIMIT + 50)).len(), CAUSE_LIMIT);
        if let Ok(home) = std::env::var("USERPROFILE") {
            assert_eq!(clean(&format!("{home}\\koleksi.json")), "%USERPROFILE%\\koleksi.json");
            assert_eq!(clean(&format!("{:?}", format!("{home}\\a"))), "\"%USERPROFILE%\\\\a\"");
        }
    }

    #[test]
    fn library_paths_are_short() {
        let library = r"D:\alat\registry\src\index.crates.io-1949cf8c6b5b557f\egui-winit-0.38.1\src\clipboard.rs";
        assert_eq!(short_path(library), "egui-winit-0.38.1/src/clipboard.rs");
        assert_eq!(short_path(r"crates\app\src\view.rs"), "crates/app/src/view.rs");
    }

    #[test]
    fn a_full_log_is_set_aside() {
        let folder = std::env::temp_dir().join(format!("bftx-musik-uji-galat-{}", std::process::id()));
        let log = folder.join(LOG);
        append(&log, "pertama\n\n").unwrap();
        append(&log, "kedua\n\n").unwrap();
        assert_eq!(fs::read_to_string(&log).unwrap(), "pertama\n\nkedua\n\n");

        fs::write(&log, vec![b'x'; LOG_LIMIT as usize + 1]).unwrap();
        append(&log, "ketiga\n\n").unwrap();
        assert_eq!(fs::read_to_string(&log).unwrap(), "ketiga\n\n");
        assert!(folder.join("galat.lama.txt").exists());
        let _ = fs::remove_dir_all(&folder);
    }

    #[cfg(windows)]
    #[test]
    fn an_entry_says_when_where_and_why() {
        let failure = Failure {
            what: "Berhenti mendadak di utas main".to_owned(),
            cause: "urutannya di luar daftar".to_owned(),
            place: Some("crates/app/src/view.rs:10:5".to_owned()),
            trace: trace(),
        };
        let entry = failure.entry();
        let lines: Vec<&str> = entry.lines().collect();
        assert!(lines[0].contains(&format!("BFTX Musik {}", update::RUNNING)) && lines[0].contains("Windows 1"));
        assert_eq!(
            lines[1..4],
            ["Berhenti mendadak di utas main", "urutannya di luar daftar", "crates/app/src/view.rs:10:5"]
        );
        let program = std::env::current_exe().unwrap().file_name().unwrap().to_string_lossy().into_owned();
        assert!(lines[4].trim_start().starts_with(&format!("{program}+0x")), "jejaknya: {}", lines[4]);
        assert!(entry.ends_with("\n\n"));
    }
}
