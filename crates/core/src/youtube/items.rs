//! Membaca kartu video, playlist, dan kanal dari jawaban YouTube.
//!
//! YouTube mengirim kartu yang sama dalam beberapa bentuk, tergantung
//! halamannya: `lockupViewModel` di halaman baru, `videoRenderer` dan
//! turunannya di pencarian, berita, dan live, `videoCardRenderer` di halaman
//! Game, dan `shortsLockupViewModel` untuk Shorts. Semuanya dijadikan
//! [`Item`] di sini.

use serde_json::Value;

use crate::model::{Broadcast, Channel, Item, Owner, Playlist, Video, is_video_id, parse_clock};

/// Teks dari bentuk mana pun yang dipakai YouTube: `simpleText`, `runs`, atau
/// `content`.
pub fn text(value: &Value) -> String {
    if let Some(text) = value.as_str() {
        return text.to_owned();
    }
    for key in ["simpleText", "content"] {
        if let Some(text) = value.get(key).and_then(Value::as_str) {
            return text.to_owned();
        }
    }
    let runs = value.get("runs").and_then(Value::as_array);
    runs.into_iter().flatten().filter_map(|run| run.get("text")?.as_str()).collect()
}

/// Teks di `pointer`, kalau ada isinya. Spasi tak terputus, yang dipakai
/// YouTube di dalam angka, dijadikan spasi biasa.
pub fn text_at(value: &Value, pointer: &str) -> Option<String> {
    let text = text(value.pointer(pointer)?).replace('\u{a0}', " ");
    let text = text.trim();
    (!text.is_empty()).then(|| text.to_owned())
}

/// Umur video yang ditulis seragam. Di beberapa daftar YouTube menulis
/// "3 h lalu", yang sulit dibedakan antara hari dan jam, dan di daftar lain
/// "Streaming 3 hari yang lalu". Semuanya menjadi "3 hari lalu".
pub fn full_age(text: &str) -> String {
    let Some((rest, tail)) = text.split_once(" lalu") else { return text.to_owned() };
    let rest = rest.strip_suffix(" yang").unwrap_or(rest);
    let Some((count, unit)) = rest.rsplit_once(' ') else { return format!("{rest} lalu{tail}") };
    // Kata pembukanya, misalnya "Tayang perdana", ada sebelum angkanya.
    let count = count.rsplit(' ').next().unwrap_or(count);
    let unit = match unit {
        "thn" => "tahun",
        "bln" => "bulan",
        "mgg" => "minggu",
        "h" | "hr" => "hari",
        "j" => "jam",
        "mnt" => "menit",
        "dtk" => "detik",
        other => other,
    };
    format!("{count} {unit} lalu{tail}")
}

/// Nilai pertama bernama `key`, dicari ke seluruh isi `value`.
pub fn find<'a>(value: &'a Value, key: &str) -> Option<&'a Value> {
    match value {
        Value::Object(map) => map.get(key).or_else(|| map.values().find_map(|inner| find(inner, key))),
        Value::Array(list) => list.iter().find_map(|inner| find(inner, key)),
        _ => None,
    }
}

/// Semua nilai bernama `key`, berurutan, tanpa masuk ke dalam yang sudah
/// ditemukan.
pub fn find_all<'a>(value: &'a Value, key: &str) -> Vec<&'a Value> {
    fn walk<'a>(value: &'a Value, key: &str, found: &mut Vec<&'a Value>) {
        match value {
            Value::Object(map) => {
                for (name, inner) in map {
                    if name == key { found.push(inner) } else { walk(inner, key, found) }
                }
            }
            Value::Array(list) => list.iter().for_each(|inner| walk(inner, key, found)),
            _ => {}
        }
    }
    let mut found = Vec::new();
    walk(value, key, &mut found);
    found
}

/// Alamat gambar terbesar dari daftar `sources` atau `thumbnails`.
pub fn image(value: &Value) -> Option<String> {
    let list = ["sources", "thumbnails"].iter().find_map(|key| value.get(key)).or(Some(value))?.as_array()?;
    let widest = list.iter().max_by_key(|entry| entry.get("width").and_then(Value::as_u64).unwrap_or(0))?;
    let url = widest.get("url")?.as_str()?;
    Some(if url.starts_with("//") { format!("https:{url}") } else { url.to_owned() })
}

/// ID kanal dari ujung mana pun yang menuju ke kanal.
fn channel_id(value: &Value) -> Option<String> {
    find(value, "browseEndpoint")
        .and_then(|browse| browse.get("browseId"))
        .and_then(Value::as_str)
        .filter(|id| id.starts_with("UC"))
        .map(str::to_owned)
}

/// Membaca satu kartu. `None` untuk bentuk yang tidak dipakai aplikasi ini,
/// misalnya iklan dan postingan.
pub fn parse_item(entry: &Value) -> Option<Item> {
    // Kartu di dalam kisi dibungkus satu atau dua lapis.
    if let Some(inner) = entry.pointer("/richItemRenderer/content") {
        return parse_item(inner);
    }
    let (kind, body) = entry.as_object()?.iter().find(|(key, _)| {
        matches!(
            key.as_str(),
            "lockupViewModel"
                | "videoRenderer"
                | "gridVideoRenderer"
                | "compactVideoRenderer"
                | "playlistVideoRenderer"
                | "playlistPanelVideoRenderer"
                | "videoCardRenderer"
                | "shortsLockupViewModel"
                | "channelRenderer"
                | "gridChannelRenderer"
                | "playlistRenderer"
                | "gridPlaylistRenderer"
        )
    })?;
    match kind.as_str() {
        "lockupViewModel" => lockup(body),
        "shortsLockupViewModel" => short(body).map(Item::Video),
        "channelRenderer" | "gridChannelRenderer" => channel(body).map(Item::Channel),
        "playlistRenderer" | "gridPlaylistRenderer" => playlist(body).map(Item::Playlist),
        _ => video(body).map(Item::Video),
    }
}

/// Semua kartu dari daftar `entries`, tanpa video yang sama dua kali.
pub fn parse_items(entries: &[Value]) -> Vec<Item> {
    let mut items: Vec<Item> = Vec::new();
    for item in entries.iter().filter_map(parse_item) {
        let id = item_id(&item);
        if !items.iter().any(|kept| item_id(kept) == id) {
            items.push(item);
        }
    }
    items
}

pub fn item_id(item: &Item) -> &str {
    match item {
        Item::Video(video) => &video.id,
        Item::Playlist(playlist) => &playlist.id,
        Item::Channel(channel) => &channel.id,
    }
}

/// Kartu `videoRenderer` dan turunannya.
fn video(body: &Value) -> Option<Video> {
    let id = body.get("videoId")?.as_str().filter(|id| is_video_id(id))?.to_owned();
    let title = text_at(body, "/title").or_else(|| text_at(body, "/headline"))?;

    let byline = ["ownerText", "longBylineText", "shortBylineText", "bylineText"].iter().find_map(|key| body.get(key));
    let avatar = body
        .pointer("/channelThumbnailSupportedRenderers/channelThumbnailWithLinkRenderer/thumbnail")
        .or_else(|| body.get("channelThumbnail"))
        .and_then(image)
        .or_else(|| find(body.get("avatar")?, "sources").and_then(image));
    let owner = Owner {
        name: byline.map(text).unwrap_or_default(),
        id: byline.and_then(channel_id),
        avatar: avatar.map(|url| small_avatar(&url)),
    };

    let status = find(body.get("thumbnailOverlays").unwrap_or(&Value::Null), "thumbnailOverlayTimeStatusRenderer");
    let style = status.and_then(|status| status.get("style")).and_then(Value::as_str).unwrap_or("");
    let broadcast = if style == "UPCOMING" || body.get("upcomingEventData").is_some() {
        Broadcast::Upcoming
    } else if style == "LIVE" || has_live_badge(body) {
        Broadcast::Live
    } else {
        Broadcast::No
    };
    let length = text_at(body, "/lengthText").or_else(|| text_at(status?, "/text"));

    // Halaman Game menulis penonton dan umur dalam satu baris.
    let joined = text_at(body, "/metadataText").or_else(|| text_at(body, "/videoInfo"));
    let mut parts =
        joined.as_deref().into_iter().flat_map(|line| line.split(['·', '•'])).map(|part| part.trim().to_owned());
    let views =
        text_at(body, "/shortViewCountText").or_else(|| text_at(body, "/viewCountText")).or_else(|| parts.next());
    let published = text_at(body, "/publishedTimeText").or_else(|| parts.next());

    Some(Video {
        id,
        title,
        owner,
        seconds: length.as_deref().and_then(parse_clock),
        views,
        published: match broadcast {
            Broadcast::Upcoming => upcoming_time(body).or(published),
            _ => published.map(|published| full_age(&published)),
        },
        broadcast,
        short: style == "SHORTS",
        snippet: text_at(body, "/detailedMetadataSnippets/0/snippetText"),
    })
}

fn has_live_badge(body: &Value) -> bool {
    let badges = body.get("badges").and_then(Value::as_array);
    badges.into_iter().flatten().any(|badge| {
        badge.pointer("/metadataBadgeRenderer/style").and_then(Value::as_str) == Some("BADGE_STYLE_TYPE_LIVE_NOW")
    })
}

/// Waktu mulai siaran mendatang, dalam detik sejak 1970, ditulis apa adanya
/// dengan awalan `@` supaya antarmuka yang mengubahnya ke jam setempat.
fn upcoming_time(body: &Value) -> Option<String> {
    let seconds = body.pointer("/upcomingEventData/startTime")?.as_str()?;
    seconds.parse::<u64>().ok().map(|seconds| format!("@{seconds}"))
}

/// Kartu `lockupViewModel`: video atau playlist.
fn lockup(body: &Value) -> Option<Item> {
    let id = body.get("contentId")?.as_str()?;
    let kind = body.get("contentType").and_then(Value::as_str).unwrap_or("");
    let metadata = body.pointer("/metadata/lockupMetadataViewModel")?;
    let title = text_at(metadata, "/title")?;
    let rows = metadata.pointer("/metadata/contentMetadataViewModel/metadataRows").and_then(Value::as_array);
    let parts: Vec<Vec<&Value>> = rows
        .into_iter()
        .flatten()
        .filter_map(|row| Some(row.get("metadataParts")?.as_array()?.iter().collect::<Vec<_>>()))
        .filter(|parts| !parts.is_empty())
        .collect();
    let badge = |kind: fn(&str) -> bool| {
        find_all(body.get("contentImage")?, "thumbnailBadgeViewModel").into_iter().find_map(|badge| {
            let text = badge.get("text").and_then(Value::as_str).unwrap_or("");
            kind(text).then(|| text.to_owned())
        })
    };

    if !matches!(kind, "LOCKUP_CONTENT_TYPE_VIDEO" | "LOCKUP_CONTENT_TYPE_SHORT" | "LOCKUP_CONTENT_TYPE_EPISODE") {
        let known = ["PL", "RD", "OL", "UU", "FL", "LL", "WL", "EL", "SP"].iter().any(|start| id.starts_with(start));
        if !known {
            return None;
        }
        let first = parts.first().and_then(|row| row.first()).copied();
        let name = first.map(part_text).filter(|name| name != "Playlist" && !name.starts_with("Lihat"));
        return Some(Item::Playlist(Playlist {
            id: id.to_owned(),
            title,
            owner: Owner { name: name.unwrap_or_default(), id: first.and_then(channel_id), avatar: None },
            size: badge(|text| text.bytes().any(|byte| byte.is_ascii_digit())),
            thumbnail: body.get("contentImage").and_then(|picture| find(picture, "image")).and_then(image),
        }));
    }

    let id = Some(id).filter(|id| is_video_id(id))?.to_owned();
    // Baris terakhir berisi penonton dan umur. Baris sebelumnya, kalau ada,
    // berisi nama kanal. Halaman kanal tidak mengulang nama kanalnya.
    let facts = parts.iter().rposition(|row| row.iter().any(|part| is_fact(&part_text(part))));
    let named = parts.first().filter(|_| facts != Some(0)).and_then(|row| row.first()).copied();
    let mut views = None;
    let mut published = None;
    for part in facts.into_iter().flat_map(|at| parts[at].iter()) {
        let value = part_text(part);
        let icon = part.pointer("/leadingIcon/name").and_then(Value::as_str).unwrap_or("");
        if icon.starts_with("PLAY") && !value.contains("ton") {
            views = Some(format!("{value} x ditonton"));
        } else if views.is_none() && is_views(&value) {
            views = Some(value);
        } else if published.is_none() {
            published = Some(value);
        }
    }

    let live = find_all(body.get("contentImage").unwrap_or(&Value::Null), "thumbnailBadgeViewModel")
        .iter()
        .any(|badge| badge.get("badgeStyle").and_then(Value::as_str).is_some_and(|style| style.ends_with("_LIVE")));
    let watching = views.as_deref().is_some_and(|views| views.contains("menonton"));
    let length = badge(|text| parse_clock(text).is_some());
    let broadcast = match (live || watching, &length) {
        (true, None) => Broadcast::Live,
        _ if badge(|text| text == "Mendatang").is_some() => Broadcast::Upcoming,
        _ => Broadcast::No,
    };
    let avatar = metadata.get("image").and_then(|image| find(image, "sources")).and_then(image);
    Some(Item::Video(Video {
        id,
        title,
        owner: Owner {
            name: named.map(part_text).unwrap_or_default(),
            id: named.and_then(channel_id).or_else(|| metadata.get("image").and_then(channel_id)),
            avatar: avatar.map(|url| small_avatar(&url)),
        },
        seconds: length.as_deref().and_then(parse_clock),
        views,
        published: published.map(|published| full_age(&published)),
        broadcast,
        short: kind == "LOCKUP_CONTENT_TYPE_SHORT",
        snippet: None,
    }))
}

fn part_text(part: &Value) -> String {
    text_at(part, "/text").unwrap_or_default()
}

fn is_views(text: &str) -> bool {
    text.contains("ditonton") || text.contains("menonton") || text.contains("menunggu")
}

/// Benar untuk teks yang berisi jumlah penonton atau umur video.
fn is_fact(text: &str) -> bool {
    is_views(text) || text.ends_with("lalu") || text.starts_with("Tayang perdana") || text.starts_with("Dijadwalkan")
}

fn short(body: &Value) -> Option<Video> {
    let id = body
        .pointer("/onTap/innertubeCommand/reelWatchEndpoint/videoId")
        .and_then(Value::as_str)
        .filter(|id| is_video_id(id))?;
    let line = text_at(body, "/overlayMetadata/secondaryText")
        .or_else(|| text_at(body, "/overlayMetadata/secondRow/metadataParts/0/text"));
    // Di hasil pencarian, umurnya ditulis di baris yang sama.
    let mut parts = line.as_deref().into_iter().flat_map(|line| line.split(['·', '•'])).map(str::trim);
    Some(Video {
        id: id.to_owned(),
        title: text_at(body, "/overlayMetadata/primaryText")?,
        views: parts.next().filter(|views| !views.is_empty()).map(str::to_owned),
        published: parts.next().map(full_age),
        short: true,
        ..Video::default()
    })
}

fn channel(body: &Value) -> Option<Channel> {
    let id = body.get("channelId")?.as_str()?.to_owned();
    // Di hasil pencarian, `subscriberCountText` berisi nama pengenal dan
    // jumlah pelanggannya ada di `videoCountText`.
    let fields = [text_at(body, "/subscriberCountText"), text_at(body, "/videoCountText")];
    let handle = fields.iter().flatten().find(|text| text.starts_with('@')).cloned();
    let subscribers = fields.iter().flatten().find(|text| text.contains("subscriber")).cloned();
    Some(Channel {
        id,
        name: text_at(body, "/title")?,
        avatar: body.get("thumbnail").and_then(image),
        subscribers,
        handle,
        about: text_at(body, "/descriptionSnippet"),
    })
}

fn playlist(body: &Value) -> Option<Playlist> {
    let count = body.get("videoCount").and_then(Value::as_str).map(|count| format!("{count} video"));
    let byline = ["shortBylineText", "longBylineText"].iter().find_map(|key| body.get(key));
    Some(Playlist {
        id: body.get("playlistId")?.as_str()?.to_owned(),
        title: text_at(body, "/title")?,
        owner: Owner { name: byline.map(text).unwrap_or_default(), id: byline.and_then(channel_id), avatar: None },
        size: count.or_else(|| text_at(body, "/videoCountText")),
        thumbnail: body.pointer("/thumbnails/0").or_else(|| body.get("thumbnail")).and_then(image),
    })
}

/// Benar untuk alamat video Shorts.
pub fn is_short_link(url: &str) -> bool {
    url.contains("/shorts/")
}

/// Foto kanal berukuran 68 titik, cukup untuk lingkaran kecil di kartu.
fn small_avatar(url: &str) -> String {
    match url.rsplit_once("=s") {
        Some((base, rest)) => {
            let tail = rest.trim_start_matches(|c: char| c.is_ascii_digit());
            format!("{base}=s68{tail}")
        }
        None => url.to_owned(),
    }
}
