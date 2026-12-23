package site.bftx.video.play

import androidx.media3.common.PlaybackException
import site.bftx.video.EngineError

const val OFFLINE = "Tidak bisa terhubung ke YouTube. Periksa sambungan internet, lalu coba lagi."

private const val REFUSED = "Video ini tidak bisa diputar di sini"

/**
 * Video yang gagal diputar, dan keterangan untuk pengguna. [unexplained] kalau YouTube menolaknya
 * tanpa alasan yang berarti.
 */
data class Failed(
    val id: String,
    val title: String,
    val text: String,
    val offline: Boolean = false,
    val unexplained: Boolean = false,
) {
    /**
     * Video khusus anak-anak ditolak YouTube tanpa alasan. Penyebabnya baru diketahui dari
     * keterangan videonya.
     */
    fun explained(forKids: Boolean): Failed = if (!unexplained || !forKids) {
        this
    } else {
        copy(
            title = "Video khusus anak-anak tidak bisa diputar di sini",
            text = "YouTube hanya memutarnya di situs dan aplikasinya sendiri.",
        )
    }
}

/** Keterangan untuk video [id] yang gagal diputar. */
fun failure(id: String, error: PlaybackException): Failed {
    val opening = generateSequence<Throwable>(error) { it.cause }.filterIsInstance<OpenException>().firstOrNull()?.error
    return when {
        opening != null -> refusal(id, opening)
        isUnready(error) -> Failed(id, REFUSED, "Server YouTube belum siap mengirim video ini. Coba lagi nanti.")
        error.errorCode == PlaybackException.ERROR_CODE_IO_NETWORK_CONNECTION_FAILED ||
            error.errorCode == PlaybackException.ERROR_CODE_IO_NETWORK_CONNECTION_TIMEOUT ->
            Failed(id, REFUSED, OFFLINE, offline = true)
        // Kode 4000 sampai 4999 untuk pemecah kode gambar dan suara.
        error.errorCode in 4000..4999 ->
            Failed(id, REFUSED, "HP ini tidak bisa membuka gambar atau suaranya. Coba kualitas yang lebih rendah.")
        else -> Failed(id, "Videonya berhenti", "Kirimannya terputus di tengah jalan. Periksa sambungan internet, lalu coba lagi.")
    }
}

/** Keterangan untuk video yang tidak bisa dibuka, sama dengan versi Windows. */
fun refusal(id: String, error: EngineError): Failed {
    val reason = error.message.orEmpty()
    // Jawabannya selalu diminta dalam bahasa Indonesia.
    val bare = reason.isBlank() || reason.trimEnd('.').endsWith("tidak tersedia")
    val text = when {
        error.offline -> OFFLINE
        error.status == "LOGIN_REQUIRED" ->
            "YouTube meminta masuk akun untuk video ini. Aplikasi ini selalu memutar video tanpa akun, " +
                "jadi videonya hanya bisa dibuka di youtube.com."
        error.kind == "unplayable" && reason.isNotBlank() -> "Kata YouTube: $reason"
        error.kind == "no_format" -> "YouTube tidak memberi format yang bisa diputar aplikasi ini."
        else -> "YouTube tidak mengirim videonya. Coba lagi sebentar lagi."
    }
    return Failed(id, REFUSED, text, offline = error.offline, unexplained = error.status == "UNPLAYABLE" && bare)
}
