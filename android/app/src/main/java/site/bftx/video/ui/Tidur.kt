package site.bftx.video.ui

import android.os.SystemClock
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.produceState
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LocalLifecycleOwner
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.repeatOnLifecycle
import kotlinx.coroutines.delay
import site.bftx.video.play.PlayNotes
import site.bftx.video.play.Sleep

/** Nama pilihan [minutes] menit. */
fun minutesName(minutes: Int): String = if (minutes % 60 == 0) "${minutes / 60} jam" else "$minutes menit"

/** Sisa waktu [timer], seperti "29:32", yang berganti setiap detik. */
@Composable
fun sleepLeft(timer: Sleep.After): String {
    val owner = LocalLifecycleOwner.current
    val left by produceState(timer.seconds(SystemClock.elapsedRealtime()), timer, owner) {
        owner.repeatOnLifecycle(Lifecycle.State.STARTED) {
            while (true) {
                val now = SystemClock.elapsedRealtime()
                value = timer.seconds(now)
                // Sampai angka detiknya berganti.
                delay((timer.until - now - 1).mod(1000L) + 1)
            }
        }
    }
    return clock(left)
}

/** Bulan dengan sisa waktunya, selama timer tidurnya berjalan. Diketuk untuk membuka pilihannya. */
@Composable
fun SleepTap(vm: AppVm, modifier: Modifier = Modifier) {
    val timer = PlayNotes.sleep.collectAsStateWithLifecycle().value ?: return
    val left = (timer as? Sleep.After)?.let { sleepLeft(it) }
    val label = if (left == null) "Timer tidur: berhenti di akhir video ini" else "Timer tidur: video berhenti dalam $left"
    Row(
        modifier.clickable(role = Role.Button) { vm.watch.panel = Panel.SLEEP }.semantics { contentDescription = label }.padding(horizontal = 12.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Icon(Ikon.Tidur, contentDescription = null, tint = Warna.AksenTeks, modifier = Modifier.size(20.dp))
        if (left != null) Text(left, style = gaya(13.sp, FontWeight.SemiBold, Warna.AksenTeks), maxLines = 1, modifier = Modifier.padding(start = 6.dp))
    }
}
