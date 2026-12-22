package site.bftx.video.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.produceState
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.TextUnit
import androidx.compose.ui.unit.dp
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LocalLifecycleOwner
import androidx.lifecycle.repeatOnLifecycle
import kotlinx.coroutines.delay
import site.bftx.video.data.Cue
import site.bftx.video.data.Opened
import site.bftx.video.data.Settings
import site.bftx.video.data.Track

/** Aturan memilih dan menampilkan subtitle, sama dengan versi Windows. */
object Subtitel {
    /**
     * Subtitle dalam bahasa yang terakhir dipilih, lalu bahasa Indonesia, lalu Inggris. Buatan
     * pengunggahnya didahulukan dari yang otomatis.
     */
    fun choose(tracks: List<Track>, wanted: String?): Int? {
        if (tracks.isEmpty()) return null
        for (language in listOfNotNull(wanted, "id", "en")) {
            for (automatic in listOf(false, true)) {
                val at = tracks.indexOfFirst { it.automatic == automatic && base(it.language) == base(language) }
                if (at >= 0) return at
            }
        }
        return 0
    }

    /** Bahasa tanpa wilayahnya: "en-GB" menjadi "en". */
    private fun base(language: String): String = language.substringBefore('-').lowercase()

    /** Baris yang tampil di detik [at], paling banyak dua yang terakhir mulai. [cues] urut dari awal. */
    fun active(cues: List<Cue>, at: Double): List<Cue> {
        var low = 0
        var high = cues.size
        while (low < high) {
            val middle = (low + high) / 2
            if (cues[middle].start <= at) low = middle + 1 else high = middle
        }
        val shown = ArrayList<Cue>(2)
        var place = low - 1
        // Baris yang masih tampil selalu di antara beberapa yang terakhir mulai.
        while (place >= 0 && place >= low - LOOK_BACK && shown.size < 2) {
            if (cues[place].end > at) shown.add(0, cues[place])
            place--
        }
        return shown
    }

    private const val LOOK_BACK = 8
}

private const val CAPTION_MS = 80L

/** Tulisan subtitle di atas gambar. Hanya bagian ini yang mengikuti waktu videonya. */
@Composable
fun CaptionText(vm: AppVm, opened: Opened, settings: Settings, size: TextUnit, width: Dp, modifier: Modifier = Modifier) {
    val track = vm.watch.track(opened, settings) ?: return
    LaunchedEffect(opened.id, track) { vm.watch.needCues(opened.id, track) }
    val cues = vm.watch.cues(opened.id, track).value ?: return
    val owner = LocalLifecycleOwner.current
    // Waktu di hub.time hanya diperbarui empat kali sedetik, terlalu jarang untuk subtitle.
    val shown by produceState(emptyList<Cue>(), cues, owner) {
        owner.repeatOnLifecycle(Lifecycle.State.STARTED) {
            while (true) {
                value = Subtitel.active(cues, vm.hub.positionMs() / 1000.0)
                delay(CAPTION_MS)
            }
        }
    }
    if (shown.isEmpty()) return
    Column(modifier.widthIn(max = width), verticalArrangement = Arrangement.spacedBy(3.dp), horizontalAlignment = Alignment.CenterHorizontally) {
        for (cue in shown) {
            Text(
                cue.text,
                style = gaya(size, FontWeight.SemiBold, Color.White, size * 1.35f),
                textAlign = TextAlign.Center,
                modifier = Modifier
                    .clip(RoundedCornerShape(5.dp))
                    .background(Color.Black.copy(alpha = 0.72f))
                    .padding(horizontal = 8.dp, vertical = 3.dp),
            )
        }
    }
}
