//! Jendela aplikasi, dan yang dijalankan di dalamnya.
//!
//! Yang dijalankan adalah satu [`Program`]. Selama tidak ada yang berubah,
//! tidak ada yang dijalankan sama sekali. Selama jendelanya disembunyikan atau
//! dikecilkan ke bilah tugas, hanya [`Program::logic`] yang jalan dan tidak
//! ada yang digambar.

use std::cell::Cell;
use std::fmt;

use egui::{Color32, Context, IconData, RawInput, Ui, ViewportBuilder};

use crate::gpu::Canvas;

mod shell;

/// Isi jendela.
pub trait Program {
    /// Pekerjaan yang tidak menggambar. Dijalankan di awal tiap bingkai, dan
    /// juga selama jendelanya tidak tampil.
    fn logic(&mut self, ctx: &Context, frame: &Frame);

    /// Menyusun satu bingkai. Hanya dipanggil kalau bingkainya digambar.
    fn ui(&mut self, ui: &mut Ui);

    /// Mengubah masukan sebelum dibaca egui. Dipakai program pemeriksa untuk
    /// mengeklik dan mengetik.
    fn input(&mut self, _ctx: &Context, _input: &mut RawInput) {}

    /// Warna jendela di belakang isinya.
    fn background(&self) -> Color32;

    /// Jendelanya akan ditutup.
    fn closing(&mut self) {}
}

/// Yang bisa ditanyakan ke jendelanya.
pub struct Frame {
    window: isize,
    canvas: Canvas,
    card: String,
    broken: Cell<bool>,
}

impl Frame {
    /// Pegangan jendelanya (HWND), untuk fungsi Windows.
    pub fn handle(&self) -> isize {
        self.window
    }

    /// Tempat gambar video dipasang.
    pub fn canvas(&self) -> Canvas {
        self.canvas.clone()
    }

    /// Kartu grafis yang menggambarnya dan versi drivernya.
    pub fn graphics(&self) -> &str {
        &self.card
    }

    /// Menganggap kartu grafisnya terputus mulai bingkai ini. Untuk
    /// pemeriksaan.
    pub fn lose_graphics(&self) {
        self.broken.set(true);
    }
}

/// Jendela yang tidak bisa dibuka, atau yang tidak bisa digambar lagi.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    /// Tidak ada kartu grafis atau prosesor yang bisa menggambarnya.
    Graphics(String),
    /// Jendelanya sendiri tidak bisa dibuat.
    Window(String),
    /// Kartu grafisnya terputus selagi dipakai, misalnya karena drivernya
    /// diperbarui atau dimulai ulang Windows. Programnya sudah ditutup dengan
    /// baik, jadi cukup dibuka lagi.
    Lost(String),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Graphics(detail) => write!(f, "jendelanya tidak bisa digambar: {detail}"),
            Error::Window(detail) => write!(f, "jendelanya tidak bisa dibuat: {detail}"),
            Error::Lost(detail) => write!(f, "kartu grafisnya terputus: {detail}"),
        }
    }
}

impl std::error::Error for Error {}

/// Pengaturan jendela saat dibuka.
pub struct Options {
    pub viewport: ViewportBuilder,
    /// Ikonnya, menurut lebarnya dalam piksel.
    pub icon: fn(usize) -> IconData,
}

/// Membuka jendela dan menjalankan program dari `create` sampai jendelanya
/// ditutup.
pub fn run<'a>(options: Options, create: impl FnOnce(&Context, &Frame) -> Box<dyn Program> + 'a) -> Result<(), Error> {
    shell::run(options, Box::new(create))
}
