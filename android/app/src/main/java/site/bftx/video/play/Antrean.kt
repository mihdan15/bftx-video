package site.bftx.video.play

/**
 * Aturan antrean putar. Isinya video yang sudah lewat, yang sedang ditonton, lalu yang menunggu.
 * Saran aplikasi selalu di urutan terakhir, dan mengalah kalau pengguna memilih yang lain.
 */
object Antrean {
    /** Video yang sudah lewat dan tetap diingat, supaya tombol sebelumnya berguna. */
    const val PAST = 20

    class Placed<T>(val items: List<T>, val index: Int)

    /**
     * Antrean setelah pengguna membuka video yang belum ada di sana. Playlist ditinggalkan. Antrean
     * lain dilanjutkan: yang baru sesudah yang sedang ditonton, dan pilihan pengguna tetap menunggu.
     */
    fun <T> opened(items: List<T>, current: Int, item: T, playlist: Boolean, isAuto: (T) -> Boolean): Placed<T> {
        if (playlist || items.isEmpty()) return Placed(listOf(item), 0)
        val past = items.take(current + 1).takeLast(PAST)
        val waiting = items.drop(current + 1).filterNot(isAuto)
        return Placed(past + item + waiting, past.size)
    }

    /** Tempat video yang diputar paling akhir: sesudah pilihan pengguna, sebelum saran aplikasi. */
    fun <T> end(items: List<T>, current: Int, isAuto: (T) -> Boolean): Int {
        var place = items.size
        while (place > current + 1 && isAuto(items[place - 1])) place--
        return place
    }
}
