//! Daftar HLS dari YouTube.
//!
//! Jawaban `player` membawa alamat daftar utama HLS. Di dalamnya ada gambar
//! H.264 sampai 1080p, VP9 sampai 4K (tidak untuk video anak), suara AAC di
//! daftar terpisah, dan subtitle. Pemutar bawaan Windows hanya bisa memutar
//! varian H.264-nya, jadi daftar utamanya ditulis ulang di sini sebelum
//! diberikan ke pemutar: hanya H.264, satu varian per kualitas, dan suara yang
//! dipilih.

pub mod ts;

use crate::language;

/// itag suara di daftar HLS: AAC-LC sekitar 128 kbps, lalu HE-AAC sekitar
/// 48 kbps.
const AUDIO_GROUPS: [&str; 2] = ["234", "233"];

/// Kualitas yang dikenal pengguna, dari yang terkecil.
const LADDER: [u32; 8] = [144, 240, 360, 480, 720, 1080, 1440, 2160];

/// Satu pilihan kualitas gambar.
#[derive(Debug, Clone, PartialEq)]
pub struct Variant {
    /// Angka kualitas yang ditulis di menu, misalnya 1080 untuk 1080p.
    pub quality: u32,
    pub width: u32,
    pub height: u32,
    pub fps: f32,
    /// Bit per detik menurut daftar. Pemutar Windows menyebut varian dengan
    /// angka ini.
    pub bandwidth: u32,
}

impl Variant {
    /// Beban untuk komputernya: piksel yang harus digambar tiap detik.
    pub fn load(&self) -> u64 {
        u64::from(self.width) * u64::from(self.height) * self.fps.max(1.0).round() as u64
    }
}

/// Satu subtitle buatan pengunggah.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Subtitle {
    /// Nama bahasanya seperti ditulis YouTube.
    pub name: String,
    pub language: String,
    /// Alamat daftar segmen WebVTT.
    pub url: String,
}

/// Jenis sebuah suara. Urutannya juga urutan di menu untuk bahasa yang sama.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum SoundKind {
    /// Suara asli videonya.
    Original,
    /// Dub dari pengunggahnya.
    Dub,
    /// Dub yang dibuat YouTube dengan mesin.
    AutoDub,
    /// Dengan narator yang menceritakan gambarnya.
    Described,
    Other,
}

/// Satu suara yang bisa dipilih: suara asli atau dub.
#[derive(Debug, Clone, PartialEq)]
pub struct Sound {
    /// Tanda dari YouTube: bahasa lalu angka jenisnya, misalnya `id.10`.
    /// Tandanya sama di video lain, jadi dipakai untuk mengingat pilihan.
    pub id: String,
    /// Nama bahasanya, dengan wilayahnya kalau bahasa yang sama ditawarkan
    /// lebih dari sekali.
    pub name: String,
    pub language: String,
    pub kind: SoundKind,
    /// Kekerasan suara ini, dalam LUFS.
    pub loudness: Option<f32>,
    /// Alamat daftar segmennya.
    pub url: String,
}

/// Baris satu varian gambar di daftar utama, dan alamat daftar segmennya.
#[derive(Debug, Clone, PartialEq)]
struct Picture {
    line: String,
    url: String,
}

/// Kekerasan suara yang dianggap wajar oleh YouTube, dalam LUFS. Yang lebih
/// keras dari ini dipelankan, supaya volumenya tidak melompat antarvideo.
const REFERENCE_LUFS: f32 = -14.0;
/// Paling banyak suaranya dipelankan sekian desibel.
const MOST_DAMPING_DB: f32 = 12.0;

/// Daftar utama yang sudah siap diberikan ke pemutar.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Master {
    /// Urut seperti `variants`.
    pictures: Vec<Picture>,
    /// Pilihan kualitas, dari yang terkecil.
    pub variants: Vec<Variant>,
    /// Pilihan suara: yang asli, lalu yang lain menurut abjad. Kosong kalau
    /// suaranya menyatu dengan gambar, seperti siaran langsung.
    pub sounds: Vec<Sound>,
    pub subtitles: Vec<Subtitle>,
    /// Kekerasan suara asli menurut YouTube, dalam LUFS.
    pub loudness: Option<f32>,
}

impl Master {
    /// Isi daftar utama dengan suara ke-`sound` saja, untuk pemutar Windows.
    pub fn playlist(&self, sound: usize) -> String {
        self.written(self.sound(sound).map_or(&[], std::slice::from_ref))
    }

    /// Suara ke-`index`, atau yang asli kalau tidak ada.
    pub fn sound(&self, index: usize) -> Option<&Sound> {
        self.sounds.get(index).or(self.sounds.first())
    }

    /// Pengali volume untuk suara ke-`sound`, dari 0 sampai 1. Yang lebih keras
    /// dari biasanya dipelankan, yang pelan dibiarkan.
    pub fn gain(&self, sound: usize) -> f32 {
        let loudness = self.sound(sound).and_then(|sound| sound.loudness).or(self.loudness);
        let excess = loudness.filter(|loudness| loudness.is_finite()).unwrap_or(REFERENCE_LUFS) - REFERENCE_LUFS;
        10.0_f32.powf(-excess.clamp(0.0, MOST_DAMPING_DB) / 20.0)
    }

    /// Alamat daftar segmen varian dengan bandwidth itu.
    pub fn picture(&self, bandwidth: u32) -> Option<&str> {
        let index = self.variants.iter().position(|variant| variant.bandwidth == bandwidth)?;
        self.pictures.get(index).map(|picture| picture.url.as_str())
    }

    /// Isi daftar utama dengan semua suaranya, untuk pemutar Android, yang
    /// bisa berganti suara tanpa memuat ulang gambarnya. Nama tiap suara di
    /// sana nomor urutnya di [`Master::sounds`].
    pub fn playlist_with_every_sound(&self) -> String {
        self.written(&self.sounds)
    }

    fn written(&self, sounds: &[Sound]) -> String {
        let mut playlist = String::from("#EXTM3U\n#EXT-X-INDEPENDENT-SEGMENTS\n");
        for (index, sound) in sounds.iter().enumerate() {
            let default = if index == 0 { "YES" } else { "NO" };
            let language = match sound.language.as_str() {
                "" => String::new(),
                language => format!(",LANGUAGE=\"{language}\""),
            };
            playlist.push_str(&format!(
                "#EXT-X-MEDIA:TYPE=AUDIO,GROUP-ID=\"suara\",NAME=\"{index}\"{language},DEFAULT={default},AUTOSELECT=YES,URI=\"{}\"\n",
                sound.url
            ));
        }
        for Picture { line, url } in &self.pictures {
            playlist.push_str(&format!("{line}\n{url}\n"));
        }
        playlist
    }
}

/// Suara yang dipasang kalau yang terakhir dipilih pengguna `wanted`, yaitu
/// [`Sound::id`] atau kode bahasa saja. Tanpa pilihan, dan untuk video yang
/// tidak punya bahasa itu, dipakai suara aslinya.
pub fn choose_sound(sounds: &[Sound], wanted: Option<&str>) -> usize {
    let Some(wanted) = wanted else { return 0 };
    if let Some(exact) = sounds.iter().position(|sound| sound.id == wanted) {
        return exact;
    }
    let code = wanted.split('.').next().unwrap_or_default();
    let base = language::base(code);
    let same = |sound: &Sound| language::base(&sound.language) == base;
    // Video yang memang berbahasa itu tidak perlu dub.
    if base.is_empty() || sounds.first().is_some_and(same) {
        return 0;
    }
    let exact = sounds.iter().position(|sound| sound.language == code);
    exact.or_else(|| sounds.iter().position(same)).unwrap_or(0)
}

/// Menulis ulang daftar utama HLS di alamat `base`. `None` kalau tidak ada
/// varian H.264 di dalamnya.
pub fn prepare(master: &str, base: &str) -> Option<Master> {
    let mut audio: Vec<(String, bool, Sound)> = Vec::new();
    let mut subtitles: Vec<Subtitle> = Vec::new();
    let mut streams: Vec<(String, String)> = Vec::new();
    let mut loudness = None;

    let mut lines = master.lines().map(str::trim).filter(|line| !line.is_empty());
    while let Some(line) = lines.next() {
        if let Some(list) = line.strip_prefix("#EXT-X-MEDIA:") {
            let Some(uri) = attribute(list, "URI") else { continue };
            let url = resolve(base, &uri);
            match attribute(list, "TYPE").as_deref() {
                Some("AUDIO") => {
                    let group = attribute(list, "GROUP-ID").unwrap_or_default();
                    let default = attribute(list, "DEFAULT").as_deref() == Some("YES");
                    audio.push((group, default, sound(list, url)));
                }
                Some("SUBTITLES") => {
                    let language = attribute(list, "LANGUAGE").unwrap_or_default();
                    let name = attribute(list, "NAME").unwrap_or_else(|| language.clone());
                    if !subtitles.iter().any(|kept| kept.name == name) {
                        subtitles.push(Subtitle { name, language, url });
                    }
                }
                _ => {}
            }
        } else if let Some(list) = line.strip_prefix("#EXT-X-STREAM-INF:") {
            let Some(uri) = lines.next() else { break };
            loudness = loudness.or_else(|| attribute(list, "YT-EXT-ABSOLUTE-LOUDNESS")?.parse().ok());
            streams.push((list.to_owned(), resolve(base, uri)));
        }
    }

    let group = AUDIO_GROUPS.iter().find(|group| audio.iter().any(|(found, ..)| found == *group));
    let sounds = group.map_or_else(Vec::new, |group| {
        arranged(audio.iter().filter(|(found, ..)| found == group).map(|(_, default, sound)| (*default, sound.clone())))
    });

    let mut kept: Vec<(Variant, Codec, String)> = Vec::new();
    for (list, url) in &streams {
        let Some((variant, codec)) = h264(list) else { continue };
        let same = |(found, ..): &(Variant, Codec, String)| {
            found.quality == variant.quality && (found.fps - variant.fps).abs() < 1.0
        };
        match kept.iter_mut().find(|entry| same(entry)) {
            // Varian yang sama muncul dua kali kalau ditawarkan dengan dua
            // suara. Yang bitnya lebih banyak memakai suara yang lebih baik.
            Some(entry) if entry.0.bandwidth < variant.bandwidth => *entry = (variant, codec, url.clone()),
            Some(_) => {}
            None => kept.push((variant, codec, url.clone())),
        }
    }
    if kept.is_empty() {
        return None;
    }
    kept.sort_by_key(|(variant, ..)| variant.bandwidth);

    let mut pictures = Vec::new();
    let mut variants = Vec::new();
    for (variant, codec, url) in kept {
        let Variant { bandwidth, width, height, fps, .. } = variant;
        let (codecs, audio) = if sounds.is_empty() {
            (codec.muxed(), "")
        } else {
            (format!("{},mp4a.40.2", codec.picture), ",AUDIO=\"suara\"")
        };
        let line = format!(
            "#EXT-X-STREAM-INF:BANDWIDTH={bandwidth},CODECS=\"{codecs}\",RESOLUTION={width}x{height},FRAME-RATE={fps}{audio}"
        );
        pictures.push(Picture { line, url });
        variants.push(variant);
    }
    Some(Master { pictures, variants, sounds, subtitles, loudness })
}

/// Suara yang dijelaskan `list`, dengan nama bahasanya saja.
fn sound(list: &str, url: String) -> Sound {
    let language = attribute(list, "LANGUAGE").unwrap_or_default();
    let id = attribute(list, "YT-EXT-AUDIO-CONTENT-ID").unwrap_or_else(|| language.clone());
    let title = attribute(list, "NAME").unwrap_or_default();
    // Bentuknya "American English - original".
    let (own, mark) = title.rsplit_once(" - ").unwrap_or((&title, ""));
    let kind = match (mark, id.rsplit_once('.').map_or("", |(_, number)| number)) {
        ("original", _) | ("", "4") => SoundKind::Original,
        ("dubbed", _) | ("", "3") => SoundKind::Dub,
        ("dubbed-auto", _) | ("", "10") => SoundKind::AutoDub,
        ("descriptive", _) => SoundKind::Described,
        _ => SoundKind::Other,
    };
    Sound {
        name: language::name(&language).map_or_else(|| own.to_owned(), str::to_owned),
        loudness: attribute(list, "YT-EXT-ABSOLUTE-LOUDNESS").and_then(|loudness| loudness.parse().ok()),
        id,
        language,
        kind,
        url,
    }
}

/// Mengurutkan suara: yang asli, lalu yang lain menurut abjad. `tracks` suara
/// dengan tanda bawaan dari daftarnya. Tanda itu tidak selalu ada, dan yang
/// pertama di daftar YouTube sering dub, jadi yang dilihat lebih dulu jenisnya.
fn arranged(tracks: impl Iterator<Item = (bool, Sound)>) -> Vec<Sound> {
    let (defaults, mut sounds): (Vec<bool>, Vec<Sound>) = tracks.unzip();
    let original = sounds
        .iter()
        .position(|sound| sound.kind == SoundKind::Original)
        .or_else(|| defaults.iter().position(|default| *default))
        .unwrap_or(0);
    if let Some(sound) = sounds.get_mut(original) {
        sound.kind = SoundKind::Original;
    }
    // Bahasa yang ditawarkan dengan beberapa wilayah dibedakan wilayahnya.
    let twice: Vec<bool> = sounds
        .iter()
        .map(|sound| sounds.iter().any(|other| other.name == sound.name && other.language != sound.language))
        .collect();
    for (sound, twice) in sounds.iter_mut().zip(twice) {
        if let Some(place) = language::place(&sound.language).filter(|_| twice) {
            sound.name = format!("{} ({place})", sound.name);
        }
    }
    sounds.sort_by(|a, b| {
        let key = |sound: &Sound| (sound.kind != SoundKind::Original, sound.name.to_lowercase(), sound.kind);
        key(a).cmp(&key(b))
    });
    sounds
}

/// Benar kalau `url` alamat daftar HLS, bukan segmennya.
pub fn is_list(url: &str) -> bool {
    url.split(['?', '#']).next().is_some_and(|path| path.ends_with(".m3u8"))
}

/// Benar kalau `url` alamat segmen suara packed audio dari YouTube, yang
/// harus dibungkus ulang dengan [`ts::wrap`].
pub fn is_packed_audio(url: &str) -> bool {
    url.contains(".googlevideo.com/") && AUDIO_GROUPS.iter().any(|itag| url.contains(&format!("/itag/{itag}/")))
}

/// Alamat-alamat segmen daftar media di `base`, berurutan, dengan panjangnya
/// dalam detik.
pub fn segments(media: &str, base: &str) -> Vec<(String, f64)> {
    let mut seconds = None;
    let mut list = Vec::new();
    for line in media.lines().map(str::trim) {
        if let Some(rest) = line.strip_prefix("#EXTINF:") {
            seconds = rest.split(',').next().and_then(|value| value.trim().parse::<f64>().ok());
        } else if !line.is_empty() && !line.starts_with('#') {
            list.push((resolve(base, line), seconds.take().unwrap_or(0.0).max(0.0)));
        }
    }
    list
}

/// Kodek satu varian: gambarnya, dan suara yang menyatu dengannya.
struct Codec {
    picture: String,
    sound: Option<String>,
}

impl Codec {
    /// Untuk varian yang suaranya menyatu dengan gambar, seperti siaran
    /// langsung. Suaranya ikut disebut, karena pemutar Android percaya pada
    /// keterangan ini dan tidak akan mencari suara yang tidak tertulis.
    fn muxed(&self) -> String {
        match &self.sound {
            Some(sound) => format!("{},{sound}", self.picture),
            None => self.picture.clone(),
        }
    }
}

/// Varian H.264 yang dijelaskan `list`, dengan kodeknya.
fn h264(list: &str) -> Option<(Variant, Codec)> {
    let codecs = attribute(list, "CODECS")?;
    let codec = |name: &str| codecs.split(',').map(str::trim).find(|codec| codec.starts_with(name)).map(str::to_owned);
    let codec = Codec { picture: codec("avc1")?, sound: codec("mp4a") };
    let resolution = attribute(list, "RESOLUTION")?;
    let (width, height) = resolution.split_once('x')?;
    let (width, height) = (width.parse().ok()?, height.parse().ok()?);
    let bandwidth = attribute(list, "BANDWIDTH")?.parse().ok()?;
    let fps = attribute(list, "FRAME-RATE").and_then(|fps| fps.parse().ok()).unwrap_or(30.0);
    Some((Variant { quality: quality(width, height), width, height, fps, bandwidth }, codec))
}

/// Angka kualitas untuk ukuran gambar. Video melebar 1920x818 tetap 1080p dan
/// video tegak 1080x1920 juga 1080p, seperti di situs YouTube.
fn quality(width: u32, height: u32) -> u32 {
    let (long, short) = (width.max(height), width.min(height));
    let size = short.max(long * 9 / 16);
    LADDER.into_iter().min_by_key(|step| step.abs_diff(size)).unwrap_or(size)
}

/// Nilai `name` dari daftar atribut HLS seperti `TYPE=AUDIO,URI="..."`.
fn attribute(list: &str, name: &str) -> Option<String> {
    let mut rest = list;
    while !rest.is_empty() {
        let (key, after) = rest.split_once('=')?;
        let (value, next) = match after.strip_prefix('"') {
            Some(quoted) => {
                let (value, tail) = quoted.split_once('"')?;
                (value, tail.strip_prefix(',').unwrap_or(tail))
            }
            None => after.split_once(',').unwrap_or((after, "")),
        };
        if key.trim() == name {
            return Some(value.to_owned());
        }
        rest = next;
    }
    None
}

/// Alamat lengkap untuk `uri` yang tertulis di daftar di alamat `base`.
fn resolve(base: &str, uri: &str) -> String {
    if uri.starts_with("https://") || uri.starts_with("http://") {
        return uri.to_owned();
    }
    let origin_end =
        base.find("://").map(|scheme| scheme + 3).and_then(|from| base[from..].find('/').map(|at| from + at));
    match (uri.strip_prefix('/'), origin_end) {
        (Some(path), Some(end)) => format!("{}/{path}", &base[..end]),
        _ => {
            let folder = base.split('?').next().unwrap_or(base);
            let folder = folder.rsplit_once('/').map_or(folder, |(folder, _)| folder);
            format!("{folder}/{uri}")
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BASE: &str = "https://manifest.contoh.test/api/manifest/hls_variant/id/abc/file/index.m3u8";

    /// Bentuknya sama dengan daftar dari YouTube, alamatnya diganti.
    const MASTER: &str = r#"#EXTM3U
#EXT-X-INDEPENDENT-SEGMENTS
#EXT-X-MEDIA:URI="https://m.contoh.test/itag/233/index.m3u8",TYPE=AUDIO,GROUP-ID="233",NAME="Default",DEFAULT=YES,AUTOSELECT=YES
#EXT-X-MEDIA:URI="https://m.contoh.test/itag/234/en/index.m3u8",TYPE=AUDIO,GROUP-ID="234",NAME="English",LANGUAGE="en",DEFAULT=NO,AUTOSELECT=YES
#EXT-X-MEDIA:URI="https://m.contoh.test/itag/234/id/index.m3u8",TYPE=AUDIO,GROUP-ID="234",NAME="Indonesia asli",LANGUAGE="id",DEFAULT=YES,AUTOSELECT=YES
#EXT-X-MEDIA:URI="https://m.contoh.test/sub/id.m3u8",TYPE=SUBTITLES,GROUP-ID="vtt",LANGUAGE="id",NAME="Indonesia",DEFAULT=NO,AUTOSELECT=YES
#EXT-X-STREAM-INF:BANDWIDTH=170000,CODECS="avc1.4D400C,mp4a.40.5",RESOLUTION=256x144,FRAME-RATE=30,YT-EXT-ABSOLUTE-LOUDNESS=-18.710,AUDIO="233"
https://m.contoh.test/itag/160.m3u8
#EXT-X-STREAM-INF:BANDWIDTH=310508,CODECS="avc1.4D4015,mp4a.40.5",RESOLUTION=426x240,FRAME-RATE=30,AUDIO="233"
https://m.contoh.test/itag/133a.m3u8
#EXT-X-STREAM-INF:BANDWIDTH=395075,CODECS="avc1.4D4015,mp4a.40.2",RESOLUTION=426x240,FRAME-RATE=30,AUDIO="234"
https://m.contoh.test/itag/133b.m3u8
#EXT-X-STREAM-INF:BANDWIDTH=7210000,CODECS="avc1.64002A,mp4a.40.2",RESOLUTION=1920x1080,FRAME-RATE=60,AUDIO="234"
/itag/299.m3u8
#EXT-X-STREAM-INF:BANDWIDTH=27990000,CODECS="vp09.00.51.08,mp4a.40.2",RESOLUTION=3840x2160,FRAME-RATE=60,AUDIO="234"
https://m.contoh.test/itag/628.m3u8
"#;

    #[test]
    fn keeps_what_windows_can_play() {
        let master = prepare(MASTER, BASE).unwrap();
        let qualities: Vec<(u32, u32)> = master.variants.iter().map(|v| (v.quality, v.bandwidth)).collect();
        assert_eq!(qualities, [(144, 170_000), (240, 395_075), (1080, 7_210_000)], "VP9 dan varian kembar dibuang");
        assert_eq!(master.variants[2].fps, 60.0);
        assert_eq!(master.loudness, Some(-18.71));
        assert_eq!(master.subtitles.len(), 1);
        assert_eq!(master.subtitles[0].language, "id");

        let text = &master.playlist(0);
        assert_eq!(text.matches("#EXT-X-STREAM-INF").count(), 3);
        assert_eq!(text.matches("#EXT-X-MEDIA").count(), 1, "hanya suara aslinya");
        assert!(text.contains("LANGUAGE=\"id\",DEFAULT=YES"));
        assert!(text.contains("URI=\"https://m.contoh.test/itag/234/id/index.m3u8\""));
        assert!(text.contains("\nhttps://manifest.contoh.test/itag/299.m3u8\n"), "alamat relatif dilengkapi");
        assert!(!text.contains("133a") && !text.contains("vp09"));
        assert_eq!(text.matches("AUDIO=\"suara\"").count(), 3);
        assert_eq!(master.picture(7_210_000), Some("https://manifest.contoh.test/itag/299.m3u8"));
        assert_eq!(master.picture(1), None);
    }

    #[test]
    fn a_silent_video_and_a_list_without_h264() {
        let silent =
            "#EXTM3U\n#EXT-X-STREAM-INF:BANDWIDTH=1,CODECS=\"avc1.4D401E\",RESOLUTION=640x360\nhttps://a.test/v\n";
        let master = prepare(silent, BASE).unwrap();
        assert!(!master.playlist(0).contains("AUDIO"));
        assert_eq!(master.variants[0].fps, 30.0);
        let vp9 = "#EXTM3U\n#EXT-X-STREAM-INF:BANDWIDTH=1,CODECS=\"vp09.00\",RESOLUTION=640x360\nhttps://a.test/v\n";
        assert!(prepare(vp9, BASE).is_none());
    }

    #[test]
    fn a_broadcast_keeps_the_sound_inside_its_picture() {
        let live = "#EXTM3U\n#EXT-X-STREAM-INF:BANDWIDTH=1,CODECS=\"mp4a.40.2,avc1.4D401E\",RESOLUTION=640x360\nhttps://a.test/v\n";
        let master = prepare(live, BASE).unwrap();
        let text = master.playlist_with_every_sound();
        assert!(text.contains("CODECS=\"avc1.4D401E,mp4a.40.2\""), "{text}");
        assert!(master.sounds.is_empty() && !text.contains("AUDIO="));
    }

    /// Daftar dengan suara dari `tracks`: bahasa, nama dan jenis menurut
    /// YouTube, lalu angka jenisnya. Bentuknya seperti yang datang dari
    /// YouTube: tidak ada yang bertanda bawaan, dan yang asli di belakang.
    fn dubbed(tracks: &[(&str, &str, u32)]) -> Vec<Sound> {
        let mut list = String::from("#EXTM3U\n");
        for (language, title, number) in tracks {
            list.push_str(&format!(
                "#EXT-X-MEDIA:URI=\"https://m.contoh.test/{language}.{number}\",TYPE=AUDIO,GROUP-ID=\"234\",LANGUAGE=\"{language}\",NAME=\"{title}\",YT-EXT-AUDIO-CONTENT-ID=\"{language}.{number}\",YT-EXT-ABSOLUTE-LOUDNESS=-14.0,DEFAULT=NO,AUTOSELECT=YES\n"
            ));
        }
        list.push_str("#EXT-X-STREAM-INF:BANDWIDTH=1,CODECS=\"avc1.4D401E,mp4a.40.2\",RESOLUTION=640x360,AUDIO=\"234\"\nhttps://a.test/v\n");
        prepare(&list, BASE).unwrap().sounds
    }

    const DUBS: [(&str, &str, u32); 6] = [
        ("ar", "العربية - dubbed", 3),
        ("es", "Español - dubbed", 3),
        ("es-US", "es-US - dubbed-auto", 10),
        ("id", "Indonesia - dubbed-auto", 10),
        ("xx", "Klingon - dubbed", 3),
        ("en-US", "American English - original", 4),
    ];

    #[test]
    fn loud_videos_are_turned_down() {
        let of = |loudness: Option<f32>, own: &[Option<f32>]| Master {
            loudness,
            sounds: own.iter().map(|&loudness| Sound { loudness, ..sound("", String::new()) }).collect(),
            ..Master::default()
        };
        let gain = |loudness: f32| of(Some(loudness), &[]).gain(0);
        assert_eq!((gain(-14.0), gain(-23.5), of(None, &[]).gain(0)), (1.0, 1.0, 1.0), "yang pelan dibiarkan");
        assert!((gain(-8.0) - 0.501).abs() < 0.001, "6 dB lebih keras: setengahnya");
        assert_eq!(gain(0.0), gain(-2.0), "paling banyak 12 dB");
        assert_eq!(gain(f32::NAN), 1.0);

        // Tiap dub punya angkanya sendiri. Yang tidak punya memakai angka
        // videonya.
        let dubbed = of(Some(-8.0), &[Some(-14.0), None, Some(-2.0)]);
        assert_eq!([0, 1, 2, 9].map(|index| dubbed.gain(index)), [1.0, gain(-8.0), gain(-2.0), 1.0]);
    }

    #[test]
    fn the_original_sound_comes_first() {
        let sounds = dubbed(&DUBS);
        let seen: Vec<(&str, SoundKind)> = sounds.iter().map(|sound| (sound.name.as_str(), sound.kind)).collect();
        use SoundKind::{AutoDub, Dub, Original};
        assert_eq!(
            seen,
            [
                ("Inggris", Original),
                ("Arab", Dub),
                ("Indonesia", AutoDub),
                ("Klingon", Dub),
                ("Spanyol", Dub),
                ("Spanyol (AS)", AutoDub),
            ]
        );
        assert_eq!((sounds[2].id.as_str(), sounds[2].loudness), ("id.10", Some(-14.0)));

        // Tanpa keterangan jenis, yang bertanda bawaan dianggap asli.
        let sounds = prepare(MASTER, BASE).unwrap().sounds;
        assert_eq!((sounds[0].name.as_str(), sounds[1].name.as_str()), ("Indonesia", "Inggris"));
        assert_eq!(sounds[0].kind, Original);
    }

    #[test]
    fn a_dub_plays_only_when_asked_for() {
        let sounds = dubbed(&DUBS);
        let pick = |wanted: Option<&str>| sounds[choose_sound(&sounds, wanted)].id.as_str();
        assert_eq!(pick(None), "en-US.4");
        assert_eq!(pick(Some("id.10")), "id.10");
        assert_eq!(pick(Some("id.3")), "id.10", "bahasanya sama, jenis dubnya lain");
        assert_eq!(pick(Some("es-US.10")), "es-US.10");
        assert_eq!(pick(Some("es-MX.3")), "es.3", "wilayah yang tidak ada diganti yang mana saja");
        assert_eq!(pick(Some("ja.3")), "en-US.4", "tanpa dub bahasa itu dipakai yang asli");
        assert_eq!(pick(Some("en-GB.3")), "en-US.4", "yang asli sudah berbahasa itu");
        assert_eq!(choose_sound(&[], Some("id")), 0);
    }

    #[test]
    fn playlists_name_the_chosen_sound() {
        let list = MASTER.replace("DEFAULT=YES", "DEFAULT=NO");
        let master = prepare(&list, BASE).unwrap();
        assert_eq!(master.sounds[0].name, "Inggris", "tanpa tanda apa pun dipakai yang pertama");
        let second = master.playlist(1);
        assert!(second.contains("/234/id/") && !second.contains("/234/en/"), "{second}");
        assert!(master.playlist(9).contains("/234/en/"), "nomor yang tidak ada kembali ke yang asli");

        let all = master.playlist_with_every_sound();
        assert!(
            all.contains("NAME=\"0\",LANGUAGE=\"en\",DEFAULT=YES")
                && all.contains("NAME=\"1\",LANGUAGE=\"id\",DEFAULT=NO")
        );
        assert_eq!(all.matches("#EXT-X-STREAM-INF").count(), 3);
    }

    #[test]
    fn quality_names() {
        assert_eq!(quality(1920, 1080), 1080);
        assert_eq!(quality(1920, 818), 1080, "film melebar");
        assert_eq!(quality(854, 364), 480);
        assert_eq!(quality(1080, 1920), 1080, "video tegak");
        assert_eq!(quality(1440, 1080), 1080, "4:3");
        assert_eq!(quality(256, 144), 144);
        assert_eq!(quality(640, 640), 720, "persegi mengikuti sisi pendeknya");
    }

    #[test]
    fn packed_audio_addresses() {
        assert!(is_packed_audio("https://rr1---sn-a.googlevideo.com/videoplayback/id/x/itag/234/sq/0/file/seg.ts"));
        assert!(is_packed_audio("https://rr1---sn-a.googlevideo.com/videoplayback/id/x/itag/233/sq/0/file/seg.ts"));
        assert!(!is_packed_audio("https://rr1---sn-a.googlevideo.com/videoplayback/id/x/itag/299/sq/0/file/seg.ts"));
        assert!(!is_list("https://rr1---sn-a.googlevideo.com/videoplayback/id/x/itag/299/sq/0/file/seg.ts"));
        assert!(is_list(
            "https://manifest.googlevideo.com/api/manifest/hls_playlist/id/x/itag/299/playlist/index.m3u8"
        ));
        assert!(is_list("https://contoh.test/index.m3u8?a=1"));
        assert!(!is_packed_audio("https://contoh.test/itag/234/seg.ts"));
    }

    #[test]
    fn segment_list() {
        let media = "#EXTM3U\n#EXTINF:5.0,\nhttps://a.test/0.vtt\n#EXTINF:4.5,\n1.vtt\n#EXT-X-ENDLIST\n";
        let list = segments(media, "https://a.test/dir/index.m3u8?x=1");
        assert_eq!(list, [("https://a.test/0.vtt".to_owned(), 5.0), ("https://a.test/dir/1.vtt".to_owned(), 4.5)]);
    }
}
