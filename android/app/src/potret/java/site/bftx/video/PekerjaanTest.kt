package site.bftx.video

import android.app.Notification
import android.app.NotificationManager
import android.app.job.JobParameters
import android.app.job.JobScheduler
import android.content.ComponentName
import android.content.Intent
import android.media.AudioManager
import android.os.Looper
import androidx.lifecycle.ViewModelProvider
import androidx.media3.session.MediaSessionService
import coil.Coil
import coil.ImageLoader
import java.util.concurrent.TimeUnit
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.Robolectric
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.Shadows.shadowOf
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode
import org.robolectric.shadow.api.Shadow
import site.bftx.video.data.Channel
import site.bftx.video.data.Checked
import site.bftx.video.data.Library
import site.bftx.video.data.Mark
import site.bftx.video.data.News
import site.bftx.video.data.Settings
import site.bftx.video.data.Uploads
import site.bftx.video.data.UploadsApi
import site.bftx.video.data.Video
import site.bftx.video.news.Checker
import site.bftx.video.news.NewsJob
import site.bftx.video.news.Notices
import site.bftx.video.play.Presence
import site.bftx.video.ui.AppVm
import site.bftx.video.ui.Screen
import site.bftx.video.ui.Stage
import site.bftx.video.ui.Tab

/** Pemeriksaan di belakang layar dan notifikasinya, dengan Android buatan Robolectric dan mesin tiruan. */
@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [35])
class PekerjaanTest {
    private val app get() = VideoApp.instance
    private val jobs get() = app.getSystemService(JobScheduler::class.java)
    private val manager get() = app.getSystemService(NotificationManager::class.java)

    /** Notifikasi yang sedang tampil, menurut ID videonya. Ringkasannya di bawah null. */
    private val shown: Map<String?, Notification> get() = manager.activeNotifications.associate { it.tag to it.notification }
    private val asked = ArrayList<Int>()
    private var fresh = emptyList<Video>()

    @Before
    fun start() {
        Coil.setImageLoader(ImageLoader.Builder(app).components { add(Pelukis(app)) }.build())
        app.store.update { Settings(notify = true) }
        app.store.change { Library() }
        app.store.note { News() }
        for (channel in Contoh.channels) app.store.mark(Mark.Following(channel), true)
        val api = object : UploadsApi {
            override suspend fun uploads(channels: List<Channel>, memory: Map<String, String>, most: Int): Checked {
                asked += channels.size
                return Checked(channels.map { Uploads(it.id, emptyList()) }, fresh, memory.mapValues { """{"asked":7}""" })
            }
        }
        app.checker = Checker(app.store, api, app::tell)
        Presence.current.value = Presence.AWAY
    }

    /** Menjalankan pekerjaannya sampai selesai, seperti yang dilakukan Android. */
    private fun work() {
        val job = Robolectric.buildService(NewsJob::class.java).create()
        assertTrue(job.get().onStartJob(Shadow.newInstanceOf(JobParameters::class.java)))
        val until = System.currentTimeMillis() + 20_000
        while (!shadowOf(job.get()).isJobFinished) {
            check(System.currentTimeMillis() < until) { "pekerjaannya tidak selesai" }
            shadowOf(Looper.getMainLooper()).idleFor(16, TimeUnit.MILLISECONDS)
            Thread.sleep(2)
        }
        job.destroy()
    }

    /** Waktu yang lewat sejak pemeriksaan terakhir, dalam jam. */
    private fun later(hours: Int) = app.store.note { it.copy(checked = System.currentTimeMillis() / 1000 - hours * 3_600L - 60) }

    private fun text(notification: Notification, key: String) = notification.extras.getCharSequence(key)?.toString()

    @Test
    fun `dijadwalkan selama ada lonceng yang menyala`() {
        NewsJob.schedule(app, on = true)
        val job = jobs.allPendingJobs.single()
        assertEquals(ComponentName(app, NewsJob::class.java), job.service)
        assertTrue("tetap terjadwal setelah HP dinyalakan ulang", job.isPersisted && job.isPeriodic)
        assertEquals(2 * 3_600_000L, job.intervalMillis)
        assertTrue("menunggu ada internet dan baterai yang cukup", job.requiredNetwork != null && job.isRequireBatteryNotLow)
        NewsJob.schedule(app, on = true)
        assertEquals("jadwalnya tidak diulang dari awal", 1, jobs.allPendingJobs.size)

        // Semua loncengnya dimatikan tanpa sempat membatalkan jadwalnya.
        app.store.update { it.withNotify(false) }
        work()
        assertTrue(asked.isEmpty() && jobs.allPendingJobs.isEmpty())
        NewsJob.schedule(app, on = false)
    }

    @Test
    fun `video baru diberitahukan dengan gambarnya`() {
        fresh = Contoh.lists.latest.filter { video -> Contoh.channels.any { it.id == video.owner.id } }.take(3).mapIndexed { at, video ->
            video.copy(published = "@${1_766_380_000 - at * 3_600}")
        }
        work()
        assertEquals(listOf(Contoh.channels.size), asked)
        assertEquals(fresh.map { it.id }.toSet() + null, shown.keys)
        val first = shown.getValue(fresh[0].id)
        assertEquals(fresh[0].title to fresh[0].owner.name, text(first, Notification.EXTRA_TITLE) to text(first, Notification.EXTRA_TEXT))
        assertNotNull("gambar videonya", first.extras.getParcelable(Notification.EXTRA_PICTURE, Any::class.java))
        assertNotNull("foto kanalnya", first.getLargeIcon())
        assertEquals(1_766_380_000_000, first.`when`)
        val tap = shadowOf(first.contentIntent).savedIntent
        assertEquals(Intent.ACTION_VIEW to fresh[0].address, tap.action to tap.dataString)
        assertEquals(ComponentName(app, MainActivity::class.java), tap.component)

        val summary = shown.getValue(null)
        assertEquals("3 video baru", text(summary, Notification.EXTRA_TITLE))
        assertEquals(MainActivity.SHOW_UPLOADS, shadowOf(summary.contentIntent).savedIntent.action)
        assertEquals("bunyinya sekali untuk semuanya", first.group to Notification.GROUP_ALERT_SUMMARY, summary.group to first.groupAlertBehavior)

        // Yang dibuka hilang dari daftarnya, dan ringkasannya dihitung ulang tanpa berbunyi.
        Notices.clear(app, fresh[0].id, fresh.drop(1))
        assertEquals(fresh.drop(1).map { it.id }.toSet() + null, shown.keys)
        val after = shown.getValue(null)
        assertEquals("2 video baru" to Notification.GROUP_ALERT_CHILDREN, text(after, Notification.EXTRA_TITLE) to after.groupAlertBehavior)
        // Ringkasannya ikut hilang bersama yang terakhir.
        Notices.clear(app, fresh[1].id, fresh.drop(2))
        Notices.clear(app, fresh[2].id, emptyList())
        assertTrue(shown.isEmpty())
    }

    @Test
    fun `yang lama memberi tempat`() {
        val owner = Contoh.channels[0].let { Contoh.videos[0].owner.copy(id = it.id, name = it.name) }
        fun uploaded(from: Int, count: Int) = List(count) { Contoh.videos[0].copy(id = "baru${from + it}", owner = owner, published = "@${1_766_380_000 - (from + it) * 600}") }
        fresh = uploaded(from = 5, count = 6)
        work()
        assertEquals(6 + 1, shown.size)
        fresh = uploaded(from = 0, count = 5)
        later(7)
        work()
        assertEquals("lima yang baru dan tiga terbaru dari yang lama", (0..7).map { "baru$it" }.toSet() + null, shown.keys)
        assertEquals("11 video baru", text(shown.getValue(null), Notification.EXTRA_TITLE))
        Notices.clear(app)
    }

    @Test
    fun `ketukannya tidak ditutup video yang tadinya di gambar kecil`() {
        // Layanan pemutarnya tidak dijalankan di sini.
        shadowOf(app).declareActionUnbindable(MediaSessionService.SERVICE_INTERFACE)
        app.store.update { it.copy(checkUpdates = false) }
        val controller = Robolectric.buildActivity(MainActivity::class.java).create().start()
        val activity = controller.get()
        val vm = ViewModelProvider(activity)[AppVm::class.java]
        fun stage() = vm.watch.stage(vm.hub.state.value)
        fun shrunk(now: Boolean) = activity.onPictureInPictureModeChanged(now, activity.resources.configuration)

        vm.open(Contoh.videos[0])
        shrunk(true)
        controller.newIntent(Intent(MainActivity.SHOW_UPLOADS))
        shrunk(false)
        assertEquals(Stage.MINI to Screen.Root(Tab.FOLLOWING), stage() to vm.screen)

        // Dibesarkan dengan tangan, videonya kembali memenuhi halamannya.
        shrunk(true)
        shrunk(false)
        assertEquals(Stage.FULL, stage())
        controller.stop().destroy()
    }

    @Test
    fun `tidak diperiksa terlalu sering`() {
        val connectivity = shadowOf(app.getSystemService(android.net.ConnectivityManager::class.java))
        connectivity.setDefaultNetworkActive(true)
        for ((hours, metered, times) in listOf(Triple(0, false, 0), Triple(1, false, 1), Triple(5, true, 0), Triple(6, true, 1))) {
            asked.clear()
            later(hours)
            // Robolectric menganggap jaringannya data seluler, jadi pemeriksaannya dipanggil langsung.
            var done = false
            CoroutineScope(Dispatchers.Main).launch {
                NewsJob.check(app, metered)
                done = true
            }
            while (!done) shadowOf(Looper.getMainLooper()).idleFor(16, TimeUnit.MILLISECONDS)
            assertEquals("$hours jam, data seluler: $metered", times, asked.size)
        }
    }

    @Test
    fun `tidak ada notifikasi selama aplikasinya terlihat`() {
        fresh = listOf(Contoh.videos[0])
        Presence.current.value = Presence.VISIBLE
        work()
        assertEquals("tetap dihitung di tab Langganan", 1 to 0, app.store.news.value.unseen.size to shown.size)
    }

    @Test
    fun `yang dimatikan di pengaturan HP tidak dikirim`() {
        fresh = listOf(Contoh.videos[0])
        shadowOf(manager).setNotificationsEnabled(false)
        work()
        assertEquals(1 to 0, app.store.news.value.unseen.size to shown.size)
        assertTrue(!Notices.areAllowed(app))
        shadowOf(manager).setNotificationsEnabled(true)
        assertTrue(Notices.areAllowed(app))
    }

    @Test
    fun `lagu yang sedang diputar tidak disela`() {
        fresh = listOf(Contoh.videos[0])
        shadowOf(app.getSystemService(AudioManager::class.java)).setIsMusicActive(true)
        work()
        // Ringkasannya menyerahkan bunyinya ke tiap video, dan tiap video ke ringkasannya, jadi semuanya diam.
        assertEquals(Notification.GROUP_ALERT_CHILDREN, shown.getValue(null).groupAlertBehavior)
        assertEquals(Notification.GROUP_ALERT_SUMMARY, shown.getValue(fresh[0].id).groupAlertBehavior)
        Notices.clear(app)
        assertTrue(shown.isEmpty())
    }
}
