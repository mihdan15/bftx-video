//! Film terbuka Blender, untuk gambar layar di situs unduhan (`web/`).
//!
//! Gambar situs dilihat siapa saja, jadi isinya film yang lisensinya
//! membolehkan itu: CC BY, dengan sebutan "(CC) Blender Foundation |
//! studio.blender.org". Logo Blender tidak termasuk dalam lisensinya, jadi yang
//! dipakai potongan adegannya, tanpa sampul buatan yang memuat logo. Judul dan
//! angkanya dari YouTube, 22 Desember 2026.

use std::fs;
use std::io::Cursor;
use std::path::Path;
use std::sync::Arc;

use bftx_video_app::images::Fetcher;
use bftx_video_app::store::Library;
use bftx_video_app::view::Home;
use bftx_video_core::Engine;
use bftx_video_core::model::{Channel, Details, Owner, Video};
use eframe::egui::ColorImage;
use image::{ImageFormat, RgbImage, imageops};
use serde_json::{Value, json};

const STUDIO: (&str, &str, &str) = ("Blender Studio", "UCz75RVbH8q2jdBJ4SnwuZZQ", "579 rb subscriber");
const BLENDER: (&str, &str, &str) = ("Blender", "UCSMOQeBJ2RAnuFungnQOxLg", "1,26 jt subscriber");

struct Film {
    id: &'static str,
    title: &'static str,
    maker: (&'static str, &'static str, &'static str),
    views: &'static str,
    age: &'static str,
    seconds: u32,
    /// Berkas potongan adegannya di server gambar YouTube.
    still: &'static str,
}

/// Lisensi film dari 2019 ke atas CC BY 4.0, yang lebih lama CC BY 3.0.
const FILMS: [Film; 8] = [
    Film {
        id: "WhWc3b3KhnY",
        title: "Spring - Blender Open Movie",
        maker: STUDIO,
        views: "11 jt x ditonton",
        age: "7 tahun lalu",
        seconds: 464,
        still: "maxres3",
    },
    Film {
        id: "_cMxraX_5RE",
        title: "Sprite Fright - Blender Open Movie",
        maker: STUDIO,
        views: "9,6 jt x ditonton",
        age: "5 tahun lalu",
        seconds: 630,
        still: "maxres1",
    },
    Film {
        id: "l5OZu-IrXpw",
        title: "SINGULARITY - Painterly Space Adventure",
        maker: STUDIO,
        views: "634 rb x ditonton",
        age: "7 bulan lalu",
        seconds: 391,
        still: "maxres3",
    },
    Film {
        id: "u9lj-c29dxI",
        title: "WING IT! - Blender Open Movie",
        maker: STUDIO,
        views: "1,2 jt x ditonton",
        age: "3 tahun lalu",
        seconds: 238,
        still: "maxres3",
    },
    Film {
        id: "UXqq0ZvbOnk",
        title: "CHARGE - Blender Open Movie",
        maker: STUDIO,
        views: "2,5 jt x ditonton",
        age: "4 tahun lalu",
        seconds: 263,
        still: "maxres2",
    },
    Film {
        id: "eRsGyueVLvQ",
        title: "Sintel - Open Movie by Blender Foundation",
        maker: BLENDER,
        views: "5,8 jt x ditonton",
        age: "16 tahun lalu",
        seconds: 888,
        still: "maxres1",
    },
    Film {
        id: "YE7VzlLtp-4",
        title: "Big Buck Bunny",
        maker: BLENDER,
        views: "9 jt x ditonton",
        age: "18 tahun lalu",
        seconds: 597,
        still: "maxresdefault",
    },
    Film {
        id: "PVGeM40dABA",
        title: "Coffee Run - Blender Open Movie",
        maker: STUDIO,
        views: "1 jt x ditonton",
        age: "6 tahun lalu",
        seconds: 185,
        still: "maxres1",
    },
];

/// Semua filmnya, Spring yang pertama.
pub fn all() -> Vec<Video> {
    FILMS
        .iter()
        .map(|film| {
            let (name, id, _) = film.maker;
            Video {
                id: film.id.to_owned(),
                title: film.title.to_owned(),
                // Foto kedua kanal ini berupa logo, jadi tidak dipakai.
                owner: Owner { name: name.to_owned(), id: Some(id.to_owned()), avatar: None },
                seconds: Some(film.seconds),
                views: Some(film.views.to_owned()),
                published: Some(film.age.to_owned()),
                ..Video::default()
            }
        })
        .collect()
}

/// Film yang judulnya diawali `start`.
pub fn named(start: &str) -> Video {
    all().into_iter().find(|film| film.title.starts_with(start)).expect("filmnya ada di daftar")
}

pub fn home() -> Home {
    let films = all();
    Home { hero: films[..5].to_vec(), suggested: films[5..].to_vec(), news: Vec::new() }
}

/// Koleksi orang yang sudah menonton beberapa filmnya.
pub fn library() -> Library {
    let mut library = Library::default();
    for (start, position, at) in [("Coffee", 74, 1), ("Sintel", 512, 2), ("Big Buck", 238, 3)] {
        let film = named(start);
        library.watched(&film, position, film.seconds.unwrap_or_default(), at);
    }
    let lists = &mut library.lists;
    for start in ["WING", "SINGULARITY", "Spring"] {
        lists.set_later(&named(start), true);
    }
    for start in ["Sintel", "CHARGE", "Sprite"] {
        lists.set_liked(&named(start), true);
    }
    for (name, id, subscribers) in [BLENDER, STUDIO] {
        let channel = Channel {
            id: id.to_owned(),
            name: name.to_owned(),
            subscribers: Some(subscribers.to_owned()),
            avatar: None,
            handle: None,
            about: None,
        };
        lists.set_following(&channel, true);
    }
    library
}

/// Keterangan dan bab sebuah film dari YouTube. Video terkait dan komentar dari
/// orang lain tidak ikut.
pub fn details(engine: &Engine, film: &Video) -> Details {
    let details = engine.youtube.details(&film.id).expect("keterangan filmnya bisa dibaca");
    let mut channel = details.channel.clone();
    channel.avatar = None;
    Details {
        title: film.title.clone(),
        channel,
        related: all().into_iter().filter(|other| other.id != film.id).collect(),
        more_related: None,
        comments: None,
        ..details
    }
}

/// Menyimpan film yang sama untuk potret Android: daftar film, koleksi,
/// keterangan film `watched`, dan potongan adegan tiap film.
pub fn write(engine: &Engine, watched: &str, folder: &Path) {
    let details = details(engine, &named(watched));
    let chapters: Vec<Value> =
        details.chapters.iter().map(|chapter| json!({ "title": chapter.title, "start": chapter.start })).collect();
    let about = json!({
        "title": details.title,
        "channel": details.channel,
        "views": details.views,
        "date": details.date,
        "age": details.age,
        "likes": details.likes,
        "description": details.description,
        "related": details.related,
        "chapters": chapters,
    });
    fs::create_dir_all(folder).expect("foldernya bisa dibuat");
    for (name, content) in [("film.json", json!(all())), ("koleksi.json", json!(library())), ("keterangan.json", about)]
    {
        fs::write(folder.join(name), content.to_string()).expect("berkasnya bisa ditulis");
    }
    for film in FILMS {
        let still = still(engine, film.id).expect("potongan adegannya bisa diambil");
        still.save(folder.join(format!("{}.png", film.id))).expect("potongan adegannya bisa disimpan");
    }
}

/// Pengambil gambar untuk aplikasinya. Gambar video diganti potongan adegan,
/// dan sisanya, misalnya lembar pratinjau, diambil apa adanya.
pub fn pictures(engine: Arc<Engine>) -> Fetcher {
    Arc::new(move |url: &str| {
        let id = url.strip_prefix("https://i.ytimg.com/vi/").and_then(|rest| rest.split('/').next());
        let Some(id) = id else {
            return engine.image(url).map_err(|err| err.to_string());
        };
        let mut bytes = Vec::new();
        let still = still(&engine, id)?;
        still.write_to(&mut Cursor::new(&mut bytes), ImageFormat::Png).map_err(|err| err.to_string())?;
        Ok(bytes)
    })
}

/// Potongan adegan sebuah film sebagai gambar videonya.
pub fn frame(engine: &Engine, film: &Video) -> ColorImage {
    let still = still(engine, &film.id).expect("potongan adegannya bisa diambil");
    ColorImage::from_rgb([still.width() as usize, still.height() as usize], &still)
}

fn still(engine: &Engine, id: &str) -> Result<RgbImage, String> {
    let film = FILMS.iter().find(|film| film.id == id).ok_or("film ini tidak ada di daftar")?;
    let url = format!("https://i.ytimg.com/vi/{id}/{}.jpg", film.still);
    let bytes = engine.image(&url).map_err(|err| err.to_string())?;
    let picture = image::load_from_memory(&bytes).map_err(|err| err.to_string())?;
    Ok(without_bars(&picture.into_rgb8()))
}

/// Gambar tanpa pita hitam di atas dan bawahnya. Film layar lebar disimpan
/// YouTube di gambar 16:9.
fn without_bars(picture: &RgbImage) -> RgbImage {
    let (width, height) = picture.dimensions();
    let lit = |y: &u32| (0..width).any(|x| picture.get_pixel(x, *y).0.iter().any(|part| *part > 48));
    let top = (0..height / 2).find(lit).unwrap_or(0);
    let bottom = (0..height / 2).find(|up| lit(&(height - 1 - up))).unwrap_or(0);
    // Kedua pitanya sama tinggi. Tepinya ikut terpotong dua piksel, karena di
    // situ warnanya bercampur dengan hitam.
    let bar = match top.min(bottom) {
        0..4 => 0,
        bar => bar + 2,
    };
    imageops::crop_imm(picture, 0, bar, width, height - 2 * bar).to_image()
}
