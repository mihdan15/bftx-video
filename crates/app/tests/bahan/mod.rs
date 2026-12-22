//! Bahan bersama untuk uji: video, kanal, dan komentar karangan, dan pengambil
//! gambar palsu. Tidak ada yang berasal dari YouTube, supaya uji tidak
//! bergantung pada isi yang bisa berubah atau dihapus.
#![allow(dead_code, reason = "tiap berkas uji hanya memakai sebagian")]

pub mod film;

use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io::Cursor;
use std::sync::Arc;

use bftx_video_app::account::{Personal, Section, Stream as Row};
use bftx_video_app::images::Fetcher;
use bftx_video_app::store::Lists;
use bftx_video_app::view::{Home, Load};
use bftx_video_core::hls::{Sound, SoundKind};
use bftx_video_core::model::{
    Account, Broadcast, Channel, Chapter, Comment, Comments, Details, Feed, Item, Owner, Playlist, Shelf, Topic, Video,
};
use bftx_video_core::youtube::{Stream, parse_player};
use serde_json::json;

/// Pengenal yang dibuat dari sebuah nama.
fn slug(name: &str) -> String {
    name.chars().filter(char::is_ascii_alphanumeric).collect()
}

pub fn owner(name: &str) -> Owner {
    let slug = slug(name);
    Owner {
        name: name.to_owned(),
        id: Some(format!("UC{slug}")),
        avatar: Some(format!("https://yt3.ggpht.com/{slug}=s88")),
    }
}

pub fn channel(name: &str, subscribers: &str) -> Channel {
    let Owner { name, id, avatar } = owner(name);
    Channel {
        id: id.unwrap_or_default(),
        handle: Some(format!("@{}", slug(&name).to_lowercase())),
        name,
        avatar,
        subscribers: Some(subscribers.to_owned()),
        about: Some("Tentang kanal karangan ini, dalam satu kalimat pendek.".to_owned()),
    }
}

pub fn video(id: &str, title: &str, from: &str, views: &str, age: &str, seconds: u32) -> Video {
    Video {
        id: id.to_owned(),
        title: title.to_owned(),
        owner: owner(from),
        seconds: Some(seconds),
        views: Some(views.to_owned()),
        published: Some(age.to_owned()),
        ..Video::default()
    }
}

pub fn videos() -> Vec<Video> {
    vec![
        video("video-aaa01", "Naik Kereta Malam ke Surabaya", "Jalan Rel", "1,2 jt x ditonton", "3 minggu lalu", 1437),
        video("video-aaa02", "Rendang di Dapur Kecil", "Dapur Bu Sari", "842 rb x ditonton", "2 hari lalu", 912),
        video(
            "video-aaa03",
            "Membangun Rumah Kayu Sendirian, dari Hari Pertama sampai Atapnya Terpasang dan Hujan Pertama Turun",
            "Bengkel di Ujung Jalan Sebelah Rumah Kepala Desa",
            "5,7 jt x ditonton",
            "1 tahun lalu",
            11_178,
        ),
        video("video-aaa04", "Belajar Rust dari Nol", "Kelas Kode", "98 rb x ditonton", "5 bulan lalu", 3605),
        video("video-aaa05", "Konser Senja Kala di Teras Kota", "Senja Kala", "310 rb x ditonton", "8 jam lalu", 251),
        video("video-aaa06", "Kucing yang Menunggu di Stasiun", "Kisah Kota", "17 jt x ditonton", "4 tahun lalu", 61),
        video("video-aaa07", "Mendaki Lawu Lewat Candi Cetho", "Jejak Kaki", "44 rb x ditonton", "6 hari lalu", 2210),
        video("video-aaa08", "Merakit Sepeda Tua", "Bengkel Pak Min", "1,5 rb x ditonton", "11 jam lalu", 1822),
    ]
}

/// Video game, berita, dan olahraga, untuk rak topik lain.
pub fn more_videos(topic: &str) -> Vec<Video> {
    (1..=5)
        .map(|number| {
            let (id, title) = (format!("{topic:-<9.9}{number:02}"), format!("{topic} nomor {number}"));
            video(&id, &title, &format!("Kanal {topic}"), "12 rb x ditonton", "1 hari lalu", 300 + number)
        })
        .collect()
}

pub fn live(id: &str, title: &str, from: &str) -> Video {
    Video {
        broadcast: Broadcast::Live,
        seconds: None,
        views: Some("2,4 rb sedang menonton".to_owned()),
        published: None,
        ..video(id, title, from, "", "", 0)
    }
}

pub fn shorts() -> Vec<Video> {
    let short = |id: &str, title: &str| Video {
        short: true,
        seconds: None,
        ..video(id, title, "Kisah Kota", "2 jt x ditonton", "", 0)
    };
    ["Payung terbalik", "Ayam menyeberang", "Tukang parkir menari", "Hujan sebelah"]
        .iter()
        .enumerate()
        .map(|(index, title)| Video { published: None, ..short(&format!("shorts-aa{index:02}"), title) })
        .collect()
}

pub fn playlist(id: &str, title: &str, from: &str, size: &str) -> Playlist {
    Playlist {
        id: id.to_owned(),
        title: title.to_owned(),
        owner: owner(from),
        size: Some(size.to_owned()),
        thumbnail: Some(format!("https://i.ytimg.com/vi/{id}/mqdefault.jpg")),
    }
}

pub fn playlists() -> Vec<Playlist> {
    vec![
        playlist("PLaaaaaaaa1", "Lagu untuk Perjalanan Jauh", "Senja Kala", "42 video"),
        playlist("PLaaaaaaaa2", "Resep Sehari-hari", "Dapur Bu Sari", "118 video"),
        playlist("PLaaaaaaaa3", "Kereta dari Ujung ke Ujung", "Jalan Rel", "9 video"),
        playlist("PLaaaaaaaa4", "Rumah Kayu", "Bengkel Pak Min", "23 video"),
    ]
}

fn shelf(title: &str, items: impl IntoIterator<Item = Item>) -> Shelf {
    Shelf { title: title.to_owned(), items: items.into_iter().collect() }
}

/// Isi semua topik.
pub fn topics() -> HashMap<Topic, Load<Vec<Shelf>>> {
    let all = |videos: Vec<Video>| videos.into_iter().map(Item::Video);
    let music = vec![
        shelf("Video klip terbaru", all(videos())),
        shelf("Playlist pilihan", playlists().into_iter().map(Item::Playlist)),
    ];
    let news = vec![
        shelf("Jembatan baru dibuka", all(more_videos("Berita"))),
        shelf("Panen raya dimulai", all(more_videos("Kabar"))),
    ];
    let shorts = shelf("Shorts", all(shorts()));
    let on_air = vec![
        live("siaran-aa01", "Kamera Stasiun Tugu", "Jalan Rel"),
        live("siaran-aa02", "Radio Santai Sore", "Senja Kala"),
        live("siaran-aa03", "Lomba Layang-Layang", "Kisah Kota"),
    ];
    HashMap::from([
        (Topic::Music, Load::Ready(music)),
        (Topic::Gaming, Load::Ready(vec![shelf("Video Trending", all(more_videos("Game"))), shorts])),
        (Topic::News, Load::Ready(news)),
        (Topic::Sports, Load::Ready(vec![shelf("Sorotan", all(more_videos("Olahraga")))])),
        (Topic::Live, Load::Ready(vec![shelf("Live sekarang", all(on_air))])),
    ])
}

/// Bahan beranda yang disusun aplikasi.
pub fn home() -> Home {
    let hero = vec![videos()[2].clone(), more_videos("Game")[0].clone(), more_videos("Olahraga")[0].clone()];
    Home { hero, suggested: videos()[3..].to_vec(), news: more_videos("Berita")[..4].to_vec() }
}

/// Akun karangan yang semua isinya sudah dimuat.
pub fn personal() -> Personal {
    let videos = recommended();
    let channels = ["Jalan Rel", "Senja Kala", "Dapur Bu Sari", "Jejak Kaki", "Kelas Kode", "Bengkel Pak Min"];
    let lists = Lists {
        later: videos[9..17].to_vec(),
        liked: videos[3..9].to_vec(),
        channels: channels.map(|name| channel(name, "310 rb subscriber")).to_vec(),
        playlists: playlists(),
        latest: videos[6..18].to_vec(),
        latest_at: 1,
    };
    let row = |videos: &[Video], shorts: Vec<Video>| Row { videos: videos.to_vec(), shorts, ..Row::default() };
    Personal {
        account: Account {
            name: "Sari Contoh".to_owned(),
            handle: Some("@saricontoh".to_owned()),
            photo: Some("https://yt3.ggpht.com/SariContoh=s108".to_owned()),
        },
        home: row(&videos, shorts()),
        latest: row(&lists.latest, shorts()),
        history: row(&videos[4..20], Vec::new()),
        lists,
        progress: SECTIONS.map(|section| (section, Load::Ready(()))).into(),
    }
}

/// Semua bagian akun.
pub const SECTIONS: [Section; 8] = [
    Section::Identity,
    Section::Home,
    Section::Latest,
    Section::Channels,
    Section::Later,
    Section::Liked,
    Section::Playlists,
    Section::History,
];

/// Rekomendasi untuk akun karangan.
pub fn recommended() -> Vec<Video> {
    let mut videos = videos();
    videos.extend([
        video(
            "video-bbb01",
            "Menanam Cabai di Balkon Lantai Tujuh",
            "Kebun Atap",
            "221 rb x ditonton",
            "4 hari lalu",
            734,
        ),
        video(
            "video-bbb02",
            "Naik Angkot Keliling Kota Seharian",
            "Kisah Kota",
            "1,9 jt x ditonton",
            "2 bulan lalu",
            1540,
        ),
        video("video-bbb03", "Belajar Gitar dari Tiga Kunci", "Senja Kala", "88 rb x ditonton", "1 minggu lalu", 623),
        video(
            "video-bbb04",
            "Soto Lamongan untuk Sepuluh Orang",
            "Dapur Bu Sari",
            "402 rb x ditonton",
            "1 hari lalu",
            1104,
        ),
        video(
            "video-bbb05",
            "Memperbaiki Radio Tabung Peninggalan Kakek",
            "Bengkel Pak Min",
            "67 rb x ditonton",
            "3 hari lalu",
            2745,
        ),
        video(
            "video-bbb06",
            "Stasiun Kecil yang Hampir Dilupakan",
            "Jalan Rel",
            "530 rb x ditonton",
            "5 hari lalu",
            988,
        ),
        video("video-bbb07", "Menulis Kompilator Mungil", "Kelas Kode", "31 rb x ditonton", "2 minggu lalu", 5210),
        video("video-bbb08", "Semalam di Ranu Kumbolo", "Jejak Kaki", "276 rb x ditonton", "3 minggu lalu", 1690),
        video("video-bbb09", "Pasar Ikan Jam Tiga Pagi", "Kisah Kota", "3,1 jt x ditonton", "8 bulan lalu", 812),
        video(
            "video-bbb10",
            "Menyusun Rak Buku dari Peti Bekas",
            "Bengkel Pak Min",
            "154 rb x ditonton",
            "9 hari lalu",
            1320,
        ),
        video("video-bbb11", "Lagu Pengantar Hujan", "Senja Kala", "2,2 jt x ditonton", "1 bulan lalu", 238),
        video("video-bbb12", "Membaca Peta Tanpa Sinyal", "Jejak Kaki", "59 rb x ditonton", "6 bulan lalu", 905),
    ]);
    videos
}

pub fn chapters() -> Vec<Chapter> {
    [("Berangkat dari Gambir", 0), ("Makan di gerbong restorasi", 180), ("Tiba di Surabaya", 1200)]
        .map(|(title, start)| Chapter { title: title.to_owned(), start })
        .to_vec()
}

pub const DESCRIPTION: &str = "Perjalanan sembilan jam di gerbong ekonomi.

0:00 Berangkat dari Gambir
3:00 Makan di gerbong restorasi
20:00 Tiba di Surabaya

Peta perjalanannya: https://contoh.id/peta/kereta-malam
#kereta #perjalanan";

pub fn details(video: &Video) -> Details {
    Details {
        title: video.title.clone(),
        channel: channel(&video.owner.name, "1,26 jt subscriber"),
        views: Some("1.204.331 x ditonton".to_owned()),
        date: Some("1 Des 2026".to_owned()),
        age: Some("3 minggu lalu".to_owned()),
        likes: Some("111 rb".to_owned()),
        liked: None,
        subscribed: None,
        description: DESCRIPTION.to_owned(),
        related: videos()[1..].to_vec(),
        more_related: None,
        comments: Some("kunci-komentar".to_owned()),
        comment_count: Some("5,2 rb".to_owned()),
        chapters: chapters(),
        for_kids: false,
    }
}

fn comment(author: &str, text: &str, published: &str) -> Comment {
    Comment {
        author: author.to_owned(),
        author_id: Some(format!("UC{}", slug(author))),
        avatar: Some(format!("https://yt3.ggpht.com/{}=s88", slug(author))),
        text: text.to_owned(),
        published: published.to_owned(),
        likes: Some("87".to_owned()),
        ..Comment::default()
    }
}

pub fn comments() -> Comments {
    let mut first = comment("@jalanrel", "Terima kasih sudah menonton. Peta ada di keterangan video.", "2 minggu lalu");
    first.pinned = true;
    first.by_owner = true;
    let mut second = comment("@rina_sore", "Menit 3:00 paling lucu, saya putar berkali-kali.", "5 hari lalu");
    second.reply_count = Some("2".to_owned());
    second.replies = Some("kunci-balasan".to_owned());
    let long = "Saya naik kereta ini tiap bulan. ".repeat(40);
    Comments {
        total: Some("5.284 Komentar".to_owned()),
        list: vec![first, second, comment("@pakmin", long.trim(), "1 hari lalu")],
        more: None,
        sorts: vec![("Teratas".to_owned(), "a".to_owned()), ("Terbaru".to_owned(), "b".to_owned())],
    }
}

pub fn answers() -> Comments {
    Comments { list: vec![comment("@dewi", "Setuju.", "4 hari lalu")], ..Comments::default() }
}

pub fn feed(videos: Vec<Video>) -> Feed {
    Feed { items: videos.into_iter().map(Item::Video).collect(), more: None }
}

/// Jawaban pemutar karangan, untuk jalur subtitle dan gambar pratinjaunya.
pub fn stream(video: &Video) -> Stream {
    let track = |name: &str, language: &str| json!({ "baseUrl": "https://contoh.invalid/teks", "name": { "simpleText": name }, "languageCode": language });
    let spec = "https://i.ytimg.com/sb/uji/storyboard3_L$L/$N.jpg|160#90#60#5#5#24000#M$M#rs";
    let answer = json!({
        "playabilityStatus": { "status": "OK" },
        "streamingData": { "hlsManifestUrl": "https://contoh.invalid/daftar" },
        "videoDetails": { "videoId": video.id, "title": video.title, "lengthSeconds": "1437" },
        "captions": { "playerCaptionsTracklistRenderer": {
            "captionTracks": [track("Indonesia", "id"), track("Inggris (dibuat otomatis)", "en")]
        } },
        "storyboards": { "playerStoryboardSpecRenderer": { "spec": spec } }
    });
    parse_player(&answer, &video.id, "uji").expect("jawaban karangan ini lengkap")
}

/// Suara asli berbahasa Indonesia dengan beberapa dub.
pub fn sounds() -> Vec<Sound> {
    let sound = |id: &str, name: &str, kind: SoundKind| Sound {
        id: id.to_owned(),
        name: name.to_owned(),
        language: id.split('.').next().unwrap_or_default().to_owned(),
        kind,
        loudness: None,
        url: "https://contoh.invalid/suara".to_owned(),
    };
    vec![
        sound("id.4", "Indonesia", SoundKind::Original),
        sound("ar.10", "Arab", SoundKind::AutoDub),
        sound("en.3", "Inggris", SoundKind::Dub),
        sound("ja.10", "Jepang", SoundKind::AutoDub),
        sound("zh-Hant.10", "Mandarin (Tradisional)", SoundKind::AutoDub),
        sound("es-419.10", "Spanyol (Amerika Latin)", SoundKind::AutoDub),
        sound("es-US.10", "Spanyol (AS)", SoundKind::AutoDub),
    ]
}

/// Pengambil gambar yang melukis sendiri.
pub fn painter() -> Fetcher {
    Arc::new(|url: &str| Ok(painted(url)))
}

/// Berkas PNG yang warnanya ditentukan alamatnya: dua warna yang berbaur dari
/// atas ke bawah, dengan bulatan dan sebuah bukit. Foto kanal berbentuk
/// persegi, gambar Shorts tegak, dan gambar lain melebar.
pub fn painted(url: &str) -> Vec<u8> {
    // Ukuran gambar video yang berbeda tetap memakai warna yang sama.
    let name = url.rsplit_once('/').map_or(url, |(name, file)| if file.contains('=') { url } else { name });
    let mut hasher = DefaultHasher::new();
    name.hash(&mut hasher);
    let seed = hasher.finish().to_le_bytes();
    let color = |at: usize| [50 + seed[at] / 2, 40 + seed[at + 1] / 2, 70 + seed[at + 2] / 2];
    let (top, bottom, dot) = (color(0), color(3), color(5));
    let (width, height) = if url.contains("ggpht") {
        (96_u32, 96_u32)
    } else if url.ends_with("/oar2.jpg") || url.ends_with("/frame0.jpg") {
        (180, 320)
    } else {
        (320, 180)
    };
    let (sun_x, sun_y) = (width as f32 * (0.25 + f32::from(seed[6]) / 510.0), height as f32 * 0.42);
    let radius = height as f32 * 0.22;
    let picture = image::RgbaImage::from_fn(width, height, |x, y| {
        let (dx, dy) = (x as f32 - sun_x, y as f32 - sun_y);
        let t = y as f32 / (height - 1) as f32;
        let hill = 0.74 + 0.1 * (x as f32 / width as f32 * 9.0 + f32::from(seed[7])).sin();
        let rgb = if t > hill {
            bottom.map(|part| part / 2)
        } else if dx * dx + dy * dy < radius * radius {
            dot.map(|part: u8| part.saturating_add(50))
        } else {
            [0, 1, 2].map(|part| (f32::from(top[part]) * (1.0 - t) + f32::from(bottom[part]) * t) as u8)
        };
        image::Rgba([rgb[0], rgb[1], rgb[2], 255])
    });
    let mut bytes = Vec::new();
    picture.write_to(&mut Cursor::new(&mut bytes), image::ImageFormat::Png).expect("PNG bisa ditulis");
    bytes
}
