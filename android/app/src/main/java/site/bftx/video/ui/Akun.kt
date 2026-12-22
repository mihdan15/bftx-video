package site.bftx.video.ui

import android.os.SystemClock
import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import site.bftx.video.data.Account
import site.bftx.video.data.AccountApi
import site.bftx.video.data.AccountVault
import site.bftx.video.data.Details
import site.bftx.video.data.From
import site.bftx.video.data.Lists
import site.bftx.video.data.Mark
import site.bftx.video.data.Playlist
import site.bftx.video.data.SavedAccount
import site.bftx.video.data.Video
import site.bftx.video.data.videos

/** Akun Google di aplikasi ini. */
sealed interface AccountState {
    /** Sesi yang tersimpan belum selesai dibaca. */
    data object Opening : AccountState

    data object SignedOut : AccountState

    /** Sesi dari halaman Google sedang dicoba ke YouTube. */
    data object Checking : AccountState

    data class SignedIn(val personal: Personal) : AccountState

    /** YouTube tidak mengenali lagi sesi yang tersimpan. */
    data object Expired : AccountState

    /** Masuknya tidak berhasil, dengan keterangan untuk pengguna. */
    data class Failed(val text: String) : AccountState
}

/** Bagian akun yang dimuat sendiri-sendiri. */
enum class Section {
    /** Nama dan foto akunnya. */
    IDENTITY,

    /** Rekomendasi di beranda. */
    HOME,

    /** Unggahan terbaru dari kanal langganan. */
    LATEST,

    CHANNELS,
    LATER,
    LIKED,
    PLAYLISTS,

    /** Riwayat YouTube. */
    HISTORY,
    ;

    companion object {
        /** Yang dipakai di luar halamannya sendiri: di beranda, dan untuk menandai tombol. */
        val BASICS = listOf(IDENTITY, LATEST, CHANNELS, LATER, PLAYLISTS)

        /** Yang tampil di halaman Koleksi. */
        val COLLECTION = listOf(HISTORY, LATER, LIKED, PLAYLISTS)
    }
}

/** Isi akun yang sedang dipakai. */
data class Personal(
    val account: Account,
    val lists: Lists = Lists(),
    /** Rekomendasi di beranda. */
    val home: Stream = Stream(),
    /** Unggahan terbaru dari kanal langganan. */
    val latest: Stream = Stream(),
    /** Riwayat YouTube. */
    val history: Stream = Stream(),
    /** Sampai mana tiap bagian dimuat. Yang belum pernah diminta tidak ada di sini. */
    val progress: Map<Section, Load<Unit>> = emptyMap(),
) {
    fun isWaiting(section: Section): Boolean = progress[section].isWaiting

    fun failure(section: Section): Load.Failed? = progress[section] as? Load.Failed

    val isLoading: Boolean get() = progress.values.any { it == Load.Loading }

    /** Deretan yang bisa dilanjutkan di sebuah bagian. */
    fun stream(section: Section): Stream? = when (section) {
        Section.HOME -> home
        Section.LATEST -> latest
        Section.HISTORY -> history
        else -> null
    }

    fun withStream(section: Section, stream: Stream): Personal = when (section) {
        Section.HOME -> copy(home = stream)
        Section.LATEST -> copy(latest = stream)
        Section.HISTORY -> copy(history = stream)
        else -> this
    }

    /** Keadaan setelah sebuah tombol ditekan. Unggahan kanal yang tidak dilanggani lagi ikut hilang. */
    fun with(mark: Mark, on: Boolean): Personal {
        val changed = copy(lists = lists.with(mark, on))
        if (mark !is Mark.Following || on) return changed
        return changed.copy(latest = latest.copy(videos = latest.videos.filter { it.owner.id != mark.id }))
    }

    /**
     * Berandanya disusun dari rekomendasi akun. Tidak kalau YouTube tidak memberi rekomendasi,
     * misalnya karena riwayat tontonannya dimatikan.
     */
    val hasHome: Boolean get() = home.videos.isNotEmpty() || isWaiting(Section.HOME)

    /** Rekomendasi yang cocok tampil besar di atas beranda. */
    fun top(most: Int): List<Video> = home.videos.filter { !it.isLive && it.seconds != null }.take(most)

    /**
     * Playlist milik akun ini sendiri, yang tidak bisa disimpan atau dilepas. Halaman playlist hanya
     * menyebut nama pemiliknya.
     */
    fun owns(playlist: Playlist): Boolean = playlist.owner.name.isNotEmpty() && playlist.owner.name == account.name

    companion object {
        /** Akun dengan daftar dari terakhir kali aplikasi dipakai. */
        fun known(account: Account, lists: Lists): Personal = Personal(account, lists, latest = Stream(videos = lists.latest))
    }
}

/**
 * Tombol yang baru ditekan selama masuk. Isi akun yang diminta sebelum YouTube mencatatnya belum
 * menghitung tombol itu, jadi pilihan pengguna dipasang lagi di atasnya.
 */
class Pressed {
    /** Yang belum dijawab YouTube. */
    private val waiting = LinkedHashMap<String, Pair<Mark, Boolean>>()

    /** Yang sudah dijawab selama masih ada isi akun yang ditunggu. */
    private val settled = LinkedHashMap<String, Pair<Mark, Boolean>>()

    private fun key(mark: Mark) = "${mark.kind} ${mark.id}"

    /**
     * Mencatat pilihan baru. Benar kalau perlu dikirim sekarang. Selama yang sebelumnya belum
     * dijawab, pilihan ini menunggu gilirannya.
     */
    fun press(mark: Mark, on: Boolean): Boolean = waiting.put(key(mark), mark to on) == null

    /** Mengambil pilihan terakhir untuk tombol yang baru dijawab. */
    fun answered(mark: Mark): Boolean? = waiting.remove(key(mark))?.second

    /** Mengingat tombol yang sudah dicatat YouTube. */
    fun settle(mark: Mark, on: Boolean) {
        settled[key(mark)] = mark to on
    }

    /** Tidak ada lagi isi akun yang diminta sebelum tombolnya dicatat. */
    fun caughtUp() = settled.clear()

    fun clear() {
        waiting.clear()
        settled.clear()
    }

    /** Yang terakhir dipilih untuk [mark], kalau baru saja ditekan. */
    fun chosen(mark: Mark): Boolean? = (waiting[key(mark)] ?: settled[key(mark)])?.second

    /** Memasang semua yang baru ditekan di atas isi akun yang baru datang. */
    fun over(personal: Personal): Personal =
        (settled.values + waiting.values).fold(personal) { now, (mark, on) -> now.with(mark, on) }
}

/**
 * Akun Google di aplikasi. Selama masuk, daftar akunlah yang tampil dan diubah tombol-tombolnya.
 * Daftar di HP ini tidak disentuh, dan tampil lagi setelah keluar.
 */
@Stable
class Akun(
    private val scope: CoroutineScope,
    private val api: AccountApi,
    private val vault: AccountVault,
    private val say: (String) -> Unit,
    /** Akunnya berganti, jadi isi yang bergantung pada pembacanya dimuat ulang. */
    private val switched: () -> Unit,
    private val io: CoroutineDispatcher = Dispatchers.IO,
    private val clock: () -> Long = SystemClock::elapsedRealtime,
) {
    var state by mutableStateOf<AccountState>(AccountState.Opening)
        private set

    val personal: Personal? get() = (state as? AccountState.SignedIn)?.personal

    /** Bertambah setiap kali akunnya berganti. Jawaban dari giliran sebelumnya dibuang. */
    @Volatile
    private var turn = 0

    /** Dipegang selama berkas akunnya ditulis atau dihapus. */
    private val file = Any()

    private var cookies: List<Pair<String, String>> = emptyList()
    private val loadedAt = HashMap<Section, Long>()
    private val pressed = Pressed()
    private var saving: Job? = null

    /** Suka menurut halaman tontonnya. Lebih lengkap dari daftar Disukai, yang hanya dimuat awalnya. */
    private val likes = mutableStateMapOf<String, Boolean>()

    private fun edit(change: (Personal) -> Personal) {
        val now = personal ?: return
        state = AccountState.SignedIn(change(now))
    }

    /** Memakai lagi akun dari terakhir kali aplikasi dibuka, lalu memanggil [ready]. */
    fun reopen(ready: () -> Unit) {
        if (!vault.exists) {
            state = AccountState.SignedOut
            return ready()
        }
        scope.launch {
            val saved = withContext(io) { vault.load() }
            if (saved == null || Load.of { api.setSession(saved.cookies) } is Load.Failed) {
                state = AccountState.SignedOut
            } else {
                cookies = saved.cookies
                state = AccountState.SignedIn(Personal.known(saved.account, saved.lists))
            }
            ready()
        }
    }

    /** Mencoba sesi baru dari halaman Google ke YouTube. */
    fun welcome(cookies: List<Pair<String, String>>) {
        turn++
        val mine = turn
        state = AccountState.Checking
        scope.launch {
            val answer = Load.of {
                api.setSession(cookies)
                api.account()
            }
            if (mine != turn) return@launch
            val known = answer.value
            if (known == null && (answer as Load.Failed).kind in setOf("signed_out", "args")) {
                Load.of { api.setSession(null) }
                state = AccountState.Failed(
                    "Google menerima masuknya, tetapi YouTube tidak mengenali sesinya. Coba masuk sekali lagi.",
                )
                return@launch
            }
            // Jaringan yang terputus sebentar tidak membatalkan masuknya. Nama dan fotonya
            // ditanyakan lagi bersama bagian lain.
            val account = known ?: Account("Akun Google")
            this@Akun.cookies = cookies
            loadedAt.clear()
            var personal = Personal.known(account, Lists())
            if (known != null) {
                personal = personal.copy(progress = mapOf(Section.IDENTITY to Load.Ready(Unit)))
                loadedAt[Section.IDENTITY] = clock()
            }
            state = AccountState.SignedIn(personal)
            say("Masuk sebagai ${account.name}")
            save()
            refresh(listOf(Section.HOME), TOPICS_AGE)
            refresh(Section.BASICS, LATEST_AGE)
            switched()
        }
    }

    /** Pesan masuk yang gagal sudah dibaca. */
    fun dismiss() {
        if (state is AccountState.Failed) state = AccountState.SignedOut
    }

    /** Berhenti memakai akun dan menghapusnya dari HP ini. Daftar yang di HP ini tampil lagi. */
    fun leave(to: AccountState = AccountState.SignedOut) {
        turn++
        saving?.cancel()
        saving = null
        cookies = emptyList()
        state = to
        loadedAt.clear()
        pressed.clear()
        likes.clear()
        scope.launch {
            Load.of { api.setSession(null) }
            withContext(io) { synchronized(file) { vault.clear() } }
        }
        if (to == AccountState.Expired) say("Sesi akun Google sudah habis")
        switched()
    }

    /**
     * Memuat bagian yang belum ada, tadi gagal, atau lebih lama dari [age]. Isi lamanya tetap tampil
     * sampai yang baru datang.
     */
    fun refresh(sections: Collection<Section>, age: Long) {
        for (section in sections) {
            val now = personal ?: return
            val recent = loadedAt[section]?.let { clock() - it <= age } == true
            if (!recent || now.failure(section) != null) load(section)
        }
    }

    /** Bagian ini sudah pernah diminta sejak aplikasi dibuka. */
    fun isAsked(section: Section): Boolean = section in loadedAt

    private fun load(section: Section) {
        val now = personal ?: return
        if (now.progress[section] == Load.Loading) return
        edit { it.copy(progress = it.progress + (section to Load.Loading)) }
        loadedAt[section] = clock()
        val mine = turn
        scope.launch {
            val answer = Load.of { ask(section) }
            if (mine != turn) return@launch
            when (answer) {
                is Load.Ready -> {
                    edit { pressed.over(answer.value(it)).run { copy(progress = progress + (section to Load.Ready(Unit))) } }
                    save()
                }
                is Load.Failed -> {
                    if (answer.kind == "signed_out") return@launch leave(AccountState.Expired)
                    edit { it.copy(progress = it.progress + (section to answer)) }
                }
                Load.Loading -> {}
            }
            if (section == Section.HOME) refresh(Section.BASICS, LATEST_AGE)
            catchUp()
        }
    }

    /** Meminta sebuah bagian, dan cara memasang jawabannya. */
    private suspend fun ask(section: Section): (Personal) -> Personal = when (section) {
        Section.IDENTITY -> api.account().let { account -> { it.copy(account = account) } }
        Section.HOME -> Stream.of(api.recommendations()).let { home -> { it.copy(home = home) } }
        Section.HISTORY -> Stream.of(api.history()).let { history -> { it.copy(history = history) } }
        Section.LATEST -> Stream.of(api.subscriptions()).let { latest ->
            // Urutannya dari YouTube, jadi tidak diurutkan lagi seperti daftar tanpa akun.
            { it.copy(latest = latest, lists = it.lists.copy(latest = latest.videos.take(Lists.LATEST_KEPT))) }
        }
        Section.CHANNELS -> api.channels().let { channels -> { it.copy(lists = it.lists.copy(channels = channels)) } }
        Section.LATER -> api.playlist(Playlist.LATER).feed.items.videos.let { later -> { it.copy(lists = it.lists.copy(later = later)) } }
        Section.LIKED -> api.playlist(Playlist.LIKED).feed.items.videos.let { liked -> { it.copy(lists = it.lists.copy(liked = liked)) } }
        Section.PLAYLISTS -> api.playlists().let { playlists -> { it.copy(lists = it.lists.copy(playlists = playlists)) } }
    }

    /** Memuat potongan berikutnya dari sebuah deretan. */
    fun more(section: Section) {
        val stream = personal?.stream(section) ?: return
        val token = stream.more ?: return
        if (stream.busy) return
        edit { it.withStream(section, stream.copy(busy = true)) }
        val mine = turn
        scope.launch {
            val answer = Load.of { api.more(From.ACCOUNT, token) }
            if (mine != turn) return@launch
            edit { now ->
                val old = now.stream(section) ?: return@edit now
                // Deretannya sudah dimuat ulang dari awal.
                if (old.more != token) return@edit now
                now.withStream(section, answer.value?.let(old::plus) ?: old.copy(more = null, busy = false))
            }
        }
    }

    /** Yang ditunjukkan sebuah tombol sekarang. */
    fun isOn(mark: Mark): Boolean {
        val known = if (mark is Mark.Liked) likes[mark.id] else null
        return known ?: (personal?.lists?.has(mark) == true)
    }

    /** Memasang keadaan baru sebuah tombol dan meneruskannya ke YouTube. */
    fun set(mark: Mark, on: Boolean) {
        show(mark, on)
        if (pressed.press(mark, on)) send(mark, on)
    }

    private fun show(mark: Mark, on: Boolean) {
        if (mark is Mark.Liked && mark.id in likes) likes[mark.id] = on
        edit { it.with(mark, on) }
        save()
    }

    private fun send(mark: Mark, on: Boolean) {
        val mine = turn
        scope.launch {
            val done = Load.of { api.mark(mark, on) }
            if (mine != turn) return@launch
            if ((done as? Load.Failed)?.kind == "signed_out") return@launch leave(AccountState.Expired)
            answered(mark, on, done is Load.Ready)
        }
    }

    private fun answered(mark: Mark, on: Boolean, done: Boolean) {
        val wanted = pressed.answered(mark) ?: on
        if (done && isExpecting) pressed.settle(mark, on)
        // Tombolnya sudah ditekan lagi selama ditunggu.
        if (done && wanted != on) {
            pressed.press(mark, wanted)
            return send(mark, wanted)
        }
        if (!done && wanted == on) {
            show(mark, !on)
            say("Tidak tersimpan di akun YouTube. Coba lagi.")
        }
        // Kanal yang baru dilanggani, atau yang batal dilepas, membawa unggahannya.
        if (mark is Mark.Following && isOn(mark)) load(Section.LATEST)
    }

    /** Keterangan video yang sedang ditunggu, yang bisa jadi belum menghitung tombol yang baru ditekan. */
    private var reading = 0

    private val isExpecting: Boolean get() = reading > 0 || personal?.isLoading == true

    private fun catchUp() {
        if (!isExpecting) pressed.caughtUp()
    }

    /** Keterangan sebuah video mulai diminta. Diakhiri dengan [read]. */
    fun startReading() {
        reading++
    }

    /**
     * Keterangan [video] sudah datang, atau gagal kalau [details] null. Tombol suka dan langganannya
     * disamakan dengan yang dikatakan YouTube di sana.
     */
    fun read(video: Video, details: Details?) {
        reading = (reading - 1).coerceAtLeast(0)
        val lists = personal?.lists
        if (lists != null && details != null) {
            details.liked?.let { likes[video.id] = pressed.chosen(Mark.Liked(video)) ?: it }
            // Halaman tanpa keterangan kanal tidak mengatakan apa-apa tentang langganannya.
            if (details.subscribed != null && details.channel.id.isNotEmpty()) {
                val mark = Mark.Following(details.channel)
                val on = pressed.chosen(mark) ?: details.subscribed
                if (on != lists.isFollowing(mark.id)) show(mark, on)
            }
        }
        catchUp()
    }

    /** Menulis akunnya ke berkas setelah tidak berubah sebentar. */
    private fun save() {
        saving?.cancel()
        saving = scope.launch {
            delay(SETTLE_MS)
            saving = null
            write()
        }
    }

    /** Menulis yang masih menunggu sekarang juga, karena prosesnya bisa segera dihentikan. */
    fun flush() {
        val waiting = saving ?: return
        waiting.cancel()
        saving = null
        scope.launch { write() }
    }

    private suspend fun write() {
        val now = personal ?: return
        val saved = SavedAccount(cookies, now.account, now.lists)
        val mine = turn
        withContext(io) {
            // Akun yang keburu ditinggalkan tidak ditulis lagi.
            synchronized(file) { if (mine == turn) vault.save(saved) }
        }
    }

    companion object {
        /** Beranda dan topik dimuat ulang kalau sudah lebih lama dari ini. */
        const val TOPICS_AGE = 40L * 60 * 1000

        /** Unggahan langganan diperiksa lagi kalau sudah lebih lama dari ini. */
        const val LATEST_AGE = 15L * 60 * 1000

        /** Isi Koleksi bisa berubah dari perangkat lain, jadi dimuat ulang setelah selama ini. */
        const val COLLECTION_AGE = 60L * 1000

        private const val SETTLE_MS = 1_000L
    }
}
