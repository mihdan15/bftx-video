//! Mengintip apa yang dibaca mesin dari tiap halaman YouTube. Berguna untuk
//! memeriksa apakah YouTube mengubah bentuk jawabannya.
//!
//! ```text
//! intip topik
//! intip cari <kata>
//! intip saran <kata>
//! intip kanal <ID kanal atau @nama>
//! intip playlist <ID playlist>
//! intip tonton <ID video>
//! intip shorts [ID video]
//! ```

use std::time::Instant;

use bftx_video_core::model::{Broadcast, Feed, Filter, Item, More, Topic, Video};
use bftx_video_core::youtube::showing;
use bftx_video_core::{Engine, Result};

fn main() {
    let words: Vec<String> = std::env::args().skip(1).collect();
    let engine = Engine::new();
    let rest = words.get(1..).unwrap_or_default().join(" ");
    let outcome = match words.first().map(String::as_str) {
        Some("topik") => topics(&engine),
        Some("cari") => search(&engine, &rest),
        Some("saran") => engine.youtube.suggest(&rest).map(|list| println!("{list:?}")),
        Some("kanal") => channel(&engine, &rest),
        Some("playlist") => playlist(&engine, &rest),
        Some("tonton") => watch(&engine, &rest),
        Some("shorts") => shorts(&engine, &rest),
        _ => {
            eprintln!("Pilih salah satu: topik, cari, saran, kanal, playlist, tonton, shorts");
            return;
        }
    };
    if let Err(err) = outcome {
        eprintln!("GAGAL: {err}");
        std::process::exit(1);
    }
}

fn topics(engine: &Engine) -> Result<()> {
    for topic in Topic::ALL {
        let start = Instant::now();
        let shelves = engine.youtube.topic(topic)?;
        println!("\n== {} ({} rak, {:.2} detik)", topic.name(), shelves.len(), start.elapsed().as_secs_f32());
        for shelf in &shelves {
            println!("  {} ({})", shelf.title, count(&shelf.items));
            shelf.items.iter().take(2).for_each(|item| println!("    {}", line(item)));
        }
    }
    Ok(())
}

fn search(engine: &Engine, query: &str) -> Result<()> {
    for filter in Filter::ALL {
        let start = Instant::now();
        let page = engine.youtube.search(query, filter)?;
        println!(
            "\n== {} ({}, Shorts {}, lanjutan {}, {:.2} detik) {}",
            filter.name(),
            count(&page.feed.items),
            page.shorts.len(),
            page.feed.more.is_some(),
            start.elapsed().as_secs_f32(),
            page.corrected.map(|words| format!("dibetulkan menjadi {words}")).unwrap_or_default(),
        );
        page.feed.items.iter().take(4).for_each(|item| println!("    {}", line(item)));
        page.shorts.iter().take(1).for_each(|video| println!("    Shorts: {}", video_line(video)));
        if filter == Filter::All
            && let Some(token) = &page.feed.more
        {
            show_more(engine, More::Search, token)?;
        }
    }
    Ok(())
}

fn channel(engine: &Engine, id: &str) -> Result<()> {
    let id = if id.starts_with("UC") { id.to_owned() } else { engine.youtube.resolve(id)? };
    let page = engine.youtube.channel(&id)?;
    let known = &page.channel;
    println!("{} | {:?} | {:?} | {:?}", known.name, known.handle, known.subscribers, page.videos);
    println!("foto {}, spanduk {}", known.avatar.is_some(), page.banner.is_some());
    println!("tab: {:?}", page.tabs.iter().map(|(tab, _)| tab.name()).collect::<Vec<_>>());
    for shelf in &page.shelves {
        println!("  rak {} ({})", shelf.title, count(&shelf.items));
        shelf.items.iter().take(1).for_each(|item| println!("    {}", line(item)));
    }
    for (tab, params) in &page.tabs {
        let start = Instant::now();
        let opened = engine.youtube.channel_tab(&id, params)?;
        println!(
            "== {} ({}, lanjutan {}, urutan {:?}, {:.2} detik)",
            tab.name(),
            count(&opened.feed.items),
            opened.feed.more.is_some(),
            opened.sorts.iter().map(|(name, _)| name.as_str()).collect::<Vec<_>>(),
            start.elapsed().as_secs_f32(),
        );
        opened.feed.items.iter().take(2).for_each(|item| println!("    {}", line(item)));
        if let Some(token) = &opened.feed.more {
            show_more(engine, More::Channel, token)?;
        }
        if let Some((name, token)) = opened.sorts.get(1) {
            println!("    urutan {name}:");
            show_more(engine, More::Channel, token)?;
        }
    }
    let latest = engine.youtube.latest(&id)?;
    println!("== Umpan kanal ({} video)", latest.len());
    latest.iter().take(3).for_each(|video| println!("    {}", video_line(video)));
    Ok(())
}

fn playlist(engine: &Engine, id: &str) -> Result<()> {
    let page = engine.youtube.playlist(id)?;
    println!("{:?}", page.playlist);
    println!("keterangan: {:?}", page.description.map(|text| text.chars().take(80).collect::<String>()));
    println!("{}, lanjutan {}", count(&page.feed.items), page.feed.more.is_some());
    page.feed.items.iter().take(3).for_each(|item| println!("    {}", line(item)));
    page.feed.more.map_or(Ok(()), |token| show_more(engine, More::Playlist, &token))
}

fn watch(engine: &Engine, id: &str) -> Result<()> {
    let start = Instant::now();
    let details = engine.youtube.details(id)?;
    println!("== Keterangan ({:.2} detik)", start.elapsed().as_secs_f32());
    println!(
        "{} | {:?} | {:?} | {:?} | suka {:?} | komentar {:?}",
        details.title, details.views, details.date, details.age, details.likes, details.comment_count
    );
    println!("{:?}", details.channel);
    println!(
        "keterangan {} huruf, {} bab: {:?}",
        details.description.len(),
        details.chapters.len(),
        details.chapters.first()
    );
    println!("{} terkait, lanjutan {}", details.related.len(), details.more_related.is_some());
    details.related.iter().take(3).for_each(|video| println!("    {}", video_line(video)));
    if let Some(token) = &details.more_related {
        show_more(engine, More::Related, token)?;
    }

    if let Some(token) = &details.comments {
        let page = engine.youtube.comments(token)?;
        let sorts: Vec<&str> = page.sorts.iter().map(|(name, _)| name.as_str()).collect();
        println!(
            "== Komentar {:?} ({} dimuat, lanjutan {}, urutan {sorts:?})",
            page.total,
            page.list.len(),
            page.more.is_some()
        );
        for comment in page.list.iter().take(3) {
            let text: String = comment.text.chars().take(60).collect();
            println!(
                "    {} · {} · suka {:?} · balasan {:?} · {text:?}",
                comment.author, comment.published, comment.likes, comment.reply_count
            );
        }
        if let Some(token) = page.list.iter().find_map(|comment| comment.replies.as_ref()) {
            let replies = engine.youtube.comments(token)?;
            println!("    balasan dimuat: {}", replies.list.len());
        }
        if let Some(token) = &page.more {
            println!("    lanjutan: {} komentar", engine.youtube.comments(token)?.list.len());
        }
    } else {
        println!("== Komentar dimatikan");
    }

    let stream = engine.youtube.stream(id)?;
    let names: Vec<&str> = stream.captions.iter().map(|track| track.name.as_str()).collect();
    println!("== Subtitle {names:?}");
    if let Some(track) = stream.captions.first() {
        let cues = engine.youtube.captions(track, None)?;
        println!(
            "    {} baris; detik 60: {:?}",
            cues.len(),
            showing(&cues, 60.0).iter().map(|cue| &cue.text).collect::<Vec<_>>()
        );
    }
    Ok(())
}

fn shorts(engine: &Engine, id: &str) -> Result<()> {
    let start = Instant::now();
    let mut feed = if id.is_empty() { engine.youtube.shorts()? } else { engine.youtube.shorts_after(id)? };
    println!("== Shorts ({}, {:.2} detik)", count(&feed.items), start.elapsed().as_secs_f32());
    feed.items.iter().for_each(|item| println!("    {}", line(item)));
    let mut seen: Vec<String> = feed.videos().map(|video| video.id.clone()).collect();
    for _ in 0..3 {
        let Some(token) = feed.more.take() else { break };
        feed = engine.youtube.more(More::Shorts, &token)?;
        let fresh = feed.videos().filter(|video| !seen.contains(&video.id)).count();
        println!("    lanjutan: {}, {fresh} baru, masih ada {}", count(&feed.items), feed.more.is_some());
        seen.extend(feed.videos().map(|video| video.id.clone()));
    }
    Ok(())
}

fn show_more(engine: &Engine, from: More, token: &str) -> Result<()> {
    let Feed { items, more } = engine.youtube.more(from, token)?;
    println!("    lanjutan: {}, masih ada {}", count(&items), more.is_some());
    items.iter().take(1).for_each(|item| println!("      {}", line(item)));
    Ok(())
}

fn count(items: &[Item]) -> String {
    let (mut videos, mut playlists, mut channels) = (0, 0, 0);
    for item in items {
        match item {
            Item::Video(_) => videos += 1,
            Item::Playlist(_) => playlists += 1,
            Item::Channel(_) => channels += 1,
        }
    }
    format!("{videos} video, {playlists} playlist, {channels} kanal")
}

fn line(item: &Item) -> String {
    match item {
        Item::Video(video) => video_line(video),
        Item::Playlist(list) => format!(
            "[playlist] {} | {} | {:?} | gambar {}",
            list.title,
            list.owner.name,
            list.size,
            list.thumbnail.is_some()
        ),
        Item::Channel(channel) => format!(
            "[kanal] {} | {:?} | {:?} | foto {}",
            channel.name,
            channel.handle,
            channel.subscribers,
            channel.avatar.is_some()
        ),
    }
}

fn video_line(video: &Video) -> String {
    let state = match video.broadcast {
        Broadcast::No => "",
        Broadcast::Live => " [live]",
        Broadcast::Upcoming => " [mendatang]",
    };
    let title: String = video.title.chars().take(48).collect();
    format!(
        "{} {title} | {} {} foto {} | {:?} | {}{state}{}",
        video.id,
        video.owner.name,
        if video.owner.id.is_some() { "(ID ada)" } else { "(tanpa ID)" },
        video.owner.avatar.is_some(),
        video.seconds,
        video.facts(),
        if video.short { " [short]" } else { "" },
    )
}
