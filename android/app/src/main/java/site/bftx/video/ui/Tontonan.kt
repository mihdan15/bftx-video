package site.bftx.video.ui

import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.geometry.Rect
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.launch
import site.bftx.video.data.Comments
import site.bftx.video.data.Cue
import site.bftx.video.data.Details
import site.bftx.video.data.Feed
import site.bftx.video.data.From
import site.bftx.video.data.Item
import site.bftx.video.data.Opened
import site.bftx.video.data.Repo
import site.bftx.video.data.Settings
import site.bftx.video.data.Sort
import site.bftx.video.data.Store
import site.bftx.video.data.Track
import site.bftx.video.data.Video
import site.bftx.video.play.Hub
import site.bftx.video.play.PlayState

/** Letak halaman tonton di layar. */
enum class Stage { HIDDEN, MINI, FULL }

/** Bagian lembar setelan video. */
enum class Panel { MAIN, QUALITY, SPEED, CAPTIONS }

/** Balasan sebuah komentar. */
data class RepliesView(val open: Boolean, val page: Load<Comments> = Load.Loading, val busy: Boolean = false)

/** Komentar sebuah video, dan balasan yang sudah dibuka. */
data class CommentsView(
    val page: Load<Comments> = Load.Loading,
    /** Nama urutan yang dipilih. Null untuk urutan bawaan YouTube. */
    val sort: String? = null,
    /** Pilihan urutannya, yang tetap tampil selama urutan lain dimuat. */
    val sorts: List<Sort> = emptyList(),
    /** Lanjutannya sedang dimuat. */
    val busy: Boolean = false,
    /** Balasan menurut kuncinya di komentarnya. */
    val replies: Map<String, RepliesView> = emptyMap(),
)

/** Isi halaman tonton di luar videonya. */
data class WatchView(
    val details: Load<Details> = Load.Loading,
    val related: Stretch = Stretch(),
    /** Null selama komentarnya belum dibuka. */
    val comments: CommentsView? = null,
)

/** Halaman tonton: video yang diminta, keterangan, komentar, dan subtitlenya. */
@Stable
class Tontonan(private val scope: CoroutineScope, private val hub: Hub, private val akun: Akun, private val store: Store) {
    /** Video yang diminta tetapi belum dijawab layanan pemutar. */
    var pending by mutableStateOf<Video?>(null)
        private set

    private var full by mutableStateOf(false)
    private var closed by mutableStateOf(false)

    var fullscreen by mutableStateOf(false)
        private set

    /** Lembar setelan video yang sedang terbuka. */
    var panel by mutableStateOf<Panel?>(null)

    /** Letak videonya di jendela, untuk menghaluskan perpindahan ke gambar kecil sistem. */
    var bounds: Rect? = null

    /** Bertambah setiap kali keterangan yang tersimpan dibuang, supaya diminta lagi. */
    var turn by mutableIntStateOf(0)
        private set

    private val views = mutableStateMapOf<String, WatchView>()

    /** Video di halaman tonton. */
    fun shown(play: PlayState): Video? = if (closed) null else pending ?: play.video

    fun stage(play: PlayState): Stage = when {
        shown(play) == null -> Stage.HIDDEN
        full -> Stage.FULL
        else -> Stage.MINI
    }

    /** Dipanggil setiap kali keadaan pemutar berubah. */
    fun follow(play: PlayState) {
        if (play.video == null) {
            closed = false
            if (pending == null) fullscreen = false
        }
        if (play.video?.id == pending?.id) pending = null
    }

    fun open(video: Video, from: Int?) {
        val play = hub.state.value
        val same = !closed && pending == null && play.video?.id == video.id
        closed = false
        full = true
        if (same) {
            if (from != null) hub.seekTo(from * 1000L)
            if (!play.wanted) hub.togglePause()
        } else {
            pending = video
            hub.open(video, from)
        }
    }

    fun playlist(videos: List<Video>, index: Int, title: String) {
        closed = false
        full = true
        pending = videos[index]
        hub.playlist(videos, index, title)
    }

    fun expand() {
        full = true
    }

    /** Mengecilkan videonya di atas halaman lain. */
    fun shrink() {
        full = false
        fullscreen = false
        panel = null
    }

    /** Menghentikan videonya dan menutup halaman tonton. */
    fun close() {
        closed = true
        full = false
        fullscreen = false
        panel = null
        pending = null
        hub.close()
    }

    fun showFullscreen(on: Boolean) {
        fullscreen = on
    }

    fun view(id: String): WatchView = views[id] ?: WatchView()

    private fun edit(id: String, change: (WatchView) -> WatchView) {
        views[id]?.let { views[id] = change(it) }
    }

    /** Memuat keterangan [video], kecuali sudah ada atau sedang dimuat. */
    fun need(video: Video) {
        val old = views[video.id]
        if (old != null && old.details !is Load.Failed) return
        if (old == null && views.size >= KEPT) views.keys.filter { it != hub.state.value.video?.id }.forEach(views::remove)
        views[video.id] = WatchView()
        akun.startReading()
        val mine = turn
        scope.launch {
            val answer = Load.of { Repo.details(video.id) }
            akun.read(video, answer.value.takeIf { mine == turn })
            if (mine != turn) return@launch
            edit(video.id) { it.copy(details = answer, related = answer.value?.let(::related) ?: Stretch()) }
        }
    }

    private fun related(details: Details): Stretch = Stretch.of(Feed(details.related.map(Item::OfVideo), details.moreRelated))

    /** Membuang semua keterangan, karena isinya bergantung pada akun yang membacanya. */
    fun forget() {
        turn++
        views.clear()
        Repo.forgetDetails()
    }

    fun moreRelated(id: String) {
        val list = views[id]?.related ?: return
        val token = list.more ?: return
        if (list.busy) return
        edit(id) { it.copy(related = list.copy(busy = true)) }
        scope.launch {
            val answer = Load.of { Repo.more(From.RELATED, token) }
            edit(id) { it.copy(related = answer.value?.let(it.related::plus) ?: it.related.ended()) }
        }
    }

    // Komentar.

    private fun editComments(id: String, change: (CommentsView) -> CommentsView) =
        edit(id) { view -> view.copy(comments = view.comments?.let(change)) }

    /** Memuat komentar begitu bagiannya dibuka. */
    fun openComments(id: String) {
        val view = views[id] ?: return
        val token = view.details.value?.comments ?: return
        if (view.comments != null && view.comments.page !is Load.Failed) return
        loadComments(id, token, null)
    }

    fun sortComments(id: String, name: String, key: String) = loadComments(id, key, name)

    private fun loadComments(id: String, token: String, sort: String?) {
        edit(id) { it.copy(comments = CommentsView(sort = sort, sorts = it.comments?.sorts.orEmpty())) }
        scope.launch {
            val answer = Load.of { Repo.comments(token) }
            editComments(id) { if (it.sort == sort) it.copy(page = answer, sorts = answer.value?.sorts?.ifEmpty { null } ?: it.sorts) else it }
        }
    }

    fun moreComments(id: String) {
        val view = views[id]?.comments ?: return
        val token = view.page.value?.more ?: return
        if (view.busy) return
        editComments(id) { it.copy(busy = true) }
        scope.launch {
            val answer = Load.of { Repo.comments(token) }
            editComments(id) { now ->
                val old = now.page.value
                // Urutannya sudah diganti selama ditunggu.
                if (old == null || old.more != token) now else now.copy(page = Load.Ready(joined(old, answer.value)), busy = false)
            }
        }
    }

    /** Membuka atau menyembunyikan balasan dengan kunci [key]. */
    fun toggleReplies(id: String, key: String) {
        val old = views[id]?.comments?.replies?.get(key)
        if (old != null && old.page !is Load.Failed) {
            editReplies(id, key) { it.copy(open = !it.open) }
            return
        }
        editComments(id) { it.copy(replies = it.replies + (key to RepliesView(open = true))) }
        scope.launch {
            val answer = Load.of { Repo.comments(key) }
            editReplies(id, key) { it.copy(page = answer) }
        }
    }

    fun moreReplies(id: String, key: String) {
        val view = views[id]?.comments?.replies?.get(key) ?: return
        val token = view.page.value?.more ?: return
        if (view.busy) return
        editReplies(id, key) { it.copy(busy = true) }
        scope.launch {
            val answer = Load.of { Repo.comments(token) }
            editReplies(id, key) { now ->
                now.copy(page = now.page.value?.let { Load.Ready(joined(it, answer.value)) } ?: now.page, busy = false)
            }
        }
    }

    private fun editReplies(id: String, key: String, change: (RepliesView) -> RepliesView) = editComments(id) { view ->
        val old = view.replies[key] ?: return@editComments view
        view.copy(replies = view.replies + (key to change(old)))
    }

    /** Lanjutan yang gagal dimuat menutup daftarnya. */
    private fun joined(old: Comments, next: Comments?): Comments =
        old.copy(list = old.list + next?.list.orEmpty(), more = next?.more?.takeIf { next.list.isNotEmpty() })

    // Subtitle.

    private val cues = mutableStateMapOf<String, Load<List<Cue>>>()
    private val picked = mutableStateMapOf<String, Int>()

    /** Urutan subtitle yang tampil untuk [opened], menurut [settings]. */
    fun track(opened: Opened, settings: Settings): Int? {
        if (!settings.captions) return null
        return picked[opened.id]?.takeIf { it in opened.tracks.indices } ?: Subtitel.choose(opened.tracks, settings.captionLanguage)
    }

    fun cues(id: String, track: Int): Load<List<Cue>>? = cues["$id/$track"]

    fun needCues(id: String, track: Int) {
        val key = "$id/$track"
        if (cues[key] != null && cues[key] !is Load.Failed) return
        if (cues.size >= KEPT) cues.clear()
        cues[key] = Load.Loading
        scope.launch { cues[key] = Load.of { Repo.captions(id, track) } }
    }

    /** Memilih subtitle ke-[index] di menu, atau mematikannya kalau null. */
    fun pickTrack(opened: Opened, index: Int?) {
        val track: Track? = index?.let(opened.tracks::getOrNull)
        if (track == null) {
            store.update { it.copy(captions = false) }
        } else {
            picked[opened.id] = index
            store.update { it.copy(captions = true, captionLanguage = track.language) }
        }
    }

    private companion object {
        /** Keterangan dan subtitle dari sebanyak ini video diingat. */
        const val KEPT = 12
    }
}
