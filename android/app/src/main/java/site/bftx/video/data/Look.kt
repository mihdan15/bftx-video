package site.bftx.video.data

/** Satu pilihan tampilan subtitle. [key] ditulis di berkas pengaturan, [label] di layar. */
interface LookPart {
    val key: String
    val label: String
}

/** Tinggi hurufnya, dibandingkan dengan ukuran sedang. */
enum class CaptionSize(override val key: String, override val label: String, val scale: Float) : LookPart {
    SMALL("small", "Kecil", 0.78f),
    MEDIUM("medium", "Sedang", 1f),
    LARGE("large", "Besar", 1.3f),
    HUGE("huge", "Sangat besar", 1.7f),
}

/** Warna hurufnya. */
enum class CaptionInk(override val key: String, override val label: String, val argb: Long) : LookPart {
    WHITE("white", "Putih", 0xFFFFFFFF),
    YELLOW("yellow", "Kuning", 0xFFFFE14D),
    GREEN("green", "Hijau", 0xFF7CF29A),
    BLUE("blue", "Biru", 0xFF7FDBFF),
    PINK("pink", "Merah muda", 0xFFF9A8D4),
}

/** Kotak hitam di belakang tulisannya. */
enum class CaptionBacking(override val key: String, override val label: String, val alpha: Float) : LookPart {
    NONE("none", "Tidak ada", 0f),
    THIN("thin", "Tipis", 0.35f),
    MEDIUM("medium", "Sedang", 0.72f),
    SOLID("solid", "Pekat", 1f),
}

/** Tepi hitam di sekeliling hurufnya. */
enum class CaptionEdge(override val key: String, override val label: String) : LookPart {
    NONE("none", "Tidak ada"),
    SHADOW("shadow", "Bayangan"),
    OUTLINE("outline", "Garis"),
}

enum class CaptionSpot(override val key: String, override val label: String) : LookPart {
    BOTTOM("bottom", "Bawah"),
    TOP("top", "Atas"),
}

/** Tampilan subtitle pilihan pengguna, sama dengan versi Windows. */
data class CaptionLook(
    val size: CaptionSize = CaptionSize.MEDIUM,
    val ink: CaptionInk = CaptionInk.WHITE,
    val backing: CaptionBacking = CaptionBacking.MEDIUM,
    val edge: CaptionEdge = CaptionEdge.NONE,
    val spot: CaptionSpot = CaptionSpot.BOTTOM,
)
