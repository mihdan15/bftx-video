package site.bftx.video

import android.app.PictureInPictureParams
import android.content.Intent
import android.content.pm.PackageManager
import android.content.res.Configuration
import android.graphics.Color
import android.graphics.Rect
import android.os.Build
import android.os.Bundle
import android.util.Rational
import androidx.activity.ComponentActivity
import androidx.activity.SystemBarStyle
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.activity.viewModels
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.core.content.ContextCompat
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import kotlin.math.roundToInt
import kotlinx.coroutines.delay
import site.bftx.video.data.Leaving
import site.bftx.video.play.PictureButton
import site.bftx.video.play.PlayState
import site.bftx.video.play.Presence
import site.bftx.video.ui.AppRoot
import site.bftx.video.ui.AppVm
import site.bftx.video.ui.Stage
import site.bftx.video.ui.TemaVideo

class MainActivity : ComponentActivity() {
    private val vm: AppVm by viewModels()

    /** Videonya di gambar kecil di atas aplikasi lain. */
    private var inPicture by mutableStateOf(false)

    /** Tautan atau notifikasi sudah memilih halamannya selagi videonya masih di gambar kecil. */
    private var sent = false

    /** Gambar kecilnya sedang ditutup dengan tombol headset, jadi suaranya tidak ikut berhenti. */
    private var soundOnly = false

    private val buttons = PictureButton.receiver(::press)

    private val canShrink by lazy { packageManager.hasSystemFeature(PackageManager.FEATURE_PICTURE_IN_PICTURE) }

    override fun onCreate(savedInstanceState: Bundle?) {
        enableEdgeToEdge(
            statusBarStyle = SystemBarStyle.dark(Color.TRANSPARENT),
            navigationBarStyle = SystemBarStyle.dark(Color.TRANSPARENT),
        )
        super.onCreate(savedInstanceState)
        ContextCompat.registerReceiver(this, buttons, PictureButton.filter, ContextCompat.RECEIVER_NOT_EXPORTED)
        setContent {
            val play by vm.hub.state.collectAsStateWithLifecycle()
            TemaVideo { AppRoot(vm, inPicture, onLeave = if (wantsPicture(play)) ::leave else null) }
            // Layanan pemutarnya disiapkan setelah halaman pertama tampil, supaya aplikasinya cepat terbuka.
            LaunchedEffect(Unit) {
                delay(CONNECT_MS)
                vm.hub.connect()
            }
            val settings = vm.settings
            LaunchedEffect(
                play.video?.id, play.wanted, play.hasNext, play.aspect,
                settings.leaving, settings.mini, vm.watch.fullscreen, vm.watch.stage(play), vm.signingIn,
            ) {
                // Letak videonya baru benar setelah gerakannya selesai.
                delay(SETTLED_MS)
                shapePicture()
            }
            // Tombol di gambar kecil langsung mengikuti videonya.
            LaunchedEffect(inPicture, play.wanted, play.hasNext) { if (inPicture) shapePicture() }
        }
        if (savedInstanceState == null) follow(intent)
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        setIntent(intent)
        sent = follow(intent) && inPicture
    }

    /** Tautan YouTube atau tulisan dari aplikasi lain, dan ketukan di notifikasi. Salah kalau tidak ada yang dibuka. */
    private fun follow(intent: Intent): Boolean {
        // Dibuka lagi dari daftar aplikasi terbaru: tautan lamanya sudah pernah dijalankan.
        if (intent.flags and Intent.FLAG_ACTIVITY_LAUNCHED_FROM_HISTORY != 0) return false
        when (intent.action) {
            Intent.ACTION_VIEW -> vm.follow(intent.dataString ?: return false)
            Intent.ACTION_SEND -> vm.follow(intent.getStringExtra(Intent.EXTRA_TEXT)?.takeIf(String::isNotBlank) ?: return false)
            SHOW_VIDEO -> vm.watch.expand()
            SHOW_UPLOADS -> vm.showUploads()
            else -> return false
        }
        return true
    }

    override fun onStart() {
        super.onStart()
        soundOnly = false
        vm.hub.visible = true
        Presence.current.value = if (isInPictureInPictureMode) Presence.PICTURE else Presence.VISIBLE
        vm.checkUpdateIfDue()
        vm.returned()
    }

    override fun onStop() {
        super.onStop()
        vm.hub.visible = false
        Presence.current.value = Presence.AWAY
        vm.flush()
    }

    override fun onDestroy() {
        unregisterReceiver(buttons)
        super.onDestroy()
    }

    // Gambar kecil di atas aplikasi lain.

    private fun wantsPicture(play: PlayState): Boolean =
        canShrink && play.wanted && vm.settings.leaving == Leaving.PICTURE && !vm.signingIn && vm.watch.stage(play) != Stage.HIDDEN

    /** Bentuk dan tombol gambar kecilnya. Android menolak yang lebih panjang dari 2,39 banding 1. */
    private fun shaped(play: PlayState): PictureInPictureParams.Builder {
        val aspect = play.aspect.coerceIn(1 / WIDEST, WIDEST)
        return PictureInPictureParams.Builder()
            .setAspectRatio(Rational((aspect * 1000).roundToInt(), 1000))
            .setActions(PictureButton.row(this, play))
    }

    private fun picture(play: PlayState): PictureInPictureParams.Builder {
        val builder = shaped(play)
        vm.watch.bounds?.let { builder.setSourceRectHint(Rect(it.left.toInt(), it.top.toInt(), it.right.toInt(), it.bottom.toInt())) }
        return builder
    }

    /**
     * Sejak Android 12 sistem mengecilkan sendiri videonya, menurut keterangan yang dipasang di sini.
     * Yang sudah kecil bentuk dan tombolnya mengikuti videonya.
     */
    private fun shapePicture() {
        if (!canShrink) return
        val play = vm.hub.state.value
        val params = when {
            isInPictureInPictureMode -> shaped(play)
            Build.VERSION.SDK_INT >= Build.VERSION_CODES.S -> picture(play).setAutoEnterEnabled(wantsPicture(play))
            else -> return
        }
        runCatching { setPictureInPictureParams(params.build()) }
    }

    override fun onUserLeaveHint() {
        super.onUserLeaveHint()
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) return
        if (wantsPicture(vm.hub.state.value)) enterPicture()
    }

    private fun enterPicture(): Boolean =
        runCatching { enterPictureInPictureMode(picture(vm.hub.state.value).build()) }.getOrDefault(false)

    /** Keluar dengan tombol kembali selagi videonya berjalan. Gambar kecil bisa dimatikan di pengaturan HP-nya. */
    private fun leave() {
        if (!enterPicture()) moveTaskToBack(true)
    }

    private fun press(button: PictureButton) = when (button) {
        PictureButton.SOUND -> keepSound()
        PictureButton.PLAY -> vm.hub.play()
        PictureButton.PAUSE -> vm.hub.pause()
        PictureButton.NEXT -> vm.hub.next()
    }

    /** Menutup gambar kecilnya dan menyisakan suaranya. Videonya tampil lagi begitu aplikasinya dibuka. */
    private fun keepSound() {
        if (!inPicture) return
        vm.hub.play()
        soundOnly = true
        moveTaskToBack(true)
    }

    override fun onPictureInPictureModeChanged(isInPictureInPictureMode: Boolean, newConfig: Configuration) {
        super.onPictureInPictureModeChanged(isInPictureInPictureMode, newConfig)
        inPicture = isInPictureInPictureMode
        when {
            isInPictureInPictureMode -> Presence.current.value = Presence.PICTURE
            // Gambar kecilnya ditutup, bukan dibesarkan.
            !lifecycle.currentState.isAtLeast(Lifecycle.State.STARTED) -> if (!soundOnly) vm.hub.pause()
            else -> {
                Presence.current.value = Presence.VISIBLE
                if (!sent) vm.watch.expand()
            }
        }
        sent = false
        soundOnly = false
    }

    companion object {
        const val SHOW_VIDEO = "site.bftx.video.TONTON"
        const val SHOW_UPLOADS = "site.bftx.video.LANGGANAN"

        private const val CONNECT_MS = 400L
        private const val SETTLED_MS = 450L
        private const val WIDEST = 2.39f
    }
}
