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
import androidx.media3.exoplayer.hls.HlsMediaSource
import androidx.media3.exoplayer.source.MediaSource
import androidx.media3.exoplayer.upstream.DefaultLoadErrorHandlingPolicy
import androidx.media3.exoplayer.upstream.LoadErrorHandlingPolicy

/**
 * Data untuk video [id]. Alamat `bftx://video/<id>` berisi daftar kualitas dari mesin, dan alamat
 * lain diunduh dengan pengenal peramban yang sama dengan saat mesin meminta videonya. Unduhan yang
 * [kept] disimpan di berkas sementara.
 */
@UnstableApi
private class VideoData(private val id: String, private val kept: Boolean) : DataSource {
    private val http = OkHttpDataSource.Factory(Net.media).createDataSource()
    private val stored by lazy { Simpanan.over(http) }
    private var open: DataSource? = null

    // Kecepatan internet diukur dari unduhan yang sebenarnya saja.
    override fun addTransferListener(transferListener: TransferListener) = http.addTransferListener(transferListener)

    override fun open(dataSpec: DataSpec): Long {
        val source = if (dataSpec.uri.scheme == Items.SCHEME) {
            ByteArrayDataSource(Openings.get(id).master.toByteArray())
        } else {
            val opened = Openings.known(id)
            opened?.let { http.setRequestProperty("User-Agent", it.userAgent) }
            // Daftar isi siaran langsung berganti terus di alamat yang sama.
            if (kept && opened?.live != true) stored else http
        }
        open = source
        return source.open(dataSpec)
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
    private var errors: LoadErrorHandlingPolicy = Patience()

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
        return HlsMediaSource.Factory(DataSource.Factory { VideoData(id, short) })
            .setAllowChunklessPreparation(true)
            .setLoadErrorHandlingPolicy(errors)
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
private class Patience : DefaultLoadErrorHandlingPolicy() {
    override fun getRetryDelayMsFor(loadErrorInfo: LoadErrorHandlingPolicy.LoadErrorInfo): Long =
        if (isFinal(loadErrorInfo.exception)) C.TIME_UNSET else super.getRetryDelayMsFor(loadErrorInfo)

    override fun getFallbackSelectionFor(
        fallbackOptions: LoadErrorHandlingPolicy.FallbackOptions,
        loadErrorInfo: LoadErrorHandlingPolicy.LoadErrorInfo,
    ): LoadErrorHandlingPolicy.FallbackSelection? =
        if (isFinal(loadErrorInfo.exception)) null else super.getFallbackSelectionFor(fallbackOptions, loadErrorInfo)

    private fun isFinal(error: Throwable): Boolean {
        val opening = generateSequence(error) { it.cause }.filterIsInstance<OpenException>().firstOrNull()
        return if (opening != null) !opening.error.offline else refusedStatus(error)
    }
}
