//! Klik pada notifikasi yang sudah masuk ke pusat notifikasi Windows.
//!
//! Selama notifikasinya tampil di layar, kliknya sampai ke notifikasi yang
//! dibuat aplikasi ini (lihat [`crate::toast`]). Setelah itu Windows memanggil
//! kelas COM yang tertulis di pintasan menu Start (lihat
//! [`crate::identity::CLICK_CLASS`]) dengan tanda notifikasinya. Selama
//! "Jangan ganggu" menyala hanya jalan ini yang ada, karena notifikasinya
//! langsung masuk ke sana.
//!
//! Kelasnya dikenal Windows selama aplikasinya terbuka, dan tidak ditulis di
//! registri.

use std::ffi::c_void;

use windows::Win32::Foundation::CLASS_E_NOAGGREGATION;
use windows::Win32::System::Com::{
    CLSCTX_LOCAL_SERVER, CoIncrementMTAUsage, CoRegisterClassObject, IClassFactory, IClassFactory_Impl,
    REGCLS_MULTIPLEUSE,
};
use windows::Win32::UI::Notifications::{
    INotificationActivationCallback, INotificationActivationCallback_Impl, NOTIFICATION_USER_INPUT_DATA,
};
use windows::core::{BOOL, GUID, IUnknown, IUnknownImpl, Interface, PCWSTR, Ref, Result, implement};

/// Penerima klik. Windows memintanya lewat pabrik kelas, yang juga objek ini.
#[implement(IClassFactory, INotificationActivationCallback)]
struct Bell {
    clicked: Box<dyn Fn(String) + Send + Sync>,
}

/// Menerima klik untuk kelas `class` sampai aplikasinya ditutup. `clicked`
/// dipanggil dengan tanda notifikasinya, dari utas Windows. Utas yang
/// mendaftarkannya tidak boleh punya jendela, supaya kliknya tidak menunggu
/// jendela itu.
pub fn listen(class: &GUID, clicked: impl Fn(String) + Send + Sync + 'static) -> Result<()> {
    let bell = IClassFactory::from(Bell { clicked: Box::new(clicked) });
    // Aman: Windows memegang objeknya sampai proses ini berakhir.
    unsafe {
        CoIncrementMTAUsage()?;
        CoRegisterClassObject(class, &bell, CLSCTX_LOCAL_SERVER, REGCLS_MULTIPLEUSE)?;
    }
    Ok(())
}

impl IClassFactory_Impl for Bell_Impl {
    fn CreateInstance(&self, outer: Ref<IUnknown>, wanted: *const GUID, made: *mut *mut c_void) -> Result<()> {
        if outer.is_some() {
            return Err(CLASS_E_NOAGGREGATION.into());
        }
        let bell: INotificationActivationCallback = self.to_interface();
        // Aman: kedua alamatnya dari Windows, untuk jawaban panggilan ini.
        unsafe { bell.query(wanted, made).ok() }
    }

    fn LockServer(&self, _: BOOL) -> Result<()> {
        Ok(())
    }
}

impl INotificationActivationCallback_Impl for Bell_Impl {
    fn Activate(&self, _: &PCWSTR, mark: &PCWSTR, _: *const NOTIFICATION_USER_INPUT_DATA, _: u32) -> Result<()> {
        if !mark.is_null() {
            // Aman: tulisannya milik Windows selama panggilan ini.
            (self.clicked)(unsafe { mark.to_string() }?);
        }
        Ok(())
    }
}

/// Mengklik notifikasi bertanda `mark` seperti yang dilakukan pusat
/// notifikasi. Hanya untuk pemeriksaan.
#[doc(hidden)]
pub fn click(class: &GUID, mark: &str) -> Result<()> {
    use windows::Win32::System::Com::CoCreateInstance;
    use windows::core::HSTRING;
    // Aman: tulisannya hidup selama panggilannya.
    unsafe {
        CoIncrementMTAUsage()?;
        let bell: INotificationActivationCallback = CoCreateInstance(class, None, CLSCTX_LOCAL_SERVER)?;
        bell.Activate(&HSTRING::from(crate::identity::APP_ID), &HSTRING::from(mark), &[])
    }
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc;
    use std::time::Duration;

    use super::*;

    /// Bukan kelas aplikasinya, supaya aplikasi yang sedang terbuka di komputer
    /// ini tidak ikut dipanggil.
    const CLASS: GUID = GUID::from_u128(0x5f1c6a52_7d0e_4b0b_9a1e_3c0f5a1d7b64);

    #[test]
    fn a_click_in_the_notification_centre_arrives() {
        assert!(click(&CLASS, "belum").is_err(), "belum ada yang menerimanya");
        let (sender, marks) = mpsc::channel();
        listen(&CLASS, move |mark| sender.send(mark).unwrap()).unwrap();
        click(&CLASS, "aqz-KE-bpKQ").unwrap();
        assert_eq!(marks.recv_timeout(Duration::from_secs(5)).as_deref(), Ok("aqz-KE-bpKQ"));
    }
}
