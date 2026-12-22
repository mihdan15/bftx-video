//! Jenis galat mesin.

use std::fmt;

/// Galat yang bisa muncul dari mesin.
#[derive(Debug)]
pub enum Error {
    /// Permintaan jaringan gagal sebelum ada jawaban yang bisa dibaca.
    Network(String),
    /// Server menjawab dengan status HTTP yang tidak diharapkan.
    Status { code: u16, what: &'static str },
    /// Bentuk jawaban server tidak dikenal.
    Parse(String),
    /// YouTube tidak mengizinkan video ini diputar. `reason` adalah
    /// keterangan dari YouTube sendiri.
    Unplayable { status: String, reason: String },
    /// Jawaban YouTube tidak memuat format yang bisa diputar aplikasi ini.
    NoFormat,
    /// ID video tidak berbentuk ID video YouTube.
    BadVideoId(String),
    /// Belum masuk dengan akun Google, atau sesinya sudah tidak diterima
    /// YouTube.
    SignedOut,
    /// Galat baca tulis.
    Io(std::io::Error),
}

pub type Result<T> = std::result::Result<T, Error>;

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Network(msg) => write!(f, "jaringan gagal: {msg}"),
            Error::Status { code, what } => write!(f, "server menjawab {code} untuk {what}"),
            Error::Parse(msg) => write!(f, "jawaban server tidak dikenal: {msg}"),
            Error::Unplayable { status, reason } if reason.is_empty() => {
                write!(f, "video tidak bisa diputar ({status})")
            }
            Error::Unplayable { reason, .. } => write!(f, "{reason}"),
            Error::NoFormat => write!(f, "tidak ada format video yang bisa diputar"),
            Error::BadVideoId(id) => write!(f, "ID video tidak sah: {id}"),
            Error::SignedOut => write!(f, "akun Google belum masuk atau sesinya sudah habis"),
            Error::Io(err) => write!(f, "galat baca tulis: {err}"),
        }
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Error::Io(err) => Some(err),
            _ => None,
        }
    }
}

impl From<std::io::Error> for Error {
    fn from(err: std::io::Error) -> Self {
        Error::Io(err)
    }
}

impl From<ureq::Error> for Error {
    fn from(err: ureq::Error) -> Self {
        Error::Network(err.to_string())
    }
}

impl From<serde_json::Error> for Error {
    fn from(err: serde_json::Error) -> Self {
        Error::Parse(err.to_string())
    }
}
