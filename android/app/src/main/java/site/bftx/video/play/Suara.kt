package site.bftx.video.play

import site.bftx.video.data.Bahasa
import site.bftx.video.data.Sound

/** Aturan memilih suara video, sama dengan `choose_sound` di crates/core/src/hls/mod.rs. */
object Suara {
    /**
     * Suara yang dipasang kalau yang terakhir dipilih pengguna [wanted], yaitu [Sound.id] atau kode
     * bahasa saja. Tanpa pilihan, dan untuk video yang tidak punya bahasa itu, dipakai suara aslinya,
     * yang selalu di urutan pertama.
     */
    fun choose(sounds: List<Sound>, wanted: String?): Int {
        if (wanted == null) return 0
        val same = sounds.indexOfFirst { it.id == wanted }
        if (same >= 0) return same
        val code = wanted.substringBefore('.')
        val spoken = sounds.map { Bahasa.base(it.language) == Bahasa.base(code) }
        // Video yang memang berbahasa itu tidak perlu dub.
        if (code.isEmpty() || spoken.firstOrNull() == true) return 0
        val exact = sounds.indexOfFirst { it.language == code }
        return (if (exact >= 0) exact else spoken.indexOf(true)).coerceAtLeast(0)
    }
}
