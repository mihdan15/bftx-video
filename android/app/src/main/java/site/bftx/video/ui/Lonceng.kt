package site.bftx.video.ui

import android.Manifest
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.os.Build
import android.provider.Settings
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.tween
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.IconButton
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.LifecycleResumeEffect
import site.bftx.video.data.Channel
import site.bftx.video.news.Notices

private const val BLOCKED = "Notifikasi aplikasi ini dimatikan di pengaturan HP"

/**
 * Menyalakan atau mematikan pemberitahuan lewat [change]. Saat dinyalakan, Android 13 ke atas
 * menanyakan izinnya kalau belum diberikan.
 */
@Composable
fun rememberRinging(vm: AppVm, change: (Boolean) -> Unit): (Boolean) -> Unit {
    val context = LocalContext.current
    val ask = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) { given -> if (!given) vm.say(BLOCKED) }
    return { on ->
        change(on)
        when {
            !on || Notices.areAllowed(context) -> {}
            needsPermission(context) -> ask.launch(Manifest.permission.POST_NOTIFICATIONS)
            else -> vm.say(BLOCKED)
        }
    }
}

private fun needsPermission(context: Context): Boolean = Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU &&
    context.checkSelfPermission(Manifest.permission.POST_NOTIFICATIONS) != PackageManager.PERMISSION_GRANTED

/** Sakelar untuk semua kanal langganan, di samping judul unggahan terbarunya. */
@Composable
fun NotifyPill(vm: AppVm, modifier: Modifier = Modifier) {
    val on = vm.settings.notify
    val ring = rememberRinging(vm, vm::setNotify)
    Pill(
        "Beri tahu",
        modifier,
        icon = if (on) Ikon.Lonceng else Ikon.LoncengKosong,
        look = if (on) PillLook.ON else PillLook.QUIET,
        description = if (on) "Berhenti memberi tahu video baru" else "Beri tahu video baru",
        bounce = true,
    ) { ring(!on) }
}

/** Lonceng satu kanal, di samping tombol langganannya. */
@Composable
fun BellButton(vm: AppVm, channel: Channel, modifier: Modifier = Modifier) {
    val on = vm.settings.rings(channel.id)
    val ring = rememberRinging(vm) { vm.setBell(channel, it) }
    val back by animateColorAsState(if (on) Warna.Aksen.copy(alpha = 0.18f) else Warna.Permukaan, tween(Gerak.WARNA), label = "latar lonceng")
    IconButton(onClick = { ring(!on) }, modifier = modifier) {
        Box(Modifier.size(40.dp).clip(CircleShape).background(back), contentAlignment = Alignment.Center) {
            BouncyIcon(
                on,
                if (on) Ikon.Lonceng else Ikon.LoncengKosong,
                if (on) "Berhenti memberi tahu video baru dari ${channel.name}" else "Beri tahu video baru dari ${channel.name}",
                if (on) Warna.AksenTeks else Warna.Teks,
            )
        }
    }
}

/** Tampil selama notifikasi aplikasi ini dimatikan di pengaturan HP, dengan tombol untuk membukanya. */
@Composable
fun NotAllowed(vm: AppVm, modifier: Modifier = Modifier) {
    val context = LocalContext.current
    var allowed by remember { mutableStateOf(true) }
    LifecycleResumeEffect(Unit) {
        allowed = Notices.areAllowed(context)
        onPauseOrDispose {}
    }
    if (allowed) return
    Column(modifier) {
        Text("$BLOCKED. Jumlah video barunya tetap tampil di tab Langganan.", style = Gaya.Biasa, modifier = Modifier.padding(top = 2.dp, bottom = 12.dp))
        Pill("Buka pengaturan HP", look = PillLook.QUIET) {
            val open = Intent(Settings.ACTION_APP_NOTIFICATION_SETTINGS).putExtra(Settings.EXTRA_APP_PACKAGE, context.packageName)
            runCatching { context.startActivity(open) }.onFailure { vm.say("Pengaturan HP ini tidak bisa dibuka dari sini") }
        }
    }
}

/** Penjelasan sakelar pemberitahuan di Pengaturan, dengan jumlah kanal yang loncengnya lain sendiri. */
fun notifyAbout(settings: site.bftx.video.data.Settings, channels: List<Channel>): String {
    val own = channels.distinctBy { it.id }.count { settings.rings(it.id) != settings.notify }
    val bells = when {
        own == 0 -> "Satu kanal bisa diatur sendiri dengan lonceng di halamannya."
        settings.notify -> "$own kanal dikecualikan dengan lonceng di halamannya."
        else -> "Sekarang hanya $own kanal yang loncengnya dinyalakan."
    }
    return "Kanal langganan diperiksa kira-kira setiap dua jam, atau setiap enam jam lewat data seluler. $bells"
}
