package site.bftx.video.play

import kotlinx.coroutines.flow.MutableSharedFlow
import kotlinx.coroutines.flow.MutableStateFlow
import site.bftx.video.data.Video

/** Hitungan mundur ke [video]. [until] menurut SystemClock.elapsedRealtime. */
data class Countdown(val video: Video, val until: Long)

/** Keterangan dari layanan pemutar untuk tampilan, di proses yang sama. */
object PlayNotes {
    val failure = MutableStateFlow<Failed?>(null)

    val countdown = MutableStateFlow<Countdown?>(null)

    /** Video yang sudah selesai dan tidak dilanjutkan, sampai diputar lagi. */
    val finished = MutableStateFlow<String?>(null)

    /** Null kalau timer tidurnya tidak dipasang. */
    val sleep = MutableStateFlow<Sleep?>(null)

    /** Timer tidurnya baru saja menghentikan video. */
    val slept = MutableSharedFlow<Unit>(extraBufferCapacity = 1)
}

/** Keadaan aplikasi di layar, diisi MainActivity dan dibaca layanan pemutar. */
enum class Presence {
    /** Aplikasinya terlihat. */
    VISIBLE,

    /** Videonya di gambar kecil di atas aplikasi lain. */
    PICTURE,

    /** Aplikasinya tidak terlihat. */
    AWAY,
    ;

    companion object {
        val current = MutableStateFlow(AWAY)
    }
}

/** Perintah tampilan ke layanan pemutar yang tidak ada di Media3. */
object Commands {
    /** Membuka sebuah video. [FROM] detik mulainya, atau kurang dari nol untuk melanjutkan. */
    const val OPEN = "site.bftx.video.BUKA"
    const val PLAYLIST = "site.bftx.video.PLAYLIST"

    /** Memutar deretan Shorts, yang terus disambung. [SOURCE] dan [TOKEN] lanjutan daftarnya, kalau ada. */
    const val SHORTS = "site.bftx.video.SHORTS"
    const val PLAY_NEXT = "site.bftx.video.BERIKUTNYA"
    const val ENQUEUE = "site.bftx.video.ANTREKAN"
    const val REMOVE = "site.bftx.video.HAPUS"
    const val CLEAR_UPCOMING = "site.bftx.video.KOSONGKAN"

    /** Hitungan mundur dibatalkan, videonya berhenti di akhir. */
    const val STAY = "site.bftx.video.TETAP"

    /** Videonya ditutup dan antreannya dikosongkan. */
    const val CLOSE = "site.bftx.video.TUTUP"

    /** Memasang timer tidur [MINUTES] menit, atau menurut [Sleep.OFF] dan [Sleep.AT_END]. */
    const val SLEEP = "site.bftx.video.TIMER_TIDUR"

    val all = listOf(OPEN, PLAYLIST, SHORTS, PLAY_NEXT, ENQUEUE, REMOVE, CLEAR_UPCOMING, STAY, CLOSE, SLEEP)

    const val VIDEO = "video"
    const val VIDEOS = "daftar"
    const val FROM = "dari"
    const val INDEX = "urutan"
    const val TITLE = "judul"
    const val SOURCE = "asal"
    const val TOKEN = "lanjutan"
    const val MINUTES = "menit"
}
