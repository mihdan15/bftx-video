package site.bftx.video.ui

import android.os.SystemClock
import android.view.accessibility.AccessibilityManager
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.core.animateDpAsState
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.gestures.drag
import androidx.compose.foundation.gestures.waitForUpOrCancellation
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxScope
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.WindowInsetsSides
import androidx.compose.foundation.layout.displayCutout
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.only
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.input.pointer.PointerEventTimeoutCancellationException
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.semantics.ProgressBarRangeInfo
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.onClick
import androidx.compose.ui.semantics.progressBarRangeInfo
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.setProgress
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import kotlin.math.roundToInt
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import site.bftx.video.data.CaptionSpot
import site.bftx.video.data.Chapter
import site.bftx.video.data.Opened
import site.bftx.video.data.Video
import site.bftx.video.play.Countdown
import site.bftx.video.play.Failed
import site.bftx.video.play.Hub
import site.bftx.video.play.PlayNotes
import site.bftx.video.play.PlayState

/** Keadaan kendali di atas gambar. */
@Stable
class Kendali {
    var shown by mutableStateOf(true)

    /** Bagian video yang ditunjuk jari di garis waktu, 0 sampai 1. */
    var scrub by mutableStateOf<Float?>(null)

    /** Lompatan yang baru dilakukan dengan ketukan ganda, dalam detik. Negatif untuk mundur. */
    var skipped by mutableIntStateOf(0)
    var skippedAt = 0L

    /** Sedang dipercepat karena ditahan. */
    var hurried by mutableStateOf(false)

    /** Yang terjadi kalau cubitannya dilepas. */
    var pinch by mutableStateOf<Cubit?>(null)

    /** Bertambah setiap kali kendalinya disentuh, supaya hitungan hilangnya mulai lagi. */
    var touched by mutableIntStateOf(0)
}

private const val HILANG_MS = 3_200L
private const val LANGKAH = 10

/** Jarak subtitle dari tepi bawah selama kendalinya tampil: di atas waktu dan garis waktunya. */
private val NAIK = 62.dp

/** Jarak subtitle dari tepi atas selama kendalinya tampil: di bawah baris tombolnya. */
private val TURUN = 44.dp

/** Di gambar kecil, tombol tengahnya ikut bergeser supaya subtitle dua baris masih terbaca. */
private val GESER = 16.dp

/** Bagian atas layar yang tertutup kamera, dalam layar penuh. */
@Composable
private fun Modifier.dibawahKamera(fullscreen: Boolean): Modifier =
    if (fullscreen) windowInsetsPadding(WindowInsets.displayCutout.only(WindowInsetsSides.Top)) else this

/**
 * Peredup gambar selama kendalinya tampil. Tempatnya di bawah subtitle, supaya warna subtitlenya
 * tidak ikut meredup.
 */
@Composable
fun Shade(vm: AppVm, video: Video, state: Kendali, modifier: Modifier) {
    val finished by PlayNotes.finished.collectAsStateWithLifecycle()
    AnimatedVisibility(
        visible = state.shown || (finished == video.id && vm.watch.pending == null),
        modifier = modifier,
        enter = fadeIn(tween(Gerak.KENDALI)),
        exit = fadeOut(tween(Gerak.KENDALI)),
    ) {
        Box(Modifier.fillMaxSize().background(Color.Black.copy(alpha = 0.46f)))
    }
}

/**
 * Subtitle di atas gambar. Menjauh dari tepinya selama kendali tampil, dan tidak tampil selama
 * garis waktunya ditarik atau setelah videonya selesai. [state] null untuk gambar kecil sistem, yang
 * tanpa kendali.
 */
@Composable
fun Captions(vm: AppVm, video: Video, opened: Opened, state: Kendali?, width: Dp, modifier: Modifier) {
    val finished by PlayNotes.finished.collectAsStateWithLifecycle()
    val fullscreen = vm.watch.fullscreen
    val top = vm.settings.captionLook.spot == CaptionSpot.TOP
    val gap by animateDpAsState(
        when {
            state == null -> 4.dp
            !state.shown -> 14.dp
            else -> (if (top) TURUN else NAIK) + if (fullscreen) 12.dp else 0.dp
        },
        tween(Gerak.KENDALI),
        label = "letak subtitle",
    )
    if (finished == video.id || state?.scrub != null) return
    Box(modifier.dibawahKamera(fullscreen && top), contentAlignment = if (top) Alignment.TopCenter else Alignment.BottomCenter) {
        val size = if (state == null) 9.sp else if (fullscreen) 18.sp else 14.sp
        CaptionText(vm, opened, vm.settings, size, width, if (top) Modifier.padding(top = gap) else Modifier.padding(bottom = gap))
    }
}

@Composable
fun Controls(vm: AppVm, play: PlayState, video: Video, opened: Opened?, state: Kendali, modifier: Modifier) {
    val failure by PlayNotes.failure.collectAsStateWithLifecycle()
    val countdown by PlayNotes.countdown.collectAsStateWithLifecycle()
    val finished by PlayNotes.finished.collectAsStateWithLifecycle()
    val pending = vm.watch.pending != null
    val failed = failure?.takeIf { it.id == video.id && !pending }
    val fullscreen = vm.watch.fullscreen
    val context = LocalContext.current
    // Pembaca layar butuh waktu lebih lama, jadi kendalinya tidak hilang sendiri.
    val spoken = remember { context.getSystemService(AccessibilityManager::class.java)?.isTouchExplorationEnabled == true }
    val chosen = vm.watch.panel != null
    LaunchedEffect(state, state.shown, chosen, state.scrub != null, state.touched, play.playing) {
        if (state.shown && play.playing && !chosen && state.scrub == null && !spoken) {
            delay(HILANG_MS)
            state.shown = false
        }
    }
    // Video yang dijeda memunculkan kendalinya. Ketukan tetap bisa menyembunyikannya lagi.
    LaunchedEffect(state, play.wanted) { if (!play.wanted) state.shown = true }

    Box(modifier) {
        if (failed != null) {
            FailurePanel(vm, video, failed)
            return@Box
        }
        val ended = finished == video.id && !pending
        val next = countdown?.takeIf { ended }
        Box(Modifier.fillMaxSize().ketukan(vm, play, state))
        SkipMark(state)
        AnimatedVisibility(
            visible = state.shown || ended,
            enter = fadeIn(tween(Gerak.KENDALI)),
            exit = fadeOut(tween(Gerak.KENDALI)),
            modifier = Modifier.fillMaxSize(),
        ) {
            val safe = if (fullscreen) Modifier.windowInsetsPadding(WindowInsets.displayCutout.only(WindowInsetsSides.Horizontal)) else Modifier
            Box(Modifier.fillMaxSize().then(safe).padding(horizontal = if (fullscreen) 14.dp else 2.dp)) {
                val above = Modifier.align(Alignment.TopCenter).dibawahKamera(fullscreen)
                if (next != null) {
                    // Selama hitungan mundur tampil, setelan dan garis waktu video yang sudah selesai disembunyikan.
                    TopRow(vm, video, null, state, above)
                    NextCard(vm, next, Modifier.align(Alignment.Center))
                    return@Box
                }
                if (state.scrub == null) {
                    TopRow(vm, video, opened, state, above, full = true, repeat = play.repeat)
                    val written = !fullscreen && !ended && opened != null && vm.watch.track(opened, vm.settings) != null
                    val away = if (vm.settings.captionLook.spot == CaptionSpot.TOP) GESER else -GESER
                    CentreRow(vm, play, pending, ended, state, Modifier.align(Alignment.Center).offset(y = if (written) away else 0.dp))
                }
                BottomRow(vm, play, video, opened, state, Modifier.align(Alignment.BottomCenter))
            }
        }
        if (!state.shown && !ended) {
            if (play.loading || pending) Box(Modifier.align(Alignment.Center)) { Spinner(38.dp, Color.White) }
            if (!fullscreen && !play.live) ThinProgress(vm, Modifier.align(Alignment.BottomStart))
        }
        val touch = state.pinch?.label ?: HURRIED.takeIf { state.hurried }
        TouchMark(touch, Modifier.align(Alignment.TopCenter).dibawahKamera(fullscreen).padding(top = 14.dp))
    }
}

/** Tanda videonya sedang dipercepat karena ditahan. */
val HURRIED = "Kecepatan ${rateLabel(Hub.HURRY)}"

/** Yang sedang dilakukan jari di atas gambarnya. Tulisan terakhirnya diingat supaya bisa memudar keluar. */
@Composable
fun TouchMark(text: String?, modifier: Modifier) {
    var last by remember { mutableStateOf("") }
    if (text != null) last = text
    AnimatedVisibility(text != null, modifier, enter = fadeIn(tween(Gerak.KENDALI)), exit = fadeOut(tween(Gerak.KENDALI))) {
        Text(
            last,
            style = gaya(13.sp, FontWeight.SemiBold, Color.White),
            modifier = Modifier.clip(RoundedCornerShape(50)).background(Color.Black.copy(alpha = 0.7f)).padding(horizontal = 14.dp, vertical = 7.dp),
        )
    }
}

/**
 * Ketukan di atas gambar: sekali untuk memunculkan atau menyembunyikan kendali, dua kali di sisi
 * kiri atau kanan untuk mundur atau maju, dan tahan untuk mempercepat.
 */
@Composable
private fun Modifier.ketukan(vm: AppVm, play: PlayState, state: Kendali): Modifier {
    val scope = rememberCoroutineScope()
    val haptic = LocalHapticFeedback.current
    val now by rememberUpdatedState(play)
    // Ketukan pertama di sisi gambar menunggu sebentar, kalau-kalau ada yang kedua.
    val waiting = remember { arrayOfNulls<Job>(1) }
    var last by remember { mutableIntStateOf(0) }
    return semantics {
        contentDescription = "Video"
        onClick(if (state.shown) "Sembunyikan kendali" else "Tampilkan kendali") {
            state.shown = !state.shown
            true
        }
        // Setiap video punya kendalinya sendiri.
    }.pointerInput(state) {
        awaitEachGesture {
            val down = awaitFirstDown()
            val side = when {
                down.position.x < size.width * 0.36f -> -1
                down.position.x > size.width * 0.64f -> 1
                else -> 0
            }
            val up = try {
                withTimeout(viewConfiguration.longPressTimeoutMillis) { waitForUpOrCancellation() }
            } catch (_: PointerEventTimeoutCancellationException) {
                if (now.playing && !now.live) {
                    haptic.performHapticFeedback(HapticFeedbackType.LongPress)
                    state.hurried = true
                    vm.hub.hurry(true, vm.settings.rate)
                    try {
                        waitForUpOrCancellation()
                    } finally {
                        state.hurried = false
                        vm.hub.hurry(false, vm.settings.rate)
                    }
                }
                null
            } ?: return@awaitEachGesture
            up.consume()
            val at = SystemClock.uptimeMillis()
            // Setelah lompatan pertama, setiap ketukan berikutnya di sisi yang sama menambah 10 detik.
            val again = state.skipped != 0 && side == (if (state.skipped > 0) 1 else -1) && at - state.skippedAt < LAGI_MS
            val second = waiting[0]?.isActive == true && last == side
            waiting[0]?.cancel()
            if (side != 0 && (second || again)) {
                skip(vm, state, side, at)
                return@awaitEachGesture
            }
            last = side
            if (side == 0) {
                state.shown = !state.shown
            } else {
                waiting[0] = scope.launch {
                    delay(viewConfiguration.doubleTapTimeoutMillis)
                    state.shown = !state.shown
                }
            }
        }
    }
}

private const val LAGI_MS = 750L

private fun skip(vm: AppVm, state: Kendali, side: Int, at: Long) {
    if (at - state.skippedAt >= LAGI_MS || state.skipped * side < 0) state.skipped = 0
    state.skipped += side * LANGKAH
    state.skippedAt = at
    vm.hub.seekTo(vm.hub.positionMs() + side * LANGKAH * 1000L)
}

/** Tanda lompatan di sisi yang diketuk. */
@Composable
private fun BoxScope.SkipMark(state: Kendali) {
    val skipped = state.skipped
    LaunchedEffect(skipped) {
        if (skipped != 0) {
            delay(LAGI_MS)
            state.skipped = 0
        }
    }
    var side by remember { mutableIntStateOf(1) }
    var amount by remember { mutableIntStateOf(0) }
    if (skipped != 0) {
        side = if (skipped > 0) 1 else -1
        amount = kotlin.math.abs(skipped)
    }
    AnimatedVisibility(
        skipped != 0,
        Modifier.align(if (side > 0) Alignment.CenterEnd else Alignment.CenterStart).fillMaxHeight().fillMaxWidth(0.36f),
        enter = fadeIn(tween(Gerak.KENDALI)),
        exit = fadeOut(tween(Gerak.HALAMAN)),
    ) {
        val shape = if (side > 0) RoundedCornerShape(topStartPercent = 50, bottomStartPercent = 50) else RoundedCornerShape(topEndPercent = 50, bottomEndPercent = 50)
        Column(
            Modifier.fillMaxSize().clip(shape).background(Color.White.copy(alpha = 0.16f)),
            verticalArrangement = Arrangement.Center,
            horizontalAlignment = Alignment.CenterHorizontally,
        ) {
            Icon(if (side > 0) Ikon.Maju else Ikon.Mundur, contentDescription = null, tint = Color.White, modifier = Modifier.size(30.dp))
            Text("$amount detik", style = gaya(13.sp, FontWeight.SemiBold, Color.White))
        }
    }
}

/** Baris atas. Tombol subtitle, setelan, dan timer tidur hanya ada kalau [full]. */
@Composable
private fun TopRow(
    vm: AppVm,
    video: Video,
    opened: Opened?,
    state: Kendali,
    modifier: Modifier,
    full: Boolean = false,
    repeat: Boolean = false,
) {
    val fullscreen = vm.watch.fullscreen
    Row(modifier.fillMaxWidth().padding(top = if (fullscreen) 8.dp else 0.dp), verticalAlignment = Alignment.CenterVertically) {
        if (fullscreen) {
            Column(Modifier.weight(1f).padding(start = 10.dp)) {
                Text(video.title, style = gaya(16.sp, FontWeight.Bold, Color.White), maxLines = 1, overflow = TextOverflow.Ellipsis)
                Text(video.owner.name, style = gaya(12.5.sp, color = Color.White.copy(alpha = 0.75f)), maxLines = 1, overflow = TextOverflow.Ellipsis)
            }
        } else {
            IconTap(Ikon.Turun, "Kecilkan video", tint = Color.White, size = 30.dp) { vm.watch.shrink() }
            Spacer(Modifier.weight(1f))
        }
        if (full) SleepTap(vm, Modifier.height(48.dp).clip(CircleShape))
        if (repeat) {
            IconTap(Ikon.Berulang, "Berhenti mengulang", tint = Warna.AksenTeks) {
                state.touched++
                vm.hub.repeat(false)
                vm.say("Video tidak diulang lagi")
            }
        }
        if (opened != null && opened.tracks.isNotEmpty()) {
            val on = vm.settings.captions
            IconTap(if (on) Ikon.Subtitel else Ikon.SubtitelMati, if (on) "Matikan subtitle" else "Nyalakan subtitle", tint = Color.White) {
                state.touched++
                vm.store.update { it.copy(captions = !on) }
                vm.say(if (on) "Subtitle mati" else "Subtitle menyala")
            }
        }
        if (full) IconTap(Ikon.Pengaturan, "Setelan video", tint = Color.White) { vm.watch.panel = Panel.MAIN }
    }
}

/** Tombol besar yang bulat di tengah gambar. */
@Composable
private fun RoundTap(icon: ImageVector, description: String, side: Int, enabled: Boolean = true, onClick: () -> Unit) {
    IconTap(
        icon,
        description,
        Modifier.size(side.dp).clip(CircleShape).background(Color.Black.copy(alpha = if (side > 56) 0.42f else 0.3f)),
        tint = if (enabled) Color.White else Color.White.copy(alpha = 0.32f),
        size = (side * 0.62f).dp,
    ) { if (enabled) onClick() }
}

@Composable
private fun CentreRow(vm: AppVm, play: PlayState, pending: Boolean, ended: Boolean, state: Kendali, modifier: Modifier) {
    val big = vm.watch.fullscreen
    Row(modifier, horizontalArrangement = Arrangement.spacedBy(if (big) 44.dp else 30.dp), verticalAlignment = Alignment.CenterVertically) {
        val side = if (big) 52 else 46
        RoundTap(Ikon.Sebelumnya, "Video sebelumnya", side, play.hasPrevious) {
            state.touched++
            vm.hub.previous()
        }
        val main = if (big) 74 else 64
        when {
            play.loading || pending -> Box(Modifier.size(main.dp), contentAlignment = Alignment.Center) { Spinner(42.dp, Color.White) }
            ended -> RoundTap(Ikon.Ulangi, "Putar lagi", main) { vm.hub.togglePause() }
            else -> RoundTap(if (play.wanted) Ikon.Jeda else Ikon.Putar, if (play.wanted) "Jeda" else "Putar", main) {
                state.touched++
                vm.hub.togglePause()
            }
        }
        RoundTap(Ikon.Berikutnya, "Video berikutnya", side, play.hasNext) {
            state.touched++
            vm.hub.next()
        }
    }
}

@Composable
private fun BottomRow(vm: AppVm, play: PlayState, video: Video, opened: Opened?, state: Kendali, modifier: Modifier) {
    val fullscreen = vm.watch.fullscreen
    val chapters = vm.watch.view(video.id).details.value?.chapters.orEmpty()
    Column(modifier.fillMaxWidth().padding(bottom = if (fullscreen) 10.dp else 0.dp)) {
        Row(Modifier.padding(start = 12.dp), verticalAlignment = Alignment.CenterVertically) {
            Box(Modifier.weight(1f)) { TimeText(vm, play, chapters, state) }
            IconTap(if (fullscreen) Ikon.LayarBiasa else Ikon.LayarPenuh, if (fullscreen) "Keluar dari layar penuh" else "Layar penuh", tint = Color.White) {
                vm.watch.showFullscreen(!fullscreen)
            }
        }
        SeekBar(vm, play, video, chapters, opened, state)
    }
}

/** Waktu video dan babnya, atau tanda siaran langsung. */
@Composable
private fun TimeText(vm: AppVm, play: PlayState, chapters: List<Chapter>, state: Kendali) {
    val time by vm.hub.time.collectAsStateWithLifecycle()
    if (play.live) {
        Row(
            Modifier.clip(RoundedCornerShape(50)).background(if (time.behind) Color.White.copy(alpha = 0.2f) else Warna.Aksen)
                .then(if (time.behind) Modifier.ketuk("Kembali ke siaran terkini") { vm.hub.goLive() } else Modifier)
                .padding(horizontal = 11.dp, vertical = 5.dp),
        ) {
            Text(if (time.behind) "Kembali ke siaran terkini" else "LIVE", style = gaya(12.sp, FontWeight.Bold, Color.White), maxLines = 1)
        }
        return
    }
    if (state.scrub != null) return
    val seconds = time.positionMs / 1000
    val chapter = chapterAt(chapters, seconds)
    val label = "${clock(seconds)} / ${clock(time.lengthMs / 1000)}" + (chapter?.let { " \u00B7 ${it.title}" } ?: "")
    Text(label, style = gaya(12.5.sp, FontWeight.SemiBold, Color.White), maxLines = 1, overflow = TextOverflow.Ellipsis)
}

/** Bab yang memuat detik [seconds]. */
fun chapterAt(chapters: List<Chapter>, seconds: Long): Chapter? = chapters.lastOrNull { it.start <= seconds }

/** Garis waktu yang bisa ditarik. Selama ditarik, gambar di tempat itu tampil di atasnya. */
@Composable
private fun SeekBar(vm: AppVm, play: PlayState, video: Video, chapters: List<Chapter>, opened: Opened?, state: Kendali) {
    val time by vm.hub.time.collectAsStateWithLifecycle()
    val length = time.lengthMs
    val share = state.scrub ?: if (length > 0) (time.positionMs.toFloat() / length).coerceIn(0f, 1f) else 0f
    val buffered = if (length > 0) (time.bufferedMs.toFloat() / length).coerceIn(0f, 1f) else 0f
    val lengthNow by rememberUpdatedState(length)
    val haptic = LocalHapticFeedback.current
    BoxWithConstraints(Modifier.fillMaxWidth().padding(horizontal = 12.dp).height(26.dp)) {
        val width = maxWidth
        Canvas(
            Modifier
                .fillMaxSize()
                .semantics {
                    contentDescription = "Posisi"
                    stateDescription = "${clock((share * length / 1000).toLong())} dari ${clock(length / 1000)}"
                    progressBarRangeInfo = ProgressBarRangeInfo(share, 0f..1f)
                    setProgress { target ->
                        vm.hub.seekTo((target * lengthNow).toLong())
                        true
                    }
                }
                .pointerInput(video.id) {
                    awaitEachGesture {
                        val down = awaitFirstDown()
                        if (lengthNow <= 0) return@awaitEachGesture
                        down.consume()
                        fun at(x: Float) = (x / size.width).coerceIn(0f, 1f)
                        state.scrub = at(down.position.x)
                        val done = drag(down.id) { change ->
                            val before = chapterAt(chapters, ((state.scrub ?: 0f) * lengthNow / 1000).toLong())
                            state.scrub = at(change.position.x)
                            if (chapters.size > 1 && chapterAt(chapters, ((state.scrub ?: 0f) * lengthNow / 1000).toLong()) != before) {
                                haptic.performHapticFeedback(HapticFeedbackType.SegmentTick)
                            }
                            change.consume()
                        }
                        if (done) state.scrub?.let { vm.hub.seekTo((it * lengthNow).toLong()) }
                        state.scrub = null
                    }
                },
        ) {
            val middle = size.height / 2
            val thick = (if (state.scrub != null) 6.dp else 3.5.dp).toPx()
            val gap = 1.5.dp.toPx()
            fun line(from: Float, to: Float, color: Color) {
                if (to - from > 0.5f) drawRoundRect(color, Offset(from, middle - thick / 2), Size(to - from, thick), CornerRadius(thick / 2))
            }
            // Garisnya terputus di antara bab.
            val cuts = if (length > 0) chapters.map { it.start * 1000f / length }.filter { it > 0.005f && it < 0.995f } else emptyList()
            val edges = listOf(0f) + cuts + 1f
            for (index in 0 until edges.size - 1) {
                val from = edges[index] * size.width + if (index > 0) gap else 0f
                val to = edges[index + 1] * size.width - if (index < edges.size - 2) gap else 0f
                line(from, to, Color.White.copy(alpha = 0.28f))
                if (!play.live) line(from, to.coerceAtMost(buffered * size.width), Color.White.copy(alpha = 0.34f))
                line(from, to.coerceAtMost(share * size.width), Warna.Aksen)
            }
            drawCircle(Warna.Aksen, (if (state.scrub != null) 9.dp else 6.5.dp).toPx(), Offset(share * size.width, middle))
        }
        val at = state.scrub
        if (at != null) {
            val seconds = at * length / 1000.0
            val board = opened?.board
            val bubble = if (board != null && board.width > 0) 152.dp else 120.dp
            val x = (width * at - bubble / 2).coerceIn(0.dp, (width - bubble).coerceAtLeast(0.dp))
            Column(
                Modifier.align(Alignment.BottomStart).offset(x = x, y = (-30).dp).width(bubble).semantics(mergeDescendants = true) {},
                horizontalAlignment = Alignment.CenterHorizontally,
            ) {
                if (board != null && board.width > 0) Preview(video.id, board, seconds, length / 1000.0, bubble)
                Text(
                    clock(seconds.toLong()),
                    style = gaya(14.sp, FontWeight.Bold, Color.White),
                    modifier = Modifier.padding(top = 5.dp),
                )
                chapterAt(chapters, seconds.toLong())?.let {
                    Text(it.title, style = gaya(12.sp, color = Color.White), maxLines = 1, overflow = TextOverflow.Ellipsis, textAlign = TextAlign.Center)
                }
            }
        }
    }
}

/** Garis tipis di tepi bawah gambar selama kendalinya tersembunyi. */
@Composable
private fun ThinProgress(vm: AppVm, modifier: Modifier) {
    val time by vm.hub.time.collectAsStateWithLifecycle()
    val share = if (time.lengthMs > 0) (time.positionMs.toFloat() / time.lengthMs).coerceIn(0f, 1f) else 0f
    Box(modifier.fillMaxWidth().height(2.5.dp).background(Color.White.copy(alpha = 0.22f))) {
        Box(Modifier.fillMaxWidth(share).fillMaxHeight().background(Warna.Aksen))
    }
}

fun rateLabel(rate: Float): String {
    val text = if (rate == rate.roundToInt().toFloat()) rate.roundToInt().toString() else rate.toString().replace('.', ',')
    return "${text}x"
}

/** Hitungan mundur ke video berikutnya. */
@Composable
private fun NextCard(vm: AppVm, next: Countdown, modifier: Modifier) {
    var left by remember(next) { mutableIntStateOf(((next.until - SystemClock.elapsedRealtime()) / 1000f).roundToInt().coerceAtLeast(0)) }
    var share by remember(next) { mutableFloatStateOf(0f) }
    LaunchedEffect(next) {
        val whole = (next.until - SystemClock.elapsedRealtime()).coerceAtLeast(1)
        while (true) {
            val rest = next.until - SystemClock.elapsedRealtime()
            left = ((rest + 999) / 1000).toInt().coerceAtLeast(0)
            share = 1f - (rest.toFloat() / whole).coerceIn(0f, 1f)
            if (rest <= 0) break
            delay(100)
        }
    }
    Column(modifier.padding(horizontal = 20.dp), horizontalAlignment = Alignment.CenterHorizontally) {
        Text("Video berikutnya dalam $left detik", style = gaya(12.5.sp, color = Color.White.copy(alpha = 0.8f)))
        Text(
            next.video.title,
            style = gaya(16.sp, FontWeight.Bold, Color.White, 21.sp),
            maxLines = 2,
            overflow = TextOverflow.Ellipsis,
            textAlign = TextAlign.Center,
            modifier = Modifier.padding(top = 4.dp),
        )
        Box(Modifier.padding(top = 9.dp).width(180.dp).height(3.dp).clip(CircleShape).background(Color.White.copy(alpha = 0.25f))) {
            Box(Modifier.fillMaxWidth(share).fillMaxHeight().background(Warna.Aksen))
        }
        Row(Modifier.padding(top = 11.dp), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            Pill("Batalkan", look = PillLook.QUIET) { vm.hub.stay() }
            Pill("Putar sekarang", icon = Ikon.Putar) { vm.hub.next() }
        }
    }
}

/** Keterangan video yang tidak bisa diputar. */
@Composable
private fun FailurePanel(vm: AppVm, video: Video, failure: Failed) {
    val context = LocalContext.current
    val forKids = vm.watch.view(video.id).details.value?.forKids == true
    val shown = failure.explained(forKids)
    val fullscreen = vm.watch.fullscreen
    BoxWithConstraints(Modifier.fillMaxSize().background(Warna.Bayang.copy(alpha = 0.9f))) {
        // Di kotak yang pendek judulnya sebaris dengan tombol kecilkan, supaya semua tulisannya muat.
        val low = !fullscreen && maxHeight < 300.dp
        val lines = if (low) TextAlign.Start else TextAlign.Center
        if (!fullscreen) IconTap(Ikon.Turun, "Kecilkan video", tint = Color.White, size = 30.dp) { vm.watch.shrink() }
        Column(
            if (low) Modifier.fillMaxSize().padding(start = TEPI, end = TEPI, bottom = 12.dp) else Modifier.align(Alignment.Center).widthIn(max = 480.dp).padding(horizontal = 24.dp),
            horizontalAlignment = if (low) Alignment.Start else Alignment.CenterHorizontally,
        ) {
            Box(if (low) Modifier.heightIn(min = 48.dp).padding(start = 34.dp) else Modifier, contentAlignment = Alignment.CenterStart) {
                Text(shown.title, style = gaya(16.sp, FontWeight.Bold, Color.White, 21.sp), textAlign = lines, maxLines = 2, overflow = TextOverflow.Ellipsis)
            }
            Text(
                shown.text,
                style = gaya(13.sp, color = Color.White.copy(alpha = 0.8f), line = 18.sp),
                textAlign = lines,
                overflow = TextOverflow.Ellipsis,
                modifier = Modifier.weight(1f, fill = low).padding(top = if (low) 2.dp else 6.dp),
            )
            Row(Modifier.padding(top = if (low) 6.dp else 13.dp), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                Pill("Coba lagi", look = if (shown.unexplained && forKids) PillLook.QUIET else PillLook.FULL) { vm.hub.retry() }
                if (!shown.offline) Pill("Buka di YouTube", icon = Ikon.Buka, look = PillLook.QUIET) { vm.openOutside(context, video.address) }
            }
        }
    }
}
