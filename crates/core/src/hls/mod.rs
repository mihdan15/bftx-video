//! Daftar HLS dari YouTube.
//!
//! Jawaban `player` membawa alamat daftar utama HLS. Di dalamnya ada gambar
//! H.264 sampai 1080p, VP9 sampai 4K (tidak untuk video anak), suara AAC di
//! daftar terpisah, dan subtitle. Pemutar bawaan Windows hanya bisa memutar
//! varian H.264-nya, jadi daftar utamanya ditulis ulang di sini sebelum
//! diberikan ke pemutar: hanya H.264, satu suara, dan satu varian per
//! kualitas.

pub mod ts;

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

/// Satu subtitle buatan pengunggah.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Subtitle {
    /// Nama bahasanya seperti ditulis YouTube.
    pub name: String,
    pub language: String,
    /// Alamat daftar segmen WebVTT.
    pub url: String,
}

/// Daftar utama yang sudah siap diberikan ke pemutar.
#[derive(Debug, Clone, PartialEq)]
pub struct Master {
    /// Isi daftar utama yang baru.
    pub playlist: String,
    /// Pilihan kualitas, dari yang terkecil.
    pub variants: Vec<Variant>,
    pub subtitles: Vec<Subtitle>,
    /// Kekerasan suara menurut YouTube, dalam LUFS.
    pub loudness: Option<f32>,
}

/// Menulis ulang daftar utama HLS di alamat `base`. `None` kalau tidak ada
/// varian H.264 di dalamnya.
pub fn prepare(master: &str, base: &str) -> Option<Master> {
    let mut audio: Vec<(String, bool, String)> = Vec::new();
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
                    audio.push((group, default, url));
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
    let sound = group.and_then(|group| {
        let mut tracks = audio.iter().filter(|(found, ..)| found == group);
        let first = tracks.clone().next()?;
        Some(tracks.find(|(_, default, _)| *default).unwrap_or(first))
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

    let mut playlist = String::from("#EXTM3U\n#EXT-X-INDEPENDENT-SEGMENTS\n");
    if let Some((_, _, url)) = sound {
        playlist.push_str(&format!(
            "#EXT-X-MEDIA:TYPE=AUDIO,GROUP-ID=\"suara\",NAME=\"Suara\",DEFAULT=YES,AUTOSELECT=YES,URI=\"{url}\"\n"
        ));
    }
    for (variant, codec, url) in &kept {
        let Variant { bandwidth, width, height, fps, .. } = variant;
        let (codecs, audio) = match sound {
            Some(_) => (format!("{},mp4a.40.2", codec.picture), ",AUDIO=\"suara\""),
            None => (codec.muxed(), ""),
        };
        playlist.push_str(&format!(
            "#EXT-X-STREAM-INF:BANDWIDTH={bandwidth},CODECS=\"{codecs}\",RESOLUTION={width}x{height},FRAME-RATE={fps}{audio}\n{url}\n"
        ));
    }
    let variants = kept.into_iter().map(|(variant, ..)| variant).collect();
    Some(Master { playlist, variants, subtitles, loudness })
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

        let text = &master.playlist;
        assert_eq!(text.matches("#EXT-X-STREAM-INF").count(), 3);
        assert_eq!(text.matches("#EXT-X-MEDIA").count(), 1, "hanya suara aslinya");
        assert!(text.contains("URI=\"https://m.contoh.test/itag/234/id/index.m3u8\""));
        assert!(text.contains("\nhttps://manifest.contoh.test/itag/299.m3u8\n"), "alamat relatif dilengkapi");
        assert!(!text.contains("133a") && !text.contains("vp09"));
        assert_eq!(text.matches("AUDIO=\"suara\"").count(), 3);
    }

    #[test]
    fn a_silent_video_and_a_list_without_h264() {
        let silent =
            "#EXTM3U\n#EXT-X-STREAM-INF:BANDWIDTH=1,CODECS=\"avc1.4D401E\",RESOLUTION=640x360\nhttps://a.test/v\n";
        let master = prepare(silent, BASE).unwrap();
        assert!(!master.playlist.contains("AUDIO"));
        assert_eq!(master.variants[0].fps, 30.0);
        let vp9 = "#EXTM3U\n#EXT-X-STREAM-INF:BANDWIDTH=1,CODECS=\"vp09.00\",RESOLUTION=640x360\nhttps://a.test/v\n";
        assert!(prepare(vp9, BASE).is_none());
    }

    #[test]
    fn a_broadcast_keeps_the_sound_inside_its_picture() {
        let live = "#EXTM3U\n#EXT-X-STREAM-INF:BANDWIDTH=1,CODECS=\"mp4a.40.2,avc1.4D401E\",RESOLUTION=640x360\nhttps://a.test/v\n";
        let master = prepare(live, BASE).unwrap();
        assert!(master.playlist.contains("CODECS=\"avc1.4D401E,mp4a.40.2\""), "{}", master.playlist);
        assert!(!master.playlist.contains("AUDIO="));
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
        assert!(!is_packed_audio("https://contoh.test/itag/234/seg.ts"));
    }

    #[test]
    fn segment_list() {
        let media = "#EXTM3U\n#EXTINF:5.0,\nhttps://a.test/0.vtt\n#EXTINF:4.5,\n1.vtt\n#EXT-X-ENDLIST\n";
        let list = segments(media, "https://a.test/dir/index.m3u8?x=1");
        assert_eq!(list, [("https://a.test/0.vtt".to_owned(), 5.0), ("https://a.test/dir/1.vtt".to_owned(), 4.5)]);
    }
}
