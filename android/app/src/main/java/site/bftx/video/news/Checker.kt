package site.bftx.video.news

import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import site.bftx.video.data.Channel
import site.bftx.video.data.Store
import site.bftx.video.data.UploadsApi
import site.bftx.video.data.Video

/**
 * Memeriksa unggahan kanal langganan dan mencatat hasilnya. Tampilan dan [NewsJob] memakai pemeriksa
 * yang sama dari utas tampilan, dan bergiliran.
 */
class Checker(
    private val store: Store,
    private val api: UploadsApi,
    /** Memberitahukan video baru. */
    private val tell: suspend (List<Video>) -> Unit,
    private val now: () -> Long = { System.currentTimeMillis() / 1000 },
) {
    private val turn = Mutex()

    /**
     * Memeriksa [channels], paling banyak [most] kanal. Salah kalau tidak satu pun menjawab, biasanya
     * karena tidak ada internet.
     */
    suspend fun check(channels: List<Channel>, most: Int = Int.MAX_VALUE): Boolean {
        val fresh = turn.withLock { ask(channels.distinctBy { it.id }, most) } ?: return false
        if (fresh.isNotEmpty()) tell(fresh)
        return true
    }

    /**
     * Membaca kanal yang loncengnya baru dinyalakan, supaya unggahannya sesudah ini dikenali sebagai
     * yang baru.
     */
    suspend fun read(channels: List<Channel>) = turn.withLock {
        val unread = store.news.value.unread
        val waiting = channels.distinctBy { it.id }.filter { it.id in unread }
        if (waiting.isNotEmpty()) ask(waiting, waiting.size)
    }

    private suspend fun ask(channels: List<Channel>, most: Int): List<Video>? {
        val checked = api.uploads(channels, store.news.value.memory, most)
        if (checked.uploads.isEmpty()) return null
        val at = now()
        val asked = channels.mapTo(HashSet()) { it.id }
        store.change { library ->
            val lists = library.lists.withUploads(checked.uploads)
            val whole = channels.size <= most && lists.channels.isNotEmpty() && lists.channels.all { it.id in asked }
            library.copy(lists = if (whole) lists.copy(latestAt = at) else lists)
        }
        val fresh = store.news.value.worthTelling(checked, store.library.value.shares.keys)
        store.note { news ->
            val next = news.after(checked, fresh)
            if (news.memory.isNotEmpty() && news.memory.keys.all { it in asked }) next.copy(checked = at) else next
        }
        return fresh
    }
}
