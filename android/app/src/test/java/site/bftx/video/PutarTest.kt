package site.bftx.video

import androidx.media3.common.PlaybackException
import java.io.IOException
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import site.bftx.video.data.Cue
import site.bftx.video.data.Track
import site.bftx.video.play.Antrean
import site.bftx.video.play.OFFLINE
import site.bftx.video.play.OpenException
import site.bftx.video.play.PlaybackService
import site.bftx.video.play.Quality
import site.bftx.video.play.failure
import site.bftx.video.play.refusal
import site.bftx.video.ui.Subtitel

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
        assertTrue(failed(PlaybackException.ERROR_CODE_IO_NETWORK_CONNECTION_FAILED).offline)
        assertTrue("kualitas" in failed(PlaybackException.ERROR_CODE_DECODING_FAILED).text)
        assertEquals("Videonya berhenti", failed(PlaybackException.ERROR_CODE_IO_BAD_HTTP_STATUS).title)
    }
}
