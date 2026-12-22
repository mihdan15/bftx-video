package site.bftx.video.play

import android.os.SystemClock
import java.io.IOException
import java.util.concurrent.ConcurrentHashMap
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.update
import site.bftx.video.EngineError
import site.bftx.video.data.Opened
import site.bftx.video.data.Repo

/** Video tidak bisa dibuka: jaringan terputus, atau YouTube menolaknya. */
class OpenException(val error: EngineError) : IOException("${error.kind}: ${error.message}", error)

/**
 * Video yang sudah dibuka mesin, per ID. Alamat YouTube berlaku sekitar 6 jam, jadi yang lebih tua
 * dari 5 jam diminta lagi. Yang sama hanya diminta sekali meskipun ditunggu beberapa utas.
 */
object Openings {
    private const val VALID_MS = 5L * 60 * 60 * 1000

    /** Sama dengan yang diingat mesin, supaya subtitle dan pratinjaunya masih bisa diminta. */
    private const val KEPT = 8

    private class Entry(val opened: Opened, val at: Long)

    private val entries = LinkedHashMap<String, Entry>()
    private val locks = ConcurrentHashMap<String, Any>()

    private val _known = MutableStateFlow<Map<String, Opened>>(emptyMap())

    /** Video yang sudah terbuka, untuk menu subtitle dan gambar pratinjau. */
    val known: StateFlow<Map<String, Opened>> = _known

    fun known(id: String): Opened? = _known.value[id]

    /** Membuka video [id]. Menunggu jaringan kalau belum terbuka. */
    fun get(id: String): Opened = synchronized(locks.getOrPut(id) { Any() }) { fresh(id) ?: ask(id) }

    private fun ask(id: String): Opened {
        val opened = try {
            Repo.openBlocking(id)
        } catch (error: EngineError) {
            throw OpenException(error)
        }
        keep(opened)
        return opened
    }

    private fun fresh(id: String): Opened? = synchronized(entries) {
        entries[id]?.takeIf { SystemClock.elapsedRealtime() - it.at < VALID_MS }?.opened
    }

    private fun keep(opened: Opened) = synchronized(entries) {
        entries.remove(opened.id)
        entries[opened.id] = Entry(opened, SystemClock.elapsedRealtime())
        while (entries.size > KEPT) entries.remove(entries.keys.first())
        publish()
    }

    /** Alamatnya ditolak server, jadi lain kali diminta lagi. */
    fun forget(id: String) = synchronized(entries) {
        entries.remove(id)
        publish()
    }

    private fun publish() {
        val now = entries.mapValues { it.value.opened }
        _known.update { now }
    }

    /** Memasang video karangan. Hanya untuk pengujian tampilan. */
    fun put(opened: Opened) = keep(opened)
}
