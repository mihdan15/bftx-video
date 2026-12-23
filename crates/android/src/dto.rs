//! Bentuk JSON yang ditukar dengan Kotlin (lihat `data/Model.kt` di aplikasi
//! Android). Video, playlist, kanal, dan akun memakai bentuk yang sama dengan
//! berkas koleksi di Windows.

use bftx_video_core::Playable;
use bftx_video_core::hls::SoundKind;
use bftx_video_core::model::{
    Channel, ChannelFeed, ChannelPage, ChannelTab, Comment, Comments, Details, Feed, Item, PlaylistPage, SearchPage,
    Shelf, Video,
};
use bftx_video_core::uploads::{Checked, Memory};
use bftx_video_core::youtube::{Cue, Link, Tile};
use serde_json::{Value, json};

fn video(video: &Video) -> Value {
    let mut value = json!(video);
    if let Some(snippet) = &video.snippet {
        value["snippet"] = Value::from(snippet.as_str());
    }
    value
}

fn videos(list: &[Video]) -> Value {
    list.iter().map(video).collect()
}

fn item(item: &Item) -> Value {
    match item {
        Item::Video(found) => json!({ "video": video(found) }),
        Item::Playlist(playlist) => json!({ "playlist": playlist }),
        Item::Channel(channel) => json!({ "channel": channel }),
    }
}

fn items(list: &[Item]) -> Value {
    list.iter().map(item).collect()
}

pub fn shelves(list: &[Shelf]) -> Value {
    list.iter().map(|shelf| json!({ "title": shelf.title, "items": items(&shelf.items) })).collect()
}

pub fn feed(feed: &Feed) -> Value {
    json!({ "items": items(&feed.items), "more": feed.more })
}

pub fn search(page: &SearchPage) -> Value {
    json!({
        "items": items(&page.feed.items),
        "more": page.feed.more,
        "shorts": videos(&page.shorts),
        "corrected": page.corrected,
    })
}

pub fn channel_page(page: &ChannelPage) -> Value {
    let tabs: Vec<Value> = page
        .tabs
        .iter()
        .map(|(tab, params)| {
            let key = match tab {
                ChannelTab::Home => "home",
                ChannelTab::Videos => "videos",
                ChannelTab::Shorts => "shorts",
                ChannelTab::Live => "live",
                ChannelTab::Playlists => "playlists",
            };
            json!({ "tab": key, "name": tab.name(), "params": params })
        })
        .collect();
    json!({
        "channel": page.channel,
        "banner": page.banner,
        "videos": page.videos,
        "tabs": tabs,
        "shelves": shelves(&page.shelves),
    })
}

/// Pilihan urutan: namanya, dan kunci lanjutan yang meminta daftarnya.
fn sorts(list: &[(String, String)]) -> Value {
    list.iter().map(|(name, token)| json!({ "name": name, "token": token })).collect()
}

pub fn channel_feed(tab: &ChannelFeed) -> Value {
    json!({ "items": items(&tab.feed.items), "more": tab.feed.more, "sorts": sorts(&tab.sorts) })
}

pub fn playlist_page(page: &PlaylistPage) -> Value {
    json!({
        "playlist": page.playlist,
        "description": page.description,
        "items": items(&page.feed.items),
        "more": page.feed.more,
    })
}

pub fn details(details: &Details) -> Value {
    let chapters: Vec<Value> =
        details.chapters.iter().map(|chapter| json!({ "title": chapter.title, "start": chapter.start })).collect();
    json!({
        "title": details.title,
        "channel": details.channel,
        "views": details.views,
        "date": details.date,
        "age": details.age,
        "likes": details.likes,
        "liked": details.liked,
        "subscribed": details.subscribed,
        "description": details.description,
        "related": videos(&details.related),
        "moreRelated": details.more_related,
        "comments": details.comments,
        "commentCount": details.comment_count,
        "chapters": chapters,
        "forKids": details.for_kids,
    })
}

fn comment(comment: &Comment) -> Value {
    json!({
        "author": comment.author,
        "authorId": comment.author_id,
        "avatar": comment.avatar,
        "text": comment.text,
        "published": comment.published,
        "likes": comment.likes,
        "replyCount": comment.reply_count,
        "replies": comment.replies,
        "pinned": comment.pinned,
        "byOwner": comment.by_owner,
    })
}

pub fn comments(comments: &Comments) -> Value {
    json!({
        "total": comments.total,
        "list": comments.list.iter().map(comment).collect::<Value>(),
        "more": comments.more,
        "sorts": sorts(&comments.sorts),
    })
}

/// Video yang siap diputar. Daftar HLS-nya memuat alamat IP pengguna, jadi
/// Kotlin hanya memberikannya ke pemutar. Alamat tiap suara ada di daftar itu
/// saja. Alamat subtitle dan gambar pratinjau tidak ikut, karena mesin yang
/// mengambilnya.
pub fn playable(playable: &Playable) -> Value {
    let (stream, master) = (&playable.stream, &playable.master);
    let variants: Vec<Value> = master
        .variants
        .iter()
        .map(|variant| {
            json!({
                "quality": variant.quality,
                "width": variant.width,
                "height": variant.height,
                "fps": variant.fps,
                "bandwidth": variant.bandwidth,
            })
        })
        .collect();
    let sounds: Vec<Value> = master
        .sounds
        .iter()
        .map(|sound| {
            let kind = match sound.kind {
                SoundKind::Original => "original",
                SoundKind::Dub => "dub",
                SoundKind::AutoDub => "auto",
                SoundKind::Described => "described",
                SoundKind::Other => "other",
            };
            json!({
                "id": sound.id,
                "name": sound.name,
                "language": sound.language,
                "kind": kind,
                "loudness": sound.loudness,
            })
        })
        .collect();
    let captions: Vec<Value> = stream
        .captions
        .iter()
        .map(|track| {
            json!({
                "name": track.name,
                "language": track.language,
                "automatic": track.automatic,
                "translatable": track.translatable,
            })
        })
        .collect();
    let board = stream.storyboard.as_ref().map(
        |board| json!({ "width": board.width, "height": board.height, "columns": board.columns, "rows": board.rows }),
    );
    json!({
        "id": stream.video_id,
        "title": stream.title,
        "channel": stream.channel,
        "channelId": stream.channel_id,
        "seconds": stream.seconds,
        "live": stream.live,
        "userAgent": stream.user_agent,
        "master": master.playlist_with_every_sound(),
        "variants": variants,
        "sounds": sounds,
        "loudness": master.loudness,
        "storyboard": board,
        "captions": captions,
    })
}

pub fn tile(tile: &Tile) -> Value {
    json!({ "url": tile.url, "column": tile.column, "row": tile.row })
}

pub fn cues(list: &[Cue]) -> Value {
    list.iter().map(|cue| json!({ "start": cue.start, "end": cue.end, "text": cue.text })).collect()
}

pub fn link(link: &Link) -> Value {
    match link {
        Link::Video { id, start, short } => json!({ "kind": "video", "id": id, "start": start, "short": short }),
        Link::Playlist(id) => json!({ "kind": "playlist", "id": id }),
        Link::Channel(id) => json!({ "kind": "channel", "id": id }),
        Link::Handle(handle) => json!({ "kind": "handle", "id": handle }),
    }
}

/// Kanal-kanal dari isian `channels`.
pub fn channels_from(args: &Value) -> Option<Vec<Channel>> {
    serde_json::from_value(args.get("channels")?.clone()).ok()
}

/// Ingatan tentang kanal-kanal dari isian `memory`, yang boleh tidak ada.
pub fn memory_from(args: &Value) -> Option<Memory> {
    match args.get("memory") {
        None | Some(Value::Null) => Some(Memory::default()),
        Some(memory) => serde_json::from_value(memory.clone()).ok(),
    }
}

/// Unggahan kanal-kanal yang menjawab, yang belum pernah dikabarkan, dan
/// ingatan yang dikirim lagi di pemeriksaan berikutnya.
pub fn checked(checked: &Checked) -> Value {
    json!({ "uploads": checked.uploads, "fresh": checked.fresh, "memory": checked.memory })
}

/// Daftar pasangan teks `[["nama", "nilai"], ...]`.
pub fn pairs(value: &Value) -> Option<Vec<(String, String)>> {
    let pair = |entry: &Value| match entry.as_array()?.as_slice() {
        [name, value] => Some((name.as_str()?.to_owned(), value.as_str()?.to_owned())),
        _ => None,
    };
    value.as_array()?.iter().map(pair).collect()
}

#[cfg(test)]
mod tests {
    use bftx_video_core::model::{Broadcast, Owner, Playlist};

    use super::*;

    #[test]
    fn a_video_keeps_the_shape_of_the_collection_file() {
        let found = Video {
            id: "aqz-KE-bpKQ".to_owned(),
            title: "Judul".to_owned(),
            owner: Owner { name: "Kanal".to_owned(), id: Some("UCa".to_owned()), avatar: None },
            seconds: Some(61),
            broadcast: Broadcast::Live,
            snippet: Some("potongan".to_owned()),
            ..Video::default()
        };
        let written = video(&found);
        assert_eq!((written["broadcast"].as_str(), written["seconds"].as_u64()), (Some("Live"), Some(61)));
        assert_eq!((written["owner"]["id"].as_str(), written["snippet"].as_str()), (Some("UCa"), Some("potongan")));
        let read: Video = serde_json::from_value(written).unwrap();
        assert_eq!(read, Video { snippet: None, ..found });
    }

    #[test]
    fn mixed_items_name_their_kind() {
        let list = [
            Item::Video(Video::default()),
            Item::Playlist(Playlist { id: "PLa".to_owned(), ..Playlist::default() }),
            Item::Channel(Channel { id: "UCa".to_owned(), ..Channel::default() }),
        ];
        let written = items(&list);
        assert!(written[0]["video"].is_object());
        assert_eq!(
            (written[1]["playlist"]["id"].as_str(), written[2]["channel"]["id"].as_str()),
            (Some("PLa"), Some("UCa"))
        );
    }

    #[test]
    fn reads_channels_and_cookies() {
        let channels = channels_from(&json!({ "channels": [{ "id": "UCa", "name": "Kanal" }] })).unwrap();
        assert_eq!(channels[0].name, "Kanal");
        assert!(channels_from(&json!({ "channels": [{ "nama": "tanpa id" }] })).is_none());
        assert_eq!(pairs(&json!([["a", "1"]])), Some(vec![("a".to_owned(), "1".to_owned())]));
        assert!(pairs(&json!([["a"]])).is_none());
    }
}
