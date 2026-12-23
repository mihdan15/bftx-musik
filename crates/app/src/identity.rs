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
/// memperbaikinya kalau sudah ada tetapi menunjuk program lain atau ikon lama.
/// Pintasan ke aplikasi yang dipasang lewat pemasang tidak diambil alih salinan
/// lain, misalnya yang dari ZIP. Benar kalau pintasannya ditulis.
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

/// Nomor ikon di dalam `bftx-musik.exe`, yang ditulis `build.rs`.
///
/// Windows mengingat ikon menurut letak berkas dan nomor ini. Kalau gambarnya
/// berubah, ganti nomornya di kedua tempat. Pintasannya lalu ditulis ulang
/// sekali, dan menu Start membaca gambar yang baru.
#[cfg(windows)]
pub(crate) const ICON: u16 = 2;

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
    use windows::Win32::System::Variant::{VT_BSTR, VT_LPWSTR};
    use windows::Win32::UI::Shell::PropertiesSystem::IPropertyStore;
    use windows::Win32::UI::Shell::{
        FOLDERID_Programs, IShellLinkW, KF_FLAG_DEFAULT, SHGetKnownFolderPath, SetCurrentProcessExplicitAppUserModelID,
        ShellLink,
    };
    use windows::core::{HSTRING, Interface, PWSTR};

    /// Ikon untuk pintasannya. Angka negatif berarti nomor, bukan urutan ikon
    /// di dalam berkas.
    const ICON: i32 = -(super::ICON as i32);

    /// Program penghapus yang ditaruh pemasang di sebelah aplikasinya.
    const UNINSTALLER: &str = "unins000.exe";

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
        let right = |found: Shortcut| {
            found.id.as_deref() == Some(id)
                && if same_path(&found.target, exe) { found.icon == ICON } else { is_installed(&found.target) }
        };
        if read(shortcut).is_some_and(right) {
            return Ok(false);
        }
        write(shortcut, exe, id, description, ICON).map_err(|err| err.message())?;
        Ok(true)
    }

    /// `program` ada dan dipasang lewat pemasang.
    fn is_installed(program: &Path) -> bool {
        program.is_file() && program.with_file_name(UNINSTALLER).is_file()
    }

    fn same_path(first: &Path, second: &Path) -> bool {
        first.as_os_str().eq_ignore_ascii_case(second.as_os_str())
    }

    /// Isi pintasan yang sudah ada.
    struct Shortcut {
        target: PathBuf,
        /// Pengenal aplikasinya.
        id: Option<String>,
        icon: i32,
    }

    /// Isi pintasan `shortcut`, kalau bisa dibaca.
    fn read(shortcut: &Path) -> Option<Shortcut> {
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
            let mut icon = 0;
            link.GetIconLocation(&mut buffer, &mut icon).ok()?;
            let store: IPropertyStore = link.cast().ok()?;
            let mut value = store.GetValue(&PKEY_AppUserModel_ID).ok()?;
            let stored = &value.Anonymous.Anonymous;
            let id = match stored.vt {
                VT_LPWSTR => stored.Anonymous.pwszVal.to_string().ok(),
                // Yang ditulis pemasangnya.
                VT_BSTR => Some(stored.Anonymous.bstrVal.to_string()),
                _ => None,
            };
            let _ = PropVariantClear(&mut value);
            Some(Shortcut { target, id, icon })
        }
    }

    fn write(shortcut: &Path, exe: &Path, id: &str, description: &str, icon: i32) -> windows::core::Result<()> {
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
            link.SetIconLocation(&HSTRING::from(exe.as_os_str()), icon)?;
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

    #[cfg(test)]
    mod tests {
        use windows::Win32::System::Com::STGM_READWRITE;

        use super::*;

        const ID: &str = "BFTX.Musik.Uji";

        #[test]
        fn a_shortcut_is_rewritten_only_when_it_is_out_of_date() {
            let folder = std::env::temp_dir().join(format!("bftx-musik-pintasan-{}", std::process::id()));
            let shortcut = folder.join("Uji.lnk");
            let exe = std::env::current_exe().expect("letak program uji diketahui");
            let ensure = |exe: &Path| ensure(&shortcut, exe, ID, "Uji").expect("pintasan bisa ditulis");

            assert!(ensure(&exe), "pintasannya belum ada");
            assert!(!ensure(&exe), "yang sudah benar dibiarkan");
            assert!(ensure(&folder.join("lain.exe")), "programnya pindah");
            assert!(ensure(&exe), "programnya kembali");

            // Pintasan dari versi 0.4.0 menunjuk ikon menurut urutannya.
            let com = Com::start();
            write(&shortcut, &exe, ID, "Uji", 0).expect("pintasan lama bisa ditulis");
            drop(com);
            assert!(ensure(&exe), "ikonnya ikon lama");
            assert!(!ensure(&exe), "ikonnya sudah baru");
            std::fs::remove_dir_all(&folder).expect("folder uji bisa dihapus");
        }

        /// Menulis pengenalnya dengan jenis data yang dipakai Inno Setup.
        fn write_id_like_the_installer(shortcut: &Path) -> windows::core::Result<()> {
            let _com = Com::start();
            // Aman: objek COM dipakai selama fungsi ini.
            unsafe {
                let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
                let file: IPersistFile = link.cast()?;
                file.Load(&HSTRING::from(shortcut.as_os_str()), STGM_READWRITE)?;
                let store: IPropertyStore = link.cast()?;
                store.SetValue(&PKEY_AppUserModel_ID, &PROPVARIANT::from(ID))?;
                store.Commit()?;
                file.Save(&HSTRING::from(shortcut.as_os_str()), true)
            }
        }

        #[test]
        fn an_installed_app_keeps_its_shortcut() {
            let folder = std::env::temp_dir().join(format!("bftx-musik-pemasang-{}", std::process::id()));
            let shortcut = folder.join("Uji.lnk");
            let [installed, copy] = ["terpasang", "zip"].map(|part| folder.join(part).join("bftx-musik.exe"));
            for file in [&installed, &installed.with_file_name(UNINSTALLER), &copy] {
                std::fs::create_dir_all(file.parent().unwrap()).unwrap();
                std::fs::write(file, "").unwrap();
            }
            let ensure = |exe: &Path| ensure(&shortcut, exe, ID, "Uji").expect("pintasan bisa ditulis");

            assert!(ensure(&copy), "belum ada yang terpasang");
            assert!(ensure(&installed), "yang terpasang mengambil pintasannya");
            write_id_like_the_installer(&shortcut).expect("pengenalnya bisa ditulis");
            assert!(!ensure(&copy), "salinan lain membiarkannya");
            assert!(!ensure(&installed));
            std::fs::remove_file(&installed).unwrap();
            assert!(ensure(&copy), "yang terpasang sudah dihapus");
            std::fs::remove_dir_all(&folder).expect("folder uji bisa dihapus");
        }
    }
}
