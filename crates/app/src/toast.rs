//! Notifikasi Windows tentang video baru dari kanal langganan.
//!
//! Windows mengenali pengirimnya dari pintasan menu Start dengan pengenal yang
//! sama (lihat [`crate::identity`]). Tanpa pintasan itu notifikasinya tidak
//! tampil. Gambarnya harus berupa berkas di komputer ini, jadi disimpan dulu di
//! folder sementara, yang dihapus saat aplikasinya ditutup.
//!
//! Klik pada notifikasi yang sedang tampil sampai ke [`present`], dan klik di
//! pusat notifikasi ke [`crate::clicks`]. Keduanya membawa tandanya, lihat
//! [`Notice::mark`].

use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Mutex, PoisonError};
use std::{fs, thread};

use bftx_video_core::Engine;
use bftx_video_core::images::sized;
use bftx_video_core::model::Video;
use windows::Data::Xml::Dom::XmlDocument;
use windows::Foundation::TypedEventHandler;
use windows::UI::Notifications::{ToastNotification, ToastNotificationManager};
use windows::core::{HSTRING, IInspectable, Result};

use crate::clicks;
use crate::identity::{APP_ID, CLICK_CLASS};

/// Lebih banyak video sekaligus dari ini digabung dalam satu notifikasi.
const ALONE: usize = 3;
/// Notifikasi yang masih bisa diklik. Windows menyimpan 20 untuk tiap
/// aplikasi.
const KEPT: usize = 20;
/// Lebar gambar videonya, dan sisi foto kanalnya, dalam piksel. Dua kali ukuran
/// yang ditampilkan Windows, supaya tajam di layar yang rapat.
const PICTURE: f32 = 728.0;
const PHOTO: u32 = 96;

/// Satu notifikasi.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Notice {
    Video(Video),
    /// Beberapa video, urut dari yang terbaru.
    Several(Vec<Video>),
}

impl Notice {
    /// Notifikasi untuk `fresh`, yang urut dari yang terbaru. Yang terbaru
    /// ditampilkan terakhir, jadi paling atas di daftar notifikasi Windows.
    pub fn gather(fresh: Vec<Video>) -> Vec<Notice> {
        if fresh.len() > ALONE {
            return vec![Notice::Several(fresh)];
        }
        fresh.into_iter().rev().map(Notice::Video).collect()
    }

    pub fn title(&self) -> String {
        match self {
            Notice::Video(video) => video.title.clone(),
            Notice::Several(videos) => format!("{} video baru", videos.len()),
        }
    }

    pub fn detail(&self) -> String {
        match self {
            Notice::Video(video) => video.owner.name.clone(),
            Notice::Several(videos) => owners(videos),
        }
    }

    /// Video yang gambarnya dipakai.
    fn picture(&self) -> Option<&Video> {
        match self {
            Notice::Video(video) => Some(video),
            Notice::Several(videos) => videos.first(),
        }
    }

    /// Tanda notifikasi ini: ID video yang gambarnya dipakai. Sebuah video
    /// hanya diberitahukan sekali, jadi tandanya tidak pernah sama.
    fn mark(&self) -> &str {
        self.picture().map_or("", |video| &video.id)
    }
}

/// Mengambil notifikasi bertanda `mark` dari `shown`. Satu klik bisa sampai
/// lewat dua jalan, dan yang kedua tidak menemukannya lagi.
fn take<T>(shown: &mut Vec<(Notice, T)>, mark: &str) -> Option<Notice> {
    let place = shown.iter().position(|(notice, _)| notice.mark() == mark)?;
    Some(shown.remove(place).0)
}

/// Satu baris tentang video-video itu, untuk ditulis di jendela aplikasi.
pub fn summary(videos: &[Video]) -> String {
    match videos.len() {
        1 => format!("Video baru dari {}", owners(videos)),
        count => format!("{count} video baru dari {}", owners(videos)),
    }
}

/// Nama kanal-kanalnya, misalnya "Dapur Sari, Rumah Kayu, dan 3 kanal lain".
fn owners(videos: &[Video]) -> String {
    let mut names: Vec<&str> = Vec::new();
    for video in videos {
        if !names.contains(&video.owner.name.as_str()) {
            names.push(&video.owner.name);
        }
    }
    match names.as_slice() {
        [] => String::new(),
        [one] => (*one).to_owned(),
        [one, two] => format!("{one} dan {two}"),
        [one, two, three] => format!("{one}, {two}, dan {three}"),
        [one, two, rest @ ..] => format!("{one}, {two}, dan {} kanal lain", rest.len()),
    }
}

/// Notifikasi yang sudah ditampilkan, dan klik padanya.
pub struct Toasts {
    engine: Arc<Engine>,
    /// Tanda notifikasi yang diklik.
    clicks: Receiver<String>,
    clicked: Arc<dyn Fn(String) + Send + Sync>,
    /// Klik pada notifikasi yang sedang tampil hanya sampai ke sini selama
    /// notifikasinya dipegang.
    shown: Arc<Mutex<Vec<(Notice, ToastNotification)>>>,
}

impl Toasts {
    /// `wake` dipanggil tiap ada notifikasi yang diklik.
    pub fn new(engine: Arc<Engine>, wake: impl Fn() + Send + Sync + 'static) -> Toasts {
        let (sender, clicks) = mpsc::channel();
        let clicked: Arc<dyn Fn(String) + Send + Sync> = Arc::new(move |mark| {
            let _ = sender.send(mark);
            wake();
        });
        let for_centre = Arc::clone(&clicked);
        let _ = thread::Builder::new()
            .name("bftx-video-klik".to_owned())
            .spawn(move || clicks::listen(&CLICK_CLASS, move |mark| for_centre(mark)));
        Toasts { engine, clicks, clicked, shown: Arc::default() }
    }

    /// Menampilkan `notices` setelah gambarnya diunduh di utas sendiri. `quiet`
    /// tanpa bunyi, supaya video yang sedang diputar tidak terganggu.
    pub fn show(&self, notices: Vec<Notice>, quiet: bool) {
        let engine = Arc::clone(&self.engine);
        let clicked = Arc::clone(&self.clicked);
        let shown = Arc::clone(&self.shown);
        let _ = thread::Builder::new().name("bftx-video-notifikasi".to_owned()).spawn(move || {
            for notice in notices {
                let video = notice.picture();
                let picture = video.and_then(|video| store(&engine, &video.thumbnail(PICTURE), &video.id));
                let photo = match &notice {
                    Notice::Video(Video { owner, .. }) => owner.avatar.as_deref().zip(owner.id.as_deref()),
                    Notice::Several(_) => None,
                };
                let photo = photo.and_then(|(url, id)| store(&engine, &sized(url, PHOTO), id));
                let document = document(&notice, picture.as_deref(), photo.as_deref(), quiet);
                let (clicked, mark) = (Arc::clone(&clicked), notice.mark().to_owned());
                // Kalau Windows menolaknya, jumlahnya tetap tampil di sisi kiri
                // jendela.
                let Ok(toast) = present(&document, move || clicked(mark.clone())) else { continue };
                let mut shown = shown.lock().unwrap_or_else(PoisonError::into_inner);
                shown.push((notice, toast));
                let extra = shown.len().saturating_sub(KEPT);
                shown.drain(..extra);
            }
        });
    }

    /// Notifikasi yang diklik sejak bingkai lalu.
    pub fn clicks(&self) -> Vec<Notice> {
        let mut shown = self.shown.lock().unwrap_or_else(PoisonError::into_inner);
        self.clicks.try_iter().filter_map(|mark| take(&mut shown, &mark)).collect()
    }

    /// Menarik semua notifikasinya. Setelah aplikasinya ditutup, klik padanya
    /// tidak membuka apa-apa.
    pub fn clear(&self) {
        if let Ok(history) = ToastNotificationManager::History() {
            let _ = history.ClearWithId(&HSTRING::from(APP_ID));
        }
        let _ = fs::remove_dir_all(folder());
    }
}

/// Mengirim notifikasi berisi `document` ke Windows. `clicked` dipanggil dari
/// utas Windows.
fn present(document: &str, clicked: impl Fn() + Send + 'static) -> Result<ToastNotification> {
    let content = XmlDocument::new()?;
    content.LoadXml(&HSTRING::from(document))?;
    let toast = ToastNotification::CreateToastNotification(&content)?;
    let handler = TypedEventHandler::<ToastNotification, IInspectable>::new(move |_, _| {
        clicked();
        Ok(())
    });
    toast.Activated(&handler)?;
    // Aplikasinya tidak ikut terbuka lagi setelah komputernya dinyalakan ulang.
    // Windows 10 sebelum versi 2004 belum mengenal ini.
    let _ = toast.SetExpiresOnReboot(true);
    ToastNotificationManager::CreateToastNotifierWithId(&HSTRING::from(APP_ID))?.Show(&toast)?;
    Ok(toast)
}

/// Isi notifikasi dalam bentuk yang diminta Windows. `picture` dan `photo`
/// alamat berkas dari [`address`].
fn document(notice: &Notice, picture: Option<&str>, photo: Option<&str>, quiet: bool) -> String {
    let texts = [
        format!("<text hint-maxLines=\"2\">{}</text>", escaped(&notice.title())),
        format!("<text>{}</text>", escaped(&notice.detail())),
    ];
    let photo = photo
        .map(|address| format!("<image placement=\"appLogoOverride\" hint-crop=\"circle\" src=\"{address}\"/>"))
        .unwrap_or_default();
    let picture = picture.map(|address| format!("<image placement=\"hero\" src=\"{address}\"/>")).unwrap_or_default();
    let audio = if quiet { "<audio silent=\"true\"/>" } else { "" };
    format!(
        "<toast launch=\"{}\"><visual><binding template=\"ToastGeneric\">{}{photo}{picture}</binding></visual>{audio}</toast>",
        escaped(notice.mark()),
        texts.concat()
    )
}

/// Tulisan yang aman di dalam XML. Tanda yang tidak boleh ada di sana dibuang.
fn escaped(text: &str) -> String {
    let mut safe = String::with_capacity(text.len());
    for letter in text.chars() {
        match letter {
            '&' => safe.push_str("&amp;"),
            '<' => safe.push_str("&lt;"),
            '>' => safe.push_str("&gt;"),
            '"' => safe.push_str("&quot;"),
            '\'' => safe.push_str("&apos;"),
            '\u{FFFE}' | '\u{FFFF}' => {}
            letter if letter.is_control() => safe.push(' '),
            letter => safe.push(letter),
        }
    }
    safe
}

/// Tempat gambar-gambarnya selama aplikasi terbuka.
fn folder() -> PathBuf {
    std::env::temp_dir().join("bftx-video-notifikasi")
}

/// Mengunduh gambar di `url` ke berkas bernama `name`, dan mengembalikan alamat
/// berkasnya. Kosong kalau gagal: notifikasinya tetap tampil tanpa gambar.
fn store(engine: &Engine, url: &str, name: &str) -> Option<String> {
    let bytes = engine.image(url).ok()?;
    let kind = match bytes.as_slice() {
        [0xFF, 0xD8, 0xFF, ..] => "jpg",
        [0x89, b'P', b'N', b'G', ..] => "png",
        _ => return None,
    };
    let name: String = name.chars().filter(|letter| letter.is_ascii_alphanumeric() || "-_".contains(*letter)).collect();
    let folder = folder();
    fs::create_dir_all(&folder).ok()?;
    let path = folder.join(format!("{name}.{kind}"));
    fs::write(&path, bytes).ok()?;
    Some(address(&path))
}

/// Alamat `file:///` untuk sebuah berkas.
fn address(path: &Path) -> String {
    let mut address = "file:///".to_owned();
    for byte in path.to_string_lossy().replace('\\', "/").bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'/' | b':' | b'-' | b'_' | b'.' | b'~' => {
                address.push(char::from(byte));
            }
            other => address.push_str(&format!("%{other:02X}")),
        }
    }
    address
}

#[cfg(test)]
mod tests {
    use bftx_video_core::model::Owner;

    use super::*;

    fn video(id: &str, owner: &str) -> Video {
        let owner = Owner { name: owner.to_owned(), id: Some(format!("UC{owner}")), avatar: None };
        Video { id: id.to_owned(), title: format!("Video {id}"), owner, ..Video::default() }
    }

    #[test]
    fn a_few_videos_are_told_one_by_one() {
        let videos: Vec<Video> = ["c", "b", "a"].map(|id| video(id, "Dapur Sari")).to_vec();
        let titles: Vec<String> = Notice::gather(videos.clone()).iter().map(Notice::title).collect();
        assert_eq!(titles, ["Video a", "Video b", "Video c"], "yang terbaru terakhir");

        let owners = ["Dapur Sari", "Rumah Kayu", "Dapur Sari", "Sepeda Tua", "Peta Buta"];
        let many: Vec<Video> = owners.map(|owner| video("x", owner)).to_vec();
        let notices = Notice::gather(many.clone());
        assert_eq!(notices.len(), 1);
        assert_eq!(notices[0].title(), "5 video baru");
        assert_eq!(notices[0].detail(), "Dapur Sari, Rumah Kayu, dan 2 kanal lain");
        assert!(Notice::gather(Vec::new()).is_empty());

        assert_eq!(summary(&many[..1]), "Video baru dari Dapur Sari");
        assert_eq!(summary(&many[..3]), "3 video baru dari Dapur Sari dan Rumah Kayu");
        assert_eq!(summary(&many[..4]), "4 video baru dari Dapur Sari, Rumah Kayu, dan Sepeda Tua");
    }

    #[test]
    fn a_click_counts_once() {
        let several = Notice::Several(["d", "c"].map(|id| video(id, "Rumah Kayu")).to_vec());
        let notices =
            [Notice::Video(video("a", "Dapur Sari")), several.clone(), Notice::Video(video("b", "Peta Buta"))];
        let mut shown = notices.map(|notice| (notice, ())).to_vec();
        assert_eq!(take(&mut shown, "d"), Some(several));
        assert_eq!(take(&mut shown, "d"), None, "sampai lewat jalan yang kedua");
        assert_eq!(take(&mut shown, "b").map(|notice| notice.title()), Some("Video b".to_owned()));
        assert_eq!(shown.len(), 1);
    }

    /// Dibaca lagi oleh pembaca XML Windows, seperti yang akan dilakukannya
    /// dengan notifikasi yang sebenarnya.
    #[test]
    fn windows_can_read_the_document() {
        let title = "Kucing & \"anjing\" <3 'lucu'\u{8} \u{1F408}";
        let notice = Notice::Video(Video { title: title.to_owned(), ..video("a", "Dapur <Sari>") });
        let picture = address(Path::new(r"C:\Users\Budi Santoso\a#1&2.jpg"));
        assert_eq!(picture, "file:///C:/Users/Budi%20Santoso/a%231%262.jpg");
        let read = |document: &str| {
            let content = XmlDocument::new().unwrap();
            content.LoadXml(&HSTRING::from(document)).unwrap();
            content
        };
        let texts = |content: &XmlDocument, tag: &str| {
            let list = content.GetElementsByTagName(&HSTRING::from(tag)).unwrap();
            let texts = (0..list.Length().unwrap()).map(|place| list.Item(place).unwrap().InnerText().unwrap());
            texts.map(|text| text.to_string()).collect::<Vec<_>>()
        };
        let full = read(&document(&notice, Some(&picture), Some("file:///C:/b.png"), true));
        assert_eq!(texts(&full, "text"), ["Kucing & \"anjing\" <3 'lucu'  \u{1F408}", "Dapur <Sari>"]);
        assert_eq!((texts(&full, "image").len(), texts(&full, "audio").len()), (2, 1));
        let launch = full.DocumentElement().unwrap().GetAttribute(&HSTRING::from("launch")).unwrap();
        assert_eq!(launch, notice.mark(), "yang dikembalikan Windows saat diklik");

        let bare = read(&document(&notice, None, None, false));
        assert_eq!((texts(&bare, "image").len(), texts(&bare, "audio").len()), (0, 0));
    }
}
