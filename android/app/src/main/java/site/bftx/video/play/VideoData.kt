package site.bftx.video.play

import android.net.Uri
import androidx.media3.common.C
import androidx.media3.common.MediaItem
import androidx.media3.common.util.UnstableApi
import androidx.media3.datasource.ByteArrayDataSource
import androidx.media3.datasource.DataSource
import androidx.media3.datasource.DataSpec
import androidx.media3.datasource.HttpDataSource
import androidx.media3.datasource.TransferListener
import androidx.media3.datasource.okhttp.OkHttpDataSource
import androidx.media3.exoplayer.drm.DrmSessionManagerProvider
import androidx.media3.exoplayer.hls.HlsDataSourceFactory
import androidx.media3.exoplayer.hls.HlsMediaSource
import androidx.media3.exoplayer.source.MediaSource
import androidx.media3.exoplayer.upstream.DefaultLoadErrorHandlingPolicy
import androidx.media3.exoplayer.upstream.LoadErrorHandlingPolicy
import java.io.IOException
import java.io.InterruptedIOException

/** Server YouTube menjawab bahwa daftar segmennya tidak ada. */
class UnreadyException(cause: IOException?) : IOException(cause)

fun isUnready(error: Throwable): Boolean = generateSequence(error) { it.cause }.any { it is UnreadyException }

/**
 * Permintaan daftar segmen untuk satu video. Selama video yang baru diunggah belum siap di semua
 * server YouTube, alamat yang sama bisa dijawab 404 lalu isinya, bergantian. Jadi diminta [tries] kali.
 */
class Daftar(private val tries: Int = 20, private val pauseMs: Long = 100) {
    /** Salah satu daftarnya sudah didapat. */
    @Volatile
    var arrived = false
        private set

    fun <T> insist(ask: () -> T): T {
        var left = tries
        while (true) {
            try {
                return ask().also { arrived = true }
            } catch (error: UnreadyException) {
                if (--left <= 0) throw error
            }
            try {
                Thread.sleep(pauseMs)
            } catch (_: InterruptedException) {
                throw InterruptedIOException()
            }
        }
    }
}

/**
 * Data untuk video [id]. Alamat `bftx://video/<id>` berisi daftar kualitas dari mesin, dan alamat
 * lain diunduh dengan pengenal peramban yang sama dengan saat mesin meminta videonya. Unduhan yang
 * [kept] disimpan di berkas sementara. [lists] diisi kalau yang diunduh daftar segmen.
 */
@UnstableApi
private class VideoData(private val id: String, private val kept: Boolean, private val lists: Daftar?) : DataSource {
    private val http = OkHttpDataSource.Factory(Net.media).createDataSource()
    private val stored by lazy { Simpanan.over(http) }
    private var open: DataSource? = null

    // Kecepatan internet diukur dari unduhan yang sebenarnya saja.
    override fun addTransferListener(transferListener: TransferListener) = http.addTransferListener(transferListener)

    override fun open(dataSpec: DataSpec): Long {
        if (dataSpec.uri.scheme == Items.SCHEME) {
            return ByteArrayDataSource(Openings.get(id).master.toByteArray()).also { open = it }.open(dataSpec)
        }
        val opened = Openings.known(id)
        opened?.let { http.setRequestProperty("User-Agent", it.userAgent) }
        // Daftar isi siaran langsung berganti terus di alamat yang sama.
        val live = opened?.live == true
        val source = if (kept && !live) stored else http
        open = source
        return if (lists == null || live) source.open(dataSpec) else lists.insist { list(source, dataSpec) }
    }

    private fun list(source: DataSource, dataSpec: DataSpec): Long = try {
        source.open(dataSpec)
    } catch (error: HttpDataSource.InvalidResponseCodeException) {
        // Yang gagal dibuka juga harus ditutup sebelum dibuka lagi.
        source.close()
        throw if (error.responseCode == 404) UnreadyException(error) else error
    }

    override fun read(buffer: ByteArray, offset: Int, length: Int): Int =
        checkNotNull(open) { "belum dibuka" }.read(buffer, offset, length)

    override fun getUri(): Uri? = open?.uri

    override fun getResponseHeaders(): Map<String, List<String>> = open?.responseHeaders ?: emptyMap()

    override fun close() {
        open?.close()
        open = null
    }
}

/** Sumber HLS untuk butir antrean dari [Items]. */
@UnstableApi
class VideoSources : MediaSource.Factory {
    private var errors: LoadErrorHandlingPolicy? = null

    // Videonya tidak berpelindung DRM.
    override fun setDrmSessionManagerProvider(drmSessionManagerProvider: DrmSessionManagerProvider): MediaSource.Factory = this

    override fun setLoadErrorHandlingPolicy(loadErrorHandlingPolicy: LoadErrorHandlingPolicy): MediaSource.Factory {
        errors = loadErrorHandlingPolicy
        return this
    }

    override fun getSupportedTypes(): IntArray = intArrayOf(C.CONTENT_TYPE_HLS)

    override fun createMediaSource(mediaItem: MediaItem): MediaSource {
        val id = mediaItem.mediaId
        val short = Items.video(mediaItem)?.short == true
        val lists = Daftar()
        return HlsMediaSource.Factory(HlsDataSourceFactory { type -> VideoData(id, short, lists.takeIf { type == C.DATA_TYPE_MANIFEST }) })
            .setAllowChunklessPreparation(true)
            .setLoadErrorHandlingPolicy(errors ?: Patience(lists))
            .createMediaSource(mediaItem)
    }
}

/** Status dari server video yang berarti alamatnya sudah tidak berlaku. */
fun refusedStatus(error: Throwable): Boolean = generateSequence(error) { it.cause }
    .filterIsInstance<HttpDataSource.InvalidResponseCodeException>()
    .any { it.responseCode == 403 || it.responseCode == 410 }

/**
 * Penolakan YouTube dan alamat yang kedaluwarsa tidak berubah kalau diminta lagi, jadi langsung
 * diteruskan ke layanan pemutar. Yang lain, misalnya sambungan yang putus, dicoba lagi seperti biasa.
 */
@UnstableApi
private class Patience(private val lists: Daftar) : DefaultLoadErrorHandlingPolicy() {
    override fun getRetryDelayMsFor(loadErrorInfo: LoadErrorHandlingPolicy.LoadErrorInfo): Long {
        val error = loadErrorInfo.exception
        // Daftar segmen sudah diminta berkali-kali oleh [Daftar].
        return if (isFinal(error) || isUnready(error)) C.TIME_UNSET else super.getRetryDelayMsFor(loadErrorInfo)
    }

    override fun getFallbackSelectionFor(
        fallbackOptions: LoadErrorHandlingPolicy.FallbackOptions,
        loadErrorInfo: LoadErrorHandlingPolicy.LoadErrorInfo,
    ): LoadErrorHandlingPolicy.FallbackSelection? = when {
        isFinal(loadErrorInfo.exception) -> null
        // Kalau belum satu pun daftar yang didapat, kualitas lain juga belum ada.
        isUnready(loadErrorInfo.exception) ->
            LoadErrorHandlingPolicy.FallbackSelection(LoadErrorHandlingPolicy.FALLBACK_TYPE_TRACK, DEFAULT_TRACK_EXCLUSION_MS)
                .takeIf { lists.arrived && fallbackOptions.isFallbackAvailable(it.type) }
        else -> super.getFallbackSelectionFor(fallbackOptions, loadErrorInfo)
    }

    private fun isFinal(error: Throwable): Boolean {
        val opening = generateSequence(error) { it.cause }.filterIsInstance<OpenException>().firstOrNull()
        return if (opening != null) !opening.error.offline else refusedStatus(error)
    }
}
