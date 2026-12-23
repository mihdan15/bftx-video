//! Membaca halaman YouTube: rak, daftar yang bisa dilanjutkan, pencarian,
//! kanal, dan playlist.

use serde_json::Value;

use super::items::{find, find_all, image, item_id, parse_item, parse_items, text, text_at};
use crate::model::{
    Channel, ChannelFeed, ChannelPage, ChannelTab, Feed, Item, LATER, LIKED, Owner, Playlist, PlaylistPage, SearchPage,
    Shelf, Video, credit,
};

/// Semua rak berjudul di sebuah jawaban, berurutan.
pub fn shelves(answer: &Value) -> Vec<Shelf> {
    fn walk(value: &Value, found: &mut Vec<Shelf>) {
        match value {
            Value::Object(map) => {
                for (key, inner) in map {
                    match shelf(key, inner) {
                        Some(shelf) if !shelf.items.is_empty() && !shelf.title.is_empty() => found.push(shelf),
                        Some(_) => {}
                        None => walk(inner, found),
                    }
                }
            }
            Value::Array(list) => list.iter().for_each(|inner| walk(inner, found)),
            _ => {}
        }
    }
    let mut found = Vec::new();
    walk(answer, &mut found);
    found
}

/// Rak bernama `key`. `None` kalau itu bukan rak.
fn shelf(key: &str, body: &Value) -> Option<Shelf> {
    let (title, entries) = match key {
        "richShelfRenderer" => ("/title", body.get("contents")),
        "shelfRenderer" => {
            let content = body.get("content").and_then(Value::as_object).and_then(|content| content.values().next());
            ("/title", content.and_then(|content| content.get("items")))
        }
        "horizontalCardListRenderer" => ("/header/richListHeaderRenderer/title", body.get("cards")),
        "reelShelfRenderer" => ("/title", body.get("items")),
        "gridShelfViewModel" => ("/header/gridShelfHeaderViewModel/title", body.get("contents")),
        _ => return None,
    };
    let items = entries.and_then(Value::as_array).map(|entries| parse_items(entries)).unwrap_or_default();
    Some(Shelf { title: text_at(body, title).unwrap_or_default(), items })
}

/// Rak khusus Shorts, yang ditampilkan terpisah dari daftar biasa.
fn is_shorts_shelf(key: &str) -> bool {
    matches!(key, "reelShelfRenderer" | "gridShelfViewModel")
}

/// Kunci lanjutan di dalam `continuationItemRenderer` dan penggantinya, atau
/// di dalam tombol urutan.
fn token(value: &Value) -> Option<String> {
    let command = find(value, "continuationCommand")?;
    let token = command.get("token").or_else(|| find(command, "token"))?;
    token.as_str().map(str::to_owned)
}

/// Semua kartu di sebuah jawaban, berurutan, dengan kunci lanjutannya. Shorts
/// di rak khususnya dilewati.
pub fn feed(answer: &Value) -> Feed {
    fn walk(value: &Value, feed: &mut Feed) {
        if let Some(item) = parse_item(value) {
            if !feed.items.iter().any(|kept| item_id(kept) == item_id(&item)) {
                feed.items.push(item);
            }
            return;
        }
        match value {
            Value::Object(map) => {
                for (key, inner) in map {
                    if key.starts_with("continuationItem") && inner.is_object() {
                        feed.more = token(inner).or(feed.more.take());
                    } else if !is_shorts_shelf(key) {
                        walk(inner, feed);
                    }
                }
            }
            Value::Array(list) => list.iter().for_each(|inner| walk(inner, feed)),
            _ => {}
        }
    }
    let mut feed = Feed::default();
    walk(answer, &mut feed);
    feed
}

/// Bagian jawaban yang berisi lanjutan sebuah daftar.
pub fn continued(answer: &Value) -> Feed {
    let list = ["onResponseReceivedCommands", "onResponseReceivedActions", "onResponseReceivedEndpoints"]
        .iter()
        .find_map(|key| answer.get(key));
    list.map(feed).unwrap_or_default()
}

/// Hasil pencarian. Shorts-nya dikumpulkan sendiri.
pub fn parse_search(answer: &Value) -> SearchPage {
    let contents = answer.pointer("/contents/twoColumnSearchResultsRenderer/primaryContents").unwrap_or(answer);
    let mut shorts = Vec::new();
    for key in ["reelShelfRenderer", "gridShelfViewModel"] {
        for body in find_all(contents, key) {
            let items = shelf(key, body).map(|shelf| shelf.items).unwrap_or_default();
            shorts.extend(items.into_iter().filter_map(|item| match item {
                Item::Video(video) => Some(video),
                _ => None,
            }));
        }
    }
    // "Menampilkan hasil untuk ...", kalau YouTube membetulkan ejaannya.
    let corrected = find(contents, "showingResultsForRenderer").and_then(|body| text_at(body, "/correctedQuery"));
    SearchPage { feed: feed(contents), shorts, corrected }
}

/// Halaman kanal: keterangannya, tab yang ada, dan rak berandanya.
pub fn parse_channel(answer: &Value, id: &str) -> Option<ChannelPage> {
    let metadata = answer.pointer("/metadata/channelMetadataRenderer");
    let header = answer.pointer("/header/pageHeaderRenderer");
    let view = header.and_then(|header| header.pointer("/content/pageHeaderViewModel"));
    let name = metadata
        .and_then(|metadata| text_at(metadata, "/title"))
        .or_else(|| text_at(header?, "/pageTitle"))
        .or_else(|| text_at(answer.pointer("/header/c4TabbedHeaderRenderer")?, "/title"))?;

    // Baris keterangan di kepala halaman: nama pengenal, jumlah pelanggan, dan
    // jumlah video.
    let facts: Vec<String> = view
        .and_then(|view| view.pointer("/metadata/contentMetadataViewModel/metadataRows"))
        .map(|rows| find_all(rows, "metadataParts"))
        .unwrap_or_default()
        .into_iter()
        .filter_map(Value::as_array)
        .flatten()
        .filter_map(|part| text_at(part, "/text"))
        .collect();
    let fact = |test: &dyn Fn(&str) -> bool| facts.iter().find(|fact| test(fact)).cloned();

    let tabs = answer.pointer("/contents/twoColumnBrowseResultsRenderer/tabs").and_then(Value::as_array);
    let mut known = Vec::new();
    let mut home = None;
    for tab in tabs.into_iter().flatten().filter_map(|tab| tab.get("tabRenderer")) {
        let Some(kind) = tab_kind(tab) else { continue };
        if kind == ChannelTab::Home {
            home = tab.get("content");
        }
        let params = tab.pointer("/endpoint/browseEndpoint/params").and_then(Value::as_str).unwrap_or("");
        known.push((kind, params.to_owned()));
    }

    let channel = Channel {
        id: id.to_owned(),
        name,
        avatar: metadata
            .and_then(|metadata| metadata.get("avatar"))
            .or_else(|| view.and_then(|view| find(view.get("image")?, "image")))
            .and_then(image),
        subscribers: fact(&|text| text.contains("subscriber")),
        handle: fact(&|text| text.starts_with('@') || text.starts_with("\u{200e}@")),
        about: metadata.and_then(|metadata| text_at(metadata, "/description")),
    };
    let mut shelves = home.map(shelves).unwrap_or_default();
    shelves.iter_mut().for_each(|shelf| credit(&mut shelf.items, &channel.as_owner()));

    Some(ChannelPage {
        channel,
        banner: view.and_then(|view| find(view.get("banner")?, "image")).and_then(image),
        videos: fact(&|text| text.ends_with(" video")),
        tabs: known,
        shelves,
    })
}

fn tab_kind(tab: &Value) -> Option<ChannelTab> {
    let url = tab.pointer("/endpoint/commandMetadata/webCommandMetadata/url")?.as_str()?;
    Some(match url.rsplit('/').next()? {
        "featured" => ChannelTab::Home,
        "videos" => ChannelTab::Videos,
        "shorts" => ChannelTab::Shorts,
        "streams" => ChannelTab::Live,
        "playlists" => ChannelTab::Playlists,
        _ => return None,
    })
}

/// Tab yang sedang dibuka di halaman kanal.
fn selected_tab(answer: &Value) -> Option<&Value> {
    let tabs = answer.pointer("/contents/twoColumnBrowseResultsRenderer/tabs")?.as_array()?;
    let mut tabs = tabs.iter().filter_map(|tab| tab.get("tabRenderer"));
    tabs.find(|tab| tab.get("selected").and_then(Value::as_bool) == Some(true))
}

/// Video di tab Video sebuah kanal. `None` kalau yang dijawab tab lain, karena
/// kanalnya tidak punya tab itu dan isinya bisa dari kanal lain.
pub fn parse_uploads(answer: &Value) -> Option<Vec<Video>> {
    let tab = selected_tab(answer).filter(|tab| tab_kind(tab) == Some(ChannelTab::Videos))?;
    let items = tab.get("content").map(feed).unwrap_or_default().items;
    Some(items.into_iter().filter_map(|item| if let Item::Video(video) = item { Some(video) } else { None }).collect())
}

/// Isi satu tab kanal, dengan pilihan urutannya kalau ada.
pub fn parse_channel_tab(answer: &Value) -> ChannelFeed {
    let Some(content) = selected_tab(answer).and_then(|tab| tab.get("content")) else {
        return ChannelFeed::default();
    };
    let chips = ["chipViewModel", "chipCloudChipRenderer"].iter().flat_map(|key| find_all(content, key));
    let sorts = chips.filter_map(|chip| Some((text_at(chip, "/text")?, token(chip)?))).collect();
    ChannelFeed { feed: feed(content), sorts }
}

/// Halaman playlist dari `browse`.
pub fn parse_playlist(answer: &Value, id: &str) -> Option<PlaylistPage> {
    let header = answer.pointer("/header/pageHeaderRenderer");
    let view = header.and_then(|header| header.pointer("/content/pageHeaderViewModel"));
    let sidebar = answer.get("sidebar");
    let title = header
        .and_then(|header| text_at(header, "/pageTitle"))
        .or_else(|| text_at(find(sidebar?, "playlistSidebarPrimaryInfoRenderer")?, "/title"))
        .or_else(|| text_at(answer, "/metadata/playlistMetadataRenderer/title"))
        .or_else(|| own_name(id).filter(|_| answer.get("contents").is_some()).map(str::to_owned))?;
    let owner = sidebar.and_then(|sidebar| find(sidebar, "videoOwnerRenderer"));
    let stats = sidebar.and_then(|sidebar| find(sidebar, "stats")).and_then(Value::as_array);
    let size = stats.into_iter().flatten().map(text).find(|stat| stat.contains("video"));
    let parts =
        view.map(|view| find_all(view.get("metadata").unwrap_or(&Value::Null), "metadataParts")).unwrap_or_default();
    let named = parts
        .into_iter()
        .filter_map(Value::as_array)
        .flatten()
        .find_map(|part| text_at(part, "/avatarStack/avatarStackViewModel/text"));
    // Di bawah isi playlist ada daftar saran dengan kunci lanjutannya
    // sendiri, yang tidak ikut dibaca.
    let feed =
        answer.get("contents").and_then(|contents| find(contents, "itemSectionRenderer")).map(feed).unwrap_or_default();
    let thumbnail = view
        .and_then(|view| find(view.get("heroImage")?, "image"))
        .and_then(image)
        .or_else(|| feed.videos().next().map(|video| video.thumbnail(640.0)));
    Some(PlaylistPage {
        playlist: Playlist {
            id: id.to_owned(),
            title,
            owner: Owner {
                name: owner
                    .and_then(|owner| text_at(owner, "/title"))
                    .or(named)
                    .map(|name| tidy_owner(&name))
                    .unwrap_or_default(),
                id: owner
                    .and_then(|owner| find(owner, "browseId"))
                    .and_then(Value::as_str)
                    .filter(|id| id.starts_with("UC"))
                    .map(str::to_owned),
                avatar: owner.and_then(|owner| owner.get("thumbnail")).and_then(image),
            },
            size,
            thumbnail,
        },
        description: view.and_then(|view| text_at(view, "/description/descriptionPreviewViewModel/description")),
        feed,
    })
}

/// Playlist campuran buatan YouTube (`RD...`), dari jawaban `next`.
pub fn parse_mix(answer: &Value, id: &str) -> Option<PlaylistPage> {
    let panel = answer.pointer("/contents/twoColumnWatchNextResults/playlist/playlist")?;
    let mut feed = feed(panel.get("contents")?);
    feed.more = None;
    let thumbnail = feed.videos().next().map(|video| video.thumbnail(640.0));
    Some(PlaylistPage {
        playlist: Playlist {
            id: id.to_owned(),
            title: text_at(panel, "/title").or_else(|| text_at(panel, "/titleText"))?,
            owner: Owner { name: "YouTube".to_owned(), ..Owner::default() },
            size: Some(format!("{} video", feed.items.len())),
            thumbnail,
        },
        description: None,
        feed,
    })
}

/// Nama playlist bawaan akun, kalau halamannya tidak menyebutkannya.
fn own_name(id: &str) -> Option<&'static str> {
    match id {
        LATER => Some("Tonton nanti"),
        LIKED => Some("Video yang disukai"),
        _ => None,
    }
}

/// "oleh Nama Kanal" menjadi "Nama Kanal".
fn tidy_owner(name: &str) -> String {
    name.trim_start_matches("oleh ").trim().to_owned()
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::model::Broadcast;

    const CHANNEL: &str = "UCaaaaaaaaaaaaaaaaaaaaaa";

    /// Kartu video baru, seperti di halaman topik dan kanal.
    fn lockup(id: &str, title: &str, rows: Value, badge: &str) -> Value {
        json!({ "richItemRenderer": { "content": { "lockupViewModel": {
            "contentId": id,
            "contentType": "LOCKUP_CONTENT_TYPE_VIDEO",
            "contentImage": { "thumbnailViewModel": { "overlays": [
                { "thumbnailBottomOverlayViewModel": { "badges": [{ "thumbnailBadgeViewModel": { "text": badge } }] } },
            ] } },
            "metadata": { "lockupMetadataViewModel": {
                "title": { "content": title },
                "metadata": { "contentMetadataViewModel": { "metadataRows": rows } },
            } },
        } } } })
    }

    fn row(parts: &[&str]) -> Value {
        json!({ "metadataParts": parts.iter().map(|part| json!({ "text": { "content": part } })).collect::<Vec<_>>() })
    }

    fn more(token: &str) -> Value {
        json!({ "continuationItemRenderer": { "continuationEndpoint": { "continuationCommand": { "token": token } } } })
    }

    #[test]
    fn topic_shelves() {
        let answer = json!({ "contents": [
            { "richSectionRenderer": { "content": { "richShelfRenderer": {
                "title": { "runs": [{ "text": "Video baru" }] },
                "contents": [
                    lockup("aaaaaaaaaaa", "Satu", json!([row(&["Kanal Satu"]), row(&["160 rb x ditonton", "10 hari yang lalu"])]), "4.13"),
                    lockup("aaaaaaaaaaa", "Satu lagi", json!([row(&["Kanal Satu"])]), "4.13"),
                    lockup("bbbbbbbbbbb", "Dua", json!([row(&["Kanal Dua"]), row(&["3\u{a0}rb x ditonton", "9 h lalu"])]), "1:02:03"),
                ],
            } } } },
            { "shelfRenderer": { "title": { "simpleText": "Live" }, "content": { "gridRenderer": { "items": [
                { "gridVideoRenderer": {
                    "videoId": "ccccccccccc",
                    "title": { "simpleText": "Siaran" },
                    "shortBylineText": { "runs": [{ "text": "Kanal Tiga", "navigationEndpoint": { "browseEndpoint": { "browseId": CHANNEL } } }] },
                    "shortViewCountText": { "simpleText": "12 sedang menonton" },
                    "thumbnailOverlays": [{ "thumbnailOverlayTimeStatusRenderer": { "style": "LIVE", "text": { "simpleText": "LIVE" } } }],
                } },
                { "gridVideoRenderer": {
                    "videoId": "ddddddddddd",
                    "title": { "simpleText": "Nanti" },
                    "upcomingEventData": { "startTime": "1795542598" },
                } },
            ] } } } },
            { "shelfRenderer": { "title": { "simpleText": "Kosong" }, "content": { "gridRenderer": { "items": [] } } } },
        ] });
        let shelves = shelves(&answer);
        assert_eq!(shelves.iter().map(|shelf| shelf.title.as_str()).collect::<Vec<_>>(), ["Video baru", "Live"]);

        let first: Vec<_> = shelves[0].items.iter().filter_map(Item::as_video).collect();
        assert_eq!(first.len(), 2, "video yang sama hanya sekali");
        assert_eq!((first[0].owner.name.as_str(), first[0].seconds), ("Kanal Satu", Some(253)));
        assert_eq!(first[1].facts(), "3 rb x ditonton · 9 hari lalu");
        assert_eq!(first[1].seconds, Some(3723));

        let live: Vec<_> = shelves[1].items.iter().filter_map(Item::as_video).collect();
        assert_eq!((live[0].broadcast, live[0].owner.id.as_deref()), (Broadcast::Live, Some(CHANNEL)));
        assert_eq!((live[1].broadcast, live[1].published.as_deref()), (Broadcast::Upcoming, Some("@1795542598")));
    }

    #[test]
    fn search_keeps_shorts_apart() {
        let answer = json!({ "contents": { "twoColumnSearchResultsRenderer": { "primaryContents": { "sectionListRenderer": { "contents": [
            { "itemSectionRenderer": { "contents": [
                { "adSlotRenderer": {} },
                { "showingResultsForRenderer": { "correctedQuery": { "runs": [{ "text": "nasi " }, { "text": "goreng" }] } } },
                { "channelRenderer": {
                    "channelId": CHANNEL, "title": { "simpleText": "Dapur" },
                    "subscriberCountText": { "simpleText": "@dapur" }, "videoCountText": { "simpleText": "100\u{a0}rb subscriber" },
                } },
                { "videoRenderer": {
                    "videoId": "aaaaaaaaaaa", "title": { "runs": [{ "text": "Resep" }] }, "ownerText": { "runs": [{ "text": "Dapur" }] },
                    "lengthText": { "simpleText": "8.41" }, "publishedTimeText": { "simpleText": "6 tahun yang lalu" },
                    "shortViewCountText": { "simpleText": "7,9 jt x ditonton" },
                } },
                { "gridShelfViewModel": {
                    "header": { "gridShelfHeaderViewModel": { "title": { "content": "Shorts" } } },
                    "contents": [{ "shortsLockupViewModel": {
                        "onTap": { "innertubeCommand": { "reelWatchEndpoint": { "videoId": "sssssssssss" } } },
                        "overlayMetadata": { "primaryText": { "content": "Pendek" }, "secondaryText": { "content": "2 jt x ditonton" } },
                    } }],
                } },
            ] } },
            more("LANJUT"),
        ] } } } } });
        let page = parse_search(&answer);
        assert_eq!(page.corrected.as_deref(), Some("nasi goreng"));
        assert_eq!(page.feed.items.len(), 2);
        assert_eq!(page.feed.more.as_deref(), Some("LANJUT"));
        let Item::Channel(channel) = &page.feed.items[0] else { panic!("seharusnya kanal") };
        assert_eq!(
            (channel.handle.as_deref(), channel.subscribers.as_deref()),
            (Some("@dapur"), Some("100 rb subscriber"))
        );
        assert_eq!(page.feed.videos().next().unwrap().seconds, Some(521));
        assert_eq!((page.shorts.len(), page.shorts[0].short), (1, true));

        let next = json!({ "onResponseReceivedCommands": [{ "appendContinuationItemsAction": { "continuationItems": [
            { "itemSectionRenderer": { "contents": [{ "videoRenderer": { "videoId": "bbbbbbbbbbb", "title": { "simpleText": "Lagi" } } }] } },
        ] } }] });
        let next = continued(&next);
        assert_eq!((next.items.len(), next.more), (1, None));
    }

    fn tab(url: &str, params: &str, content: Value) -> Value {
        json!({ "tabRenderer": {
            "selected": !content.is_null(),
            "endpoint": {
                "commandMetadata": { "webCommandMetadata": { "url": format!("/@dapur/{url}") } },
                "browseEndpoint": { "params": params },
            },
            "content": content,
        } })
    }

    #[test]
    fn channel_page_and_tab() {
        let home = json!({ "sectionListRenderer": { "contents": [{ "shelfRenderer": {
            "title": { "simpleText": "Terbaru" },
            "content": { "horizontalListRenderer": { "items": [lockup("aaaaaaaaaaa", "Tanpa nama kanal", json!([row(&["5 x ditonton", "1 hari yang lalu"])]), "0.10")] } },
        } }] } });
        let answer = json!({
            "metadata": { "channelMetadataRenderer": { "title": "Dapur", "description": "Masak tiap hari", "avatar": { "thumbnails": [{ "url": "//foto", "width": 900 }] } } },
            "header": { "pageHeaderRenderer": { "content": { "pageHeaderViewModel": {
                "metadata": { "contentMetadataViewModel": { "metadataRows": [row(&["@dapur"]), row(&["1,26\u{a0}jt subscriber", "1,5\u{a0}rb video"])] } },
                "banner": { "imageBannerViewModel": { "image": { "sources": [{ "url": "https://spanduk", "width": 1060 }] } } },
            } } } },
            "contents": { "twoColumnBrowseResultsRenderer": { "tabs": [
                tab("featured", "AWAL", home), tab("videos", "VIDEO", Value::Null), tab("community", "LAIN", Value::Null),
                { "expandableTabRenderer": {} },
            ] } },
        });
        let page = parse_channel(&answer, CHANNEL).unwrap();
        assert_eq!((page.channel.name.as_str(), page.channel.handle.as_deref()), ("Dapur", Some("@dapur")));
        assert_eq!(
            (page.channel.subscribers.as_deref(), page.videos.as_deref()),
            (Some("1,26 jt subscriber"), Some("1,5 rb video"))
        );
        assert_eq!(
            (page.channel.avatar.as_deref(), page.banner.as_deref()),
            (Some("https://foto"), Some("https://spanduk"))
        );
        assert_eq!(page.tabs, [(ChannelTab::Home, "AWAL".to_owned()), (ChannelTab::Videos, "VIDEO".to_owned())]);
        assert_eq!(page.shelves[0].items[0].as_video().unwrap().owner.name, "Dapur", "nama kanalnya diisikan");

        let chip = |name: &str, token: &str| json!({ "chipViewModel": { "text": name, "tapCommand": { "innertubeCommand": { "continuationCommand": { "token": token } } } } });
        let content = json!({ "richGridRenderer": {
            "header": { "chipBarViewModel": { "chips": [chip("Terbaru", "BARU"), chip("Populer", "RAMAI")] } },
            "contents": [lockup("bbbbbbbbbbb", "Video", json!([row(&["1 x ditonton"])]), "0.10"), more("LANJUT")],
        } });
        let answer = json!({ "contents": { "twoColumnBrowseResultsRenderer": { "tabs": [tab("featured", "", Value::Null), tab("videos", "", content.clone())] } } });
        let opened = parse_channel_tab(&answer);
        assert_eq!((opened.feed.items.len(), opened.feed.more.as_deref()), (1, Some("LANJUT")));
        assert_eq!(opened.sorts[1], ("Populer".to_owned(), "RAMAI".to_owned()));
        assert_eq!(parse_channel_tab(&json!({})), ChannelFeed::default());
        let uploads = parse_uploads(&answer).unwrap();
        assert_eq!(uploads.iter().map(|video| video.id.as_str()).collect::<Vec<_>>(), ["bbbbbbbbbbb"]);
        let elsewhere =
            json!({ "contents": { "twoColumnBrowseResultsRenderer": { "tabs": [tab("featured", "", content)] } } });
        assert!(parse_uploads(&elsewhere).is_none(), "beranda kanal bisa memuat video kanal lain");
    }

    #[test]
    fn playlist_ignores_the_suggestions_below_it() {
        let later = |token: &str| json!({ "continuationItemViewModel": { "continuationCommand": { "innertubeCommand": { "continuationCommand": { "token": token } } } } });
        let entry = json!({ "playlistVideoRenderer": { "videoId": "aaaaaaaaaaa", "title": { "runs": [{ "text": "Isi" }] }, "lengthText": { "simpleText": "3.55" } } });
        let page = |inside: Value| {
            json!({
                "header": { "pageHeaderRenderer": { "pageTitle": "Kumpulan" } },
                "sidebar": { "playlistSidebarRenderer": { "items": [
                    { "playlistSidebarPrimaryInfoRenderer": { "stats": [{ "runs": [{ "text": "182" }, { "text": " video" }] }] } },
                    { "playlistSidebarSecondaryInfoRenderer": { "videoOwner": { "videoOwnerRenderer": { "title": { "runs": [{ "text": "oleh Dapur" }] } } } } },
                ] } },
                "contents": { "sectionListRenderer": { "contents": [{ "itemSectionRenderer": { "contents": inside } }, later("SARAN")] } },
            })
        };
        let long = parse_playlist(&page(json!([entry, later("LANJUT")])), "PLx").unwrap();
        assert_eq!((long.playlist.title.as_str(), long.playlist.owner.name.as_str()), ("Kumpulan", "Dapur"));
        assert_eq!((long.playlist.size.as_deref(), long.feed.more.as_deref()), (Some("182 video"), Some("LANJUT")));
        let short = parse_playlist(&page(json!([entry])), "PLx").unwrap();
        assert_eq!((short.feed.items.len(), short.feed.more), (1, None));

        // Playlist bawaan akun tetap bernama walau halamannya tidak
        // menyebutkannya, asalkan memang ada isinya.
        let mut own = page(json!([entry]));
        own.as_object_mut().unwrap().retain(|key, _| key == "contents");
        assert_eq!(parse_playlist(&own, LATER).unwrap().playlist.title, "Tonton nanti");
        assert_eq!(parse_playlist(&own, "PLx"), None);
        assert_eq!(parse_playlist(&json!({ "alerts": [] }), LATER), None);
    }

    #[test]
    fn mix_is_a_finished_list() {
        let answer = json!({ "contents": { "twoColumnWatchNextResults": { "playlist": { "playlist": {
            "title": "Mix - Lagu",
            "contents": [
                { "playlistPanelVideoRenderer": { "videoId": "aaaaaaaaaaa", "title": { "simpleText": "Lagu" }, "longBylineText": { "runs": [{ "text": "Penyanyi" }] }, "lengthText": { "simpleText": "4.13" } } },
                { "playlistPanelVideoRenderer": { "videoId": "bbbbbbbbbbb", "title": { "simpleText": "Lagu lain" } } },
            ],
        } } } } });
        let page = parse_mix(&answer, "RDaaaaaaaaaaa").unwrap();
        assert_eq!((page.playlist.title.as_str(), page.playlist.size.as_deref()), ("Mix - Lagu", Some("2 video")));
        assert_eq!(page.feed.videos().next().unwrap().owner.name, "Penyanyi");
        assert!(page.feed.more.is_none());
    }
}
