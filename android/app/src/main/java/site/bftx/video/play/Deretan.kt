package site.bftx.video.play

import site.bftx.video.EngineError
import site.bftx.video.data.Feed
import site.bftx.video.data.From
import site.bftx.video.data.Onward
import site.bftx.video.data.Video
import site.bftx.video.data.videos

/** Permintaan Shorts ke mesin. Diganti tiruan di uji. */
interface ShortsApi {
    suspend fun more(from: From, token: String): Feed

    /** Shorts pilihan YouTube sesudah [id]. */
    suspend fun shortsAfter(id: String): Feed
}

/**
 * Lanjutan deretan Shorts. Daftar tempatnya dibuka dihabiskan dulu, misalnya Shorts sebuah kanal,
 * lalu YouTube yang memilih berikutnya, tanpa akhir.
 */
class Deretan(private val api: ShortsApi, private var rest: Onward?) {
    /**
     * Shorts sesudah [last], tanpa yang sudah [listed]. Pilihan YouTube yang sudah pernah [watched]
     * dilewati selama masih ada yang lain. Kosong kalau beberapa potongan berturut-turut tidak
     * membawa yang baru.
     */
    suspend fun next(last: String, listed: Set<String>, watched: Set<String>): List<Video> {
        var spare = emptyList<Video>()
        repeat(TRIES) {
            val now = rest
            val feed = ask(now, last)
            val chosen = now == null || now.from == From.SHORTS
            rest = feed.more?.let { Onward(if (chosen) From.SHORTS else now.from, it) }
            val fresh = feed.items.videos.filter { it.short && it.id !in listed }.distinctBy { it.id }
            val unseen = if (chosen) fresh.filter { it.id !in watched } else fresh
            if (unseen.isNotEmpty()) return unseen
            if (spare.isEmpty()) spare = fresh
        }
        return spare
    }

    private suspend fun ask(now: Onward?, last: String): Feed = try {
        if (now == null) api.shortsAfter(last) else api.more(now.from, now.token)
    } catch (error: EngineError) {
        // Kunci yang ditolak YouTube dibuang. Yang gagal karena jaringan masih bisa dipakai lagi.
        if (!error.offline) rest = null
        throw error
    }

    private companion object {
        const val TRIES = 3
    }
}
