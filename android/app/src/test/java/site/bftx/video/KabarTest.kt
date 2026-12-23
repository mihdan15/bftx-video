package site.bftx.video

import java.io.File
import java.util.concurrent.ExecutorService
import java.util.concurrent.TimeUnit
import kotlin.io.path.createTempDirectory
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.launch
import kotlinx.coroutines.runBlocking
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import site.bftx.video.data.Channel
import site.bftx.video.data.Checked
import site.bftx.video.data.Mark
import site.bftx.video.data.News
import site.bftx.video.data.Owner
import site.bftx.video.data.Settings
import site.bftx.video.data.Store
import site.bftx.video.data.Uploads
import site.bftx.video.data.UploadsApi
import site.bftx.video.data.Video
import site.bftx.video.data.owners
import site.bftx.video.news.Checker
import site.bftx.video.ui.notifyAbout

/** Pemberitahuan video baru: loncengnya, ingatannya, dan pemeriksanya, dengan mesin tiruan. */
class KabarTest {
    private fun channel(id: String) = Channel(id, "Kanal $id")

    private fun upload(id: String, channel: String, at: Long = 100) =
        Video(id, "Video $id", Owner("Kanal $channel", channel), 600, published = "@$at")

    private fun ids(videos: List<Video>) = videos.joinToString(" ") { it.id }

    /** Menjawab dengan [uploads]. Yang baru adalah yang ada di [fresh], dari kanal yang pernah dibaca. */
    private class Mesin : UploadsApi {
        val asked = ArrayList<String>()
        var uploads = listOf<Uploads>()
        var fresh = listOf<Video>()
        var hold: CompletableDeferred<Unit>? = null

        override suspend fun uploads(channels: List<Channel>, memory: Map<String, String>, most: Int): Checked {
            asked += channels.joinToString(" ") { it.id }
            val answer = Checked(
                uploads.filter { found -> channels.any { it.id == found.channel } },
                fresh.filter { memory[it.owner.id]?.contains("\"asked\":7") == true },
                memory.mapValues { (id, known) -> if (channels.any { it.id == id }) """{"asked":7}""" else known },
            )
            hold?.await()
            return answer
        }
    }

    private val folder = createTempDirectory("bftx-video-uji").toFile()
    private val store = Store(folder)
    private val mesin = Mesin()
    private val told = ArrayList<String>()
    private var clock = 1_000L
    private val checker = Checker(store, mesin, { told += ids(it) }) { clock }
    private val scope = CoroutineScope(Dispatchers.Unconfined + SupervisorJob())
    private val channels = listOf("UCa", "UCb").map(::channel)

    @After
    fun selesai() {
        scope.cancel()
        folder.deleteRecursively()
    }

    /** Melanggani [channels], menyalakan lonceng [ringing], dan membacanya untuk pertama kali. */
    private fun following(vararg ringing: String) = runBlocking {
        for (channel in channels) store.mark(Mark.Following(channel), true)
        store.note { it.following(ringing.toList()) }
        mesin.uploads = listOf(Uploads("UCa", listOf(upload("a1", "UCa"))), Uploads("UCb", listOf(upload("b1", "UCb", 90))))
        checker.read(channels)
    }

    private fun check(most: Int = Int.MAX_VALUE) = runBlocking { checker.check(channels, most) }

    @Test
    fun `satu sakelar untuk semua dan lonceng untuk tiap kanal`() {
        var settings = Settings()
        assertFalse("mati sampai dinyalakan", settings.rings("UCa"))
        settings = settings.withBell("UCa", true)
        assertEquals(true to false, settings.rings("UCa") to settings.rings("UCb"))
        assertTrue(notifyAbout(settings, channels).endsWith("Sekarang hanya 1 kanal yang loncengnya dinyalakan."))
        settings = settings.withNotify(true)
        assertTrue("sakelarnya berlaku untuk semua", settings.rings("UCb") && settings.bells.isEmpty())
        assertTrue(notifyAbout(settings, channels).endsWith("Satu kanal bisa diatur sendiri dengan lonceng di halamannya."))
        settings = settings.withBell("UCb", false)
        assertEquals(mapOf("UCb" to false), settings.bells)
        assertTrue(notifyAbout(settings, channels + channels).endsWith("1 kanal dikecualikan dengan lonceng di halamannya."))
        assertTrue("sama dengan sakelarnya, jadi bukan pengecualian lagi", settings.withBell("UCb", true).bells.isEmpty())
    }

    @Test
    fun `kanal yang loncengnya baru dinyalakan dibaca dulu tanpa kabar`() {
        mesin.fresh = listOf(upload("a1", "UCa"))
        following("UCa")
        assertEquals("yang tidak diminta kabarnya tidak dibaca", listOf("UCa"), mesin.asked)
        assertTrue(told.isEmpty() && store.news.value.unread.isEmpty())
        assertEquals("unggahannya langsung tampil", "a1", ids(store.library.value.lists.latest))
        assertEquals("daftarnya belum lengkap", 1_000L to 0L, store.news.value.checked to store.library.value.lists.latestAt)
        runBlocking { checker.read(channels) }
        assertEquals("sudah terbaca", 1, mesin.asked.size)
    }

    @Test
    fun `yang baru dikabarkan sekali lalu dihitung sampai dilihat`() {
        following("UCa", "UCb")
        clock = 2_000
        mesin.uploads = listOf(Uploads("UCa", listOf(upload("a2", "UCa", 300), upload("a1", "UCa"))), Uploads("UCb", listOf(upload("b2", "UCb", 200))))
        mesin.fresh = listOf(upload("a2", "UCa", 300), upload("b2", "UCb", 200))
        assertTrue(check())
        assertEquals(listOf("a2 b2"), told)
        assertEquals("a2 b2", ids(store.news.value.unseen))
        assertEquals("a2 b2 a1", ids(store.library.value.lists.latest))
        assertEquals(2_000L to 2_000L, store.news.value.checked to store.library.value.lists.latestAt)

        store.note { it.opened("b2") }
        assertEquals("yang dibuka tidak dihitung lagi", "a2", ids(store.news.value.unseen))
        store.note { it.looked(store.library.value.lists.latest) }
        assertTrue(store.news.value.unseen.isEmpty())
        // Mesin yang masih menyebutnya baru tidak didengar.
        check()
        assertEquals(1, told.size)
    }

    @Test
    fun `yang sudah ditonton tidak dikabarkan`() {
        following("UCa")
        val video = upload("a2", "UCa", 300)
        store.change { it.watched(video, 30, 600, 1) }
        mesin.fresh = listOf(video, upload("a3", "UCa", 310), upload("x", "UCx", 320))
        check()
        assertEquals("kanal yang tidak dikenal juga dilewati", listOf("a3"), told)
    }

    @Test
    fun `lonceng yang dimatikan selama diperiksa tidak berbunyi`() {
        following("UCa", "UCb")
        mesin.fresh = listOf(upload("a2", "UCa", 300), upload("b2", "UCb", 200))
        val hold = CompletableDeferred<Unit>().also { mesin.hold = it }
        scope.launch { checker.check(channels) }
        store.note { it.following(listOf("UCb", "UCc")) }
        // Pemeriksaan kedua menunggu gilirannya.
        scope.launch { checker.read(channels + channel("UCc")) }
        assertEquals(listOf("UCa UCb", "UCa UCb"), mesin.asked)
        hold.complete(Unit)
        assertEquals(listOf("b2"), told)
        assertEquals("kanal yang loncengnya baru menyala dibaca sesudahnya", "UCc", mesin.asked.last())
        assertEquals("ingatan yang dilupakan tidak kembali", setOf("UCb", "UCc"), store.news.value.memory.keys)
    }

    @Test
    fun `tanpa internet tidak ada yang berubah`() {
        following("UCa")
        val before = store.news.value to store.library.value
        mesin.uploads = emptyList()
        assertFalse(check())
        assertEquals(before, store.news.value to store.library.value)
    }

    @Test
    fun `sebagian kanal yang diperiksa belum berarti semuanya`() {
        following("UCa", "UCb")
        clock = 2_000
        assertTrue(check(most = 1))
        assertEquals("daftarnya belum lengkap", 1_000L, store.library.value.lists.latestAt)
        assertEquals("yang lain mendapat giliran di jadwal berikutnya", 2_000L, store.news.value.checked)
        // Tanpa lonceng yang menyala tidak ada kabar yang dicatat.
        store.note { it.following(emptyList()) }
        clock = 3_000
        check()
        assertEquals(2_000L to 3_000L, store.news.value.checked to store.library.value.lists.latestAt)
    }

    @Test
    fun `kabar dan loncengnya bertahan di folder aplikasi`() {
        following("UCa")
        store.update { it.withNotify(true).withBell("UCb", false) }
        store.note { it.copy(checked = 9, unseen = listOf(upload("a2", "UCa", 300))).run { copy(listed = setOf("a1")) } }
        store.flush()
        val writer = Store::class.java.getDeclaredField("writer").also { it.isAccessible = true }.get(store) as ExecutorService
        writer.submit {}.get(5, TimeUnit.SECONDS)
        val again = Store(folder)
        assertEquals(store.news.value, again.news.value)
        assertEquals(store.settings.value, again.settings.value)

        File(folder, Store.NEWS).writeText("""{"memory": {"UCa": 7, "UCb": {}}, "unseen": [{}], "listed": null}""")
        assertEquals(News(memory = mapOf("UCb" to "{}")), Store(folder).news.value)
        assertEquals(setOf("UCb"), Store(folder).news.value.unread)
    }

    @Test
    fun `nama kanal di ringkasannya`() {
        val videos = listOf("UCa", "UCb", "UCa", "UCc", "UCd", "UCe").mapIndexed { at, channel -> upload("v$at", channel) }
        val names = listOf(0, 1, 3, 4, 6).map { owners(videos.take(it)) }
        val expected = listOf("", "Kanal UCa", "Kanal UCa dan Kanal UCb", "Kanal UCa, Kanal UCb, dan Kanal UCc", "Kanal UCa, Kanal UCb, dan 3 kanal lain")
        assertEquals(expected, names)
    }
}
