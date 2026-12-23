package site.bftx.video.ui

import android.app.Application
import android.content.Context
import android.content.Intent
import android.net.Uri
import android.os.SystemClock
import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.viewModelScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.launch
import site.bftx.video.VideoApp
import site.bftx.video.data.Channel
import site.bftx.video.data.ChannelFeed
import site.bftx.video.data.ChannelPage
import site.bftx.video.data.ChannelTab
import site.bftx.video.data.Feed
import site.bftx.video.data.Filter
import site.bftx.video.data.From
import site.bftx.video.data.Library
import site.bftx.video.data.Link
import site.bftx.video.data.Lists
import site.bftx.video.data.Mark
import site.bftx.video.data.News
import site.bftx.video.data.Onward
import site.bftx.video.data.Playlist
import site.bftx.video.data.PlaylistPage
import site.bftx.video.data.Repo
import site.bftx.video.data.SearchPage
import site.bftx.video.data.Settings
import site.bftx.video.data.Shelf
import site.bftx.video.data.Sort
import site.bftx.video.data.Store
import site.bftx.video.data.Topic
import site.bftx.video.data.Video
import site.bftx.video.data.videos
import site.bftx.video.news.NewsJob
import site.bftx.video.news.Notices
import site.bftx.video.play.Hub
import site.bftx.video.play.PlayNotes

enum class Tab(val label: String) {
    HOME("Beranda"),
    SEARCH("Cari"),
    FOLLOWING("Langganan"),
    LIBRARY("Koleksi"),
}

/** Daftar di Koleksi yang punya halamannya sendiri. */
enum class Kept(val title: String) {
    HISTORY("Riwayat di HP ini"),
    YOUTUBE_HISTORY("Riwayat YouTube"),
    LATER("Tonton nanti"),
    LIKED("Disukai"),
    PLAYLISTS("Playlist"),
    CHANNELS("Kanal langganan"),
}

sealed interface Screen {
    /** Halaman awal sebuah tab. */
    data class Root(val tab: Tab) : Screen

    data class OfTopic(val topic: Topic) : Screen

    data class OfChannel(val id: String, val name: String = "") : Screen

    data class OfPlaylist(val id: String, val title: String = "") : Screen

    data class OfList(val list: Kept) : Screen
}

/** Satu halaman di tumpukannya. Halaman yang sama bisa terbuka di dua tab. */
data class Place(val tab: Tab, val depth: Int, val screen: Screen)

data class SearchView(
    val query: String,
    val filter: Filter,
    val page: Load<SearchPage> = Load.Loading,
    val list: Stretch = Stretch(),
)

/** Isi satu tab kanal. */
data class TabView(
    val list: Load<Stretch> = Load.Loading,
    val sorts: List<Sort> = emptyList(),
    /** Nama urutan yang dipilih. Null untuk urutan bawaan YouTube. */
    val sort: String? = null,
)

data class ChannelView(
    val page: Load<ChannelPage> = Load.Loading,
    /** Kunci tab yang sedang dibuka. */
    val tab: String = HOME,
    val tabs: Map<String, TabView> = emptyMap(),
) {
    companion object {
        /** Tab yang isinya datang bersama halaman kanalnya. */
        const val HOME = "home"
    }
}

data class PlaylistView(val page: Load<PlaylistPage> = Load.Loading, val list: Stretch = Stretch())

/** Hasil pencarian versi baru aplikasi. */
sealed interface UpdateState {
    /** Belum dicari sejak aplikasi dibuka. */
    data object Unknown : UpdateState

    data object Checking : UpdateState

    /** Yang sedang berjalan sudah yang terbaru. */
    data object Latest : UpdateState

    data class Newer(val version: String) : UpdateState

    data object Failed : UpdateState
}

@Stable
class AppVm(app: Application) : AndroidViewModel(app) {
    private val video = app as VideoApp
    val store: Store = video.store
    val hub = Hub(app, viewModelScope)
    val akun = Akun(viewModelScope, Repo, video.vault, ::say, ::switched)
    val watch = Tontonan(viewModelScope, hub, akun, store)

    var library by mutableStateOf<Library>(store.library.value)
        private set

    var settings by mutableStateOf<Settings>(store.settings.value)
        private set

    /** Kabar tentang video baru dari kanal yang loncengnya menyala. */
    var news by mutableStateOf<News>(store.news.value)
        private set

    // Halaman.

    var tab by mutableStateOf(Tab.HOME)
        private set

    private val stacks = mutableStateMapOf<Tab, List<Screen>>().apply {
        for (tab in Tab.entries) put(tab, listOf(Screen.Root(tab)))
    }

    val stack: List<Screen> get() = stacks.getValue(tab)

    val screen: Screen get() = stack.last()

    val place: Place get() = Place(tab, stack.size, screen)

    /** Semua halaman yang masih ada di tumpukan mana pun. */
    val places: Set<Place>
        get() = stacks.flatMapTo(HashSet()) { (tab, stack) -> stack.mapIndexed { at, screen -> Place(tab, at + 1, screen) } }

    /** Bertambah setiap kali tab yang halaman awalnya sedang tampil diketuk lagi. */
    var tapped by mutableIntStateOf(0)
        private set

    /** Halaman masuk Google sedang terbuka. */
    var signingIn by mutableStateOf(false)
        private set

    val canGoBack: Boolean get() = stack.size > 1 || tab != Tab.HOME

    fun select(next: Tab) {
        when {
            next != tab -> tab = next
            stack.size > 1 -> stacks[tab] = stack.take(1)
            else -> tapped++
        }
        load(screen)
    }

    fun back() {
        if (stack.size > 1) stacks[tab] = stack.dropLast(1) else tab = Tab.HOME
        load(screen)
    }

    /** Membuka [next] di atas halaman sekarang. Video yang sedang tampil penuh mengecil dulu. */
    fun go(next: Screen) {
        watch.shrink()
        closeSettings()
        if (screen != next) stacks[tab] = (stack + next).let { if (it.size > DEPTH) it.take(1) + it.takeLast(DEPTH - 1) else it }
        load(next)
    }

    fun openChannel(id: String?, name: String = "") {
        if (!id.isNullOrEmpty()) go(Screen.OfChannel(id, name))
    }

    fun openPlaylist(playlist: Playlist) = go(Screen.OfPlaylist(playlist.id, playlist.title))

    // Pengaturan.

    /** Pengaturan sedang terbuka di atas halamannya. */
    var inSettings by mutableStateOf(false)
        private set

    /** Bagian Pengaturan yang terbuka. Null selama yang tampil daftar bagiannya. */
    var section by mutableStateOf<Bagian?>(null)
        private set

    /** Membuka Pengaturan di [section], atau di daftar bagiannya. */
    fun openSettings(section: Bagian? = null) {
        watch.shrink()
        openSection(section)
        inSettings = true
    }

    fun openSection(section: Bagian?) {
        this.section = section
    }

    /** Bagian yang terbuka tidak diganti, karena masih terlihat selama Pengaturan bergeser keluar. */
    fun closeSettings() {
        inSettings = false
    }

    /** Meminta isi sebuah halaman, kalau belum ada atau sudah lama. */
    fun load(screen: Screen) {
        pulled = false
        if (akun.state == AccountState.Opening) return
        val signed = akun.personal != null
        when (screen) {
            is Screen.Root -> when (screen.tab) {
                Tab.HOME -> enterHome()
                Tab.SEARCH -> {}
                Tab.FOLLOWING -> if (signed) {
                    // Yang sudah diberitahukan harus ada di daftarnya.
                    val listed = uploads.mapTo(HashSet()) { it.id }
                    akun.refresh(listOf(Section.LATEST), if (news.unseen.all { it.id in listed }) Akun.LATEST_AGE else 0)
                    akun.refresh(listOf(Section.CHANNELS), Akun.LATEST_AGE)
                } else {
                    checkIfOld()
                }
                Tab.LIBRARY -> if (signed) akun.refresh(Section.COLLECTION, Akun.COLLECTION_AGE)
            }
            is Screen.OfTopic -> needTopics(listOf(screen.topic), Akun.TOPICS_AGE)
            is Screen.OfChannel -> if (channels[screen.id]?.page.let { it == null || it is Load.Failed }) loadChannel(screen.id)
            is Screen.OfPlaylist -> if (playlists[screen.id]?.page.let { it == null || it is Load.Failed }) loadPlaylist(screen.id)
            is Screen.OfList -> if (signed) akun.refresh(Section.COLLECTION, Akun.COLLECTION_AGE)
        }
    }

    // Beranda dan topik.

    private val topics = mutableStateMapOf<Topic, Load<List<Shelf>>>()
    private val topicsAt = HashMap<Topic, Long>()

    /** Beranda dari rak-rak topik, setelah semuanya datang. */
    var home by mutableStateOf<HomeParts?>(null)
        private set

    /** Topik yang jawabannya sedang ditunggu, juga yang isi lamanya masih tampil. */
    private var asking by mutableStateOf<Set<Topic>>(emptySet())

    private var pulled by mutableStateOf(false)

    /** Halaman ini sedang dimuat ulang karena ditarik ke bawah. */
    val refreshing: Boolean
        get() {
            if (!pulled) return false
            val progress = akun.personal?.progress.orEmpty()
            return when (val now = screen) {
                is Screen.OfTopic -> now.topic in asking
                Screen.Root(Tab.HOME) -> if (akun.personal?.hasHome == true) progress[Section.HOME] == Load.Loading else asking.isNotEmpty()
                Screen.Root(Tab.FOLLOWING) -> checking || progress[Section.LATEST] == Load.Loading
                else -> Section.COLLECTION.any { progress[it] == Load.Loading }
            }
        }

    fun topic(topic: Topic): Load<List<Shelf>> = topics[topic] ?: Load.Loading

    /** Topiknya sudah dijawab semua dan tidak ada yang berisi. */
    val homeFailed: Load.Failed?
        get() {
            val all = Topic.entries.map { topics[it] }
            if (all.any { it.isWaiting || !it.value.isNullOrEmpty() }) return null
            return all.filterIsInstance<Load.Failed>().firstOrNull() ?: Load.Failed(offline = false)
        }

    private fun enterHome() {
        arrange()
        val personal = akun.personal
        if (personal != null) {
            akun.refresh(listOf(Section.HOME), Akun.TOPICS_AGE)
            // Saat aplikasi baru dibuka, yang lain menunggu berandanya.
            if (akun.isAsked(Section.LATEST)) akun.refresh(Section.BASICS, Akun.LATEST_AGE)
        } else {
            checkIfOld()
        }
        needGeneralHome()
    }

    /** Beranda umum dipakai tanpa akun, atau kalau akunnya tidak diberi rekomendasi. */
    fun needGeneralHome() {
        if (akun.personal?.hasHome != true) needTopics(Topic.entries, Akun.TOPICS_AGE)
    }

    private fun needTopics(wanted: List<Topic>, age: Long) {
        for (topic in wanted) {
            val recent = topicsAt[topic]?.let { SystemClock.elapsedRealtime() - it <= age } == true
            if (!recent || topics[topic] is Load.Failed) loadTopic(topic)
        }
    }

    private fun loadTopic(topic: Topic) {
        if (topic in asking) return
        asking += topic
        topicsAt[topic] = SystemClock.elapsedRealtime()
        // Isi lamanya tetap tampil sampai yang baru datang.
        if (topics[topic].value.isNullOrEmpty()) topics[topic] = Load.Loading
        viewModelScope.launch {
            val answer = Load.of { Repo.topic(topic) }
            asking -= topic
            if (answer is Load.Ready || topics[topic].value.isNullOrEmpty()) topics[topic] = answer
            arrange()
        }
    }

    /** Disusun setelah semua topik datang, supaya gambar besarnya tidak berganti-ganti selama dimuat. */
    private fun arrange() {
        if (asking.isNotEmpty() || Topic.entries.any { topics[it].isWaiting }) return
        // Selama belum ada satu topik pun yang berisi, yang tampil tanda tunggu atau pesan galatnya.
        home = if (homeFailed != null) null else HomeParts.arrange(topics.mapValues { it.value.value.orEmpty() }, library.suggested(HomeParts.SHELF))
    }

    /** Memuat ulang beranda atau halaman topik yang ditarik ke bawah. */
    fun refresh() {
        pulled = true
        val signed = akun.personal != null
        when (val now = screen) {
            is Screen.OfTopic -> loadTopic(now.topic)
            Screen.Root(Tab.HOME) -> if (akun.personal?.hasHome == true) {
                akun.refresh(listOf(Section.HOME) + Section.BASICS, 0)
            } else {
                Topic.entries.forEach(::loadTopic)
                if (signed) akun.refresh(listOf(Section.HOME), 0)
            }
            Screen.Root(Tab.FOLLOWING) -> if (signed) akun.refresh(listOf(Section.LATEST, Section.CHANNELS), 0) else checkLatest()
            Screen.Root(Tab.LIBRARY), is Screen.OfList -> akun.refresh(Section.COLLECTION, 0)
            else -> {}
        }
    }

    // Pencarian.

    var typed by mutableStateOf("")
        private set

    var suggestions by mutableStateOf<List<String>>(emptyList())
        private set

    var search by mutableStateOf<SearchView?>(null)
        private set

    private var suggesting: Job? = null

    fun type(text: String) {
        typed = text
        suggesting?.cancel()
        if (text.isBlank()) {
            suggestions = emptyList()
            return
        }
        suggesting = viewModelScope.launch {
            delay(SUGGEST_MS)
            Load.of { Repo.suggest(text) }.value?.let { suggestions = it }
        }
    }

    /** Kolomnya diketuk lagi setelah mencari: saran untuk tulisan yang masih ada di sana. */
    fun suggestAgain() {
        if (typed.isNotBlank() && suggestions.isEmpty()) type(typed)
    }

    /** Mencari [text], atau langsung membukanya kalau berupa alamat YouTube. */
    fun lookFor(text: String) {
        val query = text.trim()
        if (query.isEmpty()) return
        suggesting?.cancel()
        suggestions = emptyList()
        val link = Repo.link(query)
        if (link != null) {
            typed = ""
            return follow(link)
        }
        typed = query
        if (settings.keepHistory) store.change { it.searched(query) }
        startSearch(query, Filter.ALL)
    }

    fun filter(filter: Filter) {
        search?.let { startSearch(it.query, filter) }
    }

    fun retrySearch() {
        search?.let { startSearch(it.query, it.filter) }
    }

    /** Mengosongkan kolom cari dan hasilnya. */
    fun clearSearch() {
        type("")
        search = null
    }

    private fun startSearch(query: String, filter: Filter) {
        search = SearchView(query, filter)
        viewModelScope.launch {
            val answer = Load.of { Repo.search(query, filter) }
            search = search?.takeIf { it.query == query && it.filter == filter }
                ?.copy(page = answer, list = answer.value?.feed?.let(Stretch::of) ?: Stretch())
                ?: search
        }
    }

    fun moreResults() {
        val now = search ?: return
        val token = now.list.more ?: return
        if (now.list.busy) return
        search = now.copy(list = now.list.copy(busy = true))
        viewModelScope.launch {
            val answer = Load.of { Repo.more(From.SEARCH, token) }
            search = search?.let { if (it.list.more == token) it.copy(list = it.list.next(answer)) else it }
        }
    }

    private fun Stretch.next(answer: Load<Feed>): Stretch = answer.value?.let(::plus) ?: ended()

    // Kanal.

    private val channels = mutableStateMapOf<String, ChannelView>()

    fun channel(id: String): ChannelView = channels[id] ?: ChannelView()

    private fun editChannel(id: String, change: (ChannelView) -> ChannelView) {
        channels[id]?.let { channels[id] = change(it) }
    }

    fun loadChannel(id: String) {
        if (id !in channels && channels.size >= PAGES_KEPT) channels.clear()
        channels[id] = ChannelView()
        viewModelScope.launch {
            val answer = Load.of { Repo.channel(id) }
            editChannel(id) { it.copy(page = answer) }
        }
    }

    fun openTab(id: String, tab: ChannelTab) {
        editChannel(id) { it.copy(tab = tab.key) }
        val old = channels[id]?.tabs?.get(tab.key)
        if (tab.key == ChannelView.HOME || (old != null && old.list !is Load.Failed)) return
        loadTab(id, tab, old?.sorts?.firstOrNull { it.name == old.sort })
    }

    fun sortTab(id: String, tab: ChannelTab, sort: Sort) = loadTab(id, tab, sort)

    private fun loadTab(id: String, tab: ChannelTab, sort: Sort?) {
        val key = tab.key
        editChannel(id) { view ->
            view.copy(tabs = view.tabs + (key to TabView(sorts = view.tabs[key]?.sorts.orEmpty(), sort = sort?.name)))
        }
        viewModelScope.launch {
            // Kunci urutan sudah menunjuk kanal dan tabnya. Jawabannya daftarnya saja, tanpa pilihan urutan.
            val answer = Load.of { if (sort == null) Repo.channelTab(id, tab.params) else ChannelFeed(Repo.more(From.CHANNEL, sort.token)) }
            editChannel(id) { view ->
                val old = view.tabs[key]
                if (old == null || old.sort != sort?.name) return@editChannel view
                val list = when (answer) {
                    is Load.Ready -> Load.Ready(Stretch.of(answer.value.feed))
                    is Load.Failed -> answer
                    Load.Loading -> Load.Loading
                }
                val sorts = answer.value?.sorts?.ifEmpty { null } ?: old.sorts
                view.copy(tabs = view.tabs + (key to TabView(list, sorts, sort?.name)))
            }
        }
    }

    fun moreOfTab(id: String, key: String) {
        val list = channels[id]?.tabs?.get(key)?.list.value ?: return
        val token = list.more ?: return
        if (list.busy) return
        editTab(id, key) { it.copy(busy = true) }
        viewModelScope.launch {
            val answer = Load.of { Repo.more(From.CHANNEL, token) }
            editTab(id, key) { if (it.more == token) it.next(answer) else it }
        }
    }

    private fun editTab(id: String, key: String, change: (Stretch) -> Stretch) = editChannel(id) { view ->
        val old = view.tabs[key]
        val list = old?.list.value ?: return@editChannel view
        view.copy(tabs = view.tabs + (key to old!!.copy(list = Load.Ready(change(list)))))
    }

    // Playlist.

    private val playlists = mutableStateMapOf<String, PlaylistView>()

    fun playlist(id: String): PlaylistView = playlists[id] ?: PlaylistView()

    fun loadPlaylist(id: String) {
        if (id !in playlists && playlists.size >= PAGES_KEPT) playlists.clear()
        playlists[id] = PlaylistView()
        viewModelScope.launch {
            val answer = Load.of { Repo.playlist(id) }
            if (id in playlists) playlists[id] = PlaylistView(answer, answer.value?.feed?.let(Stretch::of) ?: Stretch())
        }
    }

    fun moreOfPlaylist(id: String) {
        val list = playlists[id]?.list ?: return
        val token = list.more ?: return
        if (list.busy) return
        playlists[id] = playlists.getValue(id).copy(list = list.copy(busy = true))
        viewModelScope.launch {
            val answer = Load.of { Repo.more(From.PLAYLIST, token) }
            val now = playlists[id] ?: return@launch
            if (now.list.more == token) playlists[id] = now.copy(list = now.list.next(answer))
        }
    }

    // Unggahan terbaru kanal langganan, selama tidak memakai akun.

    var checking by mutableStateOf(false)
        private set

    /** Pemeriksaan terakhir gagal. */
    var checkFailed by mutableStateOf<Load.Failed?>(null)
        private set

    private fun checkIfOld() {
        val lists = library.lists
        if (lists.channels.isNotEmpty() && now() - lists.latestAt > Akun.LATEST_AGE / 1000) checkLatest()
    }

    fun checkLatest() {
        val channels = library.lists.channels
        if (checking || channels.isEmpty()) return
        checking = true
        viewModelScope.launch {
            val answer = Load.of { video.checker.check(channels) }
            checkFailed = if (answer.value == false) Load.Failed(offline = true) else answer as? Load.Failed
            checking = false
            // Kanal yang dilanggani selama pemeriksaan tadi belum ikut diperiksa.
            if (library.lists.channels.any { it !in channels }) checkLatest()
        }
    }

    // Pemberitahuan video baru.

    /** Isi halaman Langganan, termasuk Shorts-nya. */
    val uploads: List<Video> get() = akun.personal?.latest?.let { it.videos + it.shorts } ?: library.lists.latest

    fun setNotify(on: Boolean) = store.update { it.withNotify(on) }

    fun setBell(channel: Channel, on: Boolean) {
        store.update { it.withBell(channel.id, on) }
        say("Video baru dari ${channel.name} ${if (on) "diberitahukan" else "tidak diberitahukan lagi"}")
    }

    /** Kanal yang loncengnya menyala. Null selama akunnya belum selesai dibaca. */
    private fun ringing(): Set<String>? =
        if (akun.state == AccountState.Opening) null else lists.channels.map { it.id }.filterTo(LinkedHashSet(), settings::rings)

    private fun followBells(ringing: Set<String>) {
        store.note { it.following(ringing) }
        NewsJob.schedule(video, on = ringing.isNotEmpty())
        val unread = store.news.value.unread
        if (unread.isEmpty()) return
        val channels = lists.channels.filter { it.id in unread }
        viewModelScope.launch { Load.of { video.checker.read(channels) } }
    }

    /** Halaman Langganan sedang dilihat. */
    fun sawUploads() {
        store.note { it.looked(uploads) }
        Notices.clear(video)
    }

    /** Membuka halaman Langganan dari notifikasinya. */
    fun showUploads() {
        watch.shrink()
        closeSettings()
        stacks[Tab.FOLLOWING] = listOf(Screen.Root(Tab.FOLLOWING))
        tab = Tab.FOLLOWING
        load(screen)
    }

    /** Aplikasinya tampil lagi. Halaman Langganan yang masih terbuka diperiksa kalau sudah lama. */
    fun returned() {
        if (screen == Screen.Root(Tab.FOLLOWING)) load(screen)
    }

    private fun opened(id: String) {
        store.note { it.opened(id) }
        Notices.clear(video, id, store.news.value.unseen)
    }

    // Tombol suka, Tonton nanti, langganan, dan simpan.

    /** Daftar yang sedang dipakai: milik akun selama masuk, atau yang di HP ini. */
    val lists: Lists get() = akun.personal?.lists ?: library.lists

    fun isOn(mark: Mark): Boolean = if (akun.personal != null) akun.isOn(mark) else library.lists.has(mark)

    /** Menekan sebuah tombol. Mengembalikan keadaan barunya. */
    fun toggle(mark: Mark): Boolean {
        val on = !isOn(mark)
        if (mark is Mark.Following && !on) store.update { it.copy(bells = it.bells - mark.id) }
        if (akun.personal != null) {
            akun.set(mark, on)
            // Keterangan yang tersimpan belum menghitung tombol ini.
            if (mark is Mark.Liked) Repo.forgetDetails(mark.id)
        } else {
            store.mark(mark, on)
            if (mark is Mark.Following && on) checkLatest()
        }
        return on
    }

    fun toggleLater(video: Video) {
        say(if (toggle(Mark.Later(video))) "Disimpan di Tonton nanti" else "Dihapus dari Tonton nanti")
    }

    // Akun Google.

    fun startSignIn() {
        hub.pause()
        akun.dismiss()
        signingIn = true
    }

    fun cancelSignIn() {
        signingIn = false
    }

    fun signedIn(cookies: List<Pair<String, String>>) {
        signingIn = false
        akun.welcome(cookies)
    }

    /** Menyesuaikan yang sedang tampil setelah akunnya berganti. */
    private fun switched() {
        playlists.clear()
        watch.forget()
        if (akun.personal == null) {
            // Tonton nanti dan video yang disukai hanya bisa dibuka pemiliknya.
            for (tab in Tab.entries) stacks[tab] = stacks.getValue(tab).filterNot(::isPrivate)
        }
        load(screen)
    }

    private fun isPrivate(screen: Screen): Boolean = when (screen) {
        is Screen.OfPlaylist -> screen.id == Playlist.LATER || screen.id == Playlist.LIKED
        is Screen.OfList -> screen.list == Kept.YOUTUBE_HISTORY
        else -> false
    }

    // Pemutaran.

    /** Memutar [video]. Shorts dibuka di halamannya sendiri, dan disambung Shorts lain. */
    fun open(video: Video, from: Int? = null) = if (video.short) shorts(listOf(video), 0) else watch.open(video, from)

    /** Menonton [videos], semuanya Shorts, mulai dari yang ke-[index]. [rest] lanjutan daftarnya. */
    fun shorts(videos: List<Video>, index: Int, rest: Onward? = null) {
        if (index in videos.indices) watch.shorts(videos, index, rest)
    }

    /** Memutar [videos] berurutan mulai dari yang ke-[index]. */
    fun play(videos: List<Video>, index: Int, title: String) {
        if (index in videos.indices) watch.playlist(videos, index, title)
    }

    fun playNext(video: Video) {
        if (hub.state.value.video == null) return open(video)
        hub.playNext(video)
        say("Diputar setelah video ini")
    }

    fun enqueue(video: Video) {
        if (hub.state.value.video == null) return open(video)
        hub.enqueue(video)
        say("Masuk ke antrean")
    }

    // Tautan.

    /** Membuka tautan atau tulisan yang dibagikan ke aplikasi ini. */
    fun follow(text: String) {
        // Tautannya sering dibagikan bersama judul videonya.
        val link = Repo.link(text.trim()) ?: text.split(BLANK).filter { "youtu" in it }.firstNotNullOfOrNull(Repo::link)
        when {
            link != null -> follow(link)
            "://" in text -> say("Tautan itu bukan dari YouTube")
            else -> searchFor(text)
        }
    }

    /** Mencari [text] di tab Cari, dari halaman mana pun. */
    fun searchFor(text: String) {
        watch.shrink()
        closeSettings()
        stacks[Tab.SEARCH] = listOf(Screen.Root(Tab.SEARCH))
        tab = Tab.SEARCH
        lookFor(text.take(MAX_QUERY))
    }

    /** Membuka bagian tulisan yang diketuk: melompat ke waktunya, mencari tagarnya, atau membuka alamatnya. */
    fun follow(context: Context, spot: Spot) {
        when (spot) {
            is Spot.Time -> hub.seekTo(spot.seconds * 1000L)
            is Spot.Tag -> searchFor(spot.word)
            is Spot.Address -> Repo.link(spot.url)?.let(::follow) ?: openOutside(context, spot.url)
        }
    }

    private fun follow(link: Link) {
        when (link) {
            is Link.ToVideo -> open(known(link.id).let { if (link.short) it.copy(short = true) else it }, link.start)
            is Link.ToPlaylist -> go(Screen.OfPlaylist(link.id))
            is Link.ToChannel -> go(Screen.OfChannel(link.id))
            is Link.ToHandle -> viewModelScope.launch {
                when (val answer = Load.of { Repo.handle(link.handle) }) {
                    is Load.Ready -> go(Screen.OfChannel(answer.value))
                    is Load.Failed -> say(if (answer.offline) "Tidak bisa terhubung ke YouTube" else "Kanal ${link.handle} tidak ditemukan")
                    Load.Loading -> {}
                }
            }
        }
    }

    /** Video dengan keterangan yang sudah pernah dilihat aplikasi ini. */
    private fun known(id: String): Video =
        library.history.firstOrNull { it.video.id == id }?.video
            ?: (lists.later + lists.liked + lists.latest + news.unseen).firstOrNull { it.id == id }
            ?: search?.list?.items?.videos?.firstOrNull { it.id == id }
            ?: Video(id)

    fun share(context: Context, title: String, address: String) {
        val send = Intent(Intent.ACTION_SEND).setType("text/plain").putExtra(Intent.EXTRA_SUBJECT, title).putExtra(Intent.EXTRA_TEXT, address)
        runCatching { context.startActivity(Intent.createChooser(send, null)) }
    }

    /**
     * Membuka [url] di aplikasi lain. Tautan YouTube bisa kembali ke aplikasi ini kalau dijadikan
     * pembuka tautannya, jadi yang dicari peramban.
     */
    fun openOutside(context: Context, url: String) {
        val intent = Intent(Intent.ACTION_VIEW, Uri.parse(url)).addCategory(Intent.CATEGORY_BROWSABLE)
        val browser = Intent(Intent.ACTION_VIEW, Uri.parse("https://")).addCategory(Intent.CATEGORY_BROWSABLE)
        val name = context.packageManager.resolveActivity(browser, 0)?.activityInfo?.packageName
        // Beberapa HP menjawab dengan layar pemilih sistem kalau belum ada peramban bawaan.
        if (name != null && name != "android" && name != context.packageName) intent.setPackage(name)
        runCatching { context.startActivity(intent) }.onFailure { say("Tidak ada peramban di HP ini") }
    }

    // Versi baru aplikasi.

    var update by mutableStateOf<UpdateState>(UpdateState.Unknown)
        private set

    /** Versi baru yang ditawarkan di beranda. */
    val offered: String? get() = (update as? UpdateState.Newer)?.version?.takeIf { settings.checkUpdates }

    /** Mencari versi baru, kalau yang terakhir sudah lewat sehari. Jam HP yang pernah salah tidak menahannya. */
    fun checkUpdateIfDue() {
        if (settings.checkUpdates && now() - settings.updateChecked !in 0 until UPDATE_EVERY) checkUpdate()
    }

    /** Versi baru yang sudah diketahui tetap tampil selama dicari lagi. */
    fun checkUpdate() {
        if (update == UpdateState.Checking) return
        if (update !is UpdateState.Newer) update = UpdateState.Checking
        viewModelScope.launch {
            when (val answer = Load.of { Repo.newestVersion() }) {
                is Load.Ready -> {
                    val (version, newer) = answer.value
                    update = if (newer) UpdateState.Newer(version) else UpdateState.Latest
                    store.update { it.copy(updateChecked = now(), updateFound = version) }
                }
                else -> if (update == UpdateState.Checking) update = UpdateState.Failed
            }
        }
    }

    /** Versi baru yang ditemukan sebelum aplikasi ditutup. */
    private suspend fun recallUpdate() {
        val found = store.settings.value.updateFound ?: return
        val newer = Load.of { Repo.isNewer(found) }.value == true
        if (newer && update == UpdateState.Unknown) update = UpdateState.Newer(found)
    }

    // Keterangan singkat di bawah layar.

    var notice by mutableStateOf<String?>(null)
        private set

    private var noticing: Job? = null

    fun say(text: String) {
        notice = text
        noticing?.cancel()
        noticing = viewModelScope.launch {
            delay(NOTICE_MS)
            notice = null
        }
    }

    /** Menulis semua yang menunggu ke berkas, karena prosesnya bisa segera dihentikan. */
    fun flush() {
        store.flush()
        akun.flush()
    }

    override fun onCleared() {
        flush()
        hub.release()
    }

    // Di urutan terakhir, karena isinya langsung berjalan dan memakai semua yang ada di atas.
    init {
        viewModelScope.launch { store.library.collect { library = it } }
        viewModelScope.launch { store.settings.collect { settings = it } }
        viewModelScope.launch { store.news.collect { news = it } }
        viewModelScope.launch { hub.state.collect(watch::follow) }
        viewModelScope.launch { PlayNotes.slept.collect { say("Timer tidur selesai") } }
        viewModelScope.launch { hub.state.map { it.video?.id }.distinctUntilChanged().collect { if (it != null) opened(it) } }
        viewModelScope.launch { recallUpdate() }
        akun.reopen { load(screen) }
        viewModelScope.launch {
            // Halaman pertama didahulukan.
            delay(BELLS_MS)
            snapshotFlow(::ringing).collect { if (it != null) followBells(it) }
        }
    }

    companion object {
        /** Halaman kanal dan playlist yang isinya diingat. */
        private const val PAGES_KEPT = 16

        /** Halaman yang ditumpuk di satu tab. */
        private const val DEPTH = 20
        private const val SUGGEST_MS = 150L
        private const val BELLS_MS = 1_000L
        private const val NOTICE_MS = 2_600L
        private const val MAX_QUERY = 120

        /** Jarak antara dua pencarian versi baru, dalam detik. */
        private const val UPDATE_EVERY = 24 * 60 * 60L
        private val BLANK = Regex("""\s+""")

        fun now(): Long = System.currentTimeMillis() / 1000
    }
}
