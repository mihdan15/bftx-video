//! Permintaan atas nama akun Google: halaman pribadinya, dan tombol suka,
//! langganan, serta simpan.
//!
//! Sesinya hanya dibawa oleh permintaan di berkas ini dan oleh yang memakai
//! [`Client::best`], yaitu keterangan video dengan komentarnya, dan playlist.
//! Pencarian, topik, halaman kanal, dan alamat video selalu tanpa akun.

use std::sync::{Arc, Mutex, PoisonError};

use serde_json::{Value, json};

use super::items::{find, image, text_at};
use super::{Client, pages};
use crate::account::Session;
use crate::error::{Error, Result};
use crate::model::{Account, Channel, Feed, Item, LATER, LIKED, Playlist};

/// Paling banyak potongan yang diminta untuk daftar yang dibaca sampai habis.
const MAX_PAGES: usize = 40;

/// Sesi yang sedang dipakai, dengan pengenal pengunjungnya sendiri. Pengenal
/// itu tidak dicampur dengan yang dipakai tanpa akun.
pub(super) struct Login {
    pub session: Session,
    pub visitor: Mutex<Option<String>>,
}

impl Client {
    /// Memakai `session` untuk permintaan atas nama akun, atau berhenti
    /// memakai akun kalau kosong.
    pub fn set_session(&self, session: Option<Session>) {
        let login = session.map(|session| Arc::new(Login { session, visitor: Mutex::new(None) }));
        *self.login.write().unwrap_or_else(PoisonError::into_inner) = login;
    }

    /// Benar selama ada sesi yang belum ditolak YouTube.
    pub fn signed_in(&self) -> bool {
        self.login().is_some()
    }

    fn login(&self) -> Option<Arc<Login>> {
        self.login.read().unwrap_or_else(PoisonError::into_inner).clone()
    }

    /// Melepas `login` yang ditolak YouTube, kalau belum diganti sesi lain.
    fn release(&self, login: &Arc<Login>) {
        let mut current = self.login.write().unwrap_or_else(PoisonError::into_inner);
        if current.as_ref().is_some_and(|current| Arc::ptr_eq(current, login)) {
            *current = None;
        }
    }

    /// Mengirim permintaan atas nama akun.
    ///
    /// Sesi yang sudah tidak berlaku dijawab YouTube dengan 401, atau dengan
    /// 200 seperti untuk orang yang belum masuk. Satu penolakan belum tentu
    /// berarti sesinya habis, jadi menu akunnya ditanyakan dulu. Kalau di sana
    /// pun tidak dikenal, sesinya dilepas dan jawabannya [`Error::SignedOut`].
    fn signed(&self, endpoint: &str, fields: Value, what: &'static str) -> Result<Value> {
        let login = self.login().ok_or(Error::SignedOut)?;
        let outcome = self.site(endpoint, fields, what, Some(&login));
        if !is_refused(&outcome) {
            return outcome;
        }
        let menu = self.site(ACCOUNT_MENU, json!({}), "akun", Some(&login));
        if is_refused(&menu) {
            self.release(&login);
            return Err(Error::SignedOut);
        }
        menu.and(Err(Error::Status { code: 401, what }))
    }

    /// Mengirim permintaan atas nama akun kalau ada, dan tanpa akun kalau
    /// tidak ada atau permintaannya ditolak.
    pub(super) fn best(&self, endpoint: &str, fields: Value, what: &'static str) -> Result<Value> {
        if self.signed_in() {
            match self.signed(endpoint, fields.clone(), what) {
                Err(Error::SignedOut | Error::Status { code: 401, .. }) => {}
                outcome => return outcome,
            }
        }
        self.web(endpoint, fields, what)
    }

    /// Akun yang sedang dipakai.
    pub fn account(&self) -> Result<Account> {
        let menu = self.signed(ACCOUNT_MENU, json!({}), "akun")?;
        Ok(parse_account(&menu).unwrap_or_else(|| Account { name: "Akun Google".to_owned(), ..Account::default() }))
    }

    /// Rekomendasi di beranda akun.
    pub fn recommendations(&self) -> Result<Feed> {
        self.page("FEwhat_to_watch", "rekomendasi")
    }

    /// Unggahan terbaru dari kanal yang dilanggani akun.
    pub fn subscriptions(&self) -> Result<Feed> {
        self.page("FEsubscriptions", "video langganan")
    }

    /// Video yang pernah ditonton akun ini, dari yang terakhir.
    pub fn history(&self) -> Result<Feed> {
        self.page("FEhistory", "riwayat YouTube")
    }

    /// Semua kanal yang dilanggani akun.
    pub fn subscribed_channels(&self) -> Result<Vec<Channel>> {
        let items = self.whole("FEchannels", "daftar langganan")?;
        let channels = items.into_iter().filter_map(|item| match item {
            Item::Channel(channel) => Some(channel),
            _ => None,
        });
        Ok(channels.collect())
    }

    /// Playlist buatan akun dan yang disimpannya, tanpa Tonton nanti dan video
    /// yang disukai.
    pub fn playlists(&self) -> Result<Vec<Playlist>> {
        let items = self.whole("FEplaylist_aggregation", "daftar playlist")?;
        let playlists = items.into_iter().filter_map(|item| match item {
            Item::Playlist(playlist) if playlist.id != LATER && playlist.id != LIKED => Some(playlist),
            _ => None,
        });
        Ok(playlists.collect())
    }

    fn page(&self, id: &str, what: &'static str) -> Result<Feed> {
        Ok(pages::feed(&self.signed("browse", json!({ "browseId": id }), what)?))
    }

    /// Sebuah daftar yang dibaca sampai habis. Lanjutan yang gagal
    /// membatalkan semuanya, supaya daftar yang terpotong tidak dikira utuh.
    fn whole(&self, id: &str, what: &'static str) -> Result<Vec<Item>> {
        let mut feed = self.page(id, what)?;
        let mut items = Vec::new();
        for _ in 0..MAX_PAGES {
            items.append(&mut feed.items);
            let Some(token) = feed.more.take() else { break };
            feed = self.more_of_account(&token)?;
        }
        Ok(items)
    }

    /// Lanjutan sebuah halaman akun.
    pub(super) fn more_of_account(&self, token: &str) -> Result<Feed> {
        Ok(pages::continued(&self.signed("browse", json!({ "continuation": token }), "lanjutan daftar")?))
    }

    /// Isi playlist yang hanya ada untuk pemiliknya, yaitu [`LATER`] dan
    /// [`LIKED`].
    pub(super) fn own_playlist(&self, id: &str) -> Result<Value> {
        self.signed("browse", json!({ "browseId": format!("VL{id}") }), "playlist")
    }

    /// Menyukai sebuah video, atau membatalkannya.
    pub fn set_liked(&self, video: &str, on: bool) -> Result<()> {
        let endpoint = if on { "like/like" } else { "like/removelike" };
        self.signed(endpoint, json!({ "target": { "videoId": video } }), "tombol suka").map(drop)
    }

    /// Berlangganan sebuah kanal, atau berhenti.
    pub fn set_subscribed(&self, channel: &str, on: bool) -> Result<()> {
        let (endpoint, params) = match on {
            true => ("subscription/subscribe", "EgIIAhgA"),
            false => ("subscription/unsubscribe", "CgIIAhgA"),
        };
        self.signed(endpoint, json!({ "channelIds": [channel], "params": params }), "tombol langganan").map(drop)
    }

    /// Menyimpan sebuah video ke Tonton nanti, atau mengeluarkannya.
    pub fn set_later(&self, video: &str, on: bool) -> Result<()> {
        let action = match on {
            true => json!({ "action": "ACTION_ADD_VIDEO", "addedVideoId": video }),
            false => json!({ "action": "ACTION_REMOVE_VIDEO_BY_VIDEO_ID", "removedVideoId": video }),
        };
        let fields = json!({ "playlistId": LATER, "actions": [action] });
        let answer = self.signed("browse/edit_playlist", fields, "Tonton nanti")?;
        match answer.get("status").and_then(Value::as_str) {
            Some(status) if status != "STATUS_SUCCEEDED" => Err(Error::Parse(format!("Tonton nanti: {status}"))),
            _ => Ok(()),
        }
    }

    /// Menyimpan playlist orang lain ke koleksi akun, atau mengeluarkannya.
    pub fn set_saved(&self, playlist: &str, on: bool) -> Result<()> {
        let endpoint = if on { "like/like" } else { "like/removelike" };
        self.signed(endpoint, json!({ "target": { "playlistId": playlist } }), "simpan playlist").map(drop)
    }
}

const ACCOUNT_MENU: &str = "account/account_menu";

/// Benar kalau YouTube tidak mengenali akunnya.
fn is_refused(outcome: &Result<Value>) -> bool {
    match outcome {
        Ok(answer) => is_signed_out(answer),
        Err(Error::Status { code, .. }) => *code == 401,
        Err(_) => false,
    }
}

/// Benar kalau `answer` ditujukan untuk orang yang belum masuk.
pub(super) fn is_signed_out(answer: &Value) -> bool {
    answer.pointer("/responseContext/mainAppWebResponseContext/loggedOut").and_then(Value::as_bool) == Some(true)
}

/// Nama dan foto akun dari menu di pojok situs YouTube.
fn parse_account(menu: &Value) -> Option<Account> {
    let header = find(menu, "activeAccountHeaderRenderer")?;
    Some(Account {
        name: text_at(header, "/accountName")?,
        handle: text_at(header, "/channelHandle"),
        photo: header.get("accountPhoto").and_then(image),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn account_menu() {
        let menu = |header: Value| json!({ "actions": [{ "openPopupAction": { "popup": { "multiPageMenuRenderer": { "header": { "activeAccountHeaderRenderer": header } } } } }] });
        let full = menu(json!({
            "accountName": { "simpleText": "Sari Contoh" },
            "accountPhoto": { "thumbnails": [{ "url": "https://yt3.ggpht.com/kecil", "width": 48 }, { "url": "https://yt3.ggpht.com/besar", "width": 108 }] },
            "channelHandle": { "simpleText": "@saricontoh" },
        }));
        let account = parse_account(&full).unwrap();
        assert_eq!((account.name.as_str(), account.handle.as_deref()), ("Sari Contoh", Some("@saricontoh")));
        assert_eq!(account.photo.as_deref(), Some("https://yt3.ggpht.com/besar"));
        // Akun tanpa kanal YouTube tidak punya nama pengenal.
        let plain = parse_account(&menu(json!({ "accountName": { "simpleText": "Sari Contoh" } }))).unwrap();
        assert_eq!((plain.handle, plain.photo), (None, None));
        assert_eq!(parse_account(&json!({ "actions": [] })), None);
    }

    #[test]
    fn a_refused_session_is_recognised() {
        let marked =
            |value: bool| json!({ "responseContext": { "mainAppWebResponseContext": { "loggedOut": value } } });
        assert!(is_refused(&Ok(marked(true))) && !is_refused(&Ok(marked(false))));
        assert!(!is_refused(&Ok(json!({}))), "tanpa penanda berarti diterima");
        assert!(is_refused(&Err(Error::Status { code: 401, what: "" })));
        assert!(!is_refused(&Err(Error::Status { code: 500, what: "" })), "server yang rusak tidak membatalkan sesi");
        assert!(!is_refused(&Err(Error::Network(String::new()))));
    }
}
