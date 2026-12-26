package site.bftx.video

import android.content.ComponentName
import android.content.Intent
import android.os.Looper
import android.os.SystemClock
import androidx.annotation.OptIn
import androidx.lifecycle.ViewModelProvider
import androidx.media3.common.C
import androidx.media3.common.PlaybackException
import androidx.media3.common.Player
import androidx.media3.common.util.UnstableApi
import androidx.media3.exoplayer.ExoPlayer
import androidx.media3.session.MediaSessionService
import coil.Coil
import coil.ImageLoader
import java.net.InetAddress
import java.net.ServerSocket
import java.time.Duration
import java.util.concurrent.TimeUnit
import kotlin.concurrent.thread
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.launch
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.Robolectric
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.Shadows.shadowOf
import org.robolectric.android.controller.ServiceController
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode
import org.robolectric.shadows.ShadowSystemClock
import site.bftx.video.data.Library
import site.bftx.video.data.Settings
import site.bftx.video.data.Video
import site.bftx.video.play.Hub
import site.bftx.video.play.Items
import site.bftx.video.play.Openings
import site.bftx.video.play.PictureButton
import site.bftx.video.play.PlayNotes
import site.bftx.video.play.PlaybackService
import site.bftx.video.play.Presence
import site.bftx.video.play.Sleep
import site.bftx.video.ui.AppVm

/**
 * Layanan pemutar yang sungguhan: timer tidur, pengulangan, dan sambungan ke video berikutnya, dengan
 * jam yang dimajukan sendiri. Daftar segmen videonya dari server kecil di komputer ini. Uji ini tidak punya dekodernya, jadi videonya berjalan
 * tanpa gambar dan suara. Dijalankan bersama [PotretTest].
 */
@OptIn(UnstableApi::class)
@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [35])
class LayananTest {
    private val server = Server()
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main.immediate)
    private val first = Contoh.videos[0]
    private val second = Contoh.videos[2]

    private lateinit var service: ServiceController<PlaybackService>
    private lateinit var player: ExoPlayer
    private lateinit var hub: Hub

    /** Berapa kali layanannya memberi tahu bahwa timernya menghentikan video. */
    private var slept = 0

    /** Menjawab setiap permintaan dengan daftar segmen sepanjang [LENGTH]. Segmennya tidak pernah diminta. */
    private class Server : AutoCloseable {
        private val socket = ServerSocket(0, 50, InetAddress.getByName("127.0.0.1"))
        val address = "http://127.0.0.1:${socket.localPort}"

        init {
            val segments = (0 until LENGTH / 10_000).joinToString("") { "#EXTINF:10.0,\n$it.ts\n" }
            val list = "#EXTM3U\n#EXT-X-VERSION:3\n#EXT-X-TARGETDURATION:10\n#EXT-X-PLAYLIST-TYPE:VOD\n$segments#EXT-X-ENDLIST\n"
            thread(isDaemon = true) {
                while (true) {
                    val client = runCatching { socket.accept() }.getOrNull() ?: break
                    client.use {
                        val asked = it.getInputStream().bufferedReader()
                        while (!asked.readLine().isNullOrEmpty()) continue
                        val head = "HTTP/1.1 200 OK\r\nContent-Type: application/x-mpegURL\r\nContent-Length: ${list.length}\r\nConnection: close\r\n\r\n"
                        it.getOutputStream().run {
                            write((head + list).toByteArray())
                            flush()
                        }
                    }
                }
            }
        }

        override fun close() = socket.close()
    }

    @Before
    fun start() {
        val app = RuntimeEnvironment.getApplication()
        Coil.setImageLoader(ImageLoader.Builder(app).components { add(Pelukis(app)) }.build())
        VideoApp.instance.store.update { Settings(keepHistory = false) }
        VideoApp.instance.store.change { Library() }
        Presence.current.value = Presence.VISIBLE
        val master = "#EXTM3U\n#EXT-X-STREAM-INF:BANDWIDTH=900000,CODECS=\"avc1.64001f,mp4a.40.2\",RESOLUTION=1280x720\n"
        for (video in listOf(first, second) + Contoh.shorts) {
            // Enam desibel lebih nyaring dari acuan, jadi suaranya dipelankan separuhnya.
            val opened = Contoh.opened(video).copy(seconds = LENGTH / 1000, sounds = emptyList(), loudness = -8.0)
            Openings.put(opened.copy(master = "$master${server.address}/${video.id}.m3u8\n"))
        }
        service = Robolectric.buildService(PlaybackService::class.java).create()
        shadowOf(app).setComponentNameAndServiceForBindService(
            ComponentName(app, PlaybackService::class.java),
            service.get().onBind(Intent(MediaSessionService.SERVICE_INTERFACE)),
        )
        player = PlaybackService::class.java.getDeclaredField("player").also { it.isAccessible = true }.get(service.get()) as ExoPlayer
        scope.launch { PlayNotes.slept.collect { slept++ } }
        hub = Hub(app, scope)
        hub.connect()
    }

    @After
    fun stop() {
        hub.release()
        service.destroy()
        scope.cancel()
        server.close()
        Presence.current.value = Presence.AWAY
        assertNull("timernya hilang bersama layanannya", PlayNotes.sleep.value)
    }

    /** Memajukan jamnya [ms] milidetik, selangkah demi selangkah supaya utas pemutarnya ikut. */
    private fun pass(ms: Long, step: Long = if (ms > 60_000) 1_000 else 50) {
        var left = ms
        while (left > 0) {
            shadowOf(Looper.getMainLooper()).idleFor(minOf(step, left), TimeUnit.MILLISECONDS)
            Thread.sleep(1)
            left -= step
        }
    }

    /** Menunggu pekerjaan utas lain, yang memakai jam sungguhan. */
    private fun await(what: String, done: () -> Boolean) {
        val until = System.currentTimeMillis() + 15_000
        while (!done()) {
            check(System.currentTimeMillis() < until) { "$what: ${player.playbackState}, ${player.playerError?.cause}" }
            pass(20, step = 10)
            Thread.sleep(5)
        }
    }

    private fun play(video: Video = first) {
        hub.open(video)
        await("videonya tidak jalan") { player.isPlaying }
        assertEquals(LENGTH.toLong(), player.duration)
    }

    private fun sleep(minutes: Int) {
        hub.sleep(minutes)
        pass(100)
    }

    private fun left(): Long = (PlayNotes.sleep.value as Sleep.After).until - SystemClock.elapsedRealtime()

    private fun assertStopped(video: Video) {
        assertFalse(player.playWhenReady)
        assertNull(PlayNotes.sleep.value)
        assertNull(PlayNotes.countdown.value)
        val at = player.currentPosition
        pass(90_000)
        assertEquals("tetap berhenti", at, player.currentPosition)
        assertEquals(video.id, player.currentMediaItem?.mediaId)
        assertEquals("suaranya kembali", LOUD, player.volume, 0.005f)
    }

    @Test
    fun `suaranya memelan lalu videonya dijeda`() {
        play()
        assertEquals(LOUD, player.volume, 0.005f)
        sleep(15)
        val begin = player.currentPosition
        pass(left() - 10_050)
        assertEquals(LOUD, player.volume, 0.005f)
        pass(left() - 5_000)
        assertEquals(LOUD / 4, player.volume, 0.01f)
        assertTrue(player.isPlaying)
        pass(left() - 1_000)
        assertEquals(LOUD / 100, player.volume, 0.005f)
        pass(left() + 150)
        assertEquals("masih diam setelah dijeda", 0f, player.volume, 0.005f)
        assertEquals(900.0, (player.currentPosition - begin) / 1000.0, 1.5)
        assertStopped(first)
        assertEquals(1, slept)
        hub.togglePause()
        pass(1_000)
        assertTrue(player.isPlaying)
    }

    @Test
    fun `mematikan timer mengembalikan suaranya`() {
        play()
        sleep(15)
        pass(left() - 3_000)
        assertTrue(player.volume < LOUD / 5)
        sleep(Sleep.OFF)
        assertNull(PlayNotes.sleep.value)
        assertEquals(LOUD, player.volume, 0.005f)
        pass(10_000)
        assertTrue(player.isPlaying)
        assertEquals(0, slept)
    }

    @Test
    fun `berhenti di akhir video tanpa menyambung antrean`() {
        play()
        hub.enqueue(second)
        sleep(Sleep.AT_END)
        assertEquals(Sleep.EndOfVideo, PlayNotes.sleep.value)
        hub.seekTo(LENGTH - 3_000L)
        pass(6_000)
        assertTrue(player.hasNextMediaItem())
        assertEquals(first.id, PlayNotes.finished.value)
        assertStopped(first)
        assertEquals(1, slept)
        // Diputar lagi. Sekarang antreannya disambung seperti biasa.
        hub.togglePause()
        pass(1_000)
        assertTrue(player.isPlaying && player.currentPosition < 5_000)
        hub.seekTo(LENGTH - 3_000L)
        await("tidak pindah ke video berikutnya") { player.currentMediaItem?.mediaId == second.id && player.isPlaying }
    }

    @Test
    fun `akhir video terakhir juga menghentikan timernya sekali saja`() {
        play()
        sleep(Sleep.AT_END)
        hub.seekTo(LENGTH - 3_000L)
        pass(6_000)
        assertEquals(first.id, PlayNotes.finished.value)
        // Saran video berikutnya baru datang setelah videonya berhenti.
        player.addMediaItem(Items.of(second, auto = true))
        PlaybackService::class.java.getDeclaredMethod("finished").also { it.isAccessible = true }.invoke(service.get())
        assertStopped(first)
        assertEquals(1, slept)
    }

    @Test
    fun `hitungan mundur ke video saran ikut dibatalkan`() {
        play()
        player.addMediaItem(Items.of(second, auto = true))
        sleep(15)
        pass(left() - 8_000)
        hub.seekTo(LENGTH - 3_000L)
        await("tidak ada hitungan mundur") { PlayNotes.countdown.value != null }
        assertNotNull(PlayNotes.sleep.value)
        pass(left() + 600)
        assertStopped(first)
        assertEquals(1, slept)
    }

    @Test
    fun `timer yang lewat selama dijeda tidak berlaku lagi`() {
        play()
        sleep(15)
        hub.pause()
        pass(1_000)
        ShadowSystemClock.simulateDeepSleep(Duration.ofHours(2))
        assertNotNull(PlayNotes.sleep.value)
        hub.togglePause()
        pass(1_000)
        assertNull(PlayNotes.sleep.value)
        pass(16 * 60_000)
        assertTrue(player.isPlaying)

        // Tandanya juga hilang begitu aplikasinya dibuka lagi.
        sleep(15)
        hub.pause()
        Presence.current.value = Presence.AWAY
        pass(5_000)
        ShadowSystemClock.simulateDeepSleep(Duration.ofHours(1))
        Presence.current.value = Presence.VISIBLE
        pass(100)
        assertNull(PlayNotes.sleep.value)
        assertEquals(0, slept)
    }

    @Test
    fun `waktu selama HP tidur ikut dihitung`() {
        play()
        sleep(30)
        hub.pause()
        pass(1_000)
        ShadowSystemClock.simulateDeepSleep(Duration.ofMinutes(25))
        hub.togglePause()
        pass(1_000)
        assertEquals(298.0, left() / 1000.0, 1.0)
        pass(left() + 600)
        assertStopped(first)
    }

    @Test
    fun `timer berjalan terus di balik aplikasi lain`() {
        play()
        hub.enqueue(second)
        sleep(15)
        Presence.current.value = Presence.AWAY
        hub.seekTo(LENGTH - 3_000L)
        await("tidak pindah ke video berikutnya") { player.currentMediaItem?.mediaId == second.id && player.isPlaying }
        pass(left() + 600)
        assertStopped(second)
        // Akhir video juga ditunggu di sini, meskipun videonya sudah berganti.
        hub.togglePause()
        sleep(Sleep.AT_END)
        hub.seekTo(LENGTH - 3_000L)
        pass(6_000)
        assertStopped(second)
        assertEquals(2, slept)
    }

    @Test
    fun `Shorts dijeda timer dan tidak menunggu akhirnya`() {
        hub.shorts(Contoh.shorts.take(2), 0, null)
        await("Shorts tidak jalan") { player.isPlaying }
        sleep(Sleep.AT_END)
        assertNull(PlayNotes.sleep.value)
        sleep(15)
        hub.seekTo(LENGTH - 3_000L)
        pass(6_000)
        assertTrue("diulang dari awal", player.isPlaying && player.currentPosition < 5_000)
        pass(left() + 600)
        assertStopped(Contoh.shorts[0])
        assertEquals(1, slept)
        // Yang menunggu akhir video dibuang kalau yang dibuka deretan Shorts.
        play()
        sleep(Sleep.AT_END)
        assertEquals(Sleep.EndOfVideo, PlayNotes.sleep.value)
        hub.shorts(Contoh.shorts.take(2), 0, null)
        pass(500)
        assertNull(PlayNotes.sleep.value)
    }

    @Test
    fun `menutup video hanya membuang yang menunggu akhirnya`() {
        play()
        sleep(Sleep.AT_END)
        hub.close()
        pass(500)
        assertNull(PlayNotes.sleep.value)
        play()
        sleep(15)
        hub.close()
        pass(500)
        assertNotNull(PlayNotes.sleep.value)
        pass(left() + 600)
        assertNull(PlayNotes.sleep.value)
        assertEquals("tidak ada yang dihentikan", 0, slept)
    }

    @Test
    fun `video diulang tanpa menunggu saran`() {
        play()
        player.addMediaItem(Items.of(second, auto = true))
        hub.repeat(true)
        pass(100)
        assertTrue(hub.state.value.repeat)
        for (presence in listOf(Presence.VISIBLE, Presence.AWAY, Presence.VISIBLE)) {
            Presence.current.value = presence
            hub.seekTo(LENGTH - 3_000L)
            pass(6_000)
            assertTrue("$presence: tidak diulang", player.isPlaying && player.currentPosition < 5_000)
            assertEquals(first.id, player.currentMediaItem?.mediaId)
            assertNull(PlayNotes.countdown.value)
            assertNull(PlayNotes.finished.value)
            assertEquals(LOUD, player.volume, 0.005f)
        }
        // Setelah dimatikan, sarannya disambung seperti biasa.
        hub.repeat(false)
        hub.seekTo(LENGTH - 3_000L)
        await("tidak ada hitungan mundur") { PlayNotes.countdown.value != null }
        // Dinyalakan selama hitungannya berjalan: video ini diputar lagi.
        hub.repeat(true)
        pass(8_000)
        assertNull(PlayNotes.countdown.value)
        assertTrue(player.isPlaying && player.currentPosition < 10_000)
        assertEquals(first.id, player.currentMediaItem?.mediaId)
    }

    @Test
    fun `timer di akhir video juga menghentikan pengulangan`() {
        play()
        hub.repeat(true)
        sleep(Sleep.AT_END)
        hub.seekTo(LENGTH - 3_000L)
        pass(6_000)
        assertEquals(first.id, PlayNotes.finished.value)
        assertStopped(first)
        assertEquals(1, slept)
        assertFalse(hub.state.value.repeat)
        // Yang dinyalakan setelah videonya selesai langsung memutarnya lagi.
        hub.repeat(true)
        pass(1_000)
        assertTrue(player.isPlaying && player.currentPosition < 5_000)
        assertNull(PlayNotes.finished.value)
    }

    @Test
    fun `yang diulang hanya video yang sedang dibuka`() {
        val leaving = listOf<Pair<String, () -> Unit>>(
            "video lain" to { hub.open(second) },
            "playlist" to { hub.playlist(listOf(second, first), 0, "Kereta") },
            "Shorts" to { hub.shorts(Contoh.shorts.take(2), 0, null) },
            "video berikutnya" to {
                hub.playNext(second)
                pass(200)
                hub.next()
            },
            "ditutup" to { hub.close() },
        )
        for ((name, leave) in leaving) {
            play()
            hub.repeat(true)
            pass(200)
            assertEquals(name, Player.REPEAT_MODE_ONE, player.repeatMode)
            // Membukanya sekali lagi dan melengkapi judulnya bukan pergantian video.
            hub.open(first, 30)
            player.replaceMediaItem(player.currentMediaItemIndex, Items.of(first.copy(title = "Judul lain")))
            pass(200)
            assertEquals(name, Player.REPEAT_MODE_ONE, player.repeatMode)
            leave()
            pass(500)
            assertEquals(name, Player.REPEAT_MODE_OFF, player.repeatMode)
            assertFalse(name, hub.state.value.repeat)
        }
    }

    @Test
    fun `video yang dijeda tidak disambung sendiri kalau gagal dimuat`() {
        fun fail() {
            val failed = PlaybackService::class.java.getDeclaredMethod("failed", PlaybackException::class.java)
            failed.isAccessible = true
            failed.invoke(service.get(), PlaybackException("uji", null, PlaybackException.ERROR_CODE_DECODING_FAILED))
        }
        play()
        hub.enqueue(second)
        Presence.current.value = Presence.AWAY
        hub.pause()
        pass(500)
        fail()
        pass(5_000)
        assertEquals(first.id, player.currentMediaItem?.mediaId)
        assertFalse(player.playWhenReady)
        assertEquals(first.id, PlayNotes.failure.value?.id)
        // Begitu juga video yang diulang.
        hub.togglePause()
        await("tidak jalan lagi") { player.isPlaying }
        hub.repeat(true)
        pass(100)
        fail()
        pass(1_000)
        assertEquals(first.id, player.currentMediaItem?.mediaId)
        assertEquals(first.id, PlayNotes.failure.value?.id)
        // Yang sedang diputar tetap disambung seperti biasa.
        hub.repeat(false)
        pass(100)
        fail()
        await("tidak pindah ke video berikutnya") { player.currentMediaItem?.mediaId == second.id && player.isPlaying }
    }

    @Test
    fun `tombol headset di gambar kecil menyisakan suaranya`() {
        VideoApp.instance.store.update { it.copy(checkUpdates = false) }
        val screen = Robolectric.buildActivity(MainActivity::class.java).create().start()
        val activity = screen.get()
        val vm = ViewModelProvider(activity)[AppVm::class.java]
        fun buttons() = PictureButton.row(activity, vm.hub.state.value)
        fun titles() = buttons().map { it.title.toString() }
        fun press(title: String) {
            buttons().single { it.title == title }.actionIntent.send()
            pass(300)
        }
        fun picture(on: Boolean) = activity.onPictureInPictureModeChanged(on, activity.resources.configuration)
        fun shrink() {
            activity.enterPictureInPictureMode()
            picture(true)
        }
        // Gambar kecil yang hilang menghentikan aktivitasnya dulu, baru melapor.
        fun gone() {
            screen.stop()
            picture(false)
            pass(4_000)
        }
        fun drawn() = C.TRACK_TYPE_VIDEO !in player.trackSelectionParameters.disabledTrackTypes

        vm.open(first)
        await("videonya tidak jalan") { player.isPlaying }
        pass(300)
        shrink()
        assertEquals(listOf("Suara saja", "Jeda"), titles())
        press("Jeda")
        assertFalse(player.playWhenReady)
        assertEquals(listOf("Suara saja", "Putar"), titles())
        press("Putar")
        assertTrue(player.isPlaying)
        hub.enqueue(second)
        pass(300)
        press("Video berikutnya")
        await("tidak pindah ke video berikutnya") { player.currentMediaItem?.mediaId == second.id && player.isPlaying }

        press("Suara saja")
        assertFalse("gambar kecilnya ditutup", activity.isInPictureInPictureMode)
        gone()
        assertTrue(player.isPlaying)
        assertFalse("gambarnya tidak diunduh lagi", drawn())
        // Videonya tampil lagi begitu aplikasinya dibuka.
        screen.restart()
        pass(300)
        assertTrue(player.isPlaying && drawn())

        // Tanda silangnya tetap menghentikan videonya.
        shrink()
        gone()
        assertFalse(player.playWhenReady)
        // Yang sedang dijeda pun berbunyi setelah tombolnya ditekan.
        screen.restart()
        shrink()
        press("Suara saja")
        gone()
        assertTrue(player.isPlaying)
        screen.destroy()
    }

    private companion object {
        const val LENGTH = 1_200_000

        /** Volume video yang enam desibel lebih nyaring dari acuan. */
        const val LOUD = 0.501f
    }
}
