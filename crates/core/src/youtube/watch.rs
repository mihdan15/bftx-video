//! Membaca halaman tonton: keterangan video, video terkait, bab, dan
//! komentar.

use std::collections::HashMap;

use serde_json::Value;

use super::items::{find, find_all, full_age, image, text_at};
use super::pages::feed;
use super::personal::is_signed_out;
use crate::model::{Channel, Chapter, Comment, Comments, Details, Item, Video};

/// Promosi YouTube Kids, yang hanya ada di halaman video untuk anak.
const KIDS_PROMO: &str = "WATCH_UI_TEASER_TYPE_KIDS_PROMO";

/// Keterangan video dari jawaban `next`.
pub fn parse_details(answer: &Value) -> Option<Details> {
    let page = answer.pointer("/contents/twoColumnWatchNextResults")?;
    let results = page.pointer("/results/results/contents")?.as_array()?;
    let section = |key: &str| results.iter().find_map(|entry| entry.get(key));
    let primary = section("videoPrimaryInfoRenderer")?;
    let secondary = section("videoSecondaryInfoRenderer").unwrap_or(&Value::Null);
    let owner = secondary.pointer("/owner/videoOwnerRenderer").unwrap_or(&Value::Null);

    let views = primary.pointer("/viewCount/videoViewCountRenderer");
    let comments = results.iter().filter_map(|entry| entry.get("itemSectionRenderer")).find_map(|section| {
        let token = find(section, "continuationCommand")?.get("token")?.as_str()?;
        Some(token.to_owned())
    });
    let related = page.pointer("/secondaryResults/secondaryResults").map(feed).unwrap_or_default();

    // Untuk yang belum masuk, keduanya selalu tertulis belum.
    let signed_in = !is_signed_out(answer);
    let liked = find(primary, "likeStatusEntity").and_then(|state| state.get("likeStatus")).and_then(Value::as_str);
    let subscribed =
        find(secondary, "subscribeButtonRenderer").and_then(|button| button.get("subscribed")).and_then(Value::as_bool);

    Some(Details {
        title: text_at(primary, "/title")?,
        channel: Channel {
            id: find(owner, "browseId").and_then(Value::as_str).unwrap_or("").to_owned(),
            name: text_at(owner, "/title").unwrap_or_default(),
            avatar: owner
                .get("thumbnail")
                .and_then(image)
                .or_else(|| find(owner.get("avatarStack")?, "image").and_then(image)),
            subscribers: text_at(owner, "/subscriberCountText"),
            ..Channel::default()
        },
        views: views.and_then(|views| text_at(views, "/viewCount").or_else(|| text_at(views, "/shortViewCount"))),
        date: text_at(primary, "/dateText").map(|date| since(&date)),
        age: text_at(primary, "/relativeDateText").map(|age| full_age(&age)),
        likes: find(primary, "likeButtonViewModel")
            .and_then(|like| find(like, "defaultButtonViewModel"))
            .and_then(|button| text_at(button, "/buttonViewModel/title"))
            .filter(|likes| likes.bytes().any(|byte| byte.is_ascii_digit())),
        liked: liked.filter(|_| signed_in).map(|state| state == "LIKE"),
        subscribed: subscribed.filter(|_| signed_in),
        description: description(secondary),
        related: videos(related.items),
        more_related: related.more,
        comments,
        comment_count: comment_count(answer),
        chapters: chapters(answer),
        for_kids: results
            .iter()
            .flat_map(|entry| find_all(entry, "teaserType"))
            .any(|kind| kind.as_str() == Some(KIDS_PROMO)),
    })
}

/// Jumlah komentar, yang tertulis di kepala panelnya.
fn comment_count(answer: &Value) -> Option<String> {
    let panels = answer.get("engagementPanels")?.as_array()?;
    let panel = panels.iter().filter_map(|panel| panel.get("engagementPanelSectionListRenderer")).find(|panel| {
        panel.get("panelIdentifier").and_then(Value::as_str) == Some("engagement-panel-comments-section")
    })?;
    text_at(panel, "/header/engagementPanelTitleHeaderRenderer/contextualInfo")
        .filter(|count| count.bytes().any(|byte| byte.is_ascii_digit()))
}

/// Tanggal unggah. Untuk siaran langsung YouTube menulis "Streaming dimulai 45
/// menit yang lalu", yang di sini menjadi "mulai 45 menit lalu".
fn since(date: &str) -> String {
    if date.contains("dimulai") && date.contains(" lalu") {
        format!("mulai {}", full_age(date))
    } else {
        date.to_owned()
    }
}

/// Deskripsi video dengan alamat tautan yang utuh. Alamat yang panjang ditulis
/// YouTube terpotong, misalnya "https://contoh.id/halaman-y...", dan alamat
/// aslinya ada di perintah tautannya.
fn description(secondary: &Value) -> String {
    let body = secondary.get("attributedDescription");
    let Some(content) = body.and_then(|body| body.get("content")).and_then(Value::as_str) else {
        return text_at(secondary, "/description").unwrap_or_default();
    };
    // Letak tautan dihitung YouTube dalam satuan UTF-16.
    let units: Vec<u16> = content.encode_utf16().collect();
    let mut whole = Vec::with_capacity(units.len());
    let mut done = 0;
    let links = body.and_then(|body| body.get("commandRuns")).and_then(Value::as_array);
    for link in links.into_iter().flatten() {
        let number = |key: &str| link.get(key).and_then(Value::as_u64).and_then(|number| usize::try_from(number).ok());
        let (Some(start), Some(length)) = (number("startIndex"), number("length")) else { continue };
        let Some(shown) = units.get(start..start.saturating_add(length)).filter(|_| start >= done) else { continue };
        let shown = String::from_utf16_lossy(shown);
        let address = link.pointer("/onTap/innertubeCommand/urlEndpoint/url").and_then(Value::as_str);
        let cut = shown.trim_end().ends_with("...") || shown.trim_end().ends_with('\u{2026}');
        let Some(address) = address.filter(|_| cut).and_then(destination) else { continue };
        whole.extend_from_slice(&units[done..start]);
        whole.extend(address.encode_utf16());
        done = start + length;
    }
    whole.extend_from_slice(&units[done..]);
    String::from_utf16_lossy(&whole).replace('\u{a0}', " ").trim().to_owned()
}

/// Tujuan sebuah tautan. Alamat ke luar YouTube dibungkus halaman pengalihan,
/// dengan alamat aslinya di `q`.
fn destination(url: &str) -> Option<String> {
    let Some((_, query)) = url.split_once('?').filter(|(page, _)| page.ends_with("/redirect")) else {
        return Some(url.to_owned());
    };
    let wrapped = query.split('&').find_map(|pair| pair.strip_prefix("q="))?;
    let bytes = wrapped.as_bytes();
    let mut plain = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while at < bytes.len() {
        let hex = bytes.get(at + 1..at + 3).and_then(|pair| std::str::from_utf8(pair).ok());
        match hex.filter(|_| bytes[at] == b'%').and_then(|hex| u8::from_str_radix(hex, 16).ok()) {
            Some(byte) => {
                plain.push(byte);
                at += 3;
            }
            None => {
                plain.push(bytes[at]);
                at += 1;
            }
        }
    }
    String::from_utf8(plain).ok().filter(|address| address.starts_with("http"))
}

/// Video dari daftar kartu, tanpa Shorts.
pub fn videos(items: Vec<Item>) -> Vec<Video> {
    items
        .into_iter()
        .filter_map(|item| match item {
            Item::Video(video) if !video.short => Some(video),
            _ => None,
        })
        .collect()
}

/// Bab video dari batang posisi pemutar YouTube, atau dari daftar bab di
/// halamannya.
fn chapters(answer: &Value) -> Vec<Chapter> {
    let bar: Vec<Chapter> = answer
        .get("playerOverlays")
        .map(|overlays| find_all(overlays, "chapterRenderer"))
        .unwrap_or_default()
        .into_iter()
        .filter_map(|chapter| {
            let start = chapter.get("timeRangeStartMillis")?.as_u64()?;
            Some(Chapter { title: text_at(chapter, "/title")?, start: (start / 1000) as u32 })
        })
        .collect();
    let mut chapters = if bar.len() > 1 {
        bar
    } else {
        answer
            .get("engagementPanels")
            .map(|panels| find_all(panels, "macroMarkersListItemRenderer"))
            .unwrap_or_default()
            .into_iter()
            .filter_map(|chapter| {
                let start = find(chapter.get("onTap")?, "startTimeSeconds")?.as_u64()?;
                Some(Chapter { title: text_at(chapter, "/title")?, start: start as u32 })
            })
            .collect()
    };
    // Bab yang sama bisa disebut dua kali, dari pengunggah dan dari YouTube.
    chapters.sort_by_key(|chapter| chapter.start);
    chapters.dedup_by_key(|chapter| chapter.start);
    if chapters.len() > 1 { chapters } else { Vec::new() }
}

/// Komentar dari jawaban `next` dengan kunci komentar. Dipakai juga untuk
/// balasan.
pub fn parse_comments(answer: &Value) -> Comments {
    // Isi komentar dikirim terpisah dari urutannya.
    let bodies: HashMap<&str, &Value> = answer
        .pointer("/frameworkUpdates/entityBatchUpdate/mutations")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|mutation| {
            let body = mutation.pointer("/payload/commentEntityPayload")?;
            Some((body.get("key")?.as_str()?, body))
        })
        .collect();

    let mut comments = Comments::default();
    let commands = answer.get("onResponseReceivedEndpoints").and_then(Value::as_array);
    for command in commands.into_iter().flatten() {
        let items = ["reloadContinuationItemsCommand", "appendContinuationItemsAction"]
            .iter()
            .find_map(|key| command.get(key)?.get("continuationItems")?.as_array());
        for item in items.into_iter().flatten() {
            if let Some(header) = item.get("commentsHeaderRenderer") {
                comments.total = text_at(header, "/countText").or_else(|| text_at(header, "/commentsCount"));
                comments.sorts = sorts(header);
            } else if let Some(more) = item.get("continuationItemRenderer") {
                comments.more = find(more, "continuationCommand")
                    .and_then(|command| command.get("token")?.as_str())
                    .map(str::to_owned);
            } else {
                let view = item
                    .get("commentViewModel")
                    .or_else(|| find(item.get("commentThreadRenderer")?, "commentViewModel"));
                // Di dalam rangkaian, `commentViewModel` dibungkus dua kali.
                let view = view.map(|view| view.get("commentViewModel").unwrap_or(view));
                let body = view.and_then(|view| view.get("commentKey")?.as_str()).and_then(|key| bodies.get(key));
                if let (Some(view), Some(body)) = (view, body) {
                    let replies = item
                        .pointer("/commentThreadRenderer/replies")
                        .and_then(|replies| find(replies, "continuationCommand")?.get("token")?.as_str())
                        .map(str::to_owned);
                    comments.list.extend(comment(view, body, replies));
                }
            }
        }
    }
    comments
}

fn sorts(header: &Value) -> Vec<(String, String)> {
    let items = header.pointer("/sortMenu/sortFilterSubMenuRenderer/subMenuItems").and_then(Value::as_array);
    items
        .into_iter()
        .flatten()
        .filter_map(|item| {
            let token = item.pointer("/serviceEndpoint/continuationCommand/token")?.as_str()?;
            Some((text_at(item, "/title")?, token.to_owned()))
        })
        .collect()
}

fn comment(view: &Value, body: &Value, replies: Option<String>) -> Option<Comment> {
    let count = |key: &str| {
        text_at(body, &format!("/toolbar/{key}"))
            .filter(|count| count != "0" && count.bytes().any(|byte| byte.is_ascii_digit()))
    };
    Some(Comment {
        author: text_at(body, "/author/displayName")?,
        author_id: body.pointer("/author/channelId").and_then(Value::as_str).map(str::to_owned),
        avatar: body.pointer("/author/avatarThumbnailUrl").and_then(Value::as_str).map(str::to_owned),
        text: text_at(body, "/properties/content")?,
        published: text_at(body, "/properties/publishedTime").map(|age| full_age(&age)).unwrap_or_default(),
        likes: count("likeCountNotliked"),
        reply_count: count("replyCount"),
        replies,
        pinned: view.get("pinnedText").is_some(),
        by_owner: body.pointer("/author/isCreator").and_then(Value::as_bool).unwrap_or(false),
    })
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn live_videos_say_when_they_began() {
        assert_eq!(since("Streaming dimulai 45 menit yang lalu"), "mulai 45 menit lalu");
        assert_eq!(since("3 minggu yang lalu"), "3 minggu yang lalu");
        assert_eq!(since("Tayang perdana dimulai 21 Des 2026"), "Tayang perdana dimulai 21 Des 2026");
    }

    #[test]
    fn details_of_a_video() {
        let answer = json!({
            "contents": { "twoColumnWatchNextResults": {
                "results": { "results": { "contents": [
                    { "videoPrimaryInfoRenderer": {
                        "title": { "runs": [{ "text": "Judul" }] },
                        "viewCount": { "videoViewCountRenderer": { "viewCount": { "simpleText": "1.234 x ditonton" } } },
                        "dateText": { "simpleText": "10 Nov 2014" }, "relativeDateText": { "simpleText": "12 tahun yang lalu" },
                        "videoActions": { "likeButtonViewModel": {
                            "likeStatusEntity": { "likeStatus": "LIKE" },
                            "defaultButtonViewModel": { "buttonViewModel": { "title": "111\u{a0}rb" } },
                        } },
                    } },
                    { "videoSecondaryInfoRenderer": {
                        "owner": { "videoOwnerRenderer": {
                            "title": { "runs": [{ "text": "Dapur", "navigationEndpoint": { "browseEndpoint": { "browseId": "UCabc" } } }] },
                            "subscriberCountText": { "simpleText": "1 jt subscriber" },
                            "thumbnail": { "thumbnails": [{ "url": "https://foto", "width": 88 }] },
                        } },
                        "subscribeButton": { "subscribeButtonRenderer": { "subscribed": false } },
                        "attributedDescription": { "content": "Baris satu\nBaris dua" },
                    } },
                    { "itemSectionRenderer": { "contents": [{ "continuationItemRenderer": { "continuationEndpoint": { "continuationCommand": { "token": "KOMENTAR" } } } }] } },
                ] } },
                "secondaryResults": { "secondaryResults": { "results": [
                    { "compactVideoRenderer": { "videoId": "bbbbbbbbbbb", "title": { "simpleText": "Terkait" }, "publishedTimeText": { "simpleText": "3 bln lalu" } } },
                    { "continuationItemRenderer": { "continuationEndpoint": { "continuationCommand": { "token": "LAGI" } } } },
                ] } },
            } },
            "playerOverlays": { "markers": [
                { "chapterRenderer": { "title": { "simpleText": "Isi" }, "timeRangeStartMillis": 95_000 } },
                { "chapterRenderer": { "title": { "simpleText": "Awal" }, "timeRangeStartMillis": 0 } },
                { "chapterRenderer": { "title": { "simpleText": "Awal lagi" }, "timeRangeStartMillis": 0 } },
            ] },
            "engagementPanels": [
                { "adsEngagementPanelRenderer": {} },
                { "engagementPanelSectionListRenderer": {
                    "panelIdentifier": "engagement-panel-comments-section",
                    "header": { "engagementPanelTitleHeaderRenderer": { "contextualInfo": { "runs": [{ "text": "1,2\u{a0}rb" }] } } },
                } },
            ],
        });
        let mut answer = answer;
        let details = parse_details(&answer).unwrap();
        assert_eq!((details.liked, details.subscribed), (Some(true), Some(false)));
        answer["responseContext"] = json!({ "mainAppWebResponseContext": { "loggedOut": true } });
        let details = Details { liked: None, subscribed: None, ..details };
        assert_eq!(parse_details(&answer).as_ref(), Some(&details), "tanpa akun, suka dan langganannya tidak dikenal");
        assert_eq!((details.title.as_str(), details.channel.id.as_str()), ("Judul", "UCabc"));
        assert_eq!((details.likes.as_deref(), details.comments.as_deref()), (Some("111 rb"), Some("KOMENTAR")));
        assert_eq!(details.comment_count.as_deref(), Some("1,2 rb"));
        assert_eq!(details.description, "Baris satu\nBaris dua");
        assert_eq!((details.related.len(), details.more_related.as_deref()), (1, Some("LAGI")));
        assert_eq!(details.related[0].facts(), "3 bulan lalu");
        let chapters: Vec<_> = details.chapters.iter().map(|chapter| (chapter.start, chapter.title.as_str())).collect();
        assert_eq!(chapters, [(0, "Awal"), (95, "Isi")]);
        assert!(!details.for_kids);
        assert!(parse_details(&json!({})).is_none());
    }

    #[test]
    fn videos_for_kids_are_marked() {
        let page = |teaser: &str| {
            json!({ "contents": { "twoColumnWatchNextResults": { "results": { "results": { "contents": [
                { "videoPrimaryInfoRenderer": { "title": { "simpleText": "Judul" } } },
                { "itemSectionRenderer": { "contents": [{ "videoMetadataCarouselViewModel": {
                    "carouselTitles": [{ "carouselTitleViewModel": { "teaserType": teaser } }],
                } }] } },
            ] } } } } })
        };
        assert!(parse_details(&page(KIDS_PROMO)).unwrap().for_kids);
        assert!(!parse_details(&page("WATCH_UI_TEASER_TYPE_COMMENTS")).unwrap().for_kids);
    }

    #[test]
    fn descriptions_keep_whole_addresses() {
        // Emoji memakan dua satuan UTF-16, jadi letak tautannya bergeser dari
        // hitungan huruf.
        let content = "\u{1F33F} Resep: https://contoh.id/resep-sop-...\nTautan pendek https://a.id dan \u{2022} Lagu";
        let place = |needle: &str| content[..content.find(needle).unwrap()].encode_utf16().count();
        let link = |needle: &str, url: &str| {
            json!({ "startIndex": place(needle), "length": needle.encode_utf16().count(),
                "onTap": { "innertubeCommand": { "urlEndpoint": { "url": url } } } })
        };
        let secondary = json!({ "attributedDescription": { "content": content, "commandRuns": [
            link("https://contoh.id/resep-sop-...", "https://www.youtube.com/redirect?event=video_description&q=https%3A%2F%2Fcontoh.id%2Fresep-sop-iga%3Fa%3D1%26b%3D2&v=abc"),
            link("https://a.id", "https://www.youtube.com/redirect?q=https%3A%2F%2Fa.id"),
            { "startIndex": 900, "length": 4, "onTap": {} },
        ] } });
        let whole =
            "\u{1F33F} Resep: https://contoh.id/resep-sop-iga?a=1&b=2\nTautan pendek https://a.id dan \u{2022} Lagu";
        assert_eq!(description(&secondary), whole);
        assert_eq!(
            destination("https://www.youtube.com/watch?v=abc").as_deref(),
            Some("https://www.youtube.com/watch?v=abc")
        );
        assert_eq!(destination("https://www.youtube.com/redirect?q=javascript%3Aalert(1)"), None);
        assert_eq!(description(&json!({ "description": { "simpleText": "Lama" } })), "Lama");
    }

    #[test]
    fn comments_join_their_bodies() {
        let thread = |key: &str, extra: Value| {
            let mut view = json!({ "commentKey": key });
            view.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
            json!({ "commentThreadRenderer": {
                "commentViewModel": { "commentViewModel": view },
                "replies": { "commentRepliesRenderer": { "contents": [{ "continuationItemRenderer": { "continuationEndpoint": { "continuationCommand": { "token": format!("BALAS-{key}") } } } }] } },
            } })
        };
        let body = |key: &str, text: &str, likes: &str| {
            json!({ "payload": { "commentEntityPayload": {
                "key": key,
                "properties": { "content": { "content": text }, "publishedTime": "1 hari yang lalu" },
                "author": { "displayName": "@orang", "channelId": "UCorang", "isCreator": key == "dua" },
                "toolbar": { "likeCountNotliked": likes, "replyCount": "2" },
            } } })
        };
        let answer = json!({
            "onResponseReceivedEndpoints": [
                { "reloadContinuationItemsCommand": { "continuationItems": [{ "commentsHeaderRenderer": {
                    "countText": { "runs": [{ "text": "2" }, { "text": " Komentar" }] },
                    "sortMenu": { "sortFilterSubMenuRenderer": { "subMenuItems": [
                        { "title": "Teratas", "serviceEndpoint": { "continuationCommand": { "token": "ATAS" } } },
                        { "title": "Terbaru", "serviceEndpoint": { "continuationCommand": { "token": "BARU" } } },
                    ] } },
                } }] } },
                { "reloadContinuationItemsCommand": { "continuationItems": [
                    thread("satu", json!({ "pinnedText": "Disematkan" })), thread("dua", json!({})), thread("tanpa isi", json!({})),
                    { "continuationItemRenderer": { "continuationEndpoint": { "continuationCommand": { "token": "LAGI" } } } },
                ] } },
            ],
            // Isinya sengaja dibalik: urutannya mengikuti rangkaian.
            "frameworkUpdates": { "entityBatchUpdate": { "mutations": [body("dua", "kedua", "5"), body("satu", "pertama", "0")] } },
        });
        let comments = parse_comments(&answer);
        assert_eq!((comments.total.as_deref(), comments.more.as_deref()), (Some("2 Komentar"), Some("LAGI")));
        assert_eq!(comments.sorts[1], ("Terbaru".to_owned(), "BARU".to_owned()));
        assert_eq!(comments.list.iter().map(|comment| comment.text.as_str()).collect::<Vec<_>>(), ["pertama", "kedua"]);
        assert!(comments.list[0].pinned && !comments.list[0].by_owner && comments.list[1].by_owner);
        assert_eq!((comments.list[0].likes.as_deref(), comments.list[1].likes.as_deref()), (None, Some("5")));
        assert_eq!(comments.list[1].replies.as_deref(), Some("BALAS-dua"));
    }
}
