package site.bftx.video

import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.unit.IntRect
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import site.bftx.video.data.Chapter
import site.bftx.video.data.Feed
import site.bftx.video.data.Item
import site.bftx.video.data.Lists
import site.bftx.video.data.Shelf
import site.bftx.video.data.Topic
import site.bftx.video.data.Uploads
import site.bftx.video.data.Video
import site.bftx.video.play.PlayState
import site.bftx.video.play.Queued
import site.bftx.video.ui.Arah
import site.bftx.video.ui.Bagian
import site.bftx.video.ui.Bentuk
import site.bftx.video.ui.Cubit
import site.bftx.video.ui.HomeParts
import site.bftx.video.ui.Images
import site.bftx.video.ui.Pegangan
import site.bftx.video.ui.Pinch
import site.bftx.video.ui.Spot
import site.bftx.video.ui.Stream
import site.bftx.video.ui.Stretch
import site.bftx.video.ui.Tulisan
import site.bftx.video.ui.chapterAt
import site.bftx.video.ui.findSettings
import site.bftx.video.ui.miniSize
import site.bftx.video.ui.rateLabel
import site.bftx.video.ui.repliesLabel
import site.bftx.video.ui.retried

/** Aturan tampilan yang tidak butuh layar. */
class TampilanTest {
    private fun ids(videos: List<Video>) = videos.joinToString(" ") { it.id.removePrefix("video-") }

    @Test
    fun `beranda disusun dari semua topik`() {
        val home = HomeParts.arrange(Contoh.topics, emptyList())
        assertEquals("aaa01 Game-----01 Olahraga-01 Berita---01 aaa02", ids(home.hero))
        assertEquals("yang sudah tampil besar tidak diulang", "aaa03 aaa04 aaa05 aaa06 aaa07 aaa08", ids(home.clips))
        assertEquals("satu video dari tiap peristiwa", "Berita---01 Kabar----01", ids(home.news))
        assertEquals(5 to 4, home.games.size to home.shorts.size)
        assertEquals(3, home.live.size)
        assertEquals(Contoh.playlists, home.playlists)

        val picked = HomeParts.arrange(Contoh.topics, Contoh.recommended.takeLast(6))
        assertEquals("anjuran di urutan pertama", "bbb07", ids(picked.hero.take(1)))
        assertEquals("bbb08 bbb09 bbb10 bbb11 bbb12", ids(picked.suggested))

        val empty = HomeParts.arrange(emptyMap(), emptyList())
        assertTrue(empty.hero.isEmpty() && empty.clips.isEmpty() && empty.playlists.isEmpty())
    }

    @Test
    fun `siaran langsung dan Shorts tidak tampil besar`() {
        val live = Contoh.items(Contoh.live)
        val mixed = Shelf("Campuran", live + Contoh.items(Contoh.shorts) + Contoh.items(Contoh.videos.take(3)))
        val home = HomeParts.arrange(mapOf(Topic.MUSIC to listOf(mixed)), emptyList())
        assertEquals("aaa01 aaa02", ids(home.hero))
        assertFalse(home.clips.any { it.short })
    }

    @Test
    fun `isi yang kembar tampil sekali`() {
        val doubled = Contoh.topics.mapValues { (_, shelves) -> shelves.map { shelf -> Shelf(shelf.title, shelf.items.flatMap { listOf(it, it) }) } }
        val once = HomeParts.arrange(Contoh.topics, emptyList())
        val home = HomeParts.arrange(doubled, emptyList())
        for (part in listOf(HomeParts::hero, HomeParts::clips, HomeParts::games, HomeParts::news, HomeParts::shorts, HomeParts::live, HomeParts::sports)) {
            assertEquals(part.name, ids(part.get(once)), ids(part.get(home)))
        }
        assertEquals(once.playlists, home.playlists)
        val twice = Contoh.channels.take(2).map { Uploads(it.id, Contoh.videos) }
        assertEquals("diunggah bersama dua kanal", 8, Lists(channels = Contoh.channels).withUploads(twice).latest.size)
    }

    @Test
    fun `gambar di layar penuh bisa utuh atau memenuhi layar`() {
        val screen = IntRect(0, 0, 2340, 1080)
        val wide = 16 / 9f
        assertEquals(IntRect(210, 0, 2130, 1080), Bentuk.picture(screen, wide, fill = 0f, stretch = 1f))
        assertEquals("tepi atas dan bawahnya terpotong sama banyak", IntRect(0, -118, 2340, 1198), Bentuk.picture(screen, wide, fill = 1f, stretch = 1f))
        assertEquals(2340 / 1920f, Bentuk.room(screen, wide), 0.001f)
        val between = Bentuk.picture(screen, wide, fill = 0.5f, stretch = 1f)
        assertEquals(IntSize(2130, 1198), between.size)

        val upright = IntRect(0, 0, 1080, 2340)
        val tall = Bentuk.picture(upright, 9 / 16f, fill = 1f, stretch = 1f)
        assertTrue("video tegak memenuhi layar tegak", tall.top == 0 && tall.height == 2340 && tall.left < 0 && tall.right > 1080)

        // Bentuknya sudah sama dengan layarnya, jadi tidak ada yang bisa dipenuhi.
        assertEquals(1f, Bentuk.room(screen, 2340 / 1078f), 0f)
        assertEquals(screen, Bentuk.picture(screen, 2340 / 1078f, fill = 1f, stretch = 1f))
        assertEquals("mengecil sedikit sebelum keluar", IntRect(306, 54, 2034, 1026), Bentuk.picture(screen, wide, fill = 0f, stretch = 0.9f))
    }

    @Test
    fun `cubitan naik atau turun satu tingkat`() {
        val room = 1.22f
        fun pinch(by: Float, fullscreen: Boolean = true, filled: Boolean = false, most: Float = room) = Pinch(fullscreen, filled, most, 400f).also { it.move(by) }
        assertEquals("dari halaman biasa", listOf(null, Cubit.ENTER, null), listOf(60f, 100f, -200f).map { pinch(it, fullscreen = false).result })
        assertEquals("dari gambar utuh", listOf(null, Cubit.FILL, Cubit.LEAVE), listOf(60f, 100f, -100f).map { pinch(it).result })
        assertEquals("dari layar yang terisi", listOf(null, null, Cubit.WHOLE), listOf(-60f, 100f, -100f).map { pinch(it, filled = true).result })
        assertEquals("tidak ada garis hitam yang bisa dihilangkan", listOf(null, Cubit.LEAVE), listOf(100f, -100f).map { pinch(it, most = 1f).result })

        // Kembali ke jarak semula membatalkannya.
        val changed = pinch(100f)
        changed.move(-90f)
        assertNull(changed.result)

        // Gambarnya mengikuti jari di antara utuh dan penuh, dan berhenti di situ.
        assertEquals(listOf(0f, 0.5f, 1f), listOf(-50f, 44f, 200f).map { Math.round(pinch(it).fill * 100) / 100f })
        assertEquals(listOf(0f, 1f), listOf(-120f, 50f).map { pinch(it, filled = true).fill })
        assertTrue(pinch(-60f, filled = true).fill in 0.1f..0.9f)
        assertEquals("ukurannya hanya berubah sedikit sebelum masuk atau keluar", listOf(1.1f, 0.94f, 1f), listOf(pinch(400f, fullscreen = false), pinch(-300f), pinch(-300f, filled = true)).map { it.stretch })
    }

    private fun feed(ids: String, more: String?) =
        Feed(ids.split(" ").map { Item.OfVideo(Video(it, short = it.startsWith("s"))) }, more)

    @Test
    fun `deretan berakhir kalau tidak ada yang baru`() {
        var stream = Stream.of(feed("a s1 b a", "1"))
        assertEquals("a b" to "s1", ids(stream.videos) to ids(stream.shorts))
        stream = stream.copy(busy = true).plus(feed("b c s1 s2", "2"))
        assertEquals("a b c" to "s1 s2", ids(stream.videos) to ids(stream.shorts))
        assertEquals("2" to false, stream.more to stream.busy)
        stream = stream.plus(feed("a s3", "3"))
        assertNull("potongan tanpa video baru menutup deretannya", stream.more)

        val list = Stretch.of(feed("a b", "1")).plus(feed("b c", "2"))
        assertEquals(3 to "2", list.items.size to list.more)
        assertNull(list.plus(feed("a b c", "3")).more)
        assertEquals(3 to null, list.ended().run { items.size to more })
    }

    @Test
    fun `alamat, waktu, dan tagar ditemukan`() {
        val text = "Bab é (1:23) dan 1:02:03, lihat https://contoh.id/a?b=1. #musik versi 2.30, 12:5 #"
        val found = Tulisan.spots(text)
        assertEquals(listOf("1:23", "1:02:03", "https://contoh.id/a?b=1", "#musik"), found.map { text.substring(it.range) })
        assertEquals(listOf(Spot.Time(83), Spot.Time(3723), Spot.Address("https://contoh.id/a?b=1"), Spot.Tag("#musik")), found.map { it.spot })
        assertEquals("waktu yang lebih jauh dari videonya bukan waktu", 3, Tulisan.spots(text, 600).size)
        assertTrue(Tulisan.spots("").isEmpty())
        // Emoji memakai dua tempat di teks.
        val emoji = "\uD83D\uDE82 mulai 0:45"
        assertEquals("0:45", emoji.substring(Tulisan.spots(emoji).single().range))
    }

    @Test
    fun `gambar video memakai ukuran terkecil yang cukup`() {
        fun file(pixels: Int) = Images.video("a", pixels).substringAfterLast('/')
        assertEquals(listOf("mqdefault.jpg", "hqdefault.jpg", "sddefault.jpg", "hq720.jpg"), listOf(320, 480, 640, 1080).map(::file))
        assertEquals("https://i.ytimg.com/vi/a/hqdefault.jpg", Images.smaller(Images.upright("a")))
        assertNull(Images.smaller(Images.video("a", 480)))
        assertNull(Images.smaller("https://contoh.id/hq720.jpg"))
    }

    @Test
    fun `gambar dari server Google diminta sebesar yang dipakai`() {
        val photo = "https://yt3.ggpht.com/abc=s88-c-k-c0x00ffffff-no-rj"
        assertEquals("https://yt3.ggpht.com/abc=s176-c-k-c0x00ffffff-no-rj", Images.sized(photo, 176))
        assertEquals("alamat lain dibiarkan", "https://contoh.id/a=s88", Images.sized("https://contoh.id/a=s88", 176))
        assertEquals("https://yt3.ggpht.com/abc", Images.sized("https://yt3.ggpht.com/abc", 176))
        val banner = "https://yt3.googleusercontent.com/abc=w1060-h175-fcrop64=1,00005a57ffffa5a8-k-c0xffffffff-no-nd-rj"
        assertTrue(Images.wide(banner, 530).startsWith("https://yt3.googleusercontent.com/abc"))

        for (url in listOf("https://i.ytimg.com/vi/a/b.jpg", photo, "https://lh3.googleusercontent.com/a")) assertTrue(url, Images.isAllowed(url))
        for (url in listOf("http://i.ytimg.com/a", "https://ytimg.com.contoh.id/a", "https://contohytimg.com/a", "https://a@i.ytimg.com:9/a", "file:///a", "")) {
            assertFalse(url, Images.isAllowed(url))
        }
    }

    // Halaman tonton.

    /** HP 1080 x 2340 piksel, dengan video kecil 626 x 494 piksel. */
    private val phone = Bentuk(1080, 2340, 80, 240, IntSize(626, 494), 32, 0, filled = false)
    private val corner = Offset(1f, 1f)

    @Test
    fun `gambar yang gagal dicoba lagi`() = runBlocking {
        var asked = 0
        suspend fun answered(at: Int): Int {
            asked = 0
            return retried(longArrayOf(1, 1), { it < at }) { ++asked }
        }
        assertEquals("yang langsung berhasil tidak diulang", 1, answered(at = 1))
        assertEquals(2, answered(at = 2))
        assertEquals("setelah jeda terakhir, jawabannya dipakai apa adanya", 3, answered(at = 9))
    }

    @Test
    fun `kotak video mengikuti bentuk gambarnya`() {
        assertEquals(IntRect(0, 80, 1080, 688), phone.open(PlayState.WIDE))
        assertEquals("film lebar tetap di kotak 16:9", phone.open(PlayState.WIDE), phone.open(2.39f))
        assertEquals("video persegi", IntRect(0, 80, 1080, 1160), phone.open(1f))
        assertEquals("video tegak tidak memenuhi layarnya", IntRect(0, 80, 1080, 1484), phone.open(PlayState.TALL))

        val full = Bentuk(2340, 1080, 0, 240, IntSize(626, 494), 32, 0, filled = true)
        assertEquals(IntRect(0, 0, 2340, 1080), full.open(PlayState.WIDE))
        assertEquals("layar penuh tidak ikut mengecil", full.open(1f), full.box(0f, 1f, corner))

        val tablet = Bentuk(2560, 1600, 40, 200, IntSize(672, 486), 24, 860, filled = false)
        assertEquals(1700, tablet.main)
        assertEquals(IntRect(0, 40, 1700, 996), tablet.open(PlayState.WIDE))
    }

    @Test
    fun `video mengecil ke tempat terakhirnya`() {
        assertEquals("pojok kanan bawah, di atas menu", IntRect(422, 1574, 1048, 2068), phone.card(corner))
        assertEquals("pojok kiri atas, di bawah bilah status", IntRect(32, 112, 658, 606), phone.card(Offset.Zero))
        assertEquals("gambarnya 16:9 di bagian atas kartunya", IntRect(422, 1574, 1048, 1926), phone.box(0f, PlayState.WIDE, corner))
        assertEquals(phone.open(PlayState.TALL), phone.box(1f, PlayState.TALL, corner))
        val half = phone.box(0.5f, PlayState.WIDE, corner)
        assertTrue("$half", half.top in 826..828 && half.width in 852..854)
    }

    @Test
    fun `video kecil digeser dan dilepas`() {
        assertEquals("setengah ruangnya", Offset(0.5f, 1f), phone.moved(corner, Offset(-195f, 0f)))
        assertEquals("berhenti di tepi", corner, phone.moved(corner, Offset(90f, 900f)))
        assertEquals("berhenti di tepi", Offset.Zero, phone.moved(Offset(0.1f, 0.1f), Offset(-900f, -900f)))

        assertEquals("tetap di tempat dilepasnya", Offset(0.5f, 0.4f), phone.rest(Offset(0.5f, 0.4f), 105f))
        assertEquals("yang dekat dengan tepi menempel", Offset(0f, 1f), phone.rest(Offset(0.2f, 0.96f), 105f))
        assertEquals("yang sudah di tepi tetap di sana", corner, phone.rest(corner, 105f))

        // Jendela pendek yang tidak menyisakan ruang ke bawah.
        val short = Bentuk(700, 400, 80, 240, IntSize(500, 300), 32, 0, filled = false)
        assertEquals(IntRect(168, 112, 668, 412), short.card(corner))
        assertEquals(Offset(0f, 1f), short.moved(corner, Offset(-200f, -200f)))
        assertEquals("ruangnya sempit, jadi dipilih tepi yang lebih dekat", listOf(0f, 1f), listOf(0.4f, 0.6f).map { short.rest(Offset(it, 1f), 105f).x })
    }

    @Test
    fun `ukuran video kecil di berbagai layar`() {
        fun wide(width: Int, height: Int) = miniSize(width.dp, height.dp).also { assertEquals(it.width * 9 / 16 + 54.dp, it.height) }.width.value
        assertEquals("HP", 208.8f, wide(360, 800), 0.1f)
        assertEquals("HP yang dimiringkan", 233.8f, wide(891, 411), 0.1f)
        assertEquals("tablet", 336f, wide(800, 1280), 0.1f)
        assertEquals("jendela kecil", 200f, wide(320, 300), 0.1f)
    }

    @Test
    fun `gambar pas di dalam kotaknya`() {
        val box = IntRect(100, 200, 1700, 1100)
        assertEquals(box, Bentuk.fit(box, PlayState.WIDE))
        assertEquals("selisih kecil tidak menyisakan garis", box, Bentuk.fit(box, 846f / 480))
        assertEquals("film lebar di tengah", IntRect(100, 218, 1700, 1083), Bentuk.fit(box, 1998f / 1080))
        assertEquals("video tegak di tengah", IntRect(647, 200, 1153, 1100), Bentuk.fit(box, PlayState.TALL))
        val small = phone.box(0f, PlayState.TALL, corner)
        assertEquals(small.center.x, Bentuk.fit(small, PlayState.TALL).center.x)
    }

    @Test
    fun `Shorts memenuhi layarnya`() {
        fun upright(width: Int, height: Int, aspect: Float = PlayState.TALL) = Bentuk.upright(IntRect(0, 0, width, height), aspect, 80)
        assertEquals("HP panjang: tepinya terpotong sedikit, sisanya di bawah", IntRect(-81, 80, 1161, 2288), upright(1080, 2340))
        assertEquals("HP pendek: atas dan bawahnya terpotong", IntRect(0, -63, 1080, 1857), upright(1080, 1794))
        assertEquals("tablet: utuh di tengah", IntRect(847, 0, 1713, 1540), upright(2560, 1540))
        assertEquals("video persegi utuh di tengah", IntRect(0, 630, 1080, 1710), upright(1080, 2340, 1f))

        fun strip(width: Int, height: Int) = Bentuk(width, height + 60, 80, 240, IntSize(626, 494), 32, 0, filled = false, shorts = 60).strip
        assertEquals("HP panjang: tulisannya naik sebanyak sisa di bawah gambarnya", 52, strip(1080, 2340))
        assertEquals("HP pendek tidak punya sisa", 0, strip(1080, 1794))
        assertEquals("tablet juga tidak", 0, strip(2560, 1540))
        assertEquals("video biasa tidak memakainya", 0, phone.strip)

        // Selama lembar komentarnya naik, videonya mengecil tanpa lompatan.
        val heights = (2340 downTo 700).map { upright(1080, it).height }
        assertTrue(heights.zipWithNext().all { (before, after) -> before - after in -1..3 })
        assertEquals("di atas lembarnya videonya utuh", 700, heights.last())
    }

    @Test
    fun `ruang Shorts berhenti di atas lembarnya`() {
        val shape = Bentuk(1080, 2400, 80, 240, IntSize(626, 494), 32, 0, filled = false, shorts = 60)
        val whole = shape.open(PlayState.TALL)
        assertEquals(IntRect(0, 0, 1080, 2340), whole)
        assertEquals(whole, shape.above(whole, 0f))
        assertEquals(IntRect(0, 80, 1080, 2400 - shape.sheet), shape.above(whole, 1f))
        assertEquals("gambar kecil sistem tetap satu jendela penuh", IntRect(0, 0, 400, 225), Bentuk(400, 225, 0, 0, IntSize(200, 166), 0, 0, filled = true, shorts = 0).open(1f))
    }

    @Test
    fun `gambar Shorts selalu punya pengganti`() {
        for (url in listOf(Images.upright("a"), Images.first("a"))) assertEquals("https://i.ytimg.com/vi/a/hqdefault.jpg", Images.smaller(url))
    }

    @Test
    fun `layar berputar untuk video melebar saja`() {
        val (up, side) = Arah.TEGAK to Arah.MIRING
        assertEquals("tombol layar penuh memutar layarnya", side, Arah.entered(wide = true, screen = up, follows = true, locked = null))
        assertNull("video tegak tetap tegak", Arah.entered(wide = false, screen = up, follows = true, locked = null))
        assertNull("HP-nya sudah miring", Arah.entered(wide = true, screen = side, follows = true, locked = null))
        assertEquals("putar otomatisnya mati", side, Arah.entered(wide = true, screen = side, follows = false, locked = null))
        assertEquals("HP masih dipegang miring", up, Arah.left(side, follows = true))
        assertNull(Arah.left(side, follows = false))
        assertNull(Arah.left(up, follows = true))
        assertEquals(listOf(up, up, side, side, up, null, null), listOf(0, 340, 90, 275, 182, 45, -1).map(Arah::held))
    }

    @Test
    fun `kunci arah dilepas setelah HP diputar lagi`() {
        val (up, side) = Arah.TEGAK to Arah.MIRING
        fun turns(locked: Arah, vararg held: Arah?) = Pegangan(locked).let { grip -> held.map(grip::turnedAway) }
        assertEquals("HP-nya belum ikut dimiringkan", listOf(false, false), turns(side, up, up))
        assertEquals("sudah dimiringkan, lalu ditegakkan", listOf(false, false, false, true), turns(side, up, side, null, up))
        assertEquals("sensor yang ikut arah layar tidak melepas kuncinya", listOf(false, false, false), turns(up, side, up, up))
    }

    @Test
    fun `pengaturan urut dari akun sampai tentang`() {
        val listed = Bagian.GROUPS.flatMap { it.second }
        assertEquals(Bagian.ACCOUNT to Bagian.ABOUT, listed.first() to listed.last())
        assertEquals("tiap bagian tampil sekali", Bagian.entries.toList(), listed)
        for (section in Bagian.entries) assertTrue("${section.title} bisa dicari", findSettings(section.title).any { it.section == section })
    }

    @Test
    fun `pengaturan dicari lewat judul atau kata lain`() {
        fun found(query: String) = findSettings(query).map { "${it.section.title}: ${it.title}" }
        assertEquals(listOf("Pemutaran: Bahasa audio"), found("dub"))
        assertEquals(listOf("Subtitle: Tampilan subtitle"), found("  Font  SUBTITLE "))
        assertEquals(listOf("Tentang: Versi", "Tentang: Beri tahu kalau ada versi baru"), found("versi"))
        assertEquals(listOf("Data: Riwayat tontonan", "Data: Riwayat pencarian"), found("riwayat hapus"))
        assertTrue(found("kulkas").isEmpty() && found("   ").isEmpty())
    }

    @Test
    fun `bab, kecepatan, dan balasan`() {
        val chapters = listOf(Chapter("a", 0), Chapter("b", 30), Chapter("c", 90))
        assertEquals(listOf("a", "a", "b", "c"), listOf(0L, 29, 30, 500).map { chapterAt(chapters, it)?.title })
        assertNull("sebelum bab pertama", chapterAt(chapters.drop(1), 3))
        assertEquals(listOf("1x", "1,25x", "0,5x", "2x"), listOf(1f, 1.25f, 0.5f, 2f).map(::rateLabel))
        assertEquals(
            listOf("Sembunyikan balasan", "Lihat balasan", "3 balasan", "3 balasan", "1,2 rb balasan"),
            listOf(repliesLabel(true, "3"), repliesLabel(false, null), repliesLabel(false, "3"), repliesLabel(false, "3 balasan"), repliesLabel(false, "1,2 rb")),
        )
    }

    @Test
    fun `yang menunggu di antrean sesudah yang sedang ditonton`() {
        val queue = Contoh.videos.take(3).map { Queued(it, false) }
        assertEquals("aaa03", ids(PlayState(queue = queue, index = 1).waiting.map { it.video }))
        assertTrue(PlayState(queue = queue, index = 2).waiting.isEmpty())
    }
}
