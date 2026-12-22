package site.bftx.video.play

import kotlin.math.abs
import kotlin.math.max
import kotlin.math.min

/** Angka kualitas seperti 720p, dan aturan memilihnya. */
object Quality {
    private val LADDER = intArrayOf(144, 240, 360, 480, 720, 1080, 1440, 2160)

    /** Pilihan batas di Pengaturan. */
    val CHOICES = listOf(1080, 720, 480, 360, 240, 144)

    /**
     * Angka kualitas dari ukuran gambar. Video yang lebih lebar dari 16:9 memakai lebarnya, jadi
     * 1920 x 800 tetap 1080p. Video tegak memakai lebarnya juga, karena itu sisi pendeknya.
     */
    fun of(width: Int, height: Int): Int {
        if (width <= 0 || height <= 0) return 0
        val size = max(min(width, height).toDouble(), max(width, height) * 9.0 / 16)
        return LADDER.minBy { abs(it - size) }
    }

    /**
     * Urutan jalur dari [qualities] yang dipakai kalau kualitasnya dikunci di [lock]: yang sama,
     * atau yang terdekat di bawahnya, atau yang paling rendah.
     */
    fun locked(qualities: Map<Int, Int>, lock: Int): List<Int> {
        val best = qualities.values.filter { it <= lock }.maxOrNull() ?: qualities.values.minOrNull() ?: return emptyList()
        return qualities.filterValues { it == best }.keys.sorted()
    }

    /** Jalur dari [qualities] yang tidak melebihi [cap], atau yang paling rendah. */
    fun capped(qualities: Map<Int, Int>, cap: Int): List<Int> {
        val within = qualities.filterValues { it <= cap }.keys.sorted()
        return within.ifEmpty { locked(qualities, cap) }
    }

    /**
     * Sisi gambar terbesar untuk kualitas [quality], dipasang sebelum jalurnya diketahui supaya
     * pilihan pertama pemutar sudah benar.
     */
    fun side(quality: Int): Int = (quality * 16 + 8) / 9

    /** Sisi gambar terkecil, sedikit di atas satu kualitas di bawah [quality]. */
    fun floor(quality: Int): Int = (LADDER.lastOrNull { it < quality } ?: 0) + 1
}
