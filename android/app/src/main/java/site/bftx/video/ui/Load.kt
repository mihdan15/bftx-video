package site.bftx.video.ui

import site.bftx.video.EngineError
import site.bftx.video.data.Feed
import site.bftx.video.data.Item
import site.bftx.video.data.Video

/** Isi yang diminta dari YouTube. */
sealed interface Load<out T> {
    data object Loading : Load<Nothing>

    data class Ready<T>(val value: T) : Load<T>

    /** [offline] kalau YouTube tidak bisa dihubungi. */
    data class Failed(val offline: Boolean, val kind: String = "") : Load<Nothing>

    companion object {
        fun failed(error: EngineError): Failed = Failed(error.offline, error.kind)

        /** Menjalankan [ask] dan menangkap galat mesinnya. */
        suspend fun <T> of(ask: suspend () -> T): Load<T> = try {
            Ready(ask())
        } catch (error: EngineError) {
            failed(error)
        }
    }
}

val <T> Load<T>?.value: T? get() = (this as? Load.Ready<T>)?.value

/** Sedang dimuat, atau belum pernah diminta. */
val Load<*>?.isWaiting: Boolean get() = this == null || this == Load.Loading

/** Pembeda satu isi daftar dari yang lain. */
val Item.key: String
    get() = when (this) {
        is Item.OfVideo -> "v:${video.id}"
        is Item.OfPlaylist -> "p:${playlist.id}"
        is Item.OfChannel -> "k:${channel.id}"
    }

/**
 * Daftar yang bisa dilanjutkan. [more] kunci untuk meminta potongan berikutnya, dan [busy] selama
 * potongan itu ditunggu.
 */
data class Stretch(val items: List<Item> = emptyList(), val more: String? = null, val busy: Boolean = false) {
    /**
     * Menyambung potongan berikutnya, tanpa mengulang yang sudah ada. Potongan tanpa isi baru
     * menutup daftarnya, supaya lanjutannya tidak diminta terus.
     */
    fun plus(feed: Feed): Stretch {
        val seen = items.mapTo(HashSet()) { it.key }
        val fresh = feed.items.filter { seen.add(it.key) }
        return Stretch(items + fresh, feed.more.takeIf { fresh.isNotEmpty() })
    }

    /** Lanjutannya gagal dimuat. Yang sudah ada tetap tampil. */
    fun ended(): Stretch = copy(more = null, busy = false)

    companion object {
        fun of(feed: Feed): Stretch = Stretch().plus(feed)
    }
}

/** Deretan video dengan Shorts yang dipisahkan, karena gambarnya tegak. */
data class Stream(
    val videos: List<Video> = emptyList(),
    val shorts: List<Video> = emptyList(),
    val more: String? = null,
    val busy: Boolean = false,
) {
    /** Sama dengan [Stretch.plus]. Potongan yang isinya Shorts saja juga menutup deretannya. */
    fun plus(feed: Feed): Stream {
        val seen = HashSet<String>()
        (videos + shorts).mapTo(seen) { it.id }
        val fresh = feed.items.mapNotNull { (it as? Item.OfVideo)?.video }.filter { seen.add(it.id) }
        val (upright, plain) = fresh.partition { it.short }
        return Stream(videos + plain, shorts + upright, feed.more.takeIf { plain.isNotEmpty() })
    }

    companion object {
        fun of(feed: Feed): Stream = Stream().plus(feed)
    }
}
