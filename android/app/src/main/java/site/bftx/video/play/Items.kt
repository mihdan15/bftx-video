package site.bftx.video.play

import android.net.Uri
import android.os.Bundle
import android.util.LruCache
import androidx.media3.common.MediaItem
import androidx.media3.common.MediaMetadata
import androidx.media3.common.MimeTypes
import org.json.JSONObject
import site.bftx.video.data.Json
import site.bftx.video.data.Video
import site.bftx.video.ui.Images

/** Video sebagai butir antrean Media3, dan sebaliknya. */
object Items {
    /** Alamat `bftx://video/<id>`. Isi sebenarnya baru diminta saat videonya dimuat. */
    const val SCHEME = "bftx"
    private const val EXTRA_VIDEO = "video"
    private const val EXTRA_AUTO = "otomatis"
    private const val EXTRA_DECK = "shorts"

    private val parsed = LruCache<String, Video>(512)

    /** [auto] untuk video yang disarankan aplikasi, yang mengalah kalau pengguna memilih yang lain. */
    fun of(video: Video, auto: Boolean = false): MediaItem = MediaItem.Builder()
        .setMediaId(video.id)
        .setUri(Uri.Builder().scheme(SCHEME).authority("video").appendPath(video.id).build())
        .setMimeType(MimeTypes.APPLICATION_M3U8)
        .setMediaMetadata(
            MediaMetadata.Builder()
                .setTitle(video.title)
                .setArtist(video.owner.name)
                .setArtworkUri(Uri.parse(if (video.short) Images.upright(video.id) else Images.video(video.id, 1280)))
                .setIsPlayable(true)
                .setIsBrowsable(false)
                .setExtras(
                    Bundle().apply {
                        putString(EXTRA_VIDEO, Json.videoJson(video).toString())
                        putBoolean(EXTRA_AUTO, auto)
                    },
                )
                .build(),
        )
        .build()

    fun video(item: MediaItem?): Video? {
        val text = item?.mediaMetadata?.extras?.getString(EXTRA_VIDEO) ?: return null
        parsed.get(text)?.let { return it }
        return runCatching { Json.video(JSONObject(text)) }.getOrNull()?.also { parsed.put(text, it) }
    }

    fun isAuto(item: MediaItem?): Boolean = item?.mediaMetadata?.extras?.getBoolean(EXTRA_AUTO) == true

    /** Keterangan antrean yang berisi deretan Shorts. */
    val DECK: MediaMetadata by lazy { MediaMetadata.Builder().setExtras(Bundle().apply { putBoolean(EXTRA_DECK, true) }).build() }

    fun isDeck(queue: MediaMetadata): Boolean = queue.extras?.getBoolean(EXTRA_DECK) == true
}
