package site.bftx.video.data

/** Kode bahasa dari YouTube. Aturannya sama dengan crates/core/src/language.rs. */
object Bahasa {
    /** Kode lama yang masih dipakai YouTube, dan dua ragam bahasa Norwegia. */
    private val SAME = mapOf("iw" to "he", "in" to "id", "tl" to "fil", "nb" to "no", "nn" to "no")

    /** Bahasa tanpa wilayahnya: "en-GB" menjadi "en". */
    fun base(code: String): String {
        val base = code.split('-', '_').first().lowercase()
        return SAME[base] ?: base
    }
}
