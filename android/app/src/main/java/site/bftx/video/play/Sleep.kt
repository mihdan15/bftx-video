package site.bftx.video.play

/** Timer tidur yang sedang berjalan. */
sealed interface Sleep {
    /** Videonya dijeda [minutes] menit setelah dipilih, yaitu pada [until] menurut SystemClock.elapsedRealtime. */
    data class After(val minutes: Int, val until: Long) : Sleep {
        /** Sisa waktunya pada [now] dalam detik, dibulatkan ke atas. */
        fun seconds(now: Long): Long = ((until - now).coerceAtLeast(0) + 999) / 1000
    }

    /** Videonya berhenti begitu selesai, tanpa disambung video lain. */
    data object EndOfVideo : Sleep

    companion object {
        /** Pilihan waktunya, dalam menit. */
        val MINUTES = listOf(15, 30, 45, 60, 120)

        /** Pengganti menitnya di [Hub.sleep]: timernya dimatikan, atau menunggu akhir videonya. */
        const val OFF = 0
        const val AT_END = -1

        /** Suaranya memelan selama ini sebelum videonya dijeda. */
        const val FADE_MS = 10_000L

        /** Bagian suara yang masih terdengar [leftMs] sebelum videonya dijeda, dari 0 sampai 1. */
        fun loudness(leftMs: Long): Float {
            val share = (leftMs.toFloat() / FADE_MS).coerceIn(0f, 1f)
            return share * share
        }
    }
}
