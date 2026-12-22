package site.bftx.video.play

import android.app.PendingIntent
import android.content.Intent
import android.net.ConnectivityManager
import android.net.Network
import android.net.NetworkCapabilities
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import android.os.SystemClock
import androidx.media3.common.AudioAttributes
import androidx.media3.common.C
import androidx.media3.common.MediaItem
import androidx.media3.common.MediaMetadata
import androidx.media3.common.PlaybackException
import androidx.media3.common.Player
import androidx.media3.common.Timeline
import androidx.media3.common.TrackSelectionOverride
import androidx.media3.common.Tracks
import androidx.media3.common.util.UnstableApi
import androidx.media3.exoplayer.DefaultLoadControl
import androidx.media3.exoplayer.DefaultRenderersFactory
import androidx.media3.exoplayer.ExoPlayer
import androidx.media3.session.CacheBitmapLoader
import androidx.media3.session.CommandButton
import androidx.media3.session.DefaultMediaNotificationProvider
import androidx.media3.session.MediaSession
import androidx.media3.session.MediaSessionService
import androidx.media3.session.SessionCommand
import androidx.media3.session.SessionResult
import com.google.common.util.concurrent.Futures
import com.google.common.util.concurrent.ListenableFuture
import kotlin.math.pow
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch
import org.json.JSONArray
import org.json.JSONObject
import site.bftx.video.EngineError
import site.bftx.video.MainActivity
import site.bftx.video.R
import site.bftx.video.VideoApp
import site.bftx.video.data.Broadcast
import site.bftx.video.data.Details
import site.bftx.video.data.Json
import site.bftx.video.data.Leaving
import site.bftx.video.data.Opened
import site.bftx.video.data.Repo
import site.bftx.video.data.Video

/**
 * Pemutar video. Layanan ini memegang antrean, melanjutkan suara di latar belakang, dan mengisi
 * kendali media di layar kunci. Tampilan mengendalikannya lewat MediaController.
 */
@UnstableApi
class PlaybackService : MediaSessionService() {
    private var session: MediaSession? = null
    private lateinit var player: ExoPlayer
    private val main = Handler(Looper.getMainLooper())
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main.immediate)
    private val store get() = VideoApp.instance.store

    /** Jaringannya dihitung per pemakaian, seperti data seluler. */
    private var metered = false

    /** Gambarnya tidak dimuat karena aplikasinya tidak terlihat. */
    private var hidden = false

    /** Video yang keterangan dan sarannya sudah diminta. */
    private var asked: String? = null

    /** Berapa kali video ini sudah dibuka ulang karena alamatnya ditolak server. */
    private var reopened = 0

    private var counting: Job? = null
    private var leaving: Job? = null

    /** Keadaan terakhir video yang sedang diputar, untuk riwayat. */
    private class Seen(val video: Video, val positionMs: Long, val lengthMs: Long, val live: Boolean)

    private var seen: Seen? = null
    private var recordedAt = 0L

    private val network by lazy { getSystemService(ConnectivityManager::class.java) }

    private val networkWatch = object : ConnectivityManager.NetworkCallback() {
        override fun onCapabilitiesChanged(network: Network, capabilities: NetworkCapabilities) {
            val counted = !capabilities.hasCapability(NetworkCapabilities.NET_CAPABILITY_NOT_METERED)
            main.post { networkChanged(counted) }
        }
    }

    override fun onCreate() {
        super.onCreate()
        player = ExoPlayer.Builder(this, DefaultRenderersFactory(this).setEnableDecoderFallback(true))
            .setMediaSourceFactory(VideoSources())
            .setLoadControl(
                DefaultLoadControl.Builder()
                    .setBufferDurationsMs(BUFFER_MS, BUFFER_MS, START_MS, RESTART_MS)
                    // Yang baru lewat disimpan sebentar, supaya mundur 10 detik tidak mengunduh lagi.
                    .setBackBuffer(BEHIND_MS, true)
                    .build(),
            )
            .setAudioAttributes(
                AudioAttributes.Builder().setUsage(C.USAGE_MEDIA).setContentType(C.AUDIO_CONTENT_TYPE_MOVIE).build(),
                true,
            )
            .setHandleAudioBecomingNoisy(true)
            .setWakeMode(C.WAKE_MODE_NETWORK)
            .setSeekBackIncrementMs(STEP_MS)
            .setSeekForwardIncrementMs(STEP_MS)
            .build()
        // Subtitle digambar aplikasi ini sendiri dari berkas teks YouTube.
        player.trackSelectionParameters =
            player.trackSelectionParameters.buildUpon().setTrackTypeDisabled(C.TRACK_TYPE_TEXT, true).build()
        player.addListener(listener)

        val open = PendingIntent.getActivity(
            this,
            0,
            Intent(this, MainActivity::class.java).setAction(MainActivity.SHOW_VIDEO).addFlags(Intent.FLAG_ACTIVITY_SINGLE_TOP),
            PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
        )
        session = MediaSession.Builder(this, player)
            .setCallback(Callback())
            .setSessionActivity(open)
            .setBitmapLoader(CacheBitmapLoader(Artwork(this)))
            .setMediaButtonPreferences(
                listOf(
                    CommandButton.Builder(CommandButton.ICON_SKIP_BACK_10)
                        .setDisplayName("Mundur 10 detik")
                        .setPlayerCommand(Player.COMMAND_SEEK_BACK)
                        .setSlots(CommandButton.SLOT_BACK_SECONDARY, CommandButton.SLOT_OVERFLOW)
                        .build(),
                    CommandButton.Builder(CommandButton.ICON_SKIP_FORWARD_10)
                        .setDisplayName("Maju 10 detik")
                        .setPlayerCommand(Player.COMMAND_SEEK_FORWARD)
                        .setSlots(CommandButton.SLOT_FORWARD_SECONDARY, CommandButton.SLOT_OVERFLOW)
                        .build(),
                ),
            )
            .build()
        setMediaNotificationProvider(
            DefaultMediaNotificationProvider.Builder(this).build().apply { setSmallIcon(R.drawable.ic_notif) },
        )

        metered = network.isActiveNetworkMetered
        runCatching { network.registerDefaultNetworkCallback(networkWatch) }
        scope.launch { Presence.current.collect(::presenceChanged) }
        scope.launch { Openings.known.collect { known -> player.currentMediaItem?.let { known[it.mediaId] }?.let(::arrived) } }
        scope.launch { store.settings.map { it.quality to it.mobileCap }.distinctUntilChanged().collect { applyTracks() } }
        scope.launch { store.settings.map { it.rate }.distinctUntilChanged().collect { applySpeed() } }
        scope.launch { store.settings.map { it.autoplay }.distinctUntilChanged().collect { on -> if (on) suggest(again = true) else dropSuggestions() } }
        scope.launch {
            while (isActive) {
                delay(LOOK_EVERY_MS)
                if (!player.isPlaying) continue
                look()
                if (SystemClock.elapsedRealtime() - recordedAt >= RECORD_EVERY_MS) record(seen)
            }
        }
    }

    override fun onGetSession(controllerInfo: MediaSession.ControllerInfo): MediaSession? = session

    /** Aplikasi digeser dari daftar aplikasi terbaru: videonya ikut berhenti. */
    override fun onTaskRemoved(rootIntent: Intent?) {
        look()
        record(seen)
        store.flush()
        pauseAllPlayersAndStopSelf()
    }

    override fun onDestroy() {
        look()
        record(seen)
        store.flush()
        runCatching { network.unregisterNetworkCallback(networkWatch) }
        main.removeCallbacksAndMessages(null)
        scope.cancel()
        clearNotes()
        session?.run {
            player.release()
            release()
        }
        session = null
        super.onDestroy()
    }

    private inner class Callback : MediaSession.Callback {
        /**
         * Perintah antrean hanya untuk tampilan aplikasi ini sendiri. Pengendali lain mendapat
         * perintah bawaan Media3 sesuai dipercaya atau tidaknya. Hasil super.onConnect tidak
         * dipakai: di Media3 1.11 itu hanya penanda, tanpa perintah pemutar.
         */
        override fun onConnect(session: MediaSession, controller: MediaSession.ControllerInfo): MediaSession.ConnectionResult {
            val accepted = MediaSession.ConnectionResult.AcceptedResultBuilder(session, controller)
            if (controller.packageName == packageName) {
                val commands = MediaSession.ConnectionResult.DEFAULT_SESSION_COMMANDS.buildUpon()
                Commands.all.forEach { commands.add(SessionCommand(it, Bundle.EMPTY)) }
                accepted
                    .setAvailableSessionCommands(commands.build())
                    .setAvailablePlayerCommands(MediaSession.ConnectionResult.DEFAULT_PLAYER_COMMANDS)
            }
            return accepted.build()
        }

        override fun onCustomCommand(
            session: MediaSession,
            controller: MediaSession.ControllerInfo,
            customCommand: SessionCommand,
            args: Bundle,
        ): ListenableFuture<SessionResult> {
            val video = args.getString(Commands.VIDEO)?.let { runCatching { Json.video(JSONObject(it)) }.getOrNull() }
            val done = when (customCommand.customAction) {
                Commands.OPEN -> video != null && open(video, args.getInt(Commands.FROM, -1).takeIf { it >= 0 })
                Commands.PLAYLIST -> openPlaylist(
                    Json.videos(runCatching { JSONArray(args.getString(Commands.VIDEOS)) }.getOrNull()),
                    args.getInt(Commands.INDEX, 0),
                    args.getString(Commands.TITLE),
                )
                Commands.PLAY_NEXT -> video != null && add(video, next = true)
                Commands.ENQUEUE -> video != null && add(video, next = false)
                Commands.REMOVE -> remove(args.getInt(Commands.INDEX, -1), video?.id)
                Commands.CLEAR_UPCOMING -> clearUpcoming()
                Commands.STAY -> stay()
                Commands.CLOSE -> close()
                else -> false
            }
            return Futures.immediateFuture(
                SessionResult(if (done) SessionResult.RESULT_SUCCESS else SessionResult.RESULT_INFO_SKIPPED),
            )
        }
    }

    private val listener = object : Player.Listener {
        override fun onPositionDiscontinuity(oldPosition: Player.PositionInfo, newPosition: Player.PositionInfo, reason: Int) {
            if (reason == Player.DISCONTINUITY_REASON_SEEK) {
                clearCountdown()
                PlayNotes.finished.value = null
            }
            val left = seen ?: return
            if (oldPosition.mediaItem?.mediaId != left.video.id || newPosition.mediaItem?.mediaId == left.video.id) return
            // Yang habis diputar tercatat selesai, yang ditinggalkan tercatat sampai tempat terakhirnya.
            val at = if (reason == Player.DISCONTINUITY_REASON_AUTO_TRANSITION) left.lengthMs else oldPosition.positionMs
            record(Seen(left.video, at, left.lengthMs, left.live))
            seen = null
        }

        override fun onMediaItemTransition(mediaItem: MediaItem?, reason: Int) {
            clearNotes()
            reopened = 0
            val id = mediaItem?.mediaId ?: return
            applySpeed()
            Openings.known(id)?.let(::arrived) ?: run { player.volume = 1f }
            if (reason == Player.MEDIA_ITEM_TRANSITION_REASON_AUTO || reason == Player.MEDIA_ITEM_TRANSITION_REASON_SEEK) {
                resumeAt(id)?.let { if (player.currentPosition < 1000) player.seekTo(it) }
            }
            suggest()
        }

        override fun onTimelineChanged(timeline: Timeline, reason: Int) = pauseAtEnd()

        override fun onTracksChanged(tracks: Tracks) = applyTracks()

        override fun onIsPlayingChanged(isPlaying: Boolean) {
            if (isPlaying) {
                clearNotes()
                suggest()
            }
            look()
            if (!isPlaying) record(seen)
        }

        override fun onPlaybackStateChanged(playbackState: Int) {
            if (playbackState == Player.STATE_BUFFERING) PlayNotes.failure.value = null
            if (playbackState == Player.STATE_ENDED) finished()
        }

        override fun onPlayWhenReadyChanged(playWhenReady: Boolean, reason: Int) {
            if (reason == Player.PLAY_WHEN_READY_CHANGE_REASON_END_OF_MEDIA_ITEM) finished() else clearCountdown()
        }

        override fun onPlayerError(error: PlaybackException) = failed(error)
    }

    // Antrean.

    private fun items(): List<MediaItem> = (0 until player.mediaItemCount).map(player::getMediaItemAt)

    private fun indexOf(id: String): Int? = (0 until player.mediaItemCount).firstOrNull { player.getMediaItemAt(it).mediaId == id }

    private val isPlaylist: Boolean get() = player.playlistMetadata.title != null

    /** Tempat melanjutkan video yang belum selesai, dalam milidetik. */
    private fun resumeAt(id: String): Long? = store.library.value.resume(id)?.let { it * 1000L }

    /** Memutar [video] dari detik [from], atau dari tempat terakhir ditonton. */
    private fun open(video: Video, from: Int?): Boolean {
        val place = indexOf(video.id)
        val begin = from?.let { it * 1000L } ?: resumeAt(video.id)
        val same = place != null && place == player.currentMediaItemIndex &&
            player.playerError == null && player.playbackState != Player.STATE_ENDED && PlayNotes.finished.value == null
        when {
            same -> if (from != null) player.seekTo(from * 1000L)
            place != null -> if (begin != null) player.seekTo(place, begin) else player.seekToDefaultPosition(place)
            else -> {
                val placed = Antrean.opened(items(), player.currentMediaItemIndex, Items.of(video), isPlaylist, Items::isAuto)
                player.setMediaItems(placed.items, placed.index, begin ?: C.TIME_UNSET)
                if (isPlaylist) player.playlistMetadata = MediaMetadata.EMPTY
            }
        }
        start()
        return true
    }

    private fun openPlaylist(videos: List<Video>, index: Int, title: String?): Boolean {
        if (videos.isEmpty()) return false
        val at = index.coerceIn(videos.indices)
        player.setMediaItems(videos.map { Items.of(it) }, at, resumeAt(videos[at].id) ?: C.TIME_UNSET)
        player.playlistMetadata = MediaMetadata.Builder().setTitle(title).build()
        start()
        return true
    }

    private fun start() {
        clearNotes()
        player.prepare()
        player.play()
    }

    /**
     * Memasukkan [video] ke antrean: tepat sesudah yang sekarang, atau paling akhir. Yang sudah ada
     * dipindahkan, supaya tidak dobel.
     */
    private fun add(video: Video, next: Boolean): Boolean {
        if (player.mediaItemCount == 0) return open(video, null)
        if (player.currentMediaItem?.mediaId == video.id) return false
        indexOf(video.id)?.let(player::removeMediaItem)
        val current = player.currentMediaItemIndex
        val place = if (next) current + 1 else Antrean.end(items(), current, Items::isAuto)
        player.addMediaItem(place, Items.of(video))
        dropSuggestions()
        return true
    }

    private fun remove(index: Int, id: String?): Boolean {
        if (index !in 0 until player.mediaItemCount || index == player.currentMediaItemIndex) return false
        if (player.getMediaItemAt(index).mediaId != id) return false
        player.removeMediaItem(index)
        suggest(again = true)
        return true
    }

    private fun clearUpcoming(): Boolean {
        val after = player.currentMediaItemIndex + 1
        if (after < player.mediaItemCount) player.removeMediaItems(after, player.mediaItemCount)
        suggest(again = true)
        return true
    }

    private fun close(): Boolean {
        look()
        record(seen)
        seen = null
        asked = null
        clearNotes()
        player.stop()
        player.clearMediaItems()
        player.playlistMetadata = MediaMetadata.EMPTY
        return true
    }

    // Saran video berikutnya.

    /**
     * Kalau antreannya habis di video ini, video terkait ditambahkan di belakangnya. Keterangannya
     * sama dengan yang dibaca halaman tonton, jadi hanya diminta sekali.
     */
    private fun suggest(again: Boolean = false) {
        if (again) asked = null
        if (!player.playWhenReady && PlayNotes.finished.value == null) return
        val id = player.currentMediaItem?.mediaId ?: return
        if (asked == id) return
        asked = id
        scope.launch {
            val details = try {
                Repo.details(id)
            } catch (_: EngineError) {
                if (asked == id) asked = null
                return@launch
            }
            learned(id, details)
            val wanted = store.settings.value.autoplay && player.currentMediaItem?.mediaId == id && !player.hasNextMediaItem()
            if (!wanted || isLive()) return@launch
            player.addMediaItem(Items.of(following(details) ?: return@launch, auto = true))
            // Videonya sudah keburu selesai sebelum sarannya datang.
            if (PlayNotes.finished.value == id) finished()
        }
    }

    /** Video terkait pertama yang belum ditonton belakangan ini dan bukan siaran langsung. */
    private fun following(details: Details): Video? {
        val seen = store.library.value.history.take(30).mapTo(HashSet()) { it.video.id }
        items().mapTo(seen) { it.mediaId }
        return next(details.related, seen)
    }

    /** Saran dibuang kalau ada pilihan pengguna yang menunggu, atau kalau lanjut otomatis dimatikan. */
    private fun dropSuggestions() {
        val waiting = player.currentMediaItemIndex + 1 until player.mediaItemCount
        val chosen = waiting.any { !Items.isAuto(player.getMediaItemAt(it)) }
        if (!chosen && store.settings.value.autoplay) return
        for (index in waiting.reversed()) if (Items.isAuto(player.getMediaItemAt(index))) player.removeMediaItem(index)
    }

    /**
     * Sebelum pindah ke video saran, pemutar berhenti sebentar supaya hitungan mundurnya bisa
     * dibatalkan. Pilihan pengguna sendiri langsung dilanjutkan, begitu juga saat aplikasinya tidak
     * terlihat.
     */
    private fun pauseAtEnd() {
        val next = player.nextMediaItemIndex
        val suggestion = next != C.INDEX_UNSET && next < player.mediaItemCount && Items.isAuto(player.getMediaItemAt(next))
        player.pauseAtEndOfMediaItems = suggestion && Presence.current.value == Presence.VISIBLE
    }

    /** Videonya selesai dan tidak langsung dilanjutkan. */
    private fun finished() {
        PlayNotes.finished.value = player.currentMediaItem?.mediaId
        val next = player.nextMediaItemIndex
        val video = if (next == C.INDEX_UNSET) null else Items.video(player.getMediaItemAt(next))
        if (video == null) return
        PlayNotes.countdown.value = Countdown(video, SystemClock.elapsedRealtime() + COUNTDOWN_MS)
        counting?.cancel()
        counting = scope.launch {
            delay(COUNTDOWN_MS)
            goOn()
        }
    }

    private fun goOn() {
        clearCountdown()
        if (!player.hasNextMediaItem()) return
        player.seekToNextMediaItem()
        start()
    }

    private fun stay(): Boolean {
        clearCountdown()
        return true
    }

    private fun clearCountdown() {
        counting?.cancel()
        counting = null
        PlayNotes.countdown.value = null
    }

    private fun clearNotes() {
        clearCountdown()
        PlayNotes.failure.value = null
        PlayNotes.finished.value = null
    }

    // Keterangan video.

    /** Alamat video yang sedang diputar sudah datang. */
    private fun arrived(opened: Opened) {
        applyLoudness(opened)
        applySpeed()
        change(opened.id) { video ->
            video.copy(
                title = video.title.ifEmpty { opened.title },
                owner = if (video.owner.name.isEmpty()) video.owner.copy(name = opened.channel, id = video.owner.id ?: opened.channelId) else video.owner,
            )
        }
    }

    private fun learned(id: String, details: Details) {
        if (store.settings.value.keepHistory) store.change { it.rememberRelated(id, details.related) }
        change(id) { it.completed(details) }
    }

    /** Video yang dibuka dari tautan belum punya judul. Isinya dilengkapi begitu diketahui. */
    private fun change(id: String, change: (Video) -> Video) {
        for (index in 0 until player.mediaItemCount) {
            val item = player.getMediaItemAt(index)
            if (item.mediaId != id) continue
            val video = Items.video(item) ?: continue
            val next = change(video)
            if (next != video) player.replaceMediaItem(index, Items.of(next, Items.isAuto(item)))
        }
    }

    /** Video yang lebih nyaring dari acuan YouTube dipelankan sebesar selisihnya. */
    private fun applyLoudness(opened: Opened) {
        val excess = ((opened.loudness ?: REFERENCE_LUFS) - REFERENCE_LUFS).coerceIn(0.0, MOST_DAMPING_DB)
        player.volume = 10.0.pow(-excess / 20).toFloat()
    }

    private fun isLive(): Boolean {
        val item = player.currentMediaItem ?: return false
        return player.isCurrentMediaItemLive || Openings.known(item.mediaId)?.live == true
    }

    /** Siaran langsung tidak bisa diputar lebih cepat dari waktunya. */
    private fun applySpeed() {
        player.setPlaybackSpeed(if (isLive()) 1f else store.settings.value.rate)
    }

    // Kualitas.

    private fun networkChanged(counted: Boolean) {
        if (counted != metered) {
            metered = counted
            applyTracks()
        }
        // Sambungannya kembali setelah videonya sempat gagal.
        if (PlayNotes.failure.value?.offline == true && Presence.current.value != Presence.AWAY) player.prepare()
    }

    private fun applyTracks() {
        val settings = store.settings.value
        val lock = settings.quality
        val most = lock ?: settings.mobileCap.takeIf { metered }
        val live = isLive()
        val group = player.currentTracks.groups.firstOrNull { it.type == C.TRACK_TYPE_VIDEO }
        val now = player.trackSelectionParameters
        val next = now.buildUpon()
            // Gambar dan suara siaran langsung sering jadi satu, jadi gambarnya tidak bisa ditinggalkan.
            .setTrackTypeDisabled(C.TRACK_TYPE_VIDEO, hidden && !live)
            .clearOverridesOfType(C.TRACK_TYPE_VIDEO)
        if (most == null) next.clearVideoSizeConstraints() else next.setMaxVideoSize(Quality.side(most), Quality.side(most))
        val least = lock?.let(Quality::floor) ?: 0
        next.setMinVideoSize(least, least)
        if (group != null) {
            val set = now.overrides[group.mediaTrackGroup]?.trackIndices
            chosen(group, lock, most, hidden && live, set)?.let {
                next.setOverrideForType(TrackSelectionOverride(group.mediaTrackGroup, it))
            }
        }
        val built = next.build()
        if (built != now) player.trackSelectionParameters = built
    }

    /**
     * Jalur gambar yang dipasang dengan tepat. Null kalau pilihan pemutar sendiri sudah benar: setiap
     * penggantian jalur membuang gambar yang sudah terunduh.
     */
    private fun chosen(group: Tracks.Group, lock: Int?, most: Int?, lowest: Boolean, set: List<Int>?): List<Int>? {
        val qualities = (0 until group.length).filter { group.isTrackSupported(it) }
            .associateWith { group.getTrackFormat(it).run { Quality.of(width, height) } }
        val picked = (0 until group.length).filter { group.isTrackSelected(it) }
        val target = when {
            qualities.isEmpty() -> return null
            lowest -> Quality.locked(qualities, 0)
            lock != null -> Quality.locked(qualities, lock)
            most != null && (set != null || picked.any { (qualities[it] ?: 0) > most }) -> Quality.capped(qualities, most)
            else -> return null
        }
        return target.takeIf { set == it || picked != it }
    }

    // Layar.

    private fun presenceChanged(now: Presence) {
        leaving?.cancel()
        if (now == Presence.AWAY) {
            if (store.settings.value.leaving == Leaving.PAUSE) player.pause()
            leaving = scope.launch {
                delay(HIDE_AFTER_MS)
                hide(true)
            }
        } else {
            hide(false)
        }
        pauseAtEnd()
        if (now != Presence.VISIBLE && PlayNotes.countdown.value != null) {
            if (store.settings.value.leaving == Leaving.PAUSE) clearCountdown() else goOn()
        }
    }

    private fun hide(on: Boolean) {
        if (hidden == on) return
        hidden = on
        applyTracks()
    }

    // Riwayat.

    private fun look() {
        val video = Items.video(player.currentMediaItem) ?: return
        val length = player.duration.takeIf { it != C.TIME_UNSET } ?: 0L
        seen = Seen(video, player.currentPosition, length, isLive())
    }

    /** Mencatat sampai mana videonya ditonton. */
    private fun record(at: Seen?) {
        if (at == null || !store.settings.value.keepHistory) return
        recordedAt = SystemClock.elapsedRealtime()
        val now = System.currentTimeMillis() / 1000
        when {
            at.live -> store.change { it.watched(at.video, 0, 0, now) }
            at.positionMs >= 3000 && at.lengthMs > 0 ->
                store.change { it.watched(at.video, (at.positionMs / 1000).toInt(), (at.lengthMs / 1000).toInt(), now) }
        }
    }

    // Kegagalan.

    private fun failed(error: PlaybackException) {
        val id = player.currentMediaItem?.mediaId ?: return
        when {
            // Alamat yang kedaluwarsa atau ditolak diminta ulang.
            refusedStatus(error) && reopened < REOPEN_MOST -> {
                reopened++
                Openings.forget(id)
                val position = player.currentPosition
                if (isLive()) player.seekToDefaultPosition() else player.seekTo(position)
                player.prepare()
            }
            // Jedanya lebih lama dari yang disimpan siaran langsungnya.
            error.errorCode == PlaybackException.ERROR_CODE_BEHIND_LIVE_WINDOW -> {
                player.seekToDefaultPosition()
                player.prepare()
            }
            else -> {
                val failure = failure(id, error)
                if (Presence.current.value != Presence.VISIBLE && !failure.offline && player.hasNextMediaItem()) return goOn()
                PlayNotes.failure.value = failure
            }
        }
    }

    companion object {
        private const val STEP_MS = 10_000L

        /** Yang diunduh di depan, sebelum mulai, setelah tersendat, dan yang disimpan di belakang. */
        private const val BUFFER_MS = 50_000
        private const val START_MS = 1_000
        private const val RESTART_MS = 2_000
        private const val BEHIND_MS = 20_000

        private const val COUNTDOWN_MS = 6_000L
        private const val LOOK_EVERY_MS = 1_000L
        private const val RECORD_EVERY_MS = 15_000L

        /** Gambarnya tetap dimuat sebentar setelah aplikasinya ditinggalkan, kalau-kalau langsung kembali. */
        private const val HIDE_AFTER_MS = 3_000L
        private const val REOPEN_MOST = 2

        /** Kekerasan suara acuan YouTube, dan peredaman yang paling banyak dipakai. */
        private const val REFERENCE_LUFS = -14.0
        private const val MOST_DAMPING_DB = 12.0

        /** Video berikutnya dari [related]: yang belum pernah ditonton, atau yang mana saja selain siaran langsung. */
        fun next(related: List<Video>, seen: Set<String>): Video? {
            val videos = related.filter { it.broadcast == Broadcast.NO }
            return videos.firstOrNull { it.id !in seen } ?: videos.firstOrNull()
        }
    }
}
