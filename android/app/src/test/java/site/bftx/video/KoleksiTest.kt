package site.bftx.video

import java.io.File
import java.util.concurrent.TimeUnit
import kotlin.io.path.createTempDirectory
import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import site.bftx.video.data.Broadcast
import site.bftx.video.data.CaptionBacking
import site.bftx.video.data.CaptionEdge
import site.bftx.video.data.CaptionInk
import site.bftx.video.data.CaptionLook
import site.bftx.video.data.CaptionSize
import site.bftx.video.data.CaptionSpot
import site.bftx.video.data.Channel
import site.bftx.video.data.Json
import site.bftx.video.data.Leaving
import site.bftx.video.data.Library
import site.bftx.video.data.Link
import site.bftx.video.data.Lists
import site.bftx.video.data.Mark
import site.bftx.video.data.MiniPlace
import site.bftx.video.data.Owner
import site.bftx.video.data.Playlist
import site.bftx.video.data.Settings
import site.bftx.video.data.Uploads
import site.bftx.video.data.SoundChoice
import site.bftx.video.data.Store
import site.bftx.video.data.Video
import site.bftx.video.data.relative
import site.bftx.video.data.shortCount
import site.bftx.video.data.shortViews

/** Koleksi, pengaturan, dan bentuk JSON-nya. Aturannya sama dengan versi Windows. */
class KoleksiTest {
    private fun video(id: String) = Video(id, "Video $id", Owner("Kanal", "UCa"), 600)

    private fun ids(videos: List<Video>) = videos.joinToString(" ") { it.id }

    @Test
    fun `riwayat mengingat sampai mana tiap video ditonton`() {
        var library = Library()
            .watched(video("a"), 30, 600, 1)
            .watched(video("b"), 590, 600, 2)
            .watched(video("a"), 300, 600, 3)
        assertEquals("yang ditonton lagi pindah ke atas, tanpa kembar", "a b", ids(library.history.map { it.video }))
        assertEquals(0.5f, library.shares["a"])
        assertEquals(300, library.resume("a"))
        assertEquals("tinggal sepuluh detik berarti selesai", 1f, library.shares["b"])
        assertNull(library.resume("b"))
        assertNull(library.shares["c"])
        assertEquals(1, library.unfinished.size)

        // Baru dibuka sebentar, dan siaran langsung: tidak ada yang bisa dilanjutkan.
        library = library.watched(video("d"), 4, 600, 4).watched(video("e"), 0, 0, 5)
        assertNull(library.resume("d"))
        assertNull(library.resume("e"))

        library = library.forget("a")
        assertNull(library.shares["a"])
        repeat(Library.HISTORY_KEPT + 5) { library = library.watched(video("$it"), 1, 2, 6) }
        assertEquals(Library.HISTORY_KEPT, library.history.size)
    }

    @Test
    fun `anjuran bergantian asalnya dan melewati yang sudah ditonton`() {
        var library = Library()
            .rememberRelated("x", listOf(video("x1"), video("pendek").copy(short = true), video("x2"), video("sama")))
            .rememberRelated("y", listOf(video("y1"), video("sama"), video("y2")))
        assertEquals("y1 x1 sama x2 y2", ids(library.suggested(9)))
        assertEquals("y1 x1", ids(library.suggested(2)))
        library = library.watched(video("x1"), 1, 600, 1)
        assertEquals("y1 sama x2 y2", ids(library.suggested(9)))
        repeat(Library.PICKS_KEPT + 2) { library = library.rememberRelated("$it", listOf(video("z"))) }
        assertEquals(Library.PICKS_KEPT, library.picks.size)
        assertEquals("video tanpa anjuran tidak menggeser yang lain", library, library.rememberRelated("kosong", emptyList()))
    }

    @Test
    fun `langganan dan unggahan terbarunya`() {
        fun channel(id: String) = Channel(id, "Kanal $id", "foto")
        fun upload(id: String, owner: String, at: Int) = video(id).copy(owner = Owner("Kanal", owner), published = "@$at")
        var lists = Lists().with(Mark.Following(channel("UCa")), true).with(Mark.Following(channel("UCb")), true)
        assertTrue(lists.isFollowing("UCa"))
        val first = Uploads("UCa", listOf(upload("tengah", "UCa", 20), upload("lama", "UCa", 10)))
        lists = lists.withUploads(listOf(first, Uploads("UCb", listOf(upload("baru", "UCb", 30))), Uploads("UCx", listOf(upload("asing", "UCx", 40)))))
        assertEquals("kanal yang tidak dilanggani dilewati", "baru tengah lama", ids(lists.latest))
        assertEquals("fotonya dari daftar langganan", "foto", lists.latest[0].owner.avatar)

        // Umpan kanal kedua sedang rusak, jadi unggahannya yang terakhir dibiarkan.
        lists = lists.withUploads(listOf(Uploads("UCa", listOf(upload("terbaru", "UCa", 50), upload("tengah", "UCa", 20)))))
        assertEquals("terbaru baru tengah", ids(lists.latest))
        lists = lists.with(Mark.Following(channel("UCa")), false)
        assertEquals("unggahan kanal yang dilepas ikut hilang", "baru", ids(lists.latest))
    }

    @Test
    fun `daftar dan kata yang dicari`() {
        var lists = listOf("a", "b", "a").fold(Lists()) { now, id -> now.with(Mark.Later(video(id)), true) }
        assertEquals("yang sudah ada tidak pindah tempat", "b a", ids(lists.later))
        lists = lists.with(Mark.Later(video("a")), false).with(Mark.Later(video("a")), false)
        assertFalse(lists.isLater("a"))
        assertTrue(lists.isLater("b"))

        // Video yang sama di dua daftar berbeda tombolnya.
        val marks = listOf(Mark.Later(video("a")), Mark.Liked(video("a")), Mark.Following(Channel("UCa")), Mark.Saved(Playlist("PLa")))
        assertEquals(4, marks.map { it.kind }.toSet().size)
        lists = Lists()
        for (mark in marks) {
            assertFalse(lists.has(mark))
            lists = lists.with(mark, true)
            assertTrue(lists.has(mark))
        }
        assertEquals(listOf(1, 1, 1, 1), listOf(lists.later.size, lists.liked.size, lists.channels.size, lists.playlists.size))

        val library = listOf("satu", "dua", " SATU ", " ").fold(Library()) { now, text -> now.searched(text) }
        assertEquals(listOf("SATU", "dua"), library.searches)
    }

    /** Folder kosong baru, dihapus lagi setelah [use]. */
    private fun scratch(use: (File) -> Unit) {
        val folder = createTempDirectory("bftx-video-uji").toFile()
        try {
            use(folder)
        } finally {
            folder.deleteRecursively()
        }
    }

    /** Menunggu penulisan di utas lain selesai. */
    private fun Store.written() {
        flush()
        val writer = Store::class.java.getDeclaredField("writer").also { it.isAccessible = true }.get(this)
        (writer as java.util.concurrent.ExecutorService).submit {}.get(5, TimeUnit.SECONDS)
    }

    @Test
    fun `koleksi dan pengaturan bertahan di folder aplikasi`() = scratch { folder ->
        val store = Store(folder)
        assertEquals("belum ada berkas", Settings() to Library(), store.settings.value to store.library.value)
        store.update { it.copy(quality = 720, mobileCap = null, rate = 1.5f, captions = true, captionLanguage = "id", leaving = Leaving.SOUND, mini = MiniPlace(0.25f, 0f)) }
        val look = CaptionLook(CaptionSize.HUGE, CaptionInk.YELLOW, CaptionBacking.NONE, CaptionEdge.OUTLINE, CaptionSpot.TOP)
        store.update { it.copy(sound = SoundChoice("es-419.10", "Spanyol (Amerika Latin)"), captionLook = look) }
        store.update { it.copy(checkUpdates = false, updateChecked = 1_766_380_000, updateFound = "0.5.0") }
        store.change { it.watched(Contoh.videos[0], 30, 1437, 1).searched("kucing").rememberRelated("x", Contoh.videos.take(3)) }
        store.mark(Mark.Later(Contoh.videos[1]), true)
        store.mark(Mark.Following(Contoh.channel("Jalan Rel")), true)
        store.mark(Mark.Saved(Contoh.playlists[0]), true)
        store.written()

        val again = Store(folder)
        assertEquals(store.settings.value, again.settings.value)
        assertEquals(store.library.value, again.library.value)
        assertEquals("berkas sementaranya sudah diganti namanya", setOf(Store.LIBRARY, Store.SETTINGS), folder.list()!!.toSet())

        store.clearHistory()
        store.clearSearches()
        assertEquals(0, store.library.value.run { history.size + picks.size + searches.size })
        assertEquals("daftarnya tidak ikut terhapus", 1, store.library.value.lists.later.size)
    }

    @Test
    fun `berkas lama dan berkas rusak`() = scratch { folder ->
        // Isian yang hilang memakai nilai bawaan, isian yang tidak dikenal dilewati.
        File(folder, Store.SETTINGS).writeText("""{"autoplay": false, "tema": "gelap", "rate": 9}""")
        assertEquals(Settings(autoplay = false, rate = 2f), Store(folder).settings.value)
        File(folder, Store.SETTINGS).writeText("""{"mobileCap": null, "leaving": "entah"}""")
        assertEquals(Settings(mobileCap = null), Store(folder).settings.value)
        File(folder, Store.SETTINGS).writeText("""{"sound": {"name": "Indonesia"}, "captionLook": {"size": "large", "ink": "ungu"}}""")
        assertEquals(Settings(captionLook = CaptionLook(size = CaptionSize.LARGE)), Store(folder).settings.value)
        File(folder, Store.SETTINGS).writeText("""{"mini": [0.5]}""")
        assertEquals(Settings(mini = MiniPlace(0.5f, 1f)), Store(folder).settings.value)
        File(folder, Store.SETTINGS).writeText("""{"mini": [3, -1]}""")
        assertEquals(Settings(mini = MiniPlace(1f, 0f)), Store(folder).settings.value)

        // Berkas rusak disisihkan, tidak ditimpa.
        File(folder, Store.LIBRARY).writeText("{ bukan json")
        assertEquals(Library(), Store(folder).library.value)
        assertEquals("{ bukan json", File(folder, "${Store.LIBRARY}.rusak").readText())
        assertFalse(File(folder, Store.LIBRARY).exists())
    }

    @Test
    fun `koleksi dari versi Windows terbaca dan ditulis dengan bentuk yang sama`() {
        val windows = JSONObject(
            """{
                "history": [{"video": {"id": "a", "title": "Video a", "owner": {"name": "Kanal", "id": "UCa", "avatar": null}, "seconds": 600,
                    "views": "1,2 jt x ditonton", "published": "@1766380000", "broadcast": "No", "short": false}, "at": 5, "position": 30, "length": 600}],
                "later": [{"id": "b", "title": "Video b", "owner": {"name": "", "id": null, "avatar": null}, "seconds": null,
                    "views": null, "published": null, "broadcast": "Live", "short": false}],
                "liked": [],
                "channels": [{"id": "UCa", "name": "Kanal", "avatar": null, "subscribers": "310 rb subscriber", "handle": null, "about": null}],
                "playlists": [{"id": "PLa", "title": "Daftar", "owner": {"name": "Kanal", "id": "UCa", "avatar": null}, "size": "9 video", "thumbnail": null}],
                "latest": [], "latest_at": 1766380000,
                "picks": [{"from": "a", "videos": []}],
                "searches": ["kucing"]
            }""",
        )
        val library = Store.library(windows)
        assertEquals(30, library.resume("a"))
        assertEquals(Broadcast.LIVE, library.lists.later[0].broadcast)
        assertEquals(1_766_380_000L, library.lists.latestAt)
        assertEquals("310 rb subscriber", library.lists.channels[0].subscribers)
        assertEquals("isinya sama persis", plain(windows), plain(Store.libraryJson(library)))
    }

    /** JSON sebagai peta dan daftar biasa, supaya bisa dibandingkan. */
    private fun plain(value: Any?): Any? = when (value) {
        is JSONObject -> value.keys().asSequence().associateWith { plain(value.get(it)) }
        is JSONArray -> (0 until value.length()).map { plain(value.get(it)) }
        is Number -> value.toLong()
        JSONObject.NULL -> null
        else -> value
    }

    @Test
    fun `jawaban mesin yang kurang lengkap tetap terbaca`() {
        val shelves = JSONArray(
            """[{"title": "Rak", "items": [{"video": {"id": "a"}}, {"video": {}}, {"iklan": {}}, {"playlist": {"id": "PLa"}}, {"channel": {"id": "UCa"}}]},
                {"title": "Kosong", "items": []}]""",
        )
        assertEquals(listOf(3), Json.shelves(shelves).map { it.items.size })
        val details = Json.details(JSONObject("""{"title": "Judul", "channel": {"id": "", "name": "Kanal"}, "liked": null, "subscribed": true}"""))
        assertEquals("Kanal", details.channel.name)
        assertEquals(null to true, details.liked to details.subscribed)
        assertEquals(null to null, details.comments to details.commentCount)
        assertEquals("5,2 rb", Json.details(JSONObject("""{"title": "Judul", "comments": "kunci", "commentCount": "5,2 rb"}""")).commentCount)
        assertEquals("nama kanal yang kosong tetap ada pemiliknya", Owner("Lama"), Video("a", owner = Owner("Lama")).completed(details).owner)

        assertEquals(Link.ToVideo("a", 90), Json.link(JSONObject("""{"kind": "video", "id": "a", "start": 90}""")))
        val short = Json.link(JSONObject("""{"kind": "video", "id": "a", "start": null, "short": true}"""))
        assertEquals(Link.ToVideo("a", null, short = true), short)
        assertEquals("https://www.youtube.com/shorts/a", Video("a", short = true).address)
        assertEquals(Link.ToHandle("@kanal"), Json.link(JSONObject("""{"kind": "handle", "id": "@kanal"}""")))
        assertNull(Json.link(JSONObject("""{"kind": "entah", "id": "a"}""")))
    }

    @Test
    fun `alamat video tidak ikut tertulis di log`() {
        val opened = Contoh.opened(Contoh.videos[0]).copy(master = "https://rahasia.contoh/ip/203.0.113.7")
        assertFalse("203.0.113.7" in opened.toString())
    }

    @Test
    fun `angka dan umur ditulis dengan cara Indonesia`() {
        assertEquals(listOf("999", "1 rb", "1,5 rb", "12 rb", "1,2 jt", "23 jt", "1 M"), listOf(999L, 1_000, 1_540, 12_999, 1_240_000, 23_715_040, 1_000_000_000).map(::shortCount))
        assertEquals("23 jt x ditonton", shortViews("23.715.040 x ditonton"))
        assertEquals("847 x ditonton", shortViews("847 x ditonton"))
        assertEquals("Tidak ada penayangan", shortViews("Tidak ada penayangan"))

        val now = 1_766_380_000L
        val steps = listOf(20L, 90, 7_200, 3 * 86_400, 15 * 86_400, 70 * 86_400, 800 * 86_400)
        assertEquals(
            listOf("Baru saja", "1 menit lalu", "2 jam lalu", "3 hari lalu", "2 minggu lalu", "2 bulan lalu", "2 tahun lalu"),
            steps.map { relative(now - it, now) },
        )
        assertEquals("Mulai 2 jam lagi" to "Segera mulai", relative(now + 7_300, now) to relative(now + 5, now))
        assertEquals("3 hari lalu", video("a").copy(published = "@${now - 3 * 86_400}").age(now))
        assertEquals("9 tahun lalu", video("a").copy(published = "9 tahun lalu").age(now))
        assertNull(video("a").copy(published = "@bukan angka").age(now))
    }

    @Test
    fun `video dari tautan dilengkapi dari halaman tontonnya`() {
        val video = Contoh.videos[0]
        val bare = Video(video.id).completed(Contoh.details(video))
        assertEquals(video.title, bare.title)
        assertEquals("Jalan Rel", bare.owner.name)
        assertEquals("1,2 jt x ditonton \u00B7 3 minggu lalu", bare.facts)
        assertEquals("yang sudah terisi tidak diganti", "9 x ditonton", video.copy(views = "9 x ditonton").completed(Contoh.details(video)).views)
    }
}
