package site.bftx.video.ui

import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.Spring
import androidx.compose.animation.core.spring
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.gestures.calculateCentroidSize
import androidx.compose.runtime.Composable
import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.ui.Modifier
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.input.pointer.AwaitPointerEventScope
import androidx.compose.ui.input.pointer.PointerEvent
import androidx.compose.ui.input.pointer.PointerEventPass
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.input.pointer.positionChangedIgnoreConsumed
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.unit.IntRect
import androidx.compose.ui.unit.dp
import kotlin.math.abs
import kotlinx.coroutines.Job
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch

/** Yang terjadi kalau cubitannya dilepas, dengan tulisan di tandanya. */
enum class Cubit(val label: String) {
    ENTER("Layar penuh"),
    FILL("Memenuhi layar"),
    WHOLE("Gambar utuh"),
    LEAVE("Keluar dari layar penuh"),
}

/** Satu cubitan dua jari, dari jarinya mulai bergerak sampai dilepas. */
class Pinch(
    private val fullscreen: Boolean,
    /** Gambarnya memenuhi layar sebelum dicubit. */
    private val filled: Boolean,
    /** Berapa kali gambar utuhnya dibesarkan supaya memenuhi layar. Satu kalau keduanya sama. */
    private val room: Float,
    /** Jarak jarinya saat mulai, dalam piksel. */
    private val start: Float,
) {
    private var travel = 0f

    /** Jarak jarinya sekarang, dibanding saat mulai. */
    private val spread: Float get() = 1 + travel / start

    /** Jarak jarinya bertambah [by] piksel. */
    fun move(by: Float) {
        travel += by
    }

    /** Merenggang naik satu tingkat, merapat turun satu tingkat. Null kalau belum cukup jauh. */
    val result: Cubit?
        get() = when {
            spread >= OUT -> if (!fullscreen) Cubit.ENTER else Cubit.FILL.takeIf { !filled && room > 1 }
            spread <= IN -> if (filled) Cubit.WHOLE else Cubit.LEAVE.takeIf { fullscreen }
            else -> null
        }

    /** Gambarnya mengikuti jari: 0 saat utuh, 1 saat memenuhi layar. */
    val fill: Float
        get() {
            if (room <= 1) return 0f
            return ((if (filled) room * spread else spread) - 1).div(room - 1).coerceIn(0f, 1f)
        }

    /** Sebelum masuk atau keluar dari layar penuh, ukurannya hanya berubah sedikit. Tandanya tetap di dalam gambarnya. */
    val stretch: Float
        get() = when {
            !fullscreen -> 1 + ((spread - 1) * 0.3f).coerceIn(0f, 0.1f)
            filled -> 1f
            else -> 1 + ((spread - 1) * 0.3f).coerceIn(-0.06f, 0f)
        }

    companion object {
        private const val OUT = 1.2f
        private const val IN = 0.82f

        /** Jari yang mulai lebih rapat dari ini tetap harus merenggang sejauh jari yang mulai di jarak ini. */
        val LEAST = 90.dp
    }
}

/** Besar gambarnya di layar, menurut cubitan dua jari. */
@Stable
class Cubitan(fill: Boolean) {
    private val fill = Animatable(if (fill) 1f else 0f)
    private val stretch = Animatable(1f)

    /** Letak gambar berbentuk [aspect] di [box]. Hanya di layar penuh gambarnya bisa melebihi [box]. */
    fun picture(box: IntRect, aspect: Float, fullscreen: Boolean): IntRect =
        Bentuk.picture(box, aspect, if (fullscreen) fill.value else 0f, stretch.value)

    suspend fun follow(pinch: Pinch, fullscreen: Boolean) {
        if (fullscreen) fill.snapTo(pinch.fill)
        stretch.snapTo(pinch.stretch)
    }

    suspend fun settle(fill: Boolean) = coroutineScope {
        launch { this@Cubitan.fill.animateTo(if (fill) 1f else 0f, spring(Spring.DampingRatioNoBouncy, 420f)) }
        launch { stretch.animateTo(1f, spring(Spring.DampingRatioNoBouncy, 420f)) }
    }
}

/** Lama tandanya masih tampil setelah cubitannya dilepas. */
private const val TANDA_MS = 900L

/**
 * Cubitan dua jari di atas gambarnya. Merenggangkannya membuka layar penuh, lalu membuat gambarnya
 * memenuhi layar. Merapatkannya mengembalikan satu demi satu. [room] dibaca saat cubitannya mulai,
 * artinya sama dengan di [Pinch].
 *
 * Dipasang di luar ketukan dan seretan, karena gerakannya diambil sebelum sampai ke sana.
 */
@Composable
fun Modifier.cubit(vm: AppVm, cubitan: Cubitan, kendali: Kendali, room: () -> Float): Modifier {
    val scope = rememberCoroutineScope()
    val haptic = LocalHapticFeedback.current
    val least = with(LocalDensity.current) { Pinch.LEAST.toPx() }
    val controls by rememberUpdatedState(kendali)
    val ratio by rememberUpdatedState(room)
    val hiding = remember { arrayOfNulls<Job>(1) }
    return pointerInput(cubitan) {
        awaitEachGesture {
            val start = awaitPinch() ?: return@awaitEachGesture
            val fullscreen = vm.watch.fullscreen
            val most = ratio()
            val pinch = Pinch(fullscreen, fullscreen && vm.settings.fill && most > 1, most, start.coerceAtLeast(least))
            hiding[0]?.cancel()
            controls.shown = false
            var result: Cubit? = null
            while (true) {
                val event = awaitPointerEvent(PointerEventPass.Initial)
                // Sudah terpakai sebelum sampai di sini berarti dibatalkan sistem, misalnya karena layarnya berputar.
                if (event.changes.any { it.isConsumed }) {
                    result = null
                    break
                }
                event.changes.forEach { it.consume() }
                if (event.changes.none { it.pressed }) break
                pinch.move(event.widened())
                if (pinch.result != result) {
                    result = pinch.result
                    if (result != null) haptic.performHapticFeedback(HapticFeedbackType.GestureThresholdActivate)
                }
                controls.pinch = result
                scope.launch { cubitan.follow(pinch, fullscreen) }
            }
            when (result) {
                Cubit.ENTER, Cubit.LEAVE -> vm.watch.showFullscreen(result == Cubit.ENTER)
                Cubit.FILL, Cubit.WHOLE -> vm.store.update { it.copy(fill = result == Cubit.FILL) }
                null -> {}
            }
            val shown = controls
            hiding[0] = scope.launch {
                launch { cubitan.settle(vm.store.settings.value.fill) }
                if (result == Cubit.FILL || result == Cubit.WHOLE) delay(TANDA_MS)
                shown.pinch = null
            }
        }
    }
}

/**
 * Menunggu dua jari yang jaraknya berubah, dan mengembalikan jaraknya. Null kalau jarinya lebih dulu
 * dipakai untuk hal lain, misalnya menyeret videonya atau garis waktunya.
 */
private suspend fun AwaitPointerEventScope.awaitPinch(): Float? {
    awaitFirstDown(requireUnconsumed = false, pass = PointerEventPass.Initial)
    var travel = 0f
    while (true) {
        val event = awaitPointerEvent(PointerEventPass.Initial)
        if (event.changes.none { it.pressed }) return null
        travel += event.widened()
        if (abs(travel) > viewConfiguration.touchSlop) {
            event.changes.forEach { it.consume() }
            return event.calculateCentroidSize() * 2
        }
        val after = awaitPointerEvent(PointerEventPass.Final)
        if (after.changes.any { it.isConsumed && it.positionChangedIgnoreConsumed() }) return null
    }
}

/** Bertambahnya jarak dua jari di gerakan ini, dalam piksel. Nol kalau hanya satu jari yang menempel. */
private fun PointerEvent.widened(): Float = (calculateCentroidSize() - calculateCentroidSize(useCurrent = false)) * 2
