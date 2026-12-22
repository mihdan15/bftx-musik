//! Satu aplikasi untuk satu folder data.
//!
//! Koleksi, pengaturan, dan antrean selalu ditulis utuh. Kalau dua aplikasi
//! memakai folder data yang sama, tulisan yang belakangan menghapus perubahan
//! dari aplikasi yang lain. Karena itu aplikasi yang berjalan memegang berkas
//! `berjalan.json` di folder datanya. Windows menolak aplikasi lain yang mau
//! memegangnya juga, dan melepasnya sendiri begitu aplikasinya berakhir, juga
//! kalau berakhirnya mendadak.
//!
//! Aplikasi yang dibuka belakangan membaca dari berkas itu siapa yang sedang
//! berjalan, memintanya menampilkan jendela, lalu menutup diri. Kalau yang
//! berjalan versi lama, misalnya karena versi baru baru saja diunduh, yang
//! lama diminta keluar dan yang baru dibuka. Permintaannya dikirim lewat event
//! Windows yang namanya tertulis di berkas itu.

use std::fs::{self, File, OpenOptions};
use std::io::Write as _;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::{Duration, Instant};

use bftx_musik_core::update;
use serde::{Deserialize, Serialize};

use crate::dialog::{self, Message};
use crate::store::Store;

/// Berkas yang dipegang selama aplikasi berjalan.
const HELD: &str = "berjalan.json";
/// Selama ini jawaban aplikasi yang berjalan ditunggu. Aplikasi yang baru saja
/// dibuka di komputer lambat butuh beberapa detik sampai jendelanya ada.
const PATIENCE: Duration = Duration::from_secs(8);
/// Jarak antar pemeriksaan selama menunggu.
const STEP: Duration = Duration::from_millis(100);

/// Permintaan dari aplikasi yang dibuka belakangan.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ask {
    /// Tampilkan jendela.
    Show,
    /// Keluar, karena versi yang lebih baru dibuka.
    Quit,
}

/// Aplikasi yang berjalan, seperti yang tertulis di berkas pegangannya.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Running {
    pid: u32,
    version: String,
    /// Kapan programnya dibangun, dalam detik sejak 1970. Membedakan dua
    /// program yang nomor versinya sama.
    built: u32,
    /// Awal nama event untuk mengirim permintaan ke aplikasi ini.
    line: String,
}

impl Running {
    /// Program ini.
    fn this() -> Running {
        static TIMES: AtomicU32 = AtomicU32::new(0);
        let pid = std::process::id();
        Running {
            pid,
            version: update::RUNNING.to_owned(),
            built: built(),
            line: format!("BFTX.Musik.{pid}.{}", TIMES.fetch_add(1, Ordering::Relaxed)),
        }
    }

    fn is_newer_than(&self, other: &Running) -> bool {
        update::is_newer(&self.version, &other.version) || (self.version == other.version && self.built > other.built)
    }
}

/// Folder data yang dipegang aplikasi ini, sampai nilai ini dilepas.
pub struct Held {
    /// Kosong kalau tidak ada folder data, atau foldernya tidak bisa ditulisi.
    file: Option<File>,
    line: Option<Arc<Line>>,
}

impl Held {
    fn nothing() -> Held {
        Held { file: None, line: None }
    }

    /// Mulai menerima permintaan dari aplikasi yang dibuka belakangan. `wake`
    /// dipanggil tiap ada permintaan. Kosong kalau tidak ada yang dipegang.
    pub fn listen(&self, wake: impl Fn() + Send + 'static) -> Option<Asks> {
        let line = Arc::clone(self.line.as_ref()?);
        let (sender, incoming) = mpsc::channel();
        let ear = Arc::clone(&line);
        let listening = thread::Builder::new().name("bftx-musik-panggilan".to_owned()).spawn(move || {
            while let Some(ask) = ear.next() {
                if sender.send(ask).is_err() {
                    return;
                }
                wake();
            }
        });
        listening.ok().map(|_| Asks { incoming, line })
    }
}

impl Drop for Held {
    fn drop(&mut self) {
        // Isinya dikosongkan supaya tidak ada yang mencari aplikasi ini lagi.
        // Berkasnya dilepas bersama nilai ini.
        if let Some(file) = &self.file {
            let _ = file.set_len(0);
        }
    }
}

/// Permintaan yang masuk ke aplikasi ini.
pub struct Asks {
    incoming: Receiver<Ask>,
    line: Arc<Line>,
}

impl Asks {
    /// Permintaan yang datang sejak terakhir diambil.
    pub fn take(&self) -> Vec<Ask> {
        self.incoming.try_iter().collect()
    }

    /// Memberi tahu aplikasi yang meminta bahwa jendelanya sudah tampil.
    pub fn shown(&self) {
        self.line.answer();
    }
}

/// Memegang folder data `store` untuk aplikasi ini. Kosong kalau aplikasi ini
/// tidak perlu dibuka, karena yang sudah berjalan menampilkan jendelanya atau
/// karena pengguna membatalkannya.
pub fn claim(store: &Store) -> Option<Held> {
    let Some(folder) = store.folder() else { return Some(Held::nothing()) };
    let me = Running::this();
    loop {
        match take_turn(folder, &me, PATIENCE) {
            Turn::Ours(held) => return Some(held),
            Turn::Shown => return None,
            Turn::Silent(process) if !close_silent(process.as_ref()) => return None,
            Turn::Silent(_) => {}
        }
    }
}

/// Aplikasi yang memegang folder data tidak menjawab. Pengguna ditanya apakah
/// aplikasi itu ditutup paksa. Benar kalau foldernya bisa dicoba lagi.
fn close_silent(process: Option<&Process>) -> bool {
    let Some(process) = process else {
        dialog::tell(&Message {
            title: "BFTX Musik sudah terbuka",
            text: "Jendelanya tidak bisa ditampilkan dari sini. Klik ikon BFTX Musik di dekat jam. \
                   Kalau ikonnya tidak ada, tutup BFTX Musik lewat Task Manager, lalu buka lagi.",
            buttons: &["Tutup"],
        });
        return false;
    };
    let answer = dialog::tell(&Message {
        title: "BFTX Musik sudah terbuka, tetapi tidak menanggapi",
        text: "Yang sedang terbuka bisa ditutup paksa lalu dibuka lagi. Isi Koleksi tidak hilang.",
        buttons: &["Tutup paksa dan buka lagi", "Batal"],
    });
    if answer != Some(0) {
        return false;
    }
    process.end();
    true
}

/// Hasil mencoba memegang folder data.
enum Turn {
    /// Dipegang aplikasi ini.
    Ours(Held),
    /// Aplikasi yang berjalan sudah menampilkan jendelanya.
    Shown,
    /// Aplikasi yang memegangnya tidak menjawab. Prosesnya kosong kalau
    /// aplikasi itu tidak bisa dihubungi, misalnya karena dijalankan sebagai
    /// administrator.
    Silent(Option<Process>),
}

/// Aplikasi yang sudah diminta sesuatu dan sedang ditunggu.
struct Asked {
    running: Running,
    line: Line,
    process: Option<Process>,
}

/// Memegang `folder`, atau berurusan dengan aplikasi yang sudah memegangnya,
/// paling lama `patience` untuk tiap aplikasi. Pemegangnya bisa berganti
/// selama menunggu, kalau beberapa aplikasi dibuka hampir bersamaan.
fn take_turn(folder: &Path, me: &Running, patience: Duration) -> Turn {
    let mut until = Instant::now() + patience;
    let mut asked: Option<Asked> = None;
    loop {
        match hold(folder, me) {
            Hold::Ours(held) => {
                return match processes::retire_unmarked(folder, patience) {
                    None => Turn::Ours(held),
                    old => Turn::Silent(old),
                };
            }
            // Di folder yang tidak bisa ditulisi juga tidak ada yang bisa
            // saling menimpa.
            Hold::Impossible => return Turn::Ours(Held::nothing()),
            Hold::Taken => {}
        }
        if let Some(running) = read_running(folder)
            && asked.as_ref().is_none_or(|asked| asked.running != running)
            && let Some(line) = Line::open(&running.line)
        {
            // Pegangan prosesnya diambil sekarang, selagi nomornya pasti
            // milik aplikasi itu.
            let process = Process::open(running.pid);
            if me.is_newer_than(&running) {
                line.ask(Ask::Quit);
            } else {
                processes::let_forward(running.pid);
                line.ask(Ask::Show);
            }
            asked = Some(Asked { running, line, process });
            until = Instant::now() + patience;
        }
        match &asked {
            Some(asked) if asked.line.answered(STEP) => return Turn::Shown,
            Some(_) => {}
            None => thread::sleep(STEP),
        }
        if Instant::now() >= until {
            return Turn::Silent(asked.and_then(|asked| asked.process));
        }
    }
}

enum Hold {
    Ours(Held),
    /// Dipegang aplikasi lain.
    Taken,
    /// Berkasnya tidak bisa dibuat di sana.
    Impossible,
}

/// Memegang berkas di `folder` dan menulis siapa `me` di dalamnya.
fn hold(folder: &Path, me: &Running) -> Hold {
    let _ = fs::create_dir_all(folder);
    let mut options = OpenOptions::new();
    options.write(true).create(true).truncate(false);
    // Aplikasi lain boleh membacanya, tetapi tidak bisa membukanya untuk
    // ditulisi selama berkas ini terbuka.
    #[cfg(windows)]
    std::os::windows::fs::OpenOptionsExt::share_mode(
        &mut options,
        windows::Win32::Storage::FileSystem::FILE_SHARE_READ.0,
    );
    let mut file = match options.open(folder.join(HELD)) {
        Ok(file) => file,
        #[cfg(windows)]
        Err(err) if err.raw_os_error() == Some(windows::Win32::Foundation::ERROR_SHARING_VIOLATION.0 as i32) => {
            return Hold::Taken;
        }
        Err(_) => return Hold::Impossible,
    };
    #[cfg(not(windows))]
    if file.try_lock().is_err() {
        return Hold::Taken;
    }
    // Event-nya dibuat lebih dulu, supaya yang membaca berkas ini pasti
    // menemukannya.
    let line = Line::create(&me.line).map(Arc::new);
    let _ = file.set_len(0);
    let _ = file.write_all(&serde_json::to_vec(me).unwrap_or_default());
    Hold::Ours(Held { file: Some(file), line })
}

/// Aplikasi yang memegang `folder`, kalau catatannya sudah tertulis.
fn read_running(folder: &Path) -> Option<Running> {
    serde_json::from_slice(&fs::read(folder.join(HELD)).ok()?).ok()
}

#[cfg(not(windows))]
use elsewhere::Line;
#[cfg(not(windows))]
pub(crate) use elsewhere::{built, processes};
#[cfg(windows)]
use windows_line::Line;
#[cfg(windows)]
pub(crate) use windows_line::{built, processes};

use processes::Process;

#[cfg(not(windows))]
mod elsewhere {
    //! Di luar Windows, aplikasi kedua hanya ditolak.

    use std::time::Duration;

    use super::Ask;

    pub fn built() -> u32 {
        0
    }

    pub struct Line;

    impl Line {
        pub fn create(_name: &str) -> Option<Line> {
            None
        }

        pub fn open(_name: &str) -> Option<Line> {
            None
        }

        pub fn ask(&self, _ask: Ask) {}

        pub fn answered(&self, _wait: Duration) -> bool {
            false
        }

        pub fn next(&self) -> Option<Ask> {
            None
        }

        pub fn answer(&self) {}
    }

    pub mod processes {
        use std::path::Path;
        use std::time::Duration;

        pub struct Process;

        impl Process {
            pub fn open(_pid: u32) -> Option<Process> {
                None
            }

            pub fn end(&self) {}
        }

        pub fn let_forward(_pid: u32) {}

        pub fn retire_unmarked(_folder: &Path, _patience: Duration) -> Option<Process> {
            None
        }
    }
}

#[cfg(windows)]
mod windows_line {
    use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
    use std::time::Duration;

    use windows::Win32::Foundation::{HANDLE, WAIT_OBJECT_0};
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::System::Threading::{
        CreateEventW, EVENT_MODIFY_STATE, INFINITE, OpenEventW, ResetEvent, SYNCHRONIZATION_SYNCHRONIZE, SetEvent,
        WaitForMultipleObjects, WaitForSingleObject,
    };
    use windows::core::HSTRING;

    use super::Ask;

    /// Kapan program ini dibangun, dari kepala berkas programnya.
    pub fn built() -> u32 {
        // Aman: Windows memuat program ke memori bersama kepala berkasnya.
        // Letak kepala PE tertulis di 0x3C, dan waktunya 8 bita sesudahnya.
        unsafe {
            let Ok(module) = GetModuleHandleW(None) else { return 0 };
            let start = module.0 as *const u8;
            let header = start.add(0x3C).cast::<u32>().read_unaligned() as usize;
            start.add(header + 8).cast::<u32>().read_unaligned()
        }
    }

    /// Pegangan ke event atau proses. Ditutup saat dilepas.
    fn owned(handle: HANDLE) -> OwnedHandle {
        // Aman: pegangannya baru dibuat dan hanya dimiliki nilai ini.
        unsafe { OwnedHandle::from_raw_handle(handle.0) }
    }

    fn raw(handle: &OwnedHandle) -> HANDLE {
        HANDLE(handle.as_raw_handle())
    }

    /// Tiga event yang menghubungkan aplikasi yang berjalan dengan aplikasi
    /// yang dibuka belakangan.
    pub struct Line {
        show: OwnedHandle,
        quit: OwnedHandle,
        /// Jendelanya sudah tampil. Tetap menyala sampai ada yang meminta
        /// lagi, supaya semua yang sedang menunggu melihatnya.
        shown: OwnedHandle,
    }

    impl Line {
        pub fn create(name: &str) -> Option<Line> {
            let event = |part: &str, stays: bool| {
                // Aman: hanya membuat event bernama tanpa keadaan awal.
                unsafe { CreateEventW(None, stays, false, &full_name(name, part)) }.ok().map(owned)
            };
            Some(Line { show: event("buka", false)?, quit: event("keluar", false)?, shown: event("tampil", true)? })
        }

        pub fn open(name: &str) -> Option<Line> {
            let event = |part: &str| {
                let access = EVENT_MODIFY_STATE | SYNCHRONIZATION_SYNCHRONIZE;
                // Aman: hanya membuka event yang sudah ada.
                unsafe { OpenEventW(access, false, &full_name(name, part)) }.ok().map(owned)
            };
            Some(Line { show: event("buka")?, quit: event("keluar")?, shown: event("tampil")? })
        }

        /// Mengirim permintaan ke aplikasi yang berjalan.
        pub fn ask(&self, ask: Ask) {
            // Aman: ketiga event hidup selama nilai ini.
            unsafe {
                let _ = ResetEvent(raw(&self.shown));
                let _ = SetEvent(raw(match ask {
                    Ask::Show => &self.show,
                    Ask::Quit => &self.quit,
                }));
            }
        }

        /// Menunggu paling lama `wait` sampai aplikasi yang berjalan
        /// menampilkan jendelanya.
        pub fn answered(&self, wait: Duration) -> bool {
            // Aman: event-nya hidup selama nilai ini.
            unsafe { WaitForSingleObject(raw(&self.shown), wait.as_millis() as u32) == WAIT_OBJECT_0 }
        }

        /// Menunggu permintaan berikutnya. Kosong kalau tidak bisa menunggu.
        pub fn next(&self) -> Option<Ask> {
            // Aman: kedua event hidup selama nilai ini.
            let woken = unsafe { WaitForMultipleObjects(&[raw(&self.quit), raw(&self.show)], false, INFINITE) };
            match woken.0.checked_sub(WAIT_OBJECT_0.0) {
                Some(0) => Some(Ask::Quit),
                Some(1) => Some(Ask::Show),
                _ => None,
            }
        }

        pub fn answer(&self) {
            // Aman: event-nya hidup selama nilai ini.
            unsafe {
                let _ = SetEvent(raw(&self.shown));
            }
        }
    }

    fn full_name(name: &str, part: &str) -> HSTRING {
        HSTRING::from(format!("Local\\{name}.{part}"))
    }

    pub mod processes {
        //! Proses lain milik BFTX Musik.

        use std::os::windows::io::OwnedHandle;
        use std::path::{Path, PathBuf};
        use std::time::Duration;

        use windows::Win32::Foundation::{LPARAM, WAIT_OBJECT_0, WPARAM};
        use windows::Win32::System::Threading::{
            OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE, PROCESS_TERMINATE,
            QueryFullProcessImageNameW, TerminateProcess, WaitForSingleObject,
        };
        use windows::Win32::UI::WindowsAndMessaging::{
            AllowSetForegroundWindow, FindWindowExW, GetWindowThreadProcessId, PostMessageW, WM_CLOSE, WM_COMMAND,
        };
        use windows::core::{PCWSTR, PWSTR, w};

        use super::{owned, raw};
        use crate::store::Store;
        use crate::tray::{TrayCommand, menu_id};

        /// Nama berkas programnya di unduhan.
        const PROGRAM: &str = "bftx-musik.exe";
        /// Kelas jendela ikon baki di versi 0.4.0 dan sebelumnya.
        const OLD_TRAY: PCWSTR = w!("BftxMusikBaki");
        /// Kelas jendela aplikasinya. Nama bawaan winit, jadi dipakai program
        /// lain juga.
        const WINDOW: PCWSTR = w!("Window Class");

        /// Sebuah proses. Selama nilai ini ada, nomornya tidak dipakai proses
        /// lain.
        pub struct Process(OwnedHandle);

        impl Process {
            pub fn open(pid: u32) -> Option<Process> {
                let access = PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE | PROCESS_TERMINATE;
                // Aman: hanya membuka pegangan ke proses itu.
                unsafe { OpenProcess(access, false, pid) }.ok().map(|process| Process(owned(process)))
            }

            #[cfg(test)]
            pub fn id(&self) -> u32 {
                // Aman: pegangannya hidup selama nilai ini.
                unsafe { windows::Win32::System::Threading::GetProcessId(raw(&self.0)) }
            }

            /// Mengakhiri proses ini dan menunggu sampai berakhir.
            pub fn end(&self) {
                // Aman: pegangannya hidup selama nilai ini.
                unsafe {
                    let _ = TerminateProcess(raw(&self.0), 1);
                }
                self.ended(Duration::from_secs(5));
            }

            /// Menunggu paling lama `wait` sampai proses ini berakhir.
            fn ended(&self, wait: Duration) -> bool {
                // Aman: pegangannya hidup selama nilai ini.
                unsafe { WaitForSingleObject(raw(&self.0), wait.as_millis() as u32) == WAIT_OBJECT_0 }
            }

            /// Letak berkas programnya.
            fn program(&self) -> Option<PathBuf> {
                let mut path = [0u16; 1024];
                let mut length = path.len() as u32;
                // Aman: `length` berisi panjang `path`, dan keduanya hidup
                // selama panggilan ini.
                unsafe {
                    QueryFullProcessImageNameW(raw(&self.0), PROCESS_NAME_WIN32, PWSTR(path.as_mut_ptr()), &mut length)
                }
                .ok()?;
                Some(PathBuf::from(String::from_utf16_lossy(&path[..length as usize])))
            }
        }

        /// Mengizinkan proses `pid` membawa jendelanya ke depan. Hak itu ada
        /// di aplikasi yang baru dibuka pengguna.
        pub fn let_forward(pid: u32) {
            // Aman: hanya mengubah hak proses lain untuk maju ke depan.
            unsafe {
                let _ = AllowSetForegroundWindow(pid);
            }
        }

        /// Versi 0.4.0 dan sebelumnya tidak memegang berkas apa pun. Yang
        /// masih berjalan dengan folder data `folder` dikenali dari
        /// jendelanya, diminta keluar, lalu ditunggu paling lama `patience`.
        /// Mengembalikan proses yang tidak kunjung berakhir.
        pub fn retire_unmarked(folder: &Path, patience: Duration) -> Option<Process> {
            // Yang ditutup ke baki keluar lewat pilihan Keluar di menu
            // ikonnya. Yang tidak punya ikon baki cukup ditutup jendelanya.
            let quit = WPARAM(menu_id(TrayCommand::Quit));
            retire(OLD_TRAY, WM_COMMAND, quit, folder, patience)
                .or_else(|| retire(WINDOW, WM_CLOSE, WPARAM(0), folder, patience))
        }

        /// Mengirim pesan `ask` ke tiap jendela berkelas `class` milik BFTX
        /// Musik yang memakai `folder`, dan menunggu prosesnya berakhir.
        fn retire(class: PCWSTR, ask: u32, with: WPARAM, folder: &Path, patience: Duration) -> Option<Process> {
            let mut after = None;
            loop {
                // Aman: hanya mencari jendela menurut nama kelasnya.
                let window = unsafe { FindWindowExW(None, after, class, None) }.ok()?;
                after = Some(window);
                let mut pid = 0;
                // Aman: `pid` hidup selama panggilan ini.
                unsafe { GetWindowThreadProcessId(window, Some(&mut pid)) };
                if pid == std::process::id() {
                    continue;
                }
                let Some(process) = Process::open(pid) else { continue };
                if !process.program().is_some_and(|program| uses(&program, folder)) {
                    continue;
                }
                // Aman: pesan yang sama dengan yang dikirim Windows saat
                // pengguna menutupnya sendiri.
                unsafe {
                    let _ = PostMessageW(Some(window), ask, with, LPARAM(0));
                }
                if !process.ended(patience) {
                    return Some(process);
                }
                // Jendela itu sudah tidak ada, jadi pencariannya diulang.
                after = None;
            }
        }

        /// `program` adalah BFTX Musik yang menyimpan datanya di `folder`.
        fn uses(program: &Path, folder: &Path) -> bool {
            program.file_name().is_some_and(|name| name.eq_ignore_ascii_case(PROGRAM))
                && Store::for_program(program).folder().is_some_and(|its| its.as_os_str().eq_ignore_ascii_case(folder))
        }
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let folder = std::env::temp_dir().join(format!("bftx-musik-uji-satu-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        folder
    }

    /// Memegang `folder` yang seharusnya masih bebas.
    fn first(folder: &Path, me: &Running) -> Held {
        match take_turn(folder, me, Duration::from_secs(5)) {
            Turn::Ours(held) => held,
            _ => panic!("folder yang masih bebas tidak bisa dipegang"),
        }
    }

    /// Permintaan untuk `held`, dan tanda tiap ada yang masuk.
    #[cfg(windows)]
    fn listening(held: &Held) -> (Asks, Receiver<()>) {
        let (woken, wakes) = mpsc::channel();
        let asks = held.listen(move || {
            let _ = woken.send(());
        });
        (asks.expect("permintaan bisa diterima"), wakes)
    }

    #[test]
    fn newer_programs_are_told_apart() {
        let this = Running::this();
        let older = Running { version: "0.1.0".to_owned(), built: this.built + 1, ..this.clone() };
        assert!(this.is_newer_than(&older) && !older.is_newer_than(&this), "nomor versinya yang menentukan");
        let earlier = Running { built: this.built.saturating_sub(60), ..this.clone() };
        assert_eq!(this.is_newer_than(&earlier), this.built > 0, "versi sama, dibangun lebih awal");
        assert!(!this.is_newer_than(&this), "program yang sama");
    }

    #[cfg(windows)]
    #[test]
    fn this_program_knows_when_it_was_built() {
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs();
        // Setelah 1 Januari 2026 dan tidak dari masa depan.
        assert!((1_767_225_600..=now + 60).contains(&u64::from(built())), "waktu bangun {}", built());
    }

    #[test]
    fn a_folder_has_one_holder_at_a_time() {
        let folder = scratch("pegang");
        let (one, two) = (Running::this(), Running::this());
        let held = first(&folder, &one);
        assert_eq!(read_running(&folder), Some(one), "isinya bisa dibaca aplikasi lain");
        assert!(matches!(hold(&folder, &two), Hold::Taken));
        drop(held);
        assert_eq!(read_running(&folder), None, "isinya dikosongkan");
        assert!(matches!(hold(&folder, &two), Hold::Ours(_)), "bebas lagi setelah dilepas");
        let _ = fs::remove_dir_all(&folder);
    }

    #[test]
    fn folders_that_cannot_be_written_are_not_guarded() {
        let folder = scratch("bukan-folder");
        fs::write(&folder, "berkas, bukan folder").unwrap();
        let held = first(&folder, &Running::this());
        assert!(held.file.is_none() && held.listen(|| {}).is_none());
        let _ = fs::remove_file(&folder);
    }

    #[cfg(windows)]
    #[test]
    fn the_same_program_is_shown_instead_of_opened_twice() {
        let folder = scratch("tampil");
        let held = first(&folder, &Running::this());
        let (asks, wakes) = listening(&held);

        // Dua aplikasi dibuka hampir bersamaan. Keduanya mendapat jawaban.
        let late: Vec<_> = (0..2)
            .map(|_| {
                let folder = folder.clone();
                thread::spawn(move || matches!(take_turn(&folder, &Running::this(), PATIENCE), Turn::Shown))
            })
            .collect();
        while !late.iter().all(thread::JoinHandle::is_finished) {
            if wakes.recv_timeout(Duration::from_millis(50)).is_ok() {
                for ask in asks.take() {
                    assert_eq!(ask, Ask::Show);
                    asks.shown();
                }
            }
        }
        for one in late {
            assert!(one.join().unwrap(), "aplikasi yang dibuka belakangan menutup diri");
        }
        drop(held);
        let _ = fs::remove_dir_all(&folder);
    }

    #[cfg(windows)]
    #[test]
    fn a_newer_program_takes_over() {
        let folder = scratch("ganti");
        let old = Running { version: "0.1.0".to_owned(), ..Running::this() };
        let held = first(&folder, &old);
        let (asks, wakes) = listening(&held);

        // Versi baru dibuka dua kali. Yang satu menggantikan versi lama, lalu
        // menampilkan jendelanya untuk yang satu lagi.
        let newer: Vec<_> = (0..2)
            .map(|_| {
                let folder = folder.clone();
                thread::spawn(move || match take_turn(&folder, &Running::this(), PATIENCE) {
                    Turn::Ours(held) => {
                        let (asks, wakes) = listening(&held);
                        wakes.recv_timeout(PATIENCE).expect("diminta tampil");
                        assert_eq!(asks.take(), [Ask::Show]);
                        asks.shown();
                        Some(held)
                    }
                    Turn::Shown => None,
                    Turn::Silent(_) => panic!("tidak ada yang menjawab"),
                })
            })
            .collect();
        wakes.recv_timeout(PATIENCE).expect("yang lama diminta keluar");
        assert!(asks.take().iter().all(|ask| *ask == Ask::Quit));
        drop(held);
        let newer: Vec<_> = newer.into_iter().map(|one| one.join().unwrap()).collect();
        assert_eq!(newer.iter().flatten().count(), 1, "hanya satu yang memegang foldernya");
        drop(newer);
        let _ = fs::remove_dir_all(&folder);
    }

    #[cfg(windows)]
    #[test]
    fn a_silent_program_is_reported() {
        let folder = scratch("diam");
        let me = Running::this();
        let held = first(&folder, &me);
        let wait = Duration::from_millis(300);
        let turn = take_turn(&folder, &Running::this(), wait);
        assert!(matches!(turn, Turn::Silent(Some(process)) if process.id() == me.pid), "pemegangnya tidak menjawab");

        // Berkasnya dipegang, tetapi isinya bukan dari aplikasi yang hidup.
        let mut file = held.file.as_ref().unwrap();
        file.set_len(0).unwrap();
        file.write_all(b"{").unwrap();
        assert!(matches!(take_turn(&folder, &Running::this(), wait), Turn::Silent(None)));
        drop(held);
        let _ = fs::remove_dir_all(&folder);
    }
}
