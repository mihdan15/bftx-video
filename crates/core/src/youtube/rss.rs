//! Membaca umpan Atom kanal, daftar 15 unggahan terakhir yang jauh lebih kecil
//! daripada halaman kanalnya. Dipakai untuk halaman Langganan.

use super::items::is_short_link;
use crate::model::{Owner, Video, is_video_id};
use crate::time::{days_from_civil, short_count};

pub fn parse_feed(xml: &str) -> Vec<Video> {
    let channel = tag(xml.split("<entry>").next().unwrap_or(""), "title").unwrap_or_default();
    xml.split("<entry>")
        .skip(1)
        .filter_map(|entry| {
            let id = tag(entry, "yt:videoId").filter(|id| is_video_id(id))?;
            let views = attribute(entry, "<media:statistics", "views").and_then(|views| views.parse().ok());
            Some(Video {
                title: tag(entry, "title")?,
                owner: Owner {
                    name: tag(entry, "name").unwrap_or_else(|| channel.clone()),
                    id: tag(entry, "uri").and_then(|uri| uri.rsplit('/').next().map(str::to_owned)),
                    avatar: None,
                },
                seconds: None,
                views: views.filter(|views| *views > 0).map(|views| format!("{} x ditonton", short_count(views))),
                published: tag(entry, "published").and_then(|date| unix(&date)).map(|seconds| format!("@{seconds}")),
                short: attribute(entry, "<link", "href").is_some_and(|link| is_short_link(&link)),
                id,
                ..Video::default()
            })
        })
        .collect()
}

/// Isi `<name>...</name>` pertama.
fn tag(xml: &str, name: &str) -> Option<String> {
    let start = xml.find(&format!("<{name}>"))? + name.len() + 2;
    let end = xml[start..].find(&format!("</{name}>"))? + start;
    Some(unescape(xml[start..end].trim()))
}

/// Nilai atribut `name` di elemen pertama yang diawali `element`.
fn attribute(xml: &str, element: &str, name: &str) -> Option<String> {
    let start = xml.find(element)?;
    let body = &xml[start..start + xml[start..].find('>')?];
    let value = body.find(&format!(" {name}=\""))? + name.len() + 3;
    let end = body[value..].find('"')? + value;
    Some(unescape(&body[value..end]))
}

fn unescape(text: &str) -> String {
    if !text.contains('&') {
        return text.to_owned();
    }
    let plain = text.replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&#39;", "'");
    plain.replace("&apos;", "'").replace("&amp;", "&")
}

/// Detik sejak 1970 dari waktu berbentuk `2026-11-24T17:49:58+00:00`. Umpan
/// YouTube selalu memakai UTC.
fn unix(date: &str) -> Option<u64> {
    let number = |from: usize, to: usize| date.get(from..to)?.parse::<i64>().ok();
    let days = days_from_civil(number(0, 4)?, number(5, 7)?, number(8, 10)?);
    let seconds = days * 86_400 + number(11, 13)? * 3_600 + number(14, 16)? * 60 + number(17, 19)?;
    u64::try_from(seconds).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    const FEED: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<feed><title>Dapur Rekaan</title><author><name>Dapur Rekaan</name><uri>https://www.youtube.com/channel/UCaaaaaaaaaaaaaaaaaaaaaa</uri></author>
 <entry><yt:videoId>abcdefghijk</yt:videoId><title>Nasi &amp; sambal &quot;pedas&quot;</title>
  <link rel="alternate" href="https://www.youtube.com/watch?v=abcdefghijk"/>
  <author><name>Dapur Rekaan</name><uri>https://www.youtube.com/channel/UCaaaaaaaaaaaaaaaaaaaaaa</uri></author>
  <published>2026-11-24T17:49:58+00:00</published>
  <media:group><media:community><media:statistics views="12345"/></media:community></media:group></entry>
 <entry><yt:videoId>lmnopqrstuv</yt:videoId><title>Pendek</title>
  <link rel="alternate" href="https://www.youtube.com/shorts/lmnopqrstuv"/>
  <published>1970-01-02T00:00:01+00:00</published>
  <media:statistics views="0"/></entry>
 <entry><yt:videoId>rusak</yt:videoId><title>ID salah</title></entry>
</feed>"#;

    #[test]
    fn reads_the_channel_feed() {
        let videos = parse_feed(FEED);
        assert_eq!(videos.len(), 2);
        assert_eq!(videos[0].title, "Nasi & sambal \"pedas\"");
        assert_eq!(videos[0].owner.name, "Dapur Rekaan");
        assert_eq!(videos[0].owner.id.as_deref(), Some("UCaaaaaaaaaaaaaaaaaaaaaa"));
        assert_eq!(videos[0].views.as_deref(), Some("12 rb x ditonton"));
        assert_eq!(videos[0].published.as_deref(), Some("@1795542598"));
        assert!(!videos[0].short);
        assert!(videos[1].short);
        assert_eq!(videos[1].published.as_deref(), Some("@86401"));
        assert_eq!(videos[1].views, None);
        assert!(parse_feed("bukan xml").is_empty());
    }
}
