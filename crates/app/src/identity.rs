//! Nama dan ikon BFTX Video di Windows.
//!
//! Kontrol media Windows, bilah tugas, dan menu Start mengenali aplikasi dari
//! pengenal aplikasinya (AppUserModelID). Program tanpa paket tidak punya
//! pengenal yang terdaftar, jadi kontrol media menulis "Unknown app". Di sini
//! proses ini diberi pengenal `BFTX.Video`, dan di menu Start dibuat pintasan
//! yang membawa pengenal yang sama. Dari pintasan itu Windows membaca nama dan
//! ikonnya.
//!
//! Pengenal hanya dipasang selama pintasannya dipakai. Tanpa pintasan, jendela
//! yang disematkan ke bilah tugas tidak tahu cara membuka aplikasinya lagi.
//!
//! Di pintasan itu juga tertulis kelas penerima klik pada notifikasi yang sudah
//! masuk ke pusat notifikasi (lihat [`crate::clicks`]).

use std::path::{Path, PathBuf};

use windows::core::GUID;

/// Pengenal aplikasi BFTX Video.
pub const APP_ID: &str = "BFTX.Video";
/// Kelas COM yang dipanggil Windows saat notifikasi di pusat notifikasi diklik.
pub const CLICK_CLASS: GUID = GUID::from_u128(0xcd06e985_8498_490a_86d6_cd440749b9d2);
/// Nama pintasan di menu Start, tanpa `.lnk`.
pub const SHORTCUT_NAME: &str = "BFTX Video";
const DESCRIPTION: &str = "Menonton video YouTube";

/// Letak pintasan `name` di folder Programs menu Start pengguna ini.
pub fn shortcut_path(name: &str) -> Option<PathBuf> {
    windows_identity::programs_folder().map(|folder| folder.join(format!("{name}.lnk")))
}

/// Memasang pengenal aplikasi `id` untuk proses ini. Harus dipanggil sebelum
/// jendela pertama dibuat.
pub fn claim_app_id(id: &str) -> Result<(), String> {
    windows_identity::claim(id)
}

/// Membuat pintasan `shortcut` ke program `exe` dengan pengenal `id` dan
/// penerima klik `clicks`, atau memperbaikinya kalau isinya lain. Benar kalau
/// pintasannya ditulis.
pub fn ensure_shortcut(shortcut: &Path, exe: &Path, id: &str, clicks: &GUID) -> Result<bool, String> {
    windows_identity::ensure(shortcut, exe, id, clicks, DESCRIPTION)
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
    let _ = std::thread::Builder::new().name("bftx-video-pintasan".to_owned()).spawn(move || {
        let _ = ensure_shortcut(&shortcut, &exe, APP_ID, &CLICK_CLASS);
    });
}

mod windows_identity {
    use std::mem::ManuallyDrop;
    use std::os::windows::ffi::OsStrExt;
    use std::path::{Path, PathBuf};

    use windows::Win32::Storage::EnhancedStorage::{PKEY_AppUserModel_ID, PKEY_AppUserModel_ToastActivatorCLSID};
    use windows::Win32::System::Com::StructuredStorage::{
        PROPVARIANT, PROPVARIANT_0, PROPVARIANT_0_0, PROPVARIANT_0_0_0,
    };
    use windows::Win32::System::Com::{
        CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemAlloc, CoTaskMemFree,
        CoUninitialize, IPersistFile, STGM_READ,
    };
    use windows::Win32::System::Variant::{VARENUM, VT_CLSID, VT_LPWSTR};
    use windows::Win32::UI::Shell::PropertiesSystem::IPropertyStore;
    use windows::Win32::UI::Shell::{
        FOLDERID_Programs, IShellLinkW, KF_FLAG_DEFAULT, SHGetKnownFolderPath, SetCurrentProcessExplicitAppUserModelID,
        ShellLink,
    };
    use windows::core::{GUID, HSTRING, Interface};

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

    pub fn ensure(shortcut: &Path, exe: &Path, id: &str, clicks: &GUID, description: &str) -> Result<bool, String> {
        let _com = Com::start();
        let right = |known: Known| {
            same_path(&known.target, exe) && known.id.as_deref() == Some(id) && known.clicks == Some(*clicks)
        };
        if read(shortcut).is_some_and(right) {
            return Ok(false);
        }
        write(shortcut, exe, id, clicks, description).map_err(|err| err.message())?;
        Ok(true)
    }

    fn same_path(first: &Path, second: &Path) -> bool {
        first.as_os_str().eq_ignore_ascii_case(second.as_os_str())
    }

    /// Isi sebuah pintasan.
    struct Known {
        target: PathBuf,
        id: Option<String>,
        clicks: Option<GUID>,
    }

    /// Isi pintasan `shortcut`, kalau bisa dibaca.
    fn read(shortcut: &Path) -> Option<Known> {
        if !shortcut.is_file() {
            return None;
        }
        // Aman: objek COM dipakai selama fungsi ini, dan nilai sifatnya dibaca
        // menurut jenisnya sebelum dilepas.
        unsafe {
            let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?;
            let file: IPersistFile = link.cast().ok()?;
            file.Load(&HSTRING::from(shortcut.as_os_str()), STGM_READ).ok()?;
            let mut buffer = [0u16; 1024];
            link.GetPath(&mut buffer, std::ptr::null_mut(), 0).ok()?;
            let end = buffer.iter().position(|unit| *unit == 0).unwrap_or(buffer.len());
            let target = PathBuf::from(String::from_utf16_lossy(&buffer[..end]));
            let store: IPropertyStore = link.cast().ok()?;
            let id = store.GetValue(&PKEY_AppUserModel_ID).ok()?;
            let id = &id.Anonymous.Anonymous;
            let clicks = store.GetValue(&PKEY_AppUserModel_ToastActivatorCLSID).ok()?;
            let clicks = &clicks.Anonymous.Anonymous;
            Some(Known {
                target,
                id: if id.vt == VT_LPWSTR { id.Anonymous.pwszVal.to_string().ok() } else { None },
                clicks: if clicks.vt == VT_CLSID { clicks.Anonymous.puuid.as_ref().copied() } else { None },
            })
        }
    }

    fn write(shortcut: &Path, exe: &Path, id: &str, clicks: &GUID, description: &str) -> windows::core::Result<()> {
        if let Some(folder) = shortcut.parent() {
            let _ = std::fs::create_dir_all(folder);
        }
        // Aman: objek COM dipakai selama fungsi ini.
        unsafe {
            let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
            link.SetPath(&HSTRING::from(exe.as_os_str()))?;
            if let Some(folder) = exe.parent() {
                link.SetWorkingDirectory(&HSTRING::from(folder.as_os_str()))?;
            }
            link.SetIconLocation(&HSTRING::from(exe.as_os_str()), 0)?;
            link.SetDescription(&HSTRING::from(description))?;

            let units: Vec<u16> = std::ffi::OsStr::new(id).encode_wide().chain([0]).collect();
            let store: IPropertyStore = link.cast()?;
            store.SetValue(&PKEY_AppUserModel_ID, &value(VT_LPWSTR, &units)?)?;
            store.SetValue(&PKEY_AppUserModel_ToastActivatorCLSID, &value(VT_CLSID, &[*clicks])?)?;
            store.Commit()?;

            let file: IPersistFile = link.cast()?;
            file.Save(&HSTRING::from(shortcut.as_os_str()), true)
        }
    }

    /// Nilai sifat berjenis `kind` yang menunjuk salinan `content`.
    fn value<T: Copy>(kind: VARENUM, content: &[T]) -> windows::core::Result<PROPVARIANT> {
        // Aman: salinannya sebesar isinya, dan dilepas bersama nilainya.
        let memory = unsafe { CoTaskMemAlloc(size_of_val(content)) }.cast::<T>();
        if memory.is_null() {
            return Err(windows::core::Error::from_thread());
        }
        unsafe { std::ptr::copy_nonoverlapping(content.as_ptr(), memory, content.len()) };
        Ok(PROPVARIANT {
            Anonymous: PROPVARIANT_0 {
                Anonymous: ManuallyDrop::new(PROPVARIANT_0_0 {
                    vt: kind,
                    wReserved1: 0,
                    wReserved2: 0,
                    wReserved3: 0,
                    Anonymous: PROPVARIANT_0_0_0 { puuid: memory.cast() },
                }),
            },
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_shortcut_is_only_rewritten_when_it_differs() {
        let folder = std::env::temp_dir().join(format!("bftx-video-pintasan-{}", std::process::id()));
        let shortcut = folder.join("Uji.lnk");
        let exe = std::env::current_exe().unwrap();
        let ensure = |id: &str, clicks: &GUID| ensure_shortcut(&shortcut, &exe, id, clicks).unwrap();
        assert!(ensure(APP_ID, &GUID::zeroed()), "belum ada");
        assert!(ensure(APP_ID, &CLICK_CLASS), "dari versi sebelumnya, tanpa penerima klik");
        assert!(!ensure(APP_ID, &CLICK_CLASS));
        assert!(ensure("BFTX.Lain", &CLICK_CLASS));
        assert_eq!(ensure_shortcut(&shortcut, &folder.join("lain.exe"), APP_ID, &CLICK_CLASS), Ok(true));
        assert!(ensure(APP_ID, &CLICK_CLASS), "programnya dipindah");
        remove_shortcut(&shortcut).unwrap();
        assert!(!shortcut.exists());
        let _ = std::fs::remove_dir_all(&folder);
    }
}
