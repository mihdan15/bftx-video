//! Daftar segmen untuk pemutar Windows.
//!
//! Windows mengambil daftar segmennya sendiri begitu sebuah video disiapkan,
//! dan kalau daftar suaranya ditolak, videonya diputar tanpa suara dan tanpa
//! galat. Untuk video yang baru diunggah, server YouTube bisa menolaknya
//! berkali-kali sebelum memberikannya. Jadi permintaan itu dicegat di sini,
//! lalu dijawab dengan daftar yang diambil lewat mesin.

use std::sync::Arc;

use bftx_video_core::hls;
use windows::Foundation::{IClosable, IClosable_Impl};
use windows::Security::Cryptography::CryptographicBuffer;
use windows::Web::Http::Filters::{
    HttpBaseProtocolFilter, HttpCacheReadBehavior, HttpCacheWriteBehavior, IHttpFilter, IHttpFilter_Impl,
};
use windows::Web::Http::Headers::HttpMediaTypeHeaderValue;
use windows::Web::Http::{
    HttpBufferContent, HttpClient, HttpProgress, HttpRequestMessage, HttpResponseMessage, HttpStatusCode,
};
use windows::core::{HSTRING, Ref, Result, implement};
use windows_future::IAsyncOperationWithProgress;

/// Isi daftar segmen di sebuah alamat, atau status galatnya.
pub(super) type Lists = dyn Fn(&str) -> std::result::Result<Arc<Vec<u8>>, u32> + Send + Sync;

/// Jenis isi daftar HLS.
pub(super) const LIST: &str = "application/vnd.apple.mpegurl";

#[implement(IHttpFilter, IClosable)]
struct Gate {
    network: HttpBaseProtocolFilter,
    lists: Arc<Lists>,
}

/// Pengunduh untuk pemutar Windows. Daftar segmennya diambil lewat `lists`,
/// kecuali untuk siaran langsung, yang daftarnya terus berganti.
pub(super) fn client(user_agent: &str, lists: Option<Arc<Lists>>) -> Result<HttpClient> {
    // Tanpa ini Windows menyimpan segmen video di tembolok peramban lama di
    // disk.
    let network = HttpBaseProtocolFilter::new()?;
    network.CacheControl()?.SetReadBehavior(HttpCacheReadBehavior::NoCache)?;
    network.CacheControl()?.SetWriteBehavior(HttpCacheWriteBehavior::NoCache)?;
    let client = match lists {
        Some(lists) => HttpClient::Create(&IHttpFilter::from(Gate { network, lists }))?,
        None => HttpClient::Create(&network)?,
    };
    client.DefaultRequestHeaders()?.UserAgent()?.TryParseAdd(&HSTRING::from(user_agent))?;
    Ok(client)
}

impl IHttpFilter_Impl for Gate_Impl {
    fn SendRequestAsync(
        &self,
        request: Ref<HttpRequestMessage>,
    ) -> Result<IAsyncOperationWithProgress<HttpResponseMessage, HttpProgress>> {
        let request = request.ok()?;
        let url = request.RequestUri()?.AbsoluteUri()?.to_string();
        if !hls::is_list(&url) {
            return self.network.SendRequestAsync(request);
        }
        let (lists, request) = (Arc::clone(&self.lists), request.clone());
        Ok(IAsyncOperationWithProgress::spawn(move || answer(&request, lists(&url))))
    }
}

impl IClosable_Impl for Gate_Impl {
    fn Close(&self) -> Result<()> {
        self.network.Close()
    }
}

fn answer(request: &HttpRequestMessage, loaded: std::result::Result<Arc<Vec<u8>>, u32>) -> Result<HttpResponseMessage> {
    let status = loaded.as_ref().map_or_else(|status| HttpStatusCode(*status as i32), |_| HttpStatusCode::Ok);
    let bytes = loaded.as_ref().map_or(&[][..], |bytes| bytes.as_slice());
    let content = HttpBufferContent::CreateFromBuffer(&CryptographicBuffer::CreateFromByteArray(bytes)?)?;
    content.Headers()?.SetContentType(&HttpMediaTypeHeaderValue::Create(&HSTRING::from(LIST))?)?;
    let response = HttpResponseMessage::Create(status)?;
    response.SetContent(&content)?;
    response.SetRequestMessage(request)?;
    Ok(response)
}

#[cfg(test)]
mod tests {
    use windows::Foundation::Uri;

    use super::*;

    #[test]
    fn lists_come_from_the_engine() {
        let lists: Arc<Lists> =
            Arc::new(|url: &str| if url.ends_with("/ada.m3u8") { Ok(Arc::new(b"#EXTM3U".to_vec())) } else { Err(404) });
        let client = client("Uji/1.0", Some(lists)).unwrap();
        let ask = |url: &str| client.GetAsync(&Uri::CreateUri(&HSTRING::from(url)).unwrap()).unwrap().join().unwrap();

        let found = ask("https://contoh.test/jalur/ada.m3u8");
        assert_eq!(found.StatusCode().unwrap(), HttpStatusCode::Ok);
        assert_eq!(found.Content().unwrap().ReadAsStringAsync().unwrap().join().unwrap().to_string(), "#EXTM3U");

        let missing = ask("https://contoh.test/jalur/hilang.m3u8");
        assert_eq!(missing.StatusCode().unwrap(), HttpStatusCode::NotFound);
    }
}
