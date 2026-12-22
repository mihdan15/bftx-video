//! Permintaan atas nama akun Google, diperiksa dengan server tiruan di
//! komputer ini. Akun dan kukinya rekaan.

mod server;

use bftx_video_core::account::Session;
use bftx_video_core::model::{Filter, Item, More, Topic};
use bftx_video_core::{Engine, Error};
use serde_json::{Value, json};
use server::{Asked, Reply, Server, account_menu, channel, continued, known, more, page, playlist, status, video};

fn session() -> Session {
    let cookies = [("SAPISID", "rekaan/kunci"), ("SID", "rekaan")];
    Session::new(cookies.map(|(name, value)| (name.to_owned(), value.to_owned())).to_vec()).unwrap()
}

fn signed_engine(server: &Server) -> Engine {
    let engine = Engine::for_server(server.address());
    engine.youtube.set_session(Some(session()));
    engine
}

/// Halaman tonton paling sederhana.
fn watch_page() -> Value {
    json!({ "contents": { "twoColumnWatchNextResults": { "results": { "results": { "contents": [
        { "videoPrimaryInfoRenderer": {
            "title": { "simpleText": "Judul" },
            "videoActions": { "likeButtonViewModel": { "likeStatusEntity": { "likeStatus": "LIKE" } } },
        } },
        { "videoSecondaryInfoRenderer": { "subscribeButton": { "subscribeButtonRenderer": { "subscribed": true } } } },
    ] } } } } })
}

/// Server yang mengenali akunnya.
fn friendly(asked: &Asked) -> Reply {
    let answer = match asked.path.as_str() {
        "next" => watch_page(),
        "account/account_menu" => account_menu(),
        _ => page(vec![video("aaaaaaaaaaa", "Satu")]),
    };
    known(answer, asked.signed()).into()
}

#[test]
fn only_what_needs_the_account_carries_it() {
    let server = Server::start(friendly);
    let engine = signed_engine(&server);
    let youtube = &engine.youtube;

    let _ = youtube.search("resep sop", Filter::All);
    let _ = youtube.topic(Topic::Music);
    let _ = youtube.channel("UCdapurpagi");
    let _ = youtube.channel_tab("UCdapurpagi", "VIDEO");
    let _ = youtube.resolve("@dapurpagi");
    let _ = youtube.latest("UCdapurpagi");
    let _ = youtube.more(More::Search, "LANJUT");
    let _ = youtube.more(More::Channel, "LANJUT");
    let _ = youtube.stream("aaaaaaaaaaa");
    let anonymous = server.take();
    assert_eq!(anonymous.len(), 9);
    for asked in &anonymous {
        assert!(!asked.signed(), "{} membawa akun", asked.path);
        assert!(!format!("{asked:?}").contains("rekaan"), "{} memuat isi kuki", asked.path);
    }

    let details = youtube.details("aaaaaaaaaaa").unwrap();
    assert_eq!((details.liked, details.subscribed), (Some(true), Some(true)));
    let _ = youtube.comments("KOMENTAR");
    let _ = youtube.playlist("PLx");
    let _ = youtube.more(More::Related, "LANJUT");
    let _ = youtube.more(More::Playlist, "LANJUT");
    let _ = youtube.more(More::Account, "LANJUT");
    let _ = youtube.recommendations();
    assert_eq!(youtube.account().unwrap().name, "Sari Contoh");
    let personal = server.take();
    assert_eq!(personal.len(), 8);
    for asked in &personal {
        assert_eq!(asked.header("Cookie"), Some("SAPISID=rekaan/kunci; SID=rekaan"), "{}", asked.path);
        assert!(asked.header("Authorization").unwrap().starts_with("SAPISIDHASH "));
        assert_eq!(
            (asked.header("X-Goog-AuthUser"), asked.header("X-Origin")),
            (Some("0"), Some("https://www.youtube.com"))
        );
    }
    // Pengenal pengunjung akun dan yang anonim tidak dicampur.
    assert_eq!(anonymous.last().unwrap().text("/context/client/clientName"), "VISIONOS");
    assert_eq!(anonymous[7].text("/context/client/visitorData"), "PENGUNJUNG-ANONIM");
    assert_eq!(personal[0].text("/context/client/visitorData"), "", "belum dikenal");
    assert_eq!(personal[7].text("/context/client/visitorData"), "PENGUNJUNG-AKUN");

    youtube.set_session(None);
    let details = youtube.details("aaaaaaaaaaa").unwrap();
    assert_eq!((details.liked, details.subscribed), (None, None));
    assert!(matches!(youtube.recommendations(), Err(Error::SignedOut)));
    assert!(matches!(youtube.set_liked("aaaaaaaaaaa", true), Err(Error::SignedOut)));
    let after = server.take();
    assert_eq!((after.len(), after[0].signed()), (1, false), "setelah keluar tidak ada yang membawa akun");
}

#[test]
fn an_expired_session_is_let_go() {
    // YouTube menjawab sesi yang habis dengan 200, seperti untuk orang yang
    // belum masuk.
    let server = Server::start(|asked| match asked.path.as_str() {
        "next" => known(watch_page(), false).into(),
        _ => known(json!({}), false).into(),
    });
    let engine = signed_engine(&server);
    assert!(matches!(engine.youtube.recommendations(), Err(Error::SignedOut)));
    assert!(!engine.youtube.signed_in());
    let paths: Vec<String> = server.take().into_iter().map(|asked| asked.path).collect();
    assert_eq!(paths, ["browse", "account/account_menu"], "ditanyakan sekali lagi sebelum dilepas");

    // Keterangan video tetap terbaca, tanpa akun.
    engine.youtube.set_session(Some(session()));
    assert_eq!(engine.youtube.details("aaaaaaaaaaa").unwrap().liked, None);
    assert!(!engine.youtube.signed_in());

    // Begitu juga kalau jawabannya 401.
    let strict = Server::start(|asked| if asked.signed() { status(401) } else { known(watch_page(), false).into() });
    let engine = signed_engine(&strict);
    assert!(engine.youtube.details("aaaaaaaaaaa").is_ok());
    assert!(!engine.youtube.signed_in());
    assert!(matches!(engine.youtube.set_later("aaaaaaaaaaa", true), Err(Error::SignedOut)));
}

#[test]
fn one_refusal_does_not_end_the_session() {
    let server = Server::start(|asked| match asked.path.as_str() {
        "account/account_menu" => known(account_menu(), true).into(),
        "next" => known(watch_page(), false).into(),
        _ => status(401),
    });
    let engine = signed_engine(&server);
    assert!(matches!(engine.youtube.set_liked("aaaaaaaaaaa", true), Err(Error::Status { code: 401, .. })));
    assert!(engine.youtube.details("aaaaaaaaaaa").is_ok(), "dibaca tanpa akun");
    assert!(engine.youtube.signed_in());

    // Server yang rusak atau internet yang putus juga tidak.
    let broken = Server::start(|asked| match asked.path.as_str() {
        "account/account_menu" => status(503),
        _ => status(401),
    });
    let engine = signed_engine(&broken);
    assert!(matches!(engine.youtube.recommendations(), Err(Error::Status { code: 503, .. })));
    assert!(engine.youtube.signed_in());
}

#[test]
fn a_redirect_is_not_followed() {
    let elsewhere = Server::start(friendly);
    let target = elsewhere.address().to_owned();
    let server = Server::start(move |_| Reply { location: Some(format!("{target}/lain")), ..status(302) });
    let engine = signed_engine(&server);
    assert!(matches!(engine.youtube.recommendations(), Err(Error::Status { code: 302, .. })));
    assert!(elsewhere.take().is_empty(), "kuki akun tidak ikut pengalihan");
}

#[test]
fn lists_are_read_to_the_end() {
    let server = Server::start(|asked| {
        let answer = match (asked.page(), asked.text("/continuation")) {
            ("FEchannels", _) => page(vec![channel("UCsatu", "Satu"), more("DUA")]),
            (_, "DUA") => continued(vec![channel("UCdua", "Dua"), more("TIGA")]),
            (_, "TIGA") => continued(vec![channel("UCtiga", "Tiga")]),
            ("FEplaylist_aggregation", _) => {
                page(vec![playlist("WL", "Tonton nanti"), playlist("PLx", "Resep"), playlist("LL", "Disukai")])
            }
            _ => page(vec![video("aaaaaaaaaaa", "Satu"), more("LANJUT")]),
        };
        known(answer, true).into()
    });
    let engine = signed_engine(&server);
    let names: Vec<String> =
        engine.youtube.subscribed_channels().unwrap().into_iter().map(|channel| channel.name).collect();
    assert_eq!(names, ["Satu", "Dua", "Tiga"]);
    let playlists = engine.youtube.playlists().unwrap();
    assert_eq!(playlists.iter().map(|playlist| playlist.id.as_str()).collect::<Vec<_>>(), ["PLx"]);
    let feed = engine.youtube.subscriptions().unwrap();
    assert!(matches!(&feed.items[..], [Item::Video(video)] if video.owner.id.as_deref() == Some("UCdapurpagi")));
    assert_eq!(feed.more.as_deref(), Some("LANJUT"));

    // Daftar yang terputus di tengah tidak dikira utuh.
    let cut = Server::start(|asked| match asked.page() {
        "FEchannels" => known(page(vec![channel("UCsatu", "Satu"), more("DUA")]), true).into(),
        _ => status(500),
    });
    assert!(signed_engine(&cut).youtube.subscribed_channels().is_err());
}

#[test]
fn buttons_say_what_changes() {
    let server = Server::start(|asked| match asked.text("/actions/0/removedVideoId") {
        "ditolak----" => known(json!({ "status": "STATUS_FAILED" }), true).into(),
        _ => known(json!({ "status": "STATUS_SUCCEEDED" }), true).into(),
    });
    let engine = signed_engine(&server);
    let youtube = &engine.youtube;
    youtube.set_liked("aaaaaaaaaaa", true).unwrap();
    youtube.set_liked("aaaaaaaaaaa", false).unwrap();
    youtube.set_subscribed("UCdapurpagi", true).unwrap();
    youtube.set_subscribed("UCdapurpagi", false).unwrap();
    youtube.set_later("aaaaaaaaaaa", true).unwrap();
    youtube.set_later("aaaaaaaaaaa", false).unwrap();
    youtube.set_saved("PLx", true).unwrap();
    youtube.set_saved("PLx", false).unwrap();
    assert!(youtube.set_later("ditolak----", false).is_err());

    let asked = server.take();
    let paths: Vec<&str> = asked.iter().map(|asked| asked.path.as_str()).collect();
    assert_eq!(paths[..4], ["like/like", "like/removelike", "subscription/subscribe", "subscription/unsubscribe"]);
    assert_eq!(paths[4..8], ["browse/edit_playlist", "browse/edit_playlist", "like/like", "like/removelike"]);
    assert_eq!((asked[0].text("/target/videoId"), asked[2].text("/channelIds/0")), ("aaaaaaaaaaa", "UCdapurpagi"));
    assert_eq!((asked[4].text("/playlistId"), asked[4].text("/actions/0/addedVideoId")), ("WL", "aaaaaaaaaaa"));
    assert_eq!(asked[5].text("/actions/0/action"), "ACTION_REMOVE_VIDEO_BY_VIDEO_ID");
    assert_eq!(asked[6].text("/target/playlistId"), "PLx");
}
