package site.bftx.video.ui

import coil.intercept.Interceptor
import coil.network.HttpException
import coil.request.ErrorResult
import coil.request.ImageResult
import java.io.IOException
import kotlinx.coroutines.delay

/** Alamat gambar YouTube dalam ukuran yang pas, sama dengan `images` di mesin. */
object Images {
    private const val MAX_SIDE = 2048

    /**
     * Gambar video [id] untuk kartu selebar [pixels]: yang terkecil yang masih tajam. `hqdefault`
     * dan `sddefault` berbentuk 4:3 dengan pita hitam di atas dan bawah, yang terpotong di kartu 16:9.
     */
    fun video(id: String, pixels: Int): String {
        val file = when {
            pixels <= 330 -> "mqdefault"
            pixels <= 500 -> "hqdefault"
            pixels <= 670 -> "sddefault"
            else -> "hq720"
        }
        return "https://i.ytimg.com/vi/$id/$file.jpg"
    }

    /** Gambar tegak sebuah Shorts. */
    fun upright(id: String): String = "https://i.ytimg.com/vi/$id/oar2.jpg"

    /** Gambar pertama sebuah Shorts, sama dengan yang tampil saat videonya mulai. */
    fun first(id: String): String = "https://i.ytimg.com/vi/$id/frame0.jpg"

    /** Pengganti gambar video yang tidak ada di server. */
    fun smaller(url: String): String? {
        val folder = url.substringBeforeLast('/')
        val missing = url.substringAfterLast('/') in setOf("hq720.jpg", "sddefault.jpg", "oar2.jpg", "frame0.jpg")
        return if (missing && folder.startsWith("https://i.ytimg.com/vi/")) "$folder/hqdefault.jpg" else null
    }

    /**
     * Server gambar Google menerima ukuran di ujung alamat, misalnya `=w120-h120-l90-rj`. Angka
     * lebar, tinggi, dan sisi diganti [pixels]. Alamat lain dikembalikan apa adanya.
     */
    fun sized(url: String, pixels: Int): String {
        val side = pixels.coerceIn(1, MAX_SIDE)
        return rewrite(url) { _, _ -> side }
    }

    /** Gambar melebar yang akan dipotong: lebarnya [pixels] dan perbandingannya tetap. */
    fun wide(url: String, pixels: Int): String {
        var width = 0
        rewrite(url) { side, value ->
            if (side == 'w') width = value
            value
        }
        if (width == 0) return sized(url, pixels)
        val target = pixels.coerceIn(1, MAX_SIDE)
        return rewrite(url) { side, value -> if (side == 's') target else (value.toLong() * target / width).coerceIn(1, MAX_SIDE.toLong()).toInt() }
    }

    private fun rewrite(url: String, size: (Char, Int) -> Int): String {
        val host = hostOf(url) ?: return url
        if (!isUnder(host, "googleusercontent.com") && !isUnder(host, "ggpht.com")) return url
        val at = url.lastIndexOf('=')
        if (at < 0) return url
        val options = url.substring(at + 1)
        if (options.any { it in "/?&#" }) return url
        var changed = false
        val parts = options.split('-').map { option ->
            val side = option.firstOrNull()?.takeIf { it in "whs" }
            val value = option.drop(1).takeIf { it.length in 1..5 }?.toIntOrNull()
            if (side != null && value != null) {
                changed = true
                "$side${size(side, value)}"
            } else {
                option
            }
        }
        return if (changed) url.substring(0, at) + "=" + parts.joinToString("-") else url
    }

    /** Alamat gambar datang dari jawaban YouTube. Server lain tidak dihubungi atas dasar jawaban itu. */
    fun isAllowed(url: String): Boolean {
        val host = hostOf(url) ?: return false
        return isUnder(host, "ytimg.com") || isUnder(host, "ggpht.com") || isUnder(host, "googleusercontent.com")
    }

    private fun hostOf(url: String): String? {
        if (!url.startsWith("https://")) return null
        val host = url.removePrefix("https://").substringBefore('/').substringBefore('?').substringBefore('#')
        return host.takeIf { it.isNotEmpty() && it.all { letter -> letter.isLetterOrDigit() || letter == '.' || letter == '-' } }
    }

    private fun isUnder(host: String, domain: String): Boolean = host == domain || host.endsWith(".$domain")
}

/**
 * Mengganti gambar video yang tidak ada dengan ukuran yang lebih kecil, dan menolak server lain.
 * Gambar yang gagal karena jaringannya dicoba lagi, karena Coil membiarkannya kosong.
 */
object SmallerPicture : Interceptor {
    override suspend fun intercept(chain: Interceptor.Chain): ImageResult {
        val request = chain.request
        val url = request.data as? String ?: return chain.proceed(request)
        if (!Images.isAllowed(url)) return ErrorResult(null, request, IOException("bukan server gambar YouTube"))
        val result = retried(AGAIN, { (it as? ErrorResult)?.throwable is IOException }) { chain.proceed(request) }
        val missing = ((result as? ErrorResult)?.throwable as? HttpException)?.response?.code == 404
        val smaller = if (missing) Images.smaller(url) else null
        return if (smaller == null) result else chain.proceed(request.newBuilder().data(smaller).build())
    }

    /** Jeda sebelum setiap percobaan ulang, dalam milidetik. */
    private val AGAIN = longArrayOf(2_000, 8_000)
}

/** Mengulang [once] selama hasilnya masih [failed], sekali setelah setiap jeda di [pauses]. */
internal suspend fun <T> retried(pauses: LongArray, failed: (T) -> Boolean, once: suspend () -> T): T {
    var result = once()
    for (pause in pauses) {
        if (!failed(result)) break
        delay(pause)
        result = once()
    }
    return result
}
