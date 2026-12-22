package site.bftx.video.ui

import android.app.Activity
import android.content.pm.ActivityInfo
import android.content.res.Configuration
import android.provider.Settings
import android.view.OrientationEventListener
import androidx.activity.compose.LocalActivity
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalView
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat
import androidx.core.view.WindowInsetsControllerCompat
import androidx.lifecycle.compose.LifecycleResumeEffect
import androidx.lifecycle.compose.LifecycleStartEffect
import site.bftx.video.play.PlayState

/** Arah layar atau posisi HP. */
enum class Arah {
    TEGAK,
    MIRING,
    ;

    companion object {
        /** Arah yang dikunci setelah layar penuh dinyalakan. Null berarti layarnya mengikuti HP. */
        fun entered(wide: Boolean, screen: Arah, follows: Boolean, locked: Arah?): Arah? = when {
            // Video tegak dan persegi cukup di layar tegak.
            !wide -> null
            screen == MIRING && follows -> locked
            else -> MIRING
        }

        /** Arah yang dikunci setelah keluar dari layar penuh. */
        fun left(screen: Arah, follows: Boolean): Arah? = if (screen == MIRING && follows) TEGAK else null

        /** Posisi HP menurut sensornya. Null kalau rebah atau di antara keduanya. */
        fun held(degrees: Int): Arah? {
            if (degrees < 0) return null
            val turn = degrees % 180
            return if (turn <= NEAR || turn >= 180 - NEAR) TEGAK else if (turn in 90 - NEAR..90 + NEAR) MIRING else null
        }

        private const val NEAR = 25
    }
}

/**
 * Menentukan kapan layar yang dikunci ke arah [locked] boleh mengikuti HP lagi: setelah HP-nya
 * dipegang searah kunci, lalu diputar ke arah lain. Searah saja belum cukup, karena di emulator
 * sensornya ikut arah layar dan layarnya jadi bolak-balik.
 */
class Pegangan(private val locked: Arah) {
    private var matched = false

    /** [held] posisi HP yang baru terbaca. Null kalau tidak jelas. */
    fun turnedAway(held: Arah?): Boolean {
        if (held == locked) matched = true
        return matched && held != null && held != locked
    }
}

/** Putar otomatis menyala di setelan HP. */
private fun follows(activity: Activity): Boolean =
    Settings.System.getInt(activity.contentResolver, Settings.System.ACCELEROMETER_ROTATION, 0) == 1

/**
 * Arah layar di HP. Tombol layar penuh memutar layarnya untuk video melebar, dan HP yang diputar
 * saat menonton membuka atau menutup layar penuh. Selama halaman Shorts terbuka ([shorts]), layarnya
 * tetap tegak. Tablet dan layar terbagi dibiarkan apa adanya.
 */
@Composable
fun ScreenTurning(vm: AppVm, play: PlayState, stage: Stage, shorts: Boolean, inPicture: Boolean) {
    val activity = LocalActivity.current ?: return
    val config = LocalConfiguration.current
    val screen = if (config.orientation == Configuration.ORIENTATION_LANDSCAPE) Arah.MIRING else Arah.TEGAK
    val phone = config.smallestScreenWidthDp < 600
    val full = vm.watch.fullscreen
    var locked by rememberSaveable { mutableStateOf<Arah?>(null) }
    var before by rememberSaveable { mutableStateOf(false) }
    var held by rememberSaveable { mutableStateOf(false) }
    var seen by remember { mutableStateOf(screen) }
    var wide by remember { mutableStateOf(true) }

    // Bentuk video berikutnya baru dipercaya setelah gambarnya tampil, supaya layarnya tidak bolak-balik.
    LaunchedEffect(play.drawn, play.aspect) { if (play.drawn) wide = play.aspect > 1.1f }

    LaunchedEffect(full, wide, phone, shorts) {
        if (inPicture || activity.isInPictureInPictureMode) return@LaunchedEffect
        locked = when {
            !phone || activity.isInMultiWindowMode -> null
            shorts -> Arah.TEGAK
            full -> Arah.entered(wide, screen, follows(activity), locked)
            before -> Arah.left(screen, follows(activity))
            held -> null
            else -> locked
        }
        before = full
        held = shorts
    }

    LaunchedEffect(screen, stage == Stage.FULL, inPicture) {
        if (inPicture || activity.isInPictureInPictureMode) return@LaunchedEffect
        val turned = seen != screen
        seen = screen
        if (!phone || activity.isInMultiWindowMode || locked != null || stage != Stage.FULL) return@LaunchedEffect
        if (screen == Arah.MIRING && !full) vm.watch.showFullscreen(true)
        if (screen == Arah.TEGAK && turned && full && wide) vm.watch.showFullscreen(false)
    }

    LaunchedEffect(locked) {
        activity.requestedOrientation = when (locked) {
            Arah.MIRING -> ActivityInfo.SCREEN_ORIENTATION_SENSOR_LANDSCAPE
            Arah.TEGAK -> ActivityInfo.SCREEN_ORIENTATION_PORTRAIT
            null -> ActivityInfo.SCREEN_ORIENTATION_UNSPECIFIED
        }
    }

    val grip = remember(locked, shorts) { locked?.takeIf { !shorts }?.let(::Pegangan) }
    LifecycleStartEffect(grip) {
        val listener = if (grip == null) null else object : OrientationEventListener(activity) {
            override fun onOrientationChanged(orientation: Int) {
                if (grip.turnedAway(Arah.held(orientation)) && follows(activity)) locked = null
            }
        }
        listener?.enable()
        onStopOrDispose { listener?.disable() }
    }
}

/** Menyembunyikan bilah status dan navigasi. Keduanya muncul sebentar kalau disapu dari tepi layar. */
@Composable
fun SystemBars(hidden: Boolean) {
    val window = LocalActivity.current?.window ?: return
    val view = LocalView.current
    LifecycleResumeEffect(hidden) {
        val bars = WindowCompat.getInsetsController(window, view)
        bars.systemBarsBehavior = WindowInsetsControllerCompat.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE
        if (hidden) bars.hide(WindowInsetsCompat.Type.systemBars()) else bars.show(WindowInsetsCompat.Type.systemBars())
        onPauseOrDispose {}
    }
}
