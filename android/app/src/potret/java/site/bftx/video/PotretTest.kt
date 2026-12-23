package site.bftx.video

import android.app.NotificationManager
import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.Paint
import android.graphics.Rect
import android.graphics.drawable.AdaptiveIconDrawable
import android.graphics.drawable.ColorDrawable
import android.os.Looper
import android.os.SystemClock
import android.view.InputDevice
import android.view.MotionEvent
import android.view.ViewGroup
import androidx.activity.ComponentDialog
import androidx.activity.compose.setContent
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.text.BasicText
import androidx.compose.material3.Icon
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.State
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.ExperimentalComposeUiApi
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.node.RootForTest
import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.semantics.SemanticsNode
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.semantics.SemanticsPropertyKey
import androidx.compose.ui.semantics.getAllSemanticsNodes
import androidx.compose.ui.semantics.getOrNull
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.core.graphics.drawable.toBitmap
import androidx.lifecycle.ViewModelProvider
import androidx.media3.session.MediaSessionService
import coil.Coil
import coil.ImageLoader
import java.io.File
import java.time.Duration
import java.util.concurrent.TimeUnit
import kotlin.math.roundToInt
import kotlinx.coroutines.flow.MutableStateFlow
import org.json.JSONArray
import org.json.JSONObject
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.Robolectric
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.Shadows.shadowOf
import org.robolectric.android.controller.ActivityController
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode
import org.robolectric.shadows.ShadowChoreographer
import org.robolectric.shadows.ShadowDialog
import site.bftx.video.data.CaptionBacking
import site.bftx.video.data.CaptionEdge
import site.bftx.video.data.CaptionInk
import site.bftx.video.data.CaptionLook
import site.bftx.video.data.CaptionSize
import site.bftx.video.data.CaptionSpot
import site.bftx.video.data.Cue
import site.bftx.video.data.Feed
import site.bftx.video.data.Filter
import site.bftx.video.data.Item
import site.bftx.video.data.Json
import site.bftx.video.data.Library
import site.bftx.video.data.Mark
import site.bftx.video.data.SearchPage
import site.bftx.video.data.Settings
import site.bftx.video.data.Shelf
import site.bftx.video.data.SoundChoice
import site.bftx.video.data.Store
import site.bftx.video.data.Topic
import site.bftx.video.data.Video
import site.bftx.video.play.Choice
import site.bftx.video.play.Countdown
import site.bftx.video.play.Failed
import site.bftx.video.play.Hub
import site.bftx.video.play.OFFLINE
import site.bftx.video.play.Openings
import site.bftx.video.play.PlayNotes
import site.bftx.video.play.PlayState
import site.bftx.video.play.PlayTime
import site.bftx.video.play.Queued
import site.bftx.video.play.Sleep
import site.bftx.video.play.refusal
import site.bftx.video.ui.AccountState
import site.bftx.video.ui.Akun
import site.bftx.video.ui.AppRoot
import site.bftx.video.ui.AppVm
import site.bftx.video.ui.Bagian
import site.bftx.video.ui.ChannelView
import site.bftx.video.ui.CommentsView
import site.bftx.video.ui.HomeParts
import site.bftx.video.ui.Ikon
import site.bftx.video.ui.Kept
import site.bftx.video.ui.Load
import site.bftx.video.ui.LocalPengisiLayar
import site.bftx.video.ui.Panel
import site.bftx.video.ui.PlaylistView
import site.bftx.video.ui.Section
import site.bftx.video.ui.RepliesView
import site.bftx.video.ui.Screen
import site.bftx.video.ui.SearchView
import site.bftx.video.ui.Sheet
import site.bftx.video.ui.Stage
import site.bftx.video.ui.Stretch
import site.bftx.video.ui.Tab
import site.bftx.video.ui.TemaVideo
import site.bftx.video.ui.Tontonan
import site.bftx.video.ui.UpdateState
import site.bftx.video.ui.WatchView
import androidx.compose.ui.graphics.Color as ComposeColor

/**
 * Menggambar halaman aplikasi ke PNG tanpa emulator, untuk dilihat mata. Aplikasinya sungguhan
 * dengan mesin yang sama, isinya karangan dari [Contoh], dan tidak ada jaringan. Dijalankan dengan
 * `-Ppotret=<folder tujuan>`. `-PpotretHanya=3,5` menggambar adegan yang namanya berawalan itu saja.
 *
 * Gambar HP di situs unduhan memakai `-PpotretHanya=situs -PpotretFilm=<folder>`, dengan isi folder
 * dari uji `bahan_potret_android` di `crates/app/tests/tampilan.rs`.
 */
@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [35])
class PotretTest {
    private lateinit var controller: ActivityController<MainActivity>
    private lateinit var vm: AppVm
    private val shots = ArrayList<Pair<String, Bitmap>>()

    /** Videonya di gambar kecil sistem. */
    private var inPicture by mutableStateOf(false)

    private class Scene(val name: String, val screen: String = PHONE, val scale: Float = 0.5f, val draw: PotretTest.() -> Unit)

    private val scenes = listOf(
        Scene("1-beranda") { beranda() },
        Scene("2-cari") { cari() },
        Scene("3-tonton") { tonton() },
        Scene("4-setelan") { setelan() },
        Scene("5-tonton-lain") { tontonLain() },
        Scene("6-penuh", "w860dp-h400dp-land-xhdpi", 0.45f) { penuh() },
        Scene("7-koleksi") { koleksi() },
        Scene("8-akun") { akun() },
        Scene("9-tablet", "sw720dp-w1100dp-h720dp-land-hdpi", 0.6f) { tablet() },
        Scene("10-gambar-kecil", "w240dp-h135dp-land-xhdpi", 1f) { gambarKecil() },
        Scene("11-sempit", "w320dp-h568dp-xhdpi") { sempit() },
        Scene("12-ikon", scale = 1f) { ikon() },
        Scene("13-shorts") { shorts() },
        Scene("14-shorts-lebar", "sw720dp-w1100dp-h720dp-land-hdpi", 0.6f) { shortsLebar() },
        Scene("15-pengaturan") { pengaturan() },
        Scene("16-pengaturan-lebar", "sw720dp-w1100dp-h720dp-land-hdpi", 0.6f) { pengaturanLebar() },
        Scene("situs-film") { situs() },
    )

    /** Satu uji untuk semua adegan, karena jam gambar Compose hanya hidup selama satu uji. */
    @Test
    fun potret() {
        ShadowChoreographer.setPaused(true)
        ShadowChoreographer.setFrameDelay(Duration.ofMillis(16))
        val app = RuntimeEnvironment.getApplication()
        // Layanan pemutarnya tidak dijalankan di sini. Keadaan pemutar diisi langsung oleh tiap adegan.
        shadowOf(app).declareActionUnbindable(MediaSessionService.SERVICE_INTERFACE)
        Coil.setImageLoader(ImageLoader.Builder(app).components { add(Pelukis(app)) }.build())
        val wanted = System.getProperty("potretHanya")?.split(",")
        for (scene in scenes) {
            if (wanted?.none { scene.name.startsWith("$it-") } ?: scene.name.startsWith("situs-")) continue
            RuntimeEnvironment.setQualifiers(scene.screen)
            controller = Robolectric.buildActivity(MainActivity::class.java).setup()
            val activity = controller.get()
            vm = ViewModelProvider(activity)[AppVm::class.java]
            inPicture = false
            vm.store.update { Settings() }
            vm.store.change { Library() }
            PlayNotes.failure.value = null
            PlayNotes.countdown.value = null
            PlayNotes.finished.value = null
            PlayNotes.sleep.value = null
            activity.setContent {
                CompositionLocalProvider(LocalPengisiLayar provides { id -> Film(id) }) { TemaVideo { AppRoot(vm, inPicture) } }
            }
            settle()
            fillHome()
            scene.draw(this)
            if (shots.isNotEmpty()) save(scene.name, scene.scale)
            controller.pause().stop().destroy()
        }
    }

    @Composable
    private fun Film(id: String) {
        val short = id.startsWith("shorts")
        val picture = remember(id) { Pelukis.paint("https://i.ytimg.com/vi/$id/${if (short) "oar2" else "hq720"}.jpg").asImageBitmap() }
        Image(picture, contentDescription = null, contentScale = ContentScale.FillBounds, modifier = Modifier.fillMaxSize())
    }

    /** Akar gambar Compose di layar. Null sebelum isinya dipasang. */
    private fun root(): RootForTest? {
        val content = controller.get().findViewById<ViewGroup>(android.R.id.content)
        return (content?.getChildAt(0) as? ViewGroup)?.getChildAt(0) as? RootForTest
    }

    /** Menjalankan [ms] milidetik waktu aplikasi, dan memberi utas latar waktu untuk selesai. */
    @OptIn(ExperimentalComposeUiApi::class)
    private fun settle(ms: Int = 700) {
        val looper = shadowOf(Looper.getMainLooper())
        repeat(ms / 16) { frame ->
            looper.idleFor(16, TimeUnit.MILLISECONDS)
            // Sistem tidak menggambar layarnya di sini, jadi tata letaknya diminta di setiap langkah.
            root()?.measureAndLayoutForTest()
            if (frame % 8 == 0) Thread.sleep(6)
        }
    }

    /** Mengisi keadaan yang hanya boleh diubah pemiliknya sendiri. */
    private fun put(owner: Any, name: String, value: Any?) {
        val setter = owner.javaClass.declaredMethods.first {
            it.name == "set" + name.replaceFirstChar(Char::uppercase) && it.parameterCount == 1
        }
        setter.isAccessible = true
        setter.invoke(owner, value)
    }

    @Suppress("UNCHECKED_CAST")
    private fun <T> hidden(owner: Any, type: Class<*>, name: String): T =
        type.getDeclaredField(name).also { it.isAccessible = true }.get(owner) as T

    // YouTube kadang mengirim isi yang sama dua kali. Di sini semuanya dobel, dan tiap isi tetap tampil sekali.
    private val topics = Contoh.topics.mapValues { (_, shelves) -> shelves.map { Shelf(it.title, it.items + it.items) } }
    private val account = Contoh.personal.run {
        val doubled = lists.run {
            copy(later = later + later, liked = liked + liked, channels = channels + channels, playlists = playlists + playlists, latest = latest + latest)
        }
        copy(lists = doubled)
    }

    /** Akun yang semua isinya baru saja dimuat, jadi mesinnya tidak ditanya lagi. */
    private fun signIn() {
        hidden<MutableMap<Section, Long>>(vm.akun, Akun::class.java, "loadedAt").putAll(Section.entries.associateWith { SystemClock.elapsedRealtime() + 600_000 })
        put(vm.akun, "state", AccountState.SignedIn(account))
    }

    private fun fillHome() {
        hidden<MutableMap<Topic, Load<Any>>>(vm, AppVm::class.java, "topics").putAll(topics.mapValues { Load.Ready(it.value) })
        put(vm, "home", HomeParts.arrange(topics, Contoh.recommended.takeLast(8)))
    }

    private fun play(state: PlayState, time: PlayTime = PlayTime()) {
        put(vm.watch, "request", null)
        hidden<MutableStateFlow<PlayState>>(vm.hub, Hub::class.java, "_state").value = state
        hidden<MutableStateFlow<PlayTime>>(vm.hub, Hub::class.java, "_time").value = time
    }

    private val video = Contoh.videos[0]

    private fun playing(video: Video = this.video) = PlayState(
        video = video,
        queue = listOf(Queued(video, false), Queued(Contoh.recommended[9], true)),
        playing = true,
        wanted = true,
        quality = 720,
        choices = listOf(Choice(1080, "1080p60"), Choice(720, "720p60"), Choice(480, "480p"), Choice(360, "360p"), Choice(240, "240p"), Choice(144, "144p")),
        drawn = true,
        hasNext = true,
    )

    private fun time(seconds: Int, video: Video = this.video) =
        PlayTime(seconds * 1000L, (seconds + 60) * 1000L, (video.seconds ?: 0) * 1000L)

    private fun watch(view: WatchView, video: Video = this.video) {
        hidden<MutableMap<String, WatchView>>(vm.watch, Tontonan::class.java, "views")[video.id] = view
    }

    private fun read(video: Video = this.video, comments: CommentsView? = null) {
        val details = Contoh.details(video)
        watch(WatchView(Load.Ready(details), Stretch.of(Feed(details.related.map(Item::OfVideo))), comments), video)
    }

    private val talk = CommentsView(
        Load.Ready(Contoh.comments),
        sorts = Contoh.comments.sorts,
        replies = mapOf("kunci-balasan" to RepliesView(open = true, page = Load.Ready(Contoh.answers))),
    )

    /** Membuka halaman tonton dengan video yang sudah berjalan. */
    private fun open(video: Video = this.video, state: PlayState = playing(video), at: Int = 251) {
        read(video)
        Openings.put(Contoh.opened(video, video.isLive))
        play(state, time(at, video))
        vm.watch.expand()
        settle()
    }

    private fun settings(change: (Settings) -> Settings) = vm.store.update(change)

    private fun screen(wait: Int = 700): Bitmap {
        settle(wait)
        val view = controller.get().window.decorView
        val bitmap = Bitmap.createBitmap(view.width, view.height, Bitmap.Config.ARGB_8888)
        view.draw(Canvas(bitmap))
        return bitmap
    }

    private fun shot(name: String, wait: Int = 700) {
        shots += name to screen(wait)
    }

    private fun write(file: String, picture: Bitmap) {
        val folder = File(System.getProperty("potret")!!)
        folder.mkdirs()
        File(folder, "$file.png").outputStream().use { picture.compress(Bitmap.CompressFormat.PNG, 100, it) }
    }

    /** Menyusun semua potret yang terkumpul dalam satu gambar, paling banyak lima sebaris. */
    private fun save(file: String, scale: Float) {
        val gap = 16
        val head = 30
        val sizes = shots.map { (_, shot) -> (shot.width * scale).roundToInt() to (shot.height * scale).roundToInt() }
        val across = if (sizes.maxOf { it.first } > 600) 2 else 5
        val rows = sizes.chunked(across)
        val sheet = Bitmap.createBitmap(
            rows.maxOf { row -> row.sumOf { it.first + gap } } + gap,
            rows.sumOf { row -> row.maxOf { it.second } + head } + gap,
            Bitmap.Config.ARGB_8888,
        )
        val canvas = Canvas(sheet)
        canvas.drawColor(Color.rgb(120, 120, 120))
        val ink = Paint(Paint.ANTI_ALIAS_FLAG).apply {
            color = Color.WHITE
            textSize = 18f
        }
        val smooth = Paint(Paint.FILTER_BITMAP_FLAG)
        var top = 0
        shots.chunked(across).zip(rows).forEach { (row, measured) ->
            var left = gap
            row.zip(measured).forEach { (shot, size) ->
                canvas.drawText(shot.first, left.toFloat(), top + 21f, ink)
                canvas.drawBitmap(shot.second, null, Rect(left, top + head, left + size.first, top + head + size.second), smooth)
                left += size.first + gap
            }
            top += measured.maxOf { it.second } + head
        }
        write(file, sheet)
        shots.clear()
    }

    private fun beranda() {
        shot("beranda tanpa akun")
        put(vm, "update", UpdateState.Newer("0.6.0"))
        shot("versi baru")
        settings { it.copy(checkUpdates = false) }
        settle()
        check(nodes().none { "Versi 0.6.0 tersedia" in names(it) }) { "pemberitahuannya sudah dimatikan" }
        settings { it.copy(checkUpdates = true) }
        put(vm, "update", UpdateState.Unknown)
        settle()
        scroll(620)
        shot("digulung")
        vm.store.change { it.watched(Contoh.videos[6], 700, 2210, 1).watched(Contoh.videos[3], 3000, 3605, 2) }
        vm.go(Screen.OfTopic(Topic.MUSIC))
        shot("topik")
        vm.back()
        signIn()
        scroll(-500)
        shot("beranda akun")
        scroll(900)
        shot("beranda akun digulung")
        put(vm.akun, "state", AccountState.SignedOut)
        put(vm, "home", null)
        hidden<MutableMap<Topic, Load<Any>>>(vm, AppVm::class.java, "topics").putAll(Topic.entries.associateWith { Load.Failed(offline = true) })
        vm.back()
        shot("memuat ulang")
        val until = System.currentTimeMillis() + 20_000
        while (vm.homeFailed == null && System.currentTimeMillis() < until) settle(160)
        shot("tanpa internet")
    }

    private fun cari() {
        vm.select(Tab.SEARCH)
        shot("cari kosong")
        for (text in listOf("kereta malam", "resep soto lamongan", "belajar rust")) vm.store.change { it.searched(text) }
        shot("yang pernah dicari")
        put(vm, "typed", "kereta")
        put(vm, "suggestions", listOf("kereta api", "kereta malam jakarta surabaya", "kereta cepat", "kereta uap", "kereta anak"))
        shot("saran")
        put(vm, "suggestions", emptyList<String>())
        val found = Contoh.search.copy(shorts = Contoh.search.shorts + Contoh.search.shorts)
        put(vm, "search", SearchView("kereta", Filter.ALL, Load.Ready(found), Stretch.of(found.feed)))
        shot("hasil")
        scroll(1_250)
        shot("hasil digulung")
        hidden<MutableMap<String, ChannelView>>(vm, AppVm::class.java, "channels")["UCJalanRel"] = ChannelView(Load.Ready(Contoh.channelPage))
        vm.openChannel("UCJalanRel", "Jalan Rel")
        shot("kanal")
        vm.toggle(Mark.Following(Contoh.channelPage.channel))
        shot("kanal dilanggani")
        press("Beri tahu video baru dari Jalan Rel")
        check(vm.settings.rings("UCJalanRel") && !vm.settings.notify)
        shot("lonceng menyala", 300)
        hidden<MutableMap<String, PlaylistView>>(vm, AppVm::class.java, "playlists")[Contoh.playlists[2].id] =
            PlaylistView(Load.Ready(Contoh.playlistPage), Stretch.of(Contoh.playlistPage.feed))
        vm.openPlaylist(Contoh.playlists[2])
        shot("playlist")
        put(vm, "search", SearchView("zzz", Filter.ALL, Load.Ready(Contoh.search.copy(feed = Feed(), shorts = emptyList()))))
        vm.back()
        vm.back()
        shot("tidak ada hasil")
        put(vm, "search", SearchView("kereta", Filter.VIDEOS, Load.Loading))
        shot("mencari")
    }

    private fun tonton() {
        open()
        shot("baru dibuka")
        await("Tampilkan kendali")
        shot("kendali hilang")
        press("Selengkapnya")
        shot("deskripsi")
        press("Ringkas")
        scroll(300)
        shot("video terkait")
        read(comments = talk)
        press("Komentar")
        shot("komentar")
        pinch(200 to 130, 90, 104)
        // Dua jari yang hampir tidak bergerak bukan cubitan, dan merapat di sini tidak mengecilkan apa pun.
        pinch(200 to 130, 160, 162)
        pinch(200 to 130, 260, 120)
        check(!vm.watch.fullscreen && stage() == Stage.FULL) { "cubitan yang tidak berarti mengubah halamannya" }
        pinch(200 to 130, 90, 180) { shot("dicubit keluar", 100) }
        check(vm.watch.fullscreen) { "cubitan di halaman biasa tidak membuka layar penuh" }
        vm.watch.showFullscreen(false)
        settle()
        vm.watch.shrink()
        shot("video kecil")
        drag(300 to 740, 170 to 330)
        shot("video kecil digeser")

        // Ketukan tetap mengenai kendali yang tampil setelah videonya berganti.
        for (next in listOf(video, Contoh.videos[2])) {
            open(next)
            await("Tampilkan kendali")
            // Tombol yang masih memudar masih bisa ditekan.
            settle()
            tap(200 to 130)
            await("Sembunyikan kendali")
        }
    }

    private fun stage(): Stage = vm.watch.stage(vm.hub.state.value)

    /** Timer tidur [minutes] menit yang sisanya tinggal [seconds] detik. */
    private fun sleep(minutes: Int, seconds: Int) {
        PlayNotes.sleep.value = Sleep.After(minutes, SystemClock.elapsedRealtime() + seconds * 1000L)
    }

    private fun setelan() {
        open(state = playing().copy(playing = false, wanted = false))
        press("Setelan video")
        shot("setelan")
        press("Kualitas")
        shot("kualitas")
        vm.watch.panel = Panel.SPEED
        shot("kecepatan")
        settings { it.copy(captions = true, quality = 480, rate = 1.25f, sound = SoundChoice("en", "Inggris")) }
        vm.watch.panel = Panel.CAPTIONS
        shot("subtitle")
        vm.watch.panel = Panel.MAIN
        shot("setelan lain")
        press("Audio")
        shot("audio")
        press("Spanyol (Amerika Latin)")
        check(vm.settings.sound == SoundChoice("es-419.10", "Spanyol (Amerika Latin)") && vm.watch.panel == null)
        press("Setelan video")
        press("Subtitle")
        press("Tampilan")
        shot("tampilan subtitle")
        for (choice in listOf("Ukuran: Sangat besar", "Warna: Kuning", "Latar: Tidak ada", "Tepi huruf: Garis")) press(choice)
        shot("tampilan lain")
        press("Kembalikan seperti semula")
        check(vm.settings.captionLook == CaptionLook())
        press("Kembali ke subtitle")
        check(vm.watch.panel == Panel.CAPTIONS)
        press("Kembali ke setelan video")
        press("Timer tidur")
        shot("timer tidur mati")
        press("30 menit")
        check(vm.watch.panel == null)
        sleep(30, 1_772)
        play(playing().copy(playing = false, wanted = false, repeat = true), time(251))
        shot("diulang, timer tidur")
        press("Berhenti mengulang")
        shot("tidak diulang lagi", 300)
        press("Setelan video")
        press("Ulangi video")
        shot("setelan, timer tidur")
        press("Timer tidur")
        shot("30 menit dipilih")
        press("Akhir video ini")
        PlayNotes.sleep.value = Sleep.EndOfVideo
        shot("sampai akhir video")
        press("Timer tidur: berhenti di akhir video ini")
        shot("akhir video dipilih")
        press("Kembali ke setelan video")
        check(nodes().any { "Akhir video" in names(it) })
    }

    private fun cues(video: Video) {
        val map = hidden<MutableMap<String, Load<List<Cue>>>>(vm.watch, Tontonan::class.java, "cues")
        for (track in 0..1) map["${video.id}/$track"] = Load.Ready(listOf(Cue(0.0, 9_999.0, "Keretanya berangkat pukul sembilan malam,"), Cue(1.0, 9_999.0, "dan tiba saat matahari terbit.")))
    }

    private fun tontonLain() {
        // Baru diketuk, belum dijawab pemutar.
        vm.open(Contoh.videos[2])
        shot("menunggu")
        play(PlayState(), PlayTime())
        open(state = playing().copy(playing = false, wanted = false, hasPrevious = true), at = 1430)
        PlayNotes.finished.value = video.id
        PlayNotes.countdown.value = Countdown(Contoh.recommended[9], SystemClock.elapsedRealtime() + 6_000)
        shot("hitungan mundur")
        PlayNotes.countdown.value = null
        shot("selesai")
        PlayNotes.finished.value = null
        val failed = refusal(video.id, EngineError("unplayable", "Video ini tidak tersedia", "UNPLAYABLE"))
        PlayNotes.failure.value = failed
        watch(WatchView(Load.Ready(Contoh.details(video).copy(forKids = true, comments = null, chapters = emptyList()))))
        shot("video anak-anak")
        PlayNotes.failure.value = Failed(video.id, failed.title, OFFLINE, offline = true)
        watch(WatchView(Load.Failed(offline = true)))
        shot("gagal, tanpa internet")
        PlayNotes.failure.value = null
        val short = Contoh.shorts[1]
        open(short, playing(short).copy(aspect = PlayState.TALL))
        shot("Shorts di playlist")
        val live = Contoh.live[0]
        open(live, playing(live).copy(live = true))
        play(playing(live).copy(live = true), PlayTime(3_000_000, 3_010_000, 3_600_000, behind = true))
        shot("siaran langsung")
        val queue = Contoh.recommended.take(6).map { Queued(it, false) }
        open(queue[2].video, playing(queue[2].video).copy(queue = queue, index = 2, playlist = "Kereta dari Ujung ke Ujung", hasPrevious = true), at = 40)
        press("Tampilkan isi antrean")
        scroll(180)
        shot("playlist")
        settings { it.copy(captions = true) }
        cues(video)
        open()
        shot("subtitle")
        await("Tampilkan kendali")
        shot("kendali hilang")
        settings { it.copy(captionLook = CaptionLook(CaptionSize.LARGE, CaptionInk.PINK, CaptionBacking.THIN, CaptionEdge.SHADOW, CaptionSpot.TOP)) }
        shot("subtitle di atas")
        press("Tampilkan kendali")
        shot("subtitle di bawah tombol")
    }

    private fun penuh() {
        settings { it.copy(captions = true) }
        cues(video)
        open()
        vm.watch.showFullscreen(true)
        shot("layar penuh")
        pinch(430 to 200, 100, 126) { shot("baru dicubit", 100) }
        check(!vm.settings.fill && vm.watch.fullscreen) { "cubitannya belum cukup jauh" }
        pinch(430 to 200, 100, 180) { shot("dicubit keluar", 100) }
        check(vm.settings.fill) { "gambarnya tidak memenuhi layar" }
        press("Tampilkan kendali")
        shot("memenuhi layar", 1_200)
        pinch(430 to 200, 300, 200) { shot("dicubit ke dalam", 100) }
        check(!vm.settings.fill && vm.watch.fullscreen) { "gambarnya tidak utuh lagi" }
        shot("gambar utuh", 100)
        pinch(430 to 200, 300, 200) { shot("dicubit lagi", 100) }
        check(!vm.watch.fullscreen && stage() == Stage.FULL) { "cubitan ke dalam tidak menutup layar penuh" }
        vm.watch.showFullscreen(true)
        settle()
        press("Tampilkan kendali")
        settle()
        await("Tampilkan kendali")
        shot("kendali hilang")
        press("Tampilkan kendali")
        sleep(120, 7_172)
        play(playing().copy(repeat = true), time(251))
        shot("diulang, timer tidur")
        PlayNotes.sleep.value = null
        play(playing(), time(251))
        vm.watch.panel = Panel.QUALITY
        shot("kualitas")
        vm.watch.panel = Panel.LOOK
        settings { it.copy(captionLook = CaptionLook(CaptionSize.HUGE, backing = CaptionBacking.NONE, edge = CaptionEdge.OUTLINE)) }
        shot("tampilan subtitle")
        vm.watch.panel = null
        shot("subtitle bergaris")
        settings { it.copy(captionLook = CaptionLook(spot = CaptionSpot.TOP)) }
        shot("subtitle di atas")
        PlayNotes.finished.value = video.id
        PlayNotes.countdown.value = Countdown(Contoh.recommended[9], SystemClock.elapsedRealtime() + 6_000)
        play(playing().copy(playing = false, wanted = false), time(1437))
        shot("hitungan mundur")
        PlayNotes.countdown.value = null
        PlayNotes.finished.value = null
        open()
        vm.watch.showFullscreen(false)
        shot("mendatar biasa")
        vm.watch.shrink()
        shot("mendatar, video kecil")
    }

    /** Deretan Shorts yang sedang berjalan, yang ke-[index] yang tampil. */
    private fun reel(index: Int = 1) = playing(Contoh.shorts[index]).copy(
        queue = Contoh.shorts.map { Queued(it, false) },
        index = index,
        deck = true,
        aspect = PlayState.TALL,
        hasPrevious = index > 0,
    )

    private fun openReel(state: PlayState = reel()) {
        for (short in Contoh.shorts) {
            read(short, talk)
            Openings.put(Contoh.opened(short))
        }
        play(state, PlayTime(9_000, 14_000, 23_000))
        vm.watch.expand()
        settle()
    }

    private fun shorts() {
        vm.watch.browse()
        shot("dicari")
        await("Coba lagi")
        shot("tanpa internet")
        vm.shorts(Contoh.shorts, 1)
        shot("baru diketuk")
        openReel()
        shot("Shorts")
        sleep(30, 1_772)
        shot("timer tidur")
        press("Setelan video")
        shot("setelan")
        press("Timer tidur")
        check(nodes().none { "Akhir video ini" in names(it) })
        vm.watch.panel = Panel.MAIN
        settle()
        check(nodes().any { "Timer tidur" in names(it) } && nodes().none { "Ulangi video" in names(it) }) { "Shorts selalu diulang" }
        vm.watch.panel = null
        PlayNotes.sleep.value = null
        settle()
        hold(200 to 620, 200 to 330) { shot("digeser", 200) }
        openReel(reel(2).copy(drawn = false))
        shot("berikutnya dimuat", 1_200)
        openReel(reel(1).copy(playing = false, wanted = false))
        vm.toggle(Mark.Liked(Contoh.shorts[1]))
        vm.toggle(Mark.Later(Contoh.shorts[1]))
        vm.toggle(Mark.Following(Contoh.channel("Kisah Kota")))
        shot("dijeda, disukai")
        openReel()
        hold(90 to 806, 250 to 806) { shot("garis waktu ditarik", 200) }
        // Tandanya juga tampil di Shorts yang sudah pernah disentuh, lalu ditinggalkan.
        for (index in listOf(1, 2, 1)) {
            openReel(reel(index))
            hold(200 to 400, 200 to 400) {
                settle(300)
                check(nodes().any { "Kecepatan 2x" in names(it) }) { "tidak ada tanda dipercepat di Shorts ke-$index" }
            }
        }
        settings { it.copy(captions = true) }
        for (short in Contoh.shorts) cues(short)
        shot("subtitle")
        settings { it.copy(captions = false) }
        vm.watch.sheet = Sheet.COMMENTS
        shot("komentar", 1_200)
        vm.watch.sheet = Sheet.ABOUT
        shot("deskripsi")
        vm.watch.sheet = null
        settle()
        PlayNotes.failure.value = refusal(Contoh.shorts[1].id, EngineError("unplayable", "Video ini tidak tersedia", "UNPLAYABLE"))
        shot("gagal")
        PlayNotes.failure.value = null
        vm.say("Disimpan di Tonton nanti")
        shot("pesan singkat", 300)
        vm.watch.shrink()
        shot("video kecil")
    }

    private fun shortsLebar() {
        settings { it.copy(captions = true) }
        for (short in Contoh.shorts) cues(short)
        openReel()
        shot("Shorts")
        vm.watch.sheet = Sheet.COMMENTS
        shot("komentar", 1_200)
    }

    private fun koleksi() {
        vm.select(Tab.FOLLOWING)
        shot("langganan kosong")
        vm.select(Tab.LIBRARY)
        shot("koleksi kosong")
        for (video in Contoh.recommended.take(8)) vm.store.change { it.watched(video, 300, video.seconds ?: 0, 1) }
        for (video in Contoh.recommended.subList(8, 14)) vm.store.mark(Mark.Later(video), true)
        for (video in Contoh.recommended.subList(2, 6)) vm.store.mark(Mark.Liked(video), true)
        for (playlist in Contoh.playlists) vm.store.mark(Mark.Saved(playlist), true)
        for (channel in Contoh.channels) vm.store.mark(Mark.Following(channel), true)
        vm.store.change { it.copy(lists = it.lists.copy(latest = Contoh.lists.latest, latestAt = AppVm.now())) }
        shot("koleksi")
        for (kept in listOf(Kept.HISTORY, Kept.PLAYLISTS, Kept.CHANNELS)) {
            vm.go(Screen.OfList(kept))
            shot(kept.title)
            vm.back()
        }
        vm.select(Tab.FOLLOWING)
        shot("langganan")
        press("Beri tahu video baru")
        check(vm.settings.notify)
        settle(1_200)
        vm.select(Tab.LIBRARY)
        for (count in listOf(12, 3)) {
            vm.store.note { it.copy(unseen = Contoh.lists.latest.filter { video -> video.owner.id in it.memory }.let { found -> List(count) { at -> found[at % found.size] } }) }
            settle()
            check(nodes().any { "$count video baru" in names(it) }) { "tidak ada hitungan $count video baru" }
            shot(if (count > 9) "banyak video baru" else "tiga video baru")
        }
        vm.select(Tab.FOLLOWING)
        shot("diberitahukan")
        check(vm.news.unseen.isEmpty() && vm.news.listed == vm.uploads.map { it.id }.toSet()) { "yang sudah dilihat masih dihitung" }
        vm.say("Disimpan di Tonton nanti")
        shot("pesan singkat", 300)
    }

    private fun akun() {
        vm.select(Tab.LIBRARY)
        signIn()
        shot("koleksi akun")
        for (kept in listOf(Kept.PLAYLISTS, Kept.CHANNELS)) {
            vm.go(Screen.OfList(kept))
            shot(kept.title)
            vm.back()
        }
        vm.select(Tab.FOLLOWING)
        shot("langganan akun")
        scroll(1_300)
        shot("digulung")
        put(vm.akun, "state", AccountState.Checking)
        vm.openSettings(Bagian.ACCOUNT)
        shot("memeriksa sesi")
        put(vm.akun, "state", AccountState.Failed("Google menerima masuknya, tetapi YouTube tidak mengenali sesinya. Coba masuk sekali lagi."))
        shot("masuk gagal")
        put(vm, "signingIn", true)
        shot("halaman masuk")
    }

    /** Tombol kembali HP-nya. */
    private fun back() {
        controller.get().onBackPressedDispatcher.onBackPressed()
        settle(500)
    }

    private fun shows(label: String) = nodes().any { label in names(it) }

    /** Lembar Pengaturan di HP, dibuka dan ditutup dengan semua caranya. */
    private fun pengaturan() {
        vm.store.change { it.watched(Contoh.videos[6], 700, 2210, 1).watched(Contoh.videos[3], 3000, 3605, 2).searched("kereta malam") }
        press("Pengaturan dan akun")
        check(!shows("Shorts")) { "halaman di balik Pengaturan tidak boleh ikut dibacakan" }
        shot("daftar bagian")
        press("Akun Google")
        shot("akun")
        back()
        check(vm.inSettings && vm.section == null) { "tombol kembali menuju daftarnya dulu" }
        press("Pemutaran")
        shot("pemutaran")
        press("720p")
        press("Indonesia")
        check(vm.settings.quality == 720 && vm.settings.sound == SoundChoice("id", "Indonesia"))
        scroll(900)
        shot("pemutaran digulung")
        press("Kembali ke daftar pengaturan")
        press("Subtitle")
        shot("subtitle")
        settings { it.copy(captionLook = CaptionLook(CaptionSize.LARGE, CaptionInk.YELLOW, CaptionBacking.NONE, CaptionEdge.OUTLINE)) }
        scroll(400)
        shot("subtitle lain")
        press("Kembalikan seperti semula")
        check(vm.settings.captionLook == CaptionLook())
        back()
        press("Notifikasi")
        shot("notifikasi")
        val notices = shadowOf(controller.get().getSystemService(NotificationManager::class.java))
        notices.setNotificationsEnabled(false)
        press("Beri tahu video baru")
        check(vm.settings.notify)
        shot("dimatikan di HP", 300)
        notices.setNotificationsEnabled(true)
        back()
        press("Data")
        shot("data")
        press("Hapus riwayat pencarian")
        check(vm.library.searches.isEmpty())
        press("Hapus riwayat tontonan")
        check(vm.library.history.size == 2) { "riwayat tontonan baru dihapus setelah ditanya" }
        (ShadowDialog.getLatestDialog() as ComponentDialog).onBackPressedDispatcher.onBackPressed()
        settle()
        back()
        press("Tentang")
        settings { it.copy(updateChecked = AppVm.now() - 3 * 3600) }
        shot("tentang")
        for (state in listOf(UpdateState.Latest, UpdateState.Failed, UpdateState.Newer("0.6.0"))) {
            put(vm, "update", state)
            settle()
            val button = if (state is UpdateState.Newer) "Buka halaman unduhan" else "Cek lagi"
            check(shows(button)) { "$state: tidak ada tombol \"$button\"" }
        }
        shot("versi baru")
        back()
        shot("daftar setelah diubah")
        type("Cari pengaturan", "dub")
        shot("dicari")
        press("Bahasa audio")
        check(vm.section == Bagian.PLAYBACK)
        shot("yang dicari menyala", 300)
        back()
        type("Cari pengaturan", "kulkas")
        shot("tidak ketemu")
        back()
        check(vm.inSettings && shows("Akun Google")) { "kolom carinya dikosongkan dulu" }
        back()
        check(!vm.inSettings && shows("Shorts"))

        vm.openSettings()
        settle()
        drag(200 to 30, 200 to 420)
        check(!vm.inSettings) { "lembarnya ditarik ke bawah" }
        vm.openSettings(Bagian.DATA)
        settle()
        vm.showUploads()
        check(!vm.inSettings) { "notifikasi video baru membuka halamannya" }
        play(playing(), time(251))
        settle()
        press("Pengaturan dan akun")
        check(vm.inSettings && vm.section == null) { "selalu mulai dari daftarnya" }
        vm.watch.expand()
        settle()
        check(!vm.inSettings) { "video yang dibuka dari luar tidak tertutup Pengaturan" }
    }

    private fun pengaturanLebar() {
        press("Pengaturan dan akun")
        shot("akun")
        signIn()
        shot("sudah masuk")
        press("Subtitle")
        shot("subtitle")
        type("Cari pengaturan", "versi")
        press("Beri tahu kalau ada versi baru")
        check(vm.section == Bagian.ABOUT)
        shot("dicari", 300)
        back()
        check(vm.inSettings && shows("Pemutaran")) { "kolom carinya dikosongkan dulu" }
        back()
        check(!vm.inSettings)
        vm.openSettings(Bagian.PLAYBACK)
        settle()
        tap(550 to 300)
        check(vm.inSettings) { "ketukan di jendelanya tidak menembus" }
        tap(30 to 300)
        check(!vm.inSettings) { "ketukan di luarnya menutup" }
    }

    private fun tablet() {
        shot("beranda")
        read(comments = talk)
        Openings.put(Contoh.opened(video))
        play(playing(), time(251))
        vm.watch.expand()
        shot("tonton dua kolom")
        scroll(300)
        shot("komentar")
        vm.watch.shrink()
        vm.select(Tab.LIBRARY)
        shot("koleksi, video kecil")
    }

    private fun gambarKecil() {
        settings { it.copy(captions = true) }
        cues(video)
        open()
        inPicture = true
        shot("gambar kecil")
        settings { it.copy(captionLook = CaptionLook(CaptionSize.SMALL, CaptionInk.GREEN, spot = CaptionSpot.TOP)) }
        shot("subtitle kecil di atas")
    }

    private fun sempit() {
        shot("beranda")
        vm.openSettings()
        shot("pengaturan")
        vm.openSection(Bagian.CAPTIONS)
        shot("subtitle di pengaturan")
        vm.closeSettings()
        open()
        shot("tonton")
        sleep(120, 7_172)
        play(playing().copy(repeat = true), time(251))
        shot("diulang, timer tidur")
        PlayNotes.sleep.value = null
        vm.watch.shrink()
        shot("video kecil")
        vm.watch.expand()
        settle()
        press("Setelan video")
        shot("setelan")
        vm.watch.panel = Panel.LOOK
        shot("tampilan subtitle")
        val failed = refusal(video.id, EngineError("unplayable", "Login untuk mengonfirmasi usia", "LOGIN_REQUIRED"))
        vm.watch.panel = null
        PlayNotes.failure.value = failed
        shot("gagal")
        PlayNotes.failure.value = null
        PlayNotes.finished.value = video.id
        PlayNotes.countdown.value = Countdown(Contoh.recommended[2], SystemClock.elapsedRealtime() + 6_000)
        play(playing().copy(playing = false, wanted = false), time(1437))
        shot("hitungan mundur")
        PlayNotes.finished.value = null
        PlayNotes.countdown.value = null
        settings { it.copy(captions = true) }
        for (short in Contoh.shorts) cues(short)
        openReel()
        shot("Shorts")
    }

    private fun ikon() {
        val app = controller.get()
        val launcher = app.getDrawable(R.mipmap.ic_launcher) as AdaptiveIconDrawable
        // Lapisan satu warnanya, diwarnai seperti ikon bertema di Android 13 ke atas.
        val themed = AdaptiveIconDrawable(ColorDrawable(0xFFD6E3FF.toInt()), launcher.monochrome!!.mutate().apply { setTint(0xFF1B3A6B.toInt()) })
        val notice = app.getDrawable(R.drawable.ic_notif)!!
        controller.get().setContent {
            FlowRow(Modifier.background(ComposeColor(0xFF10101C)).fillMaxSize().padding(8.dp)) {
                for ((drawable, side) in listOf(launcher to 120, themed to 120, launcher to 48, themed to 48, notice to 72, notice to 24)) {
                    val pixels = (side * app.resources.displayMetrics.density).roundToInt()
                    val picture = drawable.toBitmap(pixels, pixels).asImageBitmap()
                    Image(picture, contentDescription = null, modifier = Modifier.padding(6.dp).size(side.dp))
                }
                for ((index, icon) in Ikon.all.withIndex()) {
                    Column(Modifier.width(74.dp).padding(3.dp), horizontalAlignment = Alignment.CenterHorizontally) {
                        Icon(icon, contentDescription = null, tint = ComposeColor.White, modifier = Modifier.size(50.dp))
                        BasicText("${index + 1} ${icon.name}", maxLines = 1, style = TextStyle(ComposeColor.LightGray, 10.sp))
                    }
                }
            }
        }
        shot("ikon")
    }

    /** Layar untuk situs unduhan, satu PNG per layar, dengan film terbuka Blender. */
    private fun situs() {
        fun text(name: String) = File(System.getProperty("potretFilm")!!, name).readText()
        val films = Json.videos(JSONArray(text("film.json")))
        fun film(start: String) = films.first { it.title.startsWith(start) }
        fun items(videos: List<Video>) = Feed(videos.map(Item::OfVideo))
        fun running(film: Video) = playing(film).copy(queue = films.map { Queued(it, false) }, index = films.indexOf(film), quality = 1080)

        vm.store.change { Store.library(JSONObject(text("koleksi.json"))) }
        // Berandanya disusun ulang setiap kali jawaban sebuah topik datang.
        while (hidden<State<Set<Topic>>>(vm, AppVm::class.java, "asking\$delegate").value.isNotEmpty()) settle(160)
        val none = emptyList<Video>()
        put(vm, "home", HomeParts(films.take(5), films.drop(5), none, none, none, none, none, none, emptyList()))
        write("hp-beranda", screen())
        vm.select(Tab.LIBRARY)
        write("hp-koleksi", screen())

        val details = Json.details(JSONObject(text("keterangan.json")))
        val watched = films.first { it.title == details.title }
        watch(WatchView(Load.Ready(details), Stretch.of(items(details.related))), watched)
        Openings.put(Contoh.opened(watched))
        play(running(watched), time(74, watched))
        vm.watch.expand()
        write("hp-tonton", screen())

        val small = film("Big Buck")
        play(running(small), time(238, small))
        vm.watch.shrink()
        vm.select(Tab.SEARCH)
        val found = SearchPage(items(listOf("Spring", "WING", "CHARGE", "Sprite", "SINGULARITY").map(::film)), none, null)
        put(vm, "typed", "film blender")
        put(vm, "search", SearchView("film blender", Filter.ALL, Load.Ready(found), Stretch.of(found.feed)))
        write("hp-video-kecil", screen())
    }

    private fun nodes(): List<SemanticsNode> = root()!!.semanticsOwner.getAllSemanticsNodes(mergingEnabled = true)

    private fun names(node: SemanticsNode): List<String> =
        node.config.getOrNull(SemanticsProperties.ContentDescription).orEmpty() +
            node.config.getOrNull(SemanticsProperties.Text).orEmpty().map { it.text } +
            listOfNotNull(node.config.getOrNull(SemanticsActions.OnClick)?.label)

    private fun find(label: String, action: SemanticsPropertyKey<*>): SemanticsNode {
        val able = nodes().filter { action in it.config }
        return able.firstOrNull { label in names(it) } ?: error("tidak ada \"$label\" di antara ${able.map(::names)}")
    }

    private fun press(label: String) {
        find(label, SemanticsActions.OnClick).config[SemanticsActions.OnClick].action!!.invoke()
        settle(400)
    }

    /** Menunggu sampai [label] ada di layar. Sebagian jeda di aplikasi memakai jam sungguhan. */
    private fun await(label: String) {
        val until = System.currentTimeMillis() + 20_000
        while (nodes().none { SemanticsActions.OnClick in it.config && label in names(it) }) {
            check(System.currentTimeMillis() < until) { "\"$label\" tidak muncul di antara ${nodes().filter { SemanticsActions.OnClick in it.config }.map(::names)}" }
            settle(160)
            Thread.sleep(40)
        }
    }

    @Suppress("unused")
    private fun type(label: String, text: String) {
        find(label, SemanticsActions.SetText).config[SemanticsActions.SetText].action!!.invoke(AnnotatedString(text))
        settle(200)
    }

    /** Menggulung daftar tegak paling kiri yang paling besar sejauh [distance] dp. */
    private fun scroll(distance: Int) {
        val list = nodes().filter { SemanticsActions.ScrollBy in it.config && SemanticsProperties.VerticalScrollAxisRange in it.config }
            .filter { it.positionInRoot.x < 100 }
            .maxByOrNull { it.size.width.toLong() * it.size.height } ?: error("tidak ada yang bisa digulung")
        list.config[SemanticsActions.ScrollBy].action!!.invoke(0f, distance * controller.get().resources.displayMetrics.density)
        settle(400)
    }

    /** Menggulung sampai [label] ada di bagian atas layar. */
    private fun scrollTo(label: String) {
        val height = controller.get().window.decorView.height
        repeat(40) {
            if (nodes().any { node -> label in names(node) && node.positionInRoot.y in 0f..height * 0.5f }) return
            scroll(120)
        }
        error("\"$label\" tidak ditemukan sampai ujung halamannya")
    }

    /** Menyeret dari [from] ke [to], dalam dp, lalu berhenti sebentar sebelum diangkat. */
    private fun drag(from: Pair<Int, Int>, to: Pair<Int, Int>) = hold(from, to) {}

    /** Mengirim satu sentuhan di ([x], [y]) dp, dari jari yang menempel sejak [start]. */
    private fun send(start: Long, action: Int, x: Float, y: Float) {
        val density = controller.get().resources.displayMetrics.density
        val event = MotionEvent.obtain(start, SystemClock.uptimeMillis(), action, x * density, y * density, 0)
        controller.get().window.decorView.dispatchTouchEvent(event)
        event.recycle()
        settle(16)
    }

    private fun tap(spot: Pair<Int, Int>) {
        val start = SystemClock.uptimeMillis()
        for (action in listOf(MotionEvent.ACTION_DOWN, MotionEvent.ACTION_UP)) send(start, action, spot.first.toFloat(), spot.second.toFloat())
        settle(400)
    }

    /** Sama dengan [drag], dengan [during] selama jarinya masih menempel di [to]. */
    private fun hold(from: Pair<Int, Int>, to: Pair<Int, Int>, during: () -> Unit) {
        val start = SystemClock.uptimeMillis()
        fun touch(action: Int, share: Float) =
            send(start, action, from.first + (to.first - from.first) * share, from.second + (to.second - from.second) * share)
        touch(MotionEvent.ACTION_DOWN, 0f)
        for (step in 1..12) touch(MotionEvent.ACTION_MOVE, step / 12f)
        repeat(8) { touch(MotionEvent.ACTION_MOVE, 1f) }
        during()
        touch(MotionEvent.ACTION_UP, 1f)
        settle(500)
    }

    /**
     * Mencubit dengan dua jari di kiri dan kanan [middle], yang jaraknya berubah dari [from] ke [to] dp.
     * [during] dijalankan selama kedua jarinya masih menempel.
     */
    private fun pinch(middle: Pair<Int, Int>, from: Int, to: Int, during: () -> Unit = {}) {
        val start = SystemClock.uptimeMillis()
        val density = controller.get().resources.displayMetrics.density
        fun touch(action: Int, gap: Float, fingers: Int = 2) {
            val properties = Array(fingers) { finger -> MotionEvent.PointerProperties().apply { id = finger } }
            val spots = Array(fingers) { finger ->
                MotionEvent.PointerCoords().apply {
                    x = (middle.first + gap * (finger - 0.5f)) * density
                    y = middle.second * density
                    pressure = 1f
                }
            }
            val event = MotionEvent.obtain(start, SystemClock.uptimeMillis(), action, fingers, properties, spots, 0, 0, 1f, 1f, 0, 0, InputDevice.SOURCE_TOUCHSCREEN, 0)
            controller.get().window.decorView.dispatchTouchEvent(event)
            event.recycle()
            settle(16)
        }
        val second = 1 shl MotionEvent.ACTION_POINTER_INDEX_SHIFT
        touch(MotionEvent.ACTION_DOWN, from.toFloat(), 1)
        touch(MotionEvent.ACTION_POINTER_DOWN or second, from.toFloat())
        for (step in 1..12) touch(MotionEvent.ACTION_MOVE, from + (to - from) * step / 12f)
        during()
        touch(MotionEvent.ACTION_POINTER_UP or second, to.toFloat())
        touch(MotionEvent.ACTION_UP, to.toFloat(), 1)
        settle(500)
    }

    private companion object {
        const val PHONE = "w400dp-h860dp-xhdpi"
    }
}
