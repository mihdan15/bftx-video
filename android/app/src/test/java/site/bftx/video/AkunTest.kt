package site.bftx.video

import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import site.bftx.video.data.Account
import site.bftx.video.data.AccountApi
import site.bftx.video.data.AccountVault
import site.bftx.video.data.Broadcast
import site.bftx.video.data.Channel
import site.bftx.video.data.Feed
import site.bftx.video.data.From
import site.bftx.video.data.Item
import site.bftx.video.data.Lists
import site.bftx.video.data.Mark
import site.bftx.video.data.Owner
import site.bftx.video.data.Playlist
import site.bftx.video.data.PlaylistPage
import site.bftx.video.data.SavedAccount
import site.bftx.video.data.Video
import site.bftx.video.ui.AccountState
import site.bftx.video.ui.Akun
import site.bftx.video.ui.Load
import site.bftx.video.ui.Personal
import site.bftx.video.ui.Pressed
import site.bftx.video.ui.Section
import site.bftx.video.ui.Stream

/** Akun Google dengan YouTube dan berkas tiruan. */
class AkunTest {
    private fun video(id: String) = Video(id, "Video $id", Owner("Kanal", "UCa"), 600)

    private fun feed(ids: String, more: String? = null) =
        Feed(ids.split(" ").filter { it.isNotEmpty() }.map { Item.OfVideo(video(it)) }, more)

    private fun ids(videos: List<Video>?) = videos.orEmpty().joinToString(" ") { it.id }

    private class Tiruan : AccountApi {
        /** Permintaan yang sudah masuk, berurutan. */
        val asked = ArrayList<String>()

        /** Jawaban yang ditahan sampai uji melepasnya. */
        val held = HashMap<String, CompletableDeferred<Unit>>()
        val errors = HashMap<String, EngineError>()
        var session: List<Pair<String, String>>? = null
        var home = Feed()
        var later = Feed()
        var latest = Feed()
        var next = Feed()
        var channels = emptyList<Channel>()

        fun hold(name: String) = CompletableDeferred<Unit>().also { held[name] = it }

        private suspend fun <T> answer(name: String, value: () -> T): T {
            asked += name
            // Isinya ditentukan saat diminta, seperti di server.
            val now = value()
            held.remove(name)?.await()
            errors[name]?.let { throw it }
            return now
        }

        override suspend fun setSession(cookies: List<Pair<String, String>>?) = answer(if (cookies == null) "keluar" else "masuk") { session = cookies }

        override suspend fun account() = answer("akun") { Account("Sari Contoh", "@saricontoh") }

        override suspend fun recommendations() = answer("beranda") { home }

        override suspend fun subscriptions() = answer("langganan") { latest }

        override suspend fun history() = answer("riwayat") { Feed() }

        override suspend fun channels() = answer("kanal") { channels }

        override suspend fun playlists() = answer("playlist") { emptyList<Playlist>() }

        override suspend fun playlist(id: String) = answer(id) { PlaylistPage(Playlist(id), null, if (id == Playlist.LATER) later else Feed()) }

        override suspend fun more(from: From, token: String) = answer("lanjutan $token") { next }

        override suspend fun mark(mark: Mark, on: Boolean) = answer("tombol") { asked += "${mark.kind} ${mark.id} ${if (on) "nyala" else "mati"}" }
    }

    private class Laci(var kept: SavedAccount? = null, override val exists: Boolean = kept != null) : AccountVault {
        override fun load() = kept

        override fun save(saved: SavedAccount): Boolean {
            kept = saved
            return true
        }

        override fun clear() {
            kept = null
        }
    }

    private val scope = CoroutineScope(Dispatchers.Unconfined + SupervisorJob())
    private val api = Tiruan()
    private val said = ArrayList<String>()
    private var switched = 0
    private var clock = 0L
    private val cookies = listOf("SAPISID" to "nilai-rekaan")

    private fun akun(vault: AccountVault = Laci()) = Akun(scope, api, vault, { said += it }, { switched++ }, Dispatchers.Unconfined) { clock }

    /** Akun yang sudah masuk dan semua bagian dasarnya sudah dimuat. */
    private fun signedIn(vault: AccountVault = Laci()): Akun = akun(vault).also {
        it.reopen {}
        it.welcome(cookies)
        api.asked.clear()
        said.clear()
    }

    @After
    fun selesai() = scope.cancel()

    @Test
    fun `tanpa sesi tersimpan langsung dipakai tanpa akun`() {
        var ready = false
        val akun = akun()
        assertEquals(AccountState.Opening, akun.state)
        akun.reopen { ready = true }
        assertTrue(ready)
        assertEquals(AccountState.SignedOut, akun.state)
        assertTrue("YouTube tidak ditanya", api.asked.isEmpty())
    }

    @Test
    fun `sesi tersimpan tampil sebelum YouTube menjawab`() {
        val saved = SavedAccount(cookies, Account("Sari Contoh"), Lists(later = listOf(video("a")), latest = listOf(video("b"))))
        val akun = akun(Laci(saved))
        akun.reopen {}
        assertEquals(cookies, api.session)
        assertEquals("a", ids(akun.personal?.lists?.later))
        assertEquals("b", ids(akun.personal?.latest?.videos))
        assertTrue("berandanya masih ditunggu", akun.personal!!.hasHome)

        val broken = akun(Laci(null, exists = true))
        broken.reopen {}
        assertEquals("berkas yang tidak terbaca dianggap belum masuk", AccountState.SignedOut, broken.state)
        assertFalse("nilai-rekaan" in saved.toString())
    }

    @Test
    fun `masuk memuat beranda dulu, lalu daftarnya`() {
        api.home = feed("a b")
        api.later = feed("c")
        val vault = Laci()
        val akun = akun(vault)
        akun.reopen {}
        akun.welcome(cookies)
        assertEquals("Sari Contoh", akun.personal?.account?.name)
        assertEquals(listOf("Masuk sebagai Sari Contoh"), said)
        assertEquals(listOf("masuk", "akun", "beranda"), api.asked.take(3))
        assertEquals("a b" to "c", ids(akun.personal?.home?.videos) to ids(akun.personal?.lists?.later))
        assertEquals(1, switched)
        assertNull("ditulis setelah tenang", vault.kept)
        akun.flush()
        assertEquals("c", ids(vault.kept?.lists?.later))
        assertEquals(cookies, vault.kept?.cookies)
    }

    @Test
    fun `sesi yang tidak dikenali tidak dipakai`() {
        api.errors["akun"] = EngineError("signed_out", "")
        val akun = akun()
        akun.reopen {}
        akun.welcome(cookies)
        assertTrue(akun.state is AccountState.Failed)
        assertNull("mesinnya kembali tanpa akun", api.session)
        akun.dismiss()
        assertEquals(AccountState.SignedOut, akun.state)
    }

    @Test
    fun `jaringan yang putus sebentar tidak membatalkan masuknya`() {
        api.errors["akun"] = EngineError("network", "putus")
        val akun = akun()
        akun.reopen {}
        akun.welcome(cookies)
        assertEquals("Akun Google", akun.personal?.account?.name)
        assertEquals(true, akun.personal?.failure(Section.IDENTITY)?.offline)
        api.errors.clear()
        akun.refresh(listOf(Section.IDENTITY), Long.MAX_VALUE)
        assertEquals("yang gagal diminta lagi", "Sari Contoh", akun.personal?.account?.name)
    }

    @Test
    fun `keluar menghapus akunnya dan membuang jawaban yang terlambat`() {
        val vault = Laci()
        val akun = signedIn(vault)
        akun.flush()
        assertTrue(vault.kept != null)
        val late = api.hold("riwayat")
        akun.refresh(listOf(Section.HISTORY), 0)
        val button = api.hold("tombol")
        akun.set(Mark.Later(video("a")), true)
        akun.leave()
        assertEquals(AccountState.SignedOut, akun.state)
        assertNull(vault.kept)
        assertNull(api.session)
        late.complete(Unit)
        button.complete(Unit)
        akun.flush()
        assertEquals(AccountState.SignedOut, akun.state)
        assertNull("tidak ditulis lagi", vault.kept)
        assertTrue(said.isEmpty())
    }

    @Test
    fun `sesi yang habis mengeluarkan akunnya`() {
        val vault = Laci()
        val akun = signedIn(vault)
        api.errors["riwayat"] = EngineError("signed_out", "")
        akun.refresh(listOf(Section.HISTORY), 0)
        assertEquals(AccountState.Expired, akun.state)
        assertEquals(listOf("Sesi akun Google sudah habis"), said)
        assertNull(vault.kept)
    }

    @Test
    fun `bagian yang masih baru tidak dimuat ulang`() {
        val akun = signedIn()
        akun.refresh(listOf(Section.LATER), 1_000)
        assertTrue(api.asked.isEmpty())
        clock += 1_001
        akun.refresh(listOf(Section.LATER), 1_000)
        assertEquals(listOf(Playlist.LATER), api.asked)
        // Yang sedang dimuat tidak diminta dua kali.
        val gate = api.hold(Playlist.LATER)
        akun.refresh(listOf(Section.LATER), 0)
        clock += 1
        akun.refresh(listOf(Section.LATER), 0)
        assertEquals(2, api.asked.size)
        gate.complete(Unit)
    }

    @Test
    fun `tombol langsung menyala dan kembali kalau YouTube menolaknya`() {
        val akun = signedIn()
        val mark = Mark.Later(video("a"))
        akun.set(mark, true)
        assertTrue(akun.isOn(mark))
        assertEquals("later a nyala", api.asked.last())

        api.errors["tombol"] = EngineError("status", "500")
        akun.set(mark, false)
        assertTrue("kembali menyala", akun.isOn(mark))
        assertEquals(listOf("Tidak tersimpan di akun YouTube. Coba lagi."), said)
    }

    @Test
    fun `tombol yang ditekan berkali-kali dikirim bergiliran`() {
        val akun = signedIn()
        val mark = Mark.Later(video("a"))
        val first = api.hold("tombol")
        akun.set(mark, true)
        akun.set(mark, false)
        akun.set(mark, true)
        akun.set(mark, false)
        assertEquals("satu saja yang sedang dikirim", listOf("later a nyala"), api.asked.filter { it.startsWith("later") })
        first.complete(Unit)
        assertEquals("lalu pilihan terakhirnya", listOf("later a nyala", "later a mati"), api.asked.filter { it.startsWith("later") })
        assertFalse(akun.isOn(mark))
    }

    @Test
    fun `daftar yang diminta sebelum tombolnya ditekan tidak membatalkannya`() {
        val akun = signedIn()
        api.later = feed("lama")
        val gate = api.hold(Playlist.LATER)
        akun.refresh(listOf(Section.LATER), -1)
        akun.set(Mark.Later(video("baru")), true)
        gate.complete(Unit)
        assertEquals("baru lama", ids(akun.personal?.lists?.later))
        // Permintaan berikutnya sudah dijawab dengan keadaan yang sebenarnya.
        akun.refresh(listOf(Section.LATER), -1)
        assertEquals("lama", ids(akun.personal?.lists?.later))
    }

    @Test
    fun `kanal yang baru dilanggani membawa unggahannya`() {
        val akun = signedIn()
        api.latest = feed("a b")
        akun.set(Mark.Following(Channel("UCa", "Kanal")), true)
        assertEquals("a b", ids(akun.personal?.latest?.videos))
        akun.set(Mark.Following(Channel("UCa", "Kanal")), false)
        assertEquals("yang dilepas ikut hilang", "", ids(akun.personal?.latest?.videos))
        assertEquals("", ids(akun.personal?.lists?.latest))
    }

    @Test
    fun `tombol suka mengikuti halaman tontonnya`() {
        val akun = signedIn()
        val video = Contoh.videos[0]
        val details = Contoh.details(video).copy(liked = true, subscribed = true)
        assertFalse(akun.isOn(Mark.Liked(video)))
        akun.startReading()
        akun.read(video, details)
        assertTrue(akun.isOn(Mark.Liked(video)))
        assertTrue(akun.isOn(Mark.Following(details.channel)))

        // Keterangan yang diminta sebelum tombolnya ditekan belum menghitungnya.
        akun.startReading()
        akun.set(Mark.Liked(video), false)
        akun.read(video, details)
        assertFalse(akun.isOn(Mark.Liked(video)))
        akun.startReading()
        akun.read(video, null)
        assertFalse("yang gagal dibaca tidak mengubah apa-apa", akun.isOn(Mark.Liked(video)))
    }

    @Test
    fun `deretan disambung sampai habis`() {
        api.home = feed("a", more = "1")
        val akun = signedIn()
        api.next = feed("b", more = "2")
        akun.more(Section.HOME)
        assertEquals("a b", ids(akun.personal?.home?.videos))
        api.errors["lanjutan 2"] = EngineError("network", "")
        akun.more(Section.HOME)
        assertEquals("yang gagal menutup deretannya", null to false, akun.personal!!.home.run { more to busy })
        akun.more(Section.HOME)
        assertEquals(2, api.asked.size)
    }

    @Test
    fun `beranda umum dipakai kalau akunnya tidak diberi rekomendasi`() {
        val akun = signedIn()
        assertFalse(akun.personal!!.hasHome)
        val live = video("langsung").copy(broadcast = Broadcast.LIVE)
        val personal = Personal(Account("Sari Contoh"), home = Stream(listOf(live, video("a"), video("b"), video("c"))))
        assertEquals("siaran langsung tidak tampil besar", "a b", ids(personal.top(2)))
        assertTrue(personal.owns(Playlist("PLa", owner = Owner("Sari Contoh"))))
        assertFalse(personal.owns(Playlist("PLa", owner = Owner("Senja Kala"))) || personal.owns(Playlist("PLa")))
    }

    @Test
    fun `tombol yang baru ditekan bertahan dari jawaban yang lebih lama`() {
        val (first, second) = Mark.Later(video("a")) to Mark.Later(video("b"))
        val pressed = Pressed()
        assertTrue("langsung dikirim", pressed.press(first, true))
        assertFalse("yang kedua menunggu jawaban yang pertama", pressed.press(first, false))
        assertEquals(false, pressed.chosen(first))
        assertEquals("yang terakhir dipilih", false, pressed.answered(first))
        assertNull(pressed.answered(first))
        assertNull(pressed.chosen(first))

        pressed.settle(first, true)
        assertTrue(pressed.press(second, true))
        var personal = pressed.over(Personal(Account("Sari"), Lists(later = listOf(video("c")))))
        assertTrue(personal.lists.has(first) && personal.lists.has(second))
        pressed.press(first, false)
        personal = pressed.over(personal)
        assertFalse("yang belum dijawab lebih baru daripada yang sudah", personal.lists.has(first))
        pressed.clear()
        pressed.settle(second, true)
        pressed.caughtUp()
        assertNull(pressed.chosen(second))
    }

    @Test
    fun `galat mesin menjadi keterangan bagian`() {
        api.errors[Playlist.LIKED] = EngineError("network", "putus")
        val akun = signedIn()
        akun.refresh(listOf(Section.LIKED), 0)
        assertEquals(Load.Failed(offline = true, kind = "network"), akun.personal?.failure(Section.LIKED))
        assertFalse(akun.personal!!.isLoading)
    }
}
