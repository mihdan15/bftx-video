package site.bftx.video.play

import android.content.ComponentName
import android.content.Context
import android.os.Bundle
import android.view.SurfaceView
import androidx.annotation.OptIn
import androidx.core.content.ContextCompat
import androidx.media3.common.C
import androidx.media3.common.MediaItem
import androidx.media3.common.Player
import androidx.media3.common.Timeline
import androidx.media3.common.Tracks
import androidx.media3.common.VideoSize
import androidx.media3.common.util.UnstableApi
import androidx.media3.session.MediaController
import androidx.media3.session.SessionCommand
import androidx.media3.session.SessionToken
import kotlin.math.roundToInt
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch
import site.bftx.video.data.Broadcast
import site.bftx.video.data.Json
import site.bftx.video.data.Onward
import site.bftx.video.data.Video

/** Satu video di antrean. [auto] untuk saran aplikasi. */
data class Queued(val video: Video, val auto: Boolean)

/** Satu pilihan kualitas video ini, misalnya "1080p60". */
data class Choice(val quality: Int, val label: String)

/** Keadaan pemutar yang digambar tampilan. */
data class PlayState(
    val video: Video? = null,
    /** Urutan video ini di [queue]. */
    val index: Int = 0,
    val queue: List<Queued> = emptyList(),
    /** Nama playlist yang sedang diputar. */
    val playlist: String? = null,
    /** Antreannya deretan Shorts, yang digeser dan terus disambung. */
    val deck: Boolean = false,
    val playing: Boolean = false,
    /** Diminta berjalan, meskipun masih dimuat. */
    val wanted: Boolean = false,
    /** Sedang dimuat atau menunggu data. */
    val loading: Boolean = false,
    val live: Boolean = false,
    /** Perbandingan lebar dan tinggi gambarnya. */
    val aspect: Float = WIDE,
    /** Kualitas yang sedang tampil. Nol kalau belum ada gambar. */
    val quality: Int = 0,
    val choices: List<Choice> = emptyList(),
    val rate: Float = 1f,
    /** Videonya diulang begitu selesai. */
    val repeat: Boolean = false,
    /** Gambar video ini sudah tampil, jadi sampulnya bisa dilepas. */
    val drawn: Boolean = false,
    val hasNext: Boolean = false,
    val hasPrevious: Boolean = false,
) {
    val waiting: List<Queued> get() = queue.drop(index + 1)

    companion object {
        const val WIDE = 16f / 9f
        const val TALL = 9f / 16f
    }
}

/** Waktu yang sering berubah, dipisah supaya halamannya tidak ikut digambar ulang. */
data class PlayTime(
    val positionMs: Long = 0,
    val bufferedMs: Long = 0,
    val lengthMs: Long = 0,
    /** Siaran langsung yang tertinggal lebih dari beberapa detik dari yang terkini. */
    val behind: Boolean = false,
)

/**
 * Sambungan tampilan ke layanan pemutar lewat MediaController. Perintah yang datang sebelum
 * sambungannya siap ditahan lalu dijalankan berurutan.
 */
@OptIn(UnstableApi::class)
class Hub(private val context: Context, private val scope: CoroutineScope) {
    private var controller: MediaController? = null
    private var connecting = false
    private val waiting = ArrayDeque<(MediaController) -> Unit>()
    private var ticker: Job? = null

    /** Aplikasinya terlihat. Waktu hanya dihitung selama ada yang melihatnya. */
    var visible = false
        set(value) {
            field = value
            publish()
        }

    private var surface: SurfaceView? = null

    private var drawn = false
    private var listed: Timeline = Timeline.EMPTY
    private var queue: List<Queued> = emptyList()
    private var offered: Tracks = Tracks.EMPTY
    private var choices: List<Choice> = emptyList()

    private val _state = MutableStateFlow(PlayState())
    val state: StateFlow<PlayState> = _state

    private val _time = MutableStateFlow(PlayTime())
    val time: StateFlow<PlayTime> = _time

    fun connect() {
        if (controller != null || connecting) return
        connecting = true
        val token = SessionToken(context, ComponentName(context, PlaybackService::class.java))
        val future = MediaController.Builder(context, token).buildAsync()
        future.addListener({
            connecting = false
            val built = runCatching { future.get() }.getOrNull() ?: return@addListener
            controller = built
            built.addListener(listener)
            surface?.let(built::setVideoSurfaceView)
            while (waiting.isNotEmpty()) waiting.removeFirst()(built)
            publish()
        }, ContextCompat.getMainExecutor(context))
    }

    fun release() {
        ticker?.cancel()
        ticker = null
        controller?.release()
        controller = null
    }

    private fun withController(action: (MediaController) -> Unit) {
        val ready = controller
        if (ready != null) {
            action(ready)
        } else {
            waiting.addLast(action)
            connect()
        }
    }

    /** Menggambar videonya di [view]. */
    fun attach(view: SurfaceView) {
        surface = view
        controller?.setVideoSurfaceView(view)
    }

    fun detach(view: SurfaceView) {
        if (surface !== view) return
        surface = null
        controller?.clearVideoSurfaceView(view)
    }

    /** Memutar [video] dari detik [from], atau dari tempat terakhir ditonton. */
    fun open(video: Video, from: Int? = null) = send(Commands.OPEN) {
        putString(Commands.VIDEO, Json.videoJson(video).toString())
        putInt(Commands.FROM, from ?: -1)
    }

    /** Mengganti antrean dengan isi playlist [title], mulai dari video ke-[index]. */
    fun playlist(videos: List<Video>, index: Int, title: String) = send(Commands.PLAYLIST) {
        putString(Commands.VIDEOS, Json.videosJson(videos).toString())
        putInt(Commands.INDEX, index)
        putString(Commands.TITLE, title)
    }

    /** Mengganti antrean dengan deretan Shorts, mulai dari yang ke-[index]. [rest] lanjutan daftarnya. */
    fun shorts(videos: List<Video>, index: Int, rest: Onward?) = send(Commands.SHORTS) {
        putString(Commands.VIDEOS, Json.videosJson(videos).toString())
        putInt(Commands.INDEX, index)
        putString(Commands.SOURCE, rest?.from?.key)
        putString(Commands.TOKEN, rest?.token)
    }

    fun playNext(video: Video) = send(Commands.PLAY_NEXT) { putString(Commands.VIDEO, Json.videoJson(video).toString()) }

    fun enqueue(video: Video) = send(Commands.ENQUEUE) { putString(Commands.VIDEO, Json.videoJson(video).toString()) }

    /** Mengeluarkan video ke-[index]. Yang sedang diputar tidak bisa dikeluarkan. */
    fun remove(index: Int) {
        val video = _state.value.queue.getOrNull(index)?.video ?: return
        send(Commands.REMOVE) {
            putInt(Commands.INDEX, index)
            putString(Commands.VIDEO, Json.videoJson(video).toString())
        }
    }

    fun clearUpcoming() = send(Commands.CLEAR_UPCOMING) {}

    /** Membatalkan hitungan mundur ke video berikutnya. */
    fun stay() = send(Commands.STAY) {}

    /** Menghentikan videonya dan mengosongkan antrean. */
    fun close() = send(Commands.CLOSE) {}

    /** Memasang timer tidur [minutes] menit lagi, atau menurut [Sleep.OFF] dan [Sleep.AT_END]. */
    fun sleep(minutes: Int) = send(Commands.SLEEP) { putInt(Commands.MINUTES, minutes) }

    private fun send(action: String, fill: Bundle.() -> Unit) {
        val args = Bundle().apply(fill)
        withController { it.sendCustomCommand(SessionCommand(action, Bundle.EMPTY), args) }
    }

    fun togglePause() = withController { c ->
        if (c.playWhenReady && c.playbackState != Player.STATE_ENDED && c.playerError == null) c.pause() else play(c)
    }

    fun pause() = withController { it.pause() }

    /** Melanjutkan video yang dijeda, atau mengulangnya dari awal kalau sudah selesai. */
    fun play() = withController(::play)

    private fun play(c: MediaController) {
        if (c.playbackState == Player.STATE_ENDED || PlayNotes.finished.value != null) c.seekTo(0)
        resume(c)
    }

    /** Mencoba lagi video yang gagal, dari tempat yang sama. */
    fun retry() = withController(::resume)

    /** Pindah ke video ke-[index] di antrean. */
    fun jumpTo(index: Int) = withController { c ->
        if (index !in 0 until c.mediaItemCount) return@withController
        c.seekToDefaultPosition(index)
        resume(c)
    }

    fun next() = withController { c ->
        if (!c.hasNextMediaItem()) return@withController
        c.seekToNextMediaItem()
        resume(c)
    }

    /** Mengulang video dari awal kalau sudah lewat beberapa detik, atau pindah ke yang sebelumnya. */
    fun previous() = withController { c ->
        if (c.hasPreviousMediaItem() && c.currentPosition < BACK_TO_PREVIOUS_MS) c.seekToPreviousMediaItem() else c.seekTo(0)
        resume(c)
    }

    fun seekTo(positionMs: Long) = withController { c ->
        val length = c.duration.takeIf { it != C.TIME_UNSET } ?: Long.MAX_VALUE
        c.seekTo(positionMs.coerceIn(0, (length - 200).coerceAtLeast(0)))
        tellTime()
    }

    /** Kembali ke siaran terkini. */
    fun goLive() = withController { c ->
        c.seekToDefaultPosition()
        resume(c)
    }

    /** Mengulang video ini begitu selesai, sampai dimatikan atau berganti video. */
    fun repeat(on: Boolean) = withController { it.repeatMode = if (on) Player.REPEAT_MODE_ONE else Player.REPEAT_MODE_OFF }

    /** Mempercepat selama ditahan. [on] false mengembalikan kecepatan [usual]. */
    fun hurry(on: Boolean, usual: Float) = withController { it.setPlaybackSpeed(if (on) HURRY else usual) }

    private fun resume(c: MediaController) {
        if (c.playbackState == Player.STATE_IDLE || c.playerError != null) c.prepare()
        c.play()
    }

    /** Posisi saat ini juga. Posisi di [time] hanya diperbarui beberapa kali sedetik. */
    fun positionMs(): Long = controller?.currentPosition?.coerceAtLeast(0) ?: _time.value.positionMs

    private val listener = object : Player.Listener {
        override fun onMediaItemTransition(mediaItem: MediaItem?, reason: Int) {
            // Video yang diulang menyambung gambarnya sendiri, jadi sampulnya tidak perlu tampil lagi.
            if (reason != Player.MEDIA_ITEM_TRANSITION_REASON_REPEAT) drawn = false
        }

        override fun onRenderedFirstFrame() {
            drawn = true
            publish()
        }

        override fun onEvents(player: Player, events: Player.Events) = publish()
    }

    /** Permukaan gambarnya hilang, jadi sampulnya dipasang lagi sampai ada gambar baru. */
    fun surfaceLost() {
        drawn = false
        publish()
    }

    private fun publish() {
        val c = controller ?: return
        if (c.currentTimeline !== listed) {
            listed = c.currentTimeline
            queue = (0 until c.mediaItemCount).mapNotNull { at ->
                val item = c.getMediaItemAt(at)
                Items.video(item)?.let { Queued(it, Items.isAuto(item)) }
            }
        }
        if (c.currentTracks !== offered) {
            offered = c.currentTracks
            choices = choices(offered)
        }
        val item = c.currentMediaItem
        val video = Items.video(item)
        val opened = item?.let { Openings.known(it.mediaId) }
        val size = c.videoSize
        _state.value = PlayState(
            video = video,
            index = c.currentMediaItemIndex,
            queue = queue,
            playlist = c.playlistMetadata.title?.toString(),
            deck = Items.isDeck(c.playlistMetadata),
            playing = c.isPlaying,
            wanted = c.playWhenReady && c.playbackState != Player.STATE_ENDED && c.playbackState != Player.STATE_IDLE,
            loading = c.playbackState == Player.STATE_BUFFERING && c.playWhenReady,
            live = c.isCurrentMediaItemLive || opened?.live == true || video?.broadcast == Broadcast.LIVE,
            aspect = aspect(size.takeIf { drawn }) ?: opened?.variants?.lastOrNull()?.let { aspect(VideoSize(it.width, it.height)) }
                ?: if (video?.short == true) PlayState.TALL else PlayState.WIDE,
            quality = if (drawn) Quality.of(size.width, size.height) else 0,
            choices = choices,
            rate = c.playbackParameters.speed,
            repeat = c.repeatMode == Player.REPEAT_MODE_ONE,
            drawn = drawn,
            hasNext = c.hasNextMediaItem(),
            hasPrevious = c.hasPreviousMediaItem(),
        )
        tellTime()
        if (visible && (c.isPlaying || c.isLoading)) {
            if (ticker == null) ticker = scope.launch { tick() }
        } else {
            ticker?.cancel()
            ticker = null
        }
    }

    private suspend fun tick() {
        while (scope.isActive) {
            delay(TICK_MS)
            tellTime()
        }
    }

    private fun tellTime() {
        val c = controller ?: return
        val length = c.duration.takeIf { it != C.TIME_UNSET && it > 0 }
            ?: (_state.value.video?.seconds ?: 0) * 1000L
        val offset = c.currentLiveOffset
        _time.value = PlayTime(
            positionMs = c.currentPosition.coerceAtLeast(0),
            bufferedMs = c.bufferedPosition.coerceAtLeast(0),
            lengthMs = length,
            behind = offset != C.TIME_UNSET && offset > BEHIND_MS,
        )
    }

    private fun aspect(size: VideoSize?): Float? {
        if (size == null || size.width == 0 || size.height == 0) return null
        return size.width * size.pixelWidthHeightRatio / size.height
    }

    companion object {
        /** Kecepatan selama videonya ditahan. */
        const val HURRY = 2f
        private const val TICK_MS = 250L
        private const val BACK_TO_PREVIOUS_MS = 4_000L

        /** Siaran langsung biasanya tertinggal belasan detik, karena dikirim per potongan. */
        private const val BEHIND_MS = 45_000L

        /** Kualitas yang bisa diputar HP ini, dari yang paling tinggi. */
        private fun choices(tracks: Tracks): List<Choice> = tracks.groups
            .filter { it.type == C.TRACK_TYPE_VIDEO }
            .flatMap { group -> (0 until group.length).filter { group.isTrackSupported(it) }.map(group::getTrackFormat) }
            .groupBy { Quality.of(it.width, it.height) }
            .filterKeys { it > 0 }
            .map { (quality, formats) ->
                val frames = formats.maxOf { it.frameRate }.roundToInt()
                Choice(quality, if (frames > 32) "${quality}p$frames" else "${quality}p")
            }
            .sortedByDescending { it.quality }
    }
}
