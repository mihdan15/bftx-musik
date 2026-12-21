//! Nama dan ikon BFTX Musik di Windows.
//!
//! Kontrol media Windows, bilah tugas, dan menu Start mengenali aplikasi dari
//! pengenal aplikasinya (AppUserModelID). Program tanpa paket tidak punya
//! pengenal yang terdaftar, jadi kontrol media menulis "Unknown app". Di sini
//! proses ini diberi pengenal `BFTX.Musik`, dan di menu Start dibuat pintasan
//! yang membawa pengenal yang sama. Dari pintasan itu Windows membaca nama dan
//! ikonnya.
//!
//! Pengenal hanya dipasang selama pintasannya dipakai. Tanpa pintasan, jendela
//! yang disematkan ke bilah tugas tidak tahu cara membuka aplikasinya lagi.

use std::path::{Path, PathBuf};

/// Pengenal aplikasi BFTX Musik.
pub const APP_ID: &str = "BFTX.Musik";
/// Nama pintasan di menu Start, tanpa `.lnk`.
pub const SHORTCUT_NAME: &str = "BFTX Musik";
const DESCRIPTION: &str = "Pemutar YouTube Music";

/// Letak pintasan `name` di folder Programs menu Start pengguna ini.
pub fn shortcut_path(name: &str) -> Option<PathBuf> {
    windows_identity::programs_folder().map(|folder| folder.join(format!("{name}.lnk")))
}

/// Memasang pengenal aplikasi `id` untuk proses ini. Harus dipanggil sebelum
/// jendela pertama dibuat.
pub fn claim_app_id(id: &str) -> Result<(), String> {
    windows_identity::claim(id)
}

/// Membuat pintasan `shortcut` ke program `exe` dengan pengenal `id`, atau
/// memperbaikinya kalau sudah ada tetapi menunjuk program lain. Benar kalau
/// pintasannya ditulis.
pub fn ensure_shortcut(shortcut: &Path, exe: &Path, id: &str) -> Result<bool, String> {
    windows_identity::ensure(shortcut, exe, id, DESCRIPTION)
}

/// Menghapus pintasan `shortcut` kalau ada.
pub fn remove_shortcut(shortcut: &Path) -> Result<(), String> {
    match std::fs::remove_file(shortcut) {
        Ok(()) => Ok(()),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(err) => Err(format!("{}: {err}", shortcut.display())),
    }
}

/// Memasang pengenal aplikasi dan memastikan pintasan menu Start untuk
/// program yang sedang berjalan. Pintasannya ditulis di utas lain, supaya
/// jendela tidak menunggu.
pub fn prepare() {
    if claim_app_id(APP_ID).is_err() {
        return;
    }
    let (Some(shortcut), Ok(exe)) = (shortcut_path(SHORTCUT_NAME), std::env::current_exe()) else { return };
    let _ = std::thread::Builder::new().name("bftx-musik-pintasan".to_owned()).spawn(move || {
        let _ = ensure_shortcut(&shortcut, &exe, APP_ID);
    });
}

#[cfg(not(windows))]
mod windows_identity {
    use std::path::{Path, PathBuf};

    pub fn programs_folder() -> Option<PathBuf> {
        None
    }

    pub fn claim(_id: &str) -> Result<(), String> {
        Err("hanya ada di Windows".to_owned())
    }

    pub fn ensure(_shortcut: &Path, _exe: &Path, _id: &str, _description: &str) -> Result<bool, String> {
        Err("hanya ada di Windows".to_owned())
    }
}

#[cfg(windows)]
mod windows_identity {
    use std::mem::ManuallyDrop;
    use std::os::windows::ffi::OsStrExt;
    use std::path::{Path, PathBuf};

    use windows::Win32::Storage::EnhancedStorage::PKEY_AppUserModel_ID;
    use windows::Win32::System::Com::StructuredStorage::{
        PROPVARIANT, PROPVARIANT_0, PROPVARIANT_0_0, PROPVARIANT_0_0_0, PropVariantClear,
    };
    use windows::Win32::System::Com::{
        CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemAlloc, CoTaskMemFree,
        CoUninitialize, IPersistFile, STGM_READ,
    };
    use windows::Win32::System::Variant::VT_LPWSTR;
    use windows::Win32::UI::Shell::PropertiesSystem::IPropertyStore;
    use windows::Win32::UI::Shell::{
        FOLDERID_Programs, IShellLinkW, KF_FLAG_DEFAULT, SHGetKnownFolderPath, SetCurrentProcessExplicitAppUserModelID,
        ShellLink,
    };
    use windows::core::{HSTRING, Interface, PWSTR};

    pub fn programs_folder() -> Option<PathBuf> {
        // Aman: string hasil Windows dibaca lalu dilepas dengan CoTaskMemFree.
        unsafe {
            let raw = SHGetKnownFolderPath(&FOLDERID_Programs, KF_FLAG_DEFAULT, None).ok()?;
            let folder = raw.to_string().ok();
            CoTaskMemFree(Some(raw.0 as *const _));
            folder.map(PathBuf::from)
        }
    }

    pub fn claim(id: &str) -> Result<(), String> {
        // Aman: hanya memberi tahu Windows pengenal proses ini.
        unsafe { SetCurrentProcessExplicitAppUserModelID(&HSTRING::from(id)) }.map_err(|err| err.message())
    }

    /// COM untuk utas ini selama nilai ini hidup.
    struct Com(bool);

    impl Com {
        fn start() -> Com {
            // Aman: dilepas lagi oleh `Drop` kalau berhasil dipasang di sini.
            Com(unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_ok())
        }
    }

    impl Drop for Com {
        fn drop(&mut self) {
            if self.0 {
                // Aman: pasangan CoInitializeEx yang berhasil di atas.
                unsafe { CoUninitialize() };
            }
        }
    }

    pub fn ensure(shortcut: &Path, exe: &Path, id: &str, description: &str) -> Result<bool, String> {
        let _com = Com::start();
        if read(shortcut).is_some_and(|(target, known)| same_path(&target, exe) && known.as_deref() == Some(id)) {
            return Ok(false);
        }
        write(shortcut, exe, id, description).map_err(|err| err.message())?;
        Ok(true)
    }

    fn same_path(first: &Path, second: &Path) -> bool {
        first.as_os_str().eq_ignore_ascii_case(second.as_os_str())
    }

    /// Tujuan dan pengenal aplikasi pintasan `shortcut`, kalau bisa dibaca.
    fn read(shortcut: &Path) -> Option<(PathBuf, Option<String>)> {
        if !shortcut.is_file() {
            return None;
        }
        // Aman: objek COM dipakai selama fungsi ini, dan nilai sifatnya
        // dilepas dengan PropVariantClear.
        unsafe {
            let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?;
            let file: IPersistFile = link.cast().ok()?;
            file.Load(&HSTRING::from(shortcut.as_os_str()), STGM_READ).ok()?;
            let mut buffer = [0u16; 1024];
            link.GetPath(&mut buffer, std::ptr::null_mut(), 0).ok()?;
            let end = buffer.iter().position(|unit| *unit == 0).unwrap_or(buffer.len());
            let target = PathBuf::from(String::from_utf16_lossy(&buffer[..end]));
            let store: IPropertyStore = link.cast().ok()?;
            let mut value = store.GetValue(&PKEY_AppUserModel_ID).ok()?;
            let known = if value.Anonymous.Anonymous.vt == VT_LPWSTR {
                value.Anonymous.Anonymous.Anonymous.pwszVal.to_string().ok()
            } else {
                None
            };
            let _ = PropVariantClear(&mut value);
            Some((target, known))
        }
    }

    fn write(shortcut: &Path, exe: &Path, id: &str, description: &str) -> windows::core::Result<()> {
        if let Some(folder) = shortcut.parent() {
            let _ = std::fs::create_dir_all(folder);
        }
        // Aman: objek COM dipakai selama fungsi ini. String pengenal dipesan
        // dengan CoTaskMemAlloc dan dilepas oleh PropVariantClear.
        unsafe {
            let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
            link.SetPath(&HSTRING::from(exe.as_os_str()))?;
            if let Some(folder) = exe.parent() {
                link.SetWorkingDirectory(&HSTRING::from(folder.as_os_str()))?;
            }
            link.SetIconLocation(&HSTRING::from(exe.as_os_str()), 0)?;
            link.SetDescription(&HSTRING::from(description))?;

            let units: Vec<u16> = std::ffi::OsStr::new(id).encode_wide().chain([0]).collect();
            let memory = CoTaskMemAlloc(units.len() * 2) as *mut u16;
            if memory.is_null() {
                return Err(windows::core::Error::from_thread());
            }
            std::ptr::copy_nonoverlapping(units.as_ptr(), memory, units.len());
            let mut value = PROPVARIANT {
                Anonymous: PROPVARIANT_0 {
                    Anonymous: ManuallyDrop::new(PROPVARIANT_0_0 {
                        vt: VT_LPWSTR,
                        wReserved1: 0,
                        wReserved2: 0,
                        wReserved3: 0,
                        Anonymous: PROPVARIANT_0_0_0 { pwszVal: PWSTR(memory) },
                    }),
                },
            };
            let store: IPropertyStore = link.cast()?;
            let stored = store.SetValue(&PKEY_AppUserModel_ID, &value).and_then(|()| store.Commit());
            let _ = PropVariantClear(&mut value);
            stored?;

            let file: IPersistFile = link.cast()?;
            file.Save(&HSTRING::from(shortcut.as_os_str()), true)
        }
    }
}
