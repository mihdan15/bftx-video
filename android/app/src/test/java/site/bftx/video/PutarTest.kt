package site.bftx.video

import androidx.media3.common.PlaybackException
import java.io.IOException
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertThrows
import org.junit.Assert.assertTrue
import org.junit.Test
import org.json.JSONObject
import site.bftx.video.data.Cue
import site.bftx.video.data.Feed
import site.bftx.video.data.From
import site.bftx.video.data.Item
import site.bftx.video.data.Json
import site.bftx.video.data.Onward
import site.bftx.video.data.Sound
import site.bftx.video.data.SoundKind
import site.bftx.video.data.Track
import site.bftx.video.data.Video
import site.bftx.video.play.Antrean
import site.bftx.video.play.Daftar
import site.bftx.video.play.Deretan
import site.bftx.video.play.OFFLINE
import site.bftx.video.play.OpenException
import site.bftx.video.play.PlaybackService
import site.bftx.video.play.Quality
import site.bftx.video.play.ShortsApi
import site.bftx.video.play.Simpanan
import site.bftx.video.play.Sleep
import site.bftx.video.play.Suara
import site.bftx.video.play.UnreadyException
import site.bftx.video.play.failure
import site.bftx.video.play.refusal
import site.bftx.video.ui.Subtitel
import site.bftx.video.ui.minutesName

/** Aturan antrean, kualitas, subtitle, dan keterangan video yang gagal. */
class PutarTest {
    /** Huruf besar untuk saran aplikasi. */
    private val auto: (Char) -> Boolean = { it.isUpperCase() }

    private fun opened(items: String, current: Int, item: Char, playlist: Boolean = false): String {
        val placed = Antrean.opened(items.toList(), current, item, playlist, auto)
        return placed.items.joinToString("") + " " + placed.index
    }

    @Test
    fun `video yang dibuka masuk sesudah yang sedang ditonton`() {
        assertEquals("x 0", opened("", 0, 'x'))
        assertEquals("saran aplikasi mengalah, pilihan pengguna tetap menunggu", "abxcd 2", opened("abcdE", 1, 'x'))
        assertEquals("ax 1", opened("aBC", 0, 'x'))
        assertEquals("playlist ditinggalkan", "x 0", opened("abc", 1, 'x', playlist = true))
        val long = (1..60).toList()
        val placed = Antrean.opened(long, 49, 0, false) { false }
        assertEquals("yang lama sekali tidak ikut disimpan", Antrean.PAST, placed.index)
        assertEquals(listOf(50, 0, 51), placed.items.subList(Antrean.PAST - 1, Antrean.PAST + 2))
    }

    @Test
    fun `video yang diantrekan mendahului saran aplikasi`() {
        fun end(items: String, current: Int) = Antrean.end(items.toList(), current, auto)
        assertEquals(3, end("abcDE", 0))
        assertEquals(1, end("aB", 0))
        assertEquals("yang sedang ditonton tidak digeser", 1, end("A", 0))
        assertEquals(2, end("AB", 1))
        assertEquals(3, end("abc", 0))
    }

    /** Mesin tiruan yang mencatat permintaannya. Tiap permintaan mendapat jawaban berikutnya. */
    private class Tiruan(private vararg val answers: Any) : ShortsApi {
        val asked = ArrayList<String>()

        private fun answer(question: String): Feed {
            asked += question
            return when (val next = answers[asked.size - 1]) {
                is Throwable -> throw next
                else -> next as Feed
            }
        }

        override suspend fun more(from: From, token: String): Feed = answer("${from.key} $token")

        override suspend fun shortsAfter(id: String): Feed = answer("sesudah $id")
    }

    private fun shorts(ids: String, more: String?) = Feed(ids.split(" ").filter(String::isNotEmpty).map { Item.OfVideo(Video(it, short = true)) }, more)

    private suspend fun Deretan.after(last: String, listed: String, watched: String = "") =
        next(last, listed.split(" ").toSet(), watched.split(" ").toSet()).joinToString(" ") { it.id }

    @Test
    fun `deretan Shorts menghabiskan daftarnya dulu`() = runBlocking {
        val api = Tiruan(shorts("b c", "k2"), shorts("d", null), shorts("x y", "s1"), shorts("z", "s2"))
        val deck = Deretan(api, Onward(From.CHANNEL, "k1"))
        assertEquals("b c", deck.after("a", "a", watched = "b"))
        assertEquals("d", deck.after("c", "a b c"))
        assertEquals("x y", deck.after("d", "a b c d"))
        assertEquals("z", deck.after("y", "a b c d x y"))
        assertEquals(listOf("channel k1", "channel k2", "sesudah d", "shorts s1"), api.asked)
    }

    @Test
    fun `pilihan YouTube yang sudah ditonton dilewati`() = runBlocking {
        val api = Tiruan(shorts("a w", "s1"), shorts("v", "s2"), shorts("w n", "s3"), shorts("w", "s4"), shorts("", "s5"), shorts("v", "s6"))
        val deck = Deretan(api, null)
        assertEquals("n", deck.after("a", "a", watched = "w v"))
        assertEquals("kalau tidak ada lagi, yang sudah ditonton tetap diputar", "w", deck.after("n", "a n", watched = "w v"))
        assertEquals(listOf("sesudah a", "shorts s1", "shorts s2", "shorts s3", "shorts s4", "shorts s5"), api.asked)
    }

    @Test
    fun `kunci Shorts yang ditolak dibuang`() = runBlocking {
        val api = Tiruan(error("network"), error("other"), shorts("b", null))
        val deck = Deretan(api, Onward(From.CHANNEL, "k1"))
        repeat(2) { assertTrue(runCatching { deck.after("a", "a") }.exceptionOrNull() is EngineError) }
        assertEquals("b", deck.after("a", "a"))
        assertEquals("yang gagal karena jaringan dipakai lagi", listOf("channel k1", "channel k1", "sesudah a"), api.asked)
    }

    @Test
    fun `alamat Shorts tidak tertulis di berkas sementaranya`() {
        val key = Simpanan.key("https://rahasia.contoh/ip/203.0.113.7/potongan")
        assertTrue(key, key.length == 64 && key.all { it in "0123456789abcdef" })
        assertFalse(key == Simpanan.key("https://rahasia.contoh/ip/203.0.113.7/potongan-lain"))
    }

    @Test
    fun `saran berikutnya melewati yang baru ditonton dan siaran langsung`() {
        val related = Contoh.live.take(1) + Contoh.videos.take(3)
        assertEquals("video-aaa02", PlaybackService.next(related, setOf("video-aaa01"))?.id)
        assertEquals("semuanya sudah ditonton", "video-aaa01", PlaybackService.next(related, related.map { it.id }.toSet())?.id)
        assertNull(PlaybackService.next(Contoh.live, emptySet()))
    }

    @Test
    fun `kualitas dibaca dari ukuran gambar`() {
        assertEquals(1080, Quality.of(1920, 1080))
        assertEquals("film lebar tetap 1080p", 1080, Quality.of(1920, 800))
        assertEquals("video tegak", 1080, Quality.of(1080, 1920))
        assertEquals("video 4:3", 480, Quality.of(640, 480))
        assertEquals(360, Quality.of(640, 360))
        assertEquals(144, Quality.of(256, 144))
        assertEquals(0, Quality.of(0, 720))
    }

    @Test
    fun `kualitas yang dikunci memakai yang ada`() {
        val tracks = mapOf(0 to 144, 1 to 360, 2 to 720, 3 to 720, 4 to 1080)
        assertEquals(listOf(2, 3), Quality.locked(tracks, 720))
        assertEquals("yang terdekat di bawahnya", listOf(1), Quality.locked(tracks, 480))
        assertEquals("yang paling rendah kalau semuanya lebih tinggi", listOf(4), Quality.locked(mapOf(4 to 1080), 360))
        assertEquals(emptyList<Int>(), Quality.locked(emptyMap(), 360))
        assertEquals(listOf(0, 1), Quality.capped(tracks, 480))
        assertEquals(listOf(0, 1, 2, 3, 4), Quality.capped(tracks, 1080))
        assertEquals(listOf(4), Quality.capped(mapOf(4 to 1080), 360))
    }

    @Test
    fun `batas ukuran memuat kualitasnya dan bukan yang di bawahnya`() {
        val sizes = mapOf(144 to 256, 240 to 426, 360 to 640, 480 to 854, 720 to 1280, 1080 to 1920)
        for ((quality, side) in sizes) {
            assertTrue("$quality", side <= Quality.side(quality))
            assertTrue("$quality", quality >= Quality.floor(quality))
        }
        assertTrue("720p tidak lolos batas bawah 1080p", 720 < Quality.floor(1080))
    }

    /** Sama dengan uji `a_dub_plays_only_when_asked_for` di mesinnya. */
    @Test
    fun `dub hanya diputar kalau dipilih`() {
        val sounds = listOf("en-US.4", "id.10", "es-US.10", "es.3").map { Sound(it, it, it.substringBefore('.'), SoundKind.OTHER) }
        fun pick(wanted: String?) = sounds[Suara.choose(sounds, wanted)].id
        assertEquals("en-US.4", pick(null))
        assertEquals("id.10", pick("id.10"))
        assertEquals("bahasanya sama, jenis dubnya lain", "id.10", pick("id.3"))
        assertEquals("kode bahasa saja, dari Pengaturan", "id.10", pick("id"))
        assertEquals("kode lama untuk bahasa Indonesia", "id.10", pick("in"))
        assertEquals("es.3", pick("es"))
        assertEquals("wilayah yang tidak ada diganti yang mana saja", "es-US.10", pick("es-MX.3"))
        assertEquals("tanpa dub bahasa itu dipakai yang asli", "en-US.4", pick("ja.3"))
        assertEquals("yang asli sudah berbahasa itu", "en-US.4", pick("en-GB.3"))
        assertEquals(0, Suara.choose(emptyList(), "id"))
    }

    @Test
    fun `suara dari mesin terbaca`() {
        val answer = """{"id": "a", "userAgent": "uji", "master": "#EXTM3U", "loudness": -12.5, "sounds": [
            {"id": "en.4", "name": "Inggris", "language": "en", "kind": "original", "loudness": -12.5},
            {"id": "id.10", "name": "Indonesia", "language": "id", "kind": "auto", "loudness": null},
            {"id": "xx.99", "name": "xx", "language": "xx", "kind": "baru"}]}"""
        val opened = Json.opened(JSONObject(answer))
        val auto = Sound("id.10", "Indonesia", "id", SoundKind.AUTO)
        assertEquals(listOf(Sound("en.4", "Inggris", "en", SoundKind.ORIGINAL, -12.5), auto, Sound("xx.99", "xx", "xx", SoundKind.OTHER)), opened.sounds)
        assertTrue("siaran langsung", Json.opened(JSONObject("""{"id": "a", "userAgent": "uji", "master": ""}""")).sounds.isEmpty())
    }

    @Test
    fun `subtitle dipilih menurut bahasanya`() {
        val tracks = listOf(Track("Inggris", "en-GB", true), Track("Jepang", "ja", false), Track("Inggris", "en", false), Track("Indonesia", "id", true))
        assertEquals("bahasa Indonesia didahulukan", 3, Subtitel.choose(tracks, null))
        assertEquals(1, Subtitel.choose(tracks, "ja"))
        assertEquals("buatan pengunggahnya didahulukan", 2, Subtitel.choose(tracks, "en"))
        assertEquals("bahasa yang tidak ada diganti Indonesia", 3, Subtitel.choose(tracks, "fr"))
        assertEquals("tanpa Indonesia dan Inggris dipakai yang pertama", 0, Subtitel.choose(listOf(Track("Jepang", "ja", false)), null))
        assertNull(Subtitel.choose(emptyList(), "id"))
    }

    @Test
    fun `baris subtitle tampil menurut waktunya`() {
        val cues = listOf(Cue(1.0, 3.0, "satu"), Cue(2.0, 4.0, "dua"), Cue(3.5, 5.0, "tiga"), Cue(9.0, 10.0, "empat"))
        fun at(seconds: Double) = Subtitel.active(cues, seconds).joinToString(" ") { it.text }
        assertEquals(listOf("", "satu", "satu dua", "dua", "dua tiga", "tiga", "", "empat", ""), listOf(0.5, 1.0, 2.5, 3.2, 3.7, 4.5, 6.0, 9.5, 10.0).map(::at))
        assertEquals("", Subtitel.active(emptyList(), 1.0).joinToString())
    }

    private fun error(kind: String, message: String = "", status: String? = null) = EngineError(kind, message, status)

    @Test
    fun `sisa timer tidur dibulatkan ke atas dan suaranya memelan di akhir`() {
        val timer = Sleep.After(30, 1_800_000)
        assertEquals(listOf(1800L, 1800L, 1799L, 1L, 0L, 0L), listOf(0L, 500L, 1_000L, 1_799_200L, 1_800_000L, 9_000_000L).map(timer::seconds))
        assertEquals(1f, Sleep.loudness(3_600_000), 0f)
        assertEquals(1f, Sleep.loudness(Sleep.FADE_MS), 0f)
        assertEquals(0.25f, Sleep.loudness(Sleep.FADE_MS / 2), 0.0001f)
        assertEquals(0f, Sleep.loudness(-5), 0f)
        assertEquals(listOf("15 menit", "30 menit", "45 menit", "1 jam", "2 jam"), Sleep.MINUTES.map(::minutesName))
    }

    @Test
    fun `alasan video yang gagal ditulis untuk pengguna`() {
        assertEquals(OFFLINE, refusal("a", error("network", "dns")).text)
        assertTrue("youtube.com" in refusal("a", error("unplayable", "Login untuk mengonfirmasi", "LOGIN_REQUIRED")).text)
        assertEquals("Kata YouTube: Video ini pribadi", refusal("a", error("unplayable", "Video ini pribadi", "UNPLAYABLE")).text)
        assertFalse("galat dalam tidak ditampilkan", "json" in refusal("a", error("parse", "json rusak")).text)

        // Video khusus anak-anak ditolak dengan alasan yang tidak berarti apa-apa.
        val kids = refusal("a", error("unplayable", "Video ini tidak tersedia", "UNPLAYABLE"))
        assertTrue(kids.unexplained)
        assertEquals(kids, kids.explained(forKids = false))
        assertEquals("Video khusus anak-anak tidak bisa diputar di sini", kids.explained(forKids = true).title)
        val private = refusal("a", error("unplayable", "Video ini pribadi", "UNPLAYABLE"))
        assertEquals("alasan yang jelas tidak diganti", private, private.explained(forKids = true))
    }

    @Test
    fun `galat pemutar dijelaskan menurut penyebabnya`() {
        fun failed(code: Int, cause: Throwable? = null) = failure("a", PlaybackException("uji", cause, code))
        val refused = failed(PlaybackException.ERROR_CODE_IO_UNSPECIFIED, IOException(OpenException(error("no_format"))))
        assertEquals("YouTube tidak memberi format yang bisa diputar aplikasi ini.", refused.text)
        val unready = failed(PlaybackException.ERROR_CODE_IO_UNSPECIFIED, UnreadyException(IOException("404")))
        assertTrue(unready.text, "belum siap" in unready.text && !unready.offline)
        assertTrue(failed(PlaybackException.ERROR_CODE_IO_NETWORK_CONNECTION_FAILED).offline)
        assertTrue("kualitas" in failed(PlaybackException.ERROR_CODE_DECODING_FAILED).text)
        assertEquals("Videonya berhenti", failed(PlaybackException.ERROR_CODE_IO_BAD_HTTP_STATUS).title)
    }

    @Test
    fun `daftar segmen yang belum ada diminta lagi`() {
        fun answer(lists: Daftar, vararg ready: Boolean): Int {
            var asked = 0
            runCatching { lists.insist { if (!ready.getOrElse(asked++) { false }) throw UnreadyException(null) } }
            return asked
        }
        val lists = Daftar(tries = 4, pauseMs = 0)
        assertEquals("tidak diminta tanpa batas", 4, answer(lists))
        assertFalse(lists.arrived)
        assertEquals(3, answer(lists, false, false, true))
        assertTrue(lists.arrived)
        assertThrows(IOException::class.java) { lists.insist { throw IOException("putus") } }
        assertThrows(UnreadyException::class.java) { lists.insist { throw UnreadyException(null) } }
    }
}
