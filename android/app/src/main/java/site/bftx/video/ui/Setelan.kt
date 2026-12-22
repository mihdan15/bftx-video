package site.bftx.video.ui

import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.slideInVertically
import androidx.compose.animation.slideOutVertically
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.paneTitle
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import site.bftx.video.data.Opened
import site.bftx.video.play.PlayState

private val RATES = listOf(0.25f, 0.5f, 0.75f, 1f, 1.25f, 1.5f, 1.75f, 2f)

/**
 * Lembar setelan video di bawah layar: kualitas, kecepatan, subtitle, dan lanjut otomatis. Digambar
 * di jendela yang sama, karena jendela terpisah memunculkan lagi bilah sistem saat layar penuh.
 */
@Composable
fun PlayerSheet(vm: AppVm, play: PlayState, opened: Opened?) {
    val panel = vm.watch.panel
    // Isinya tetap digambar selama lembarnya bergeser keluar.
    var last by remember { mutableStateOf(Panel.MAIN) }
    if (panel != null) last = panel
    fun close() {
        vm.watch.panel = null
    }
    BoxWithConstraints(Modifier.fillMaxSize()) {
        AnimatedVisibility(panel != null, enter = fadeIn(tween(Gerak.HALAMAN)), exit = fadeOut(tween(Gerak.HILANG))) {
            Box(
                Modifier.fillMaxSize().background(Color.Black.copy(alpha = 0.5f))
                    .clickable(interactionSource = null, indication = null, onClickLabel = "Tutup setelan video", onClick = ::close),
            )
        }
        AnimatedVisibility(
            visible = panel != null,
            modifier = Modifier.align(Alignment.BottomCenter),
            enter = slideInVertically(tween(Gerak.HALAMAN)) { it },
            exit = slideOutVertically(tween(Gerak.HILANG)) { it },
        ) {
            Column(
                Modifier
                    .widthIn(max = 480.dp)
                    .fillMaxWidth()
                    .heightIn(max = maxHeight * 0.86f)
                    .clip(RoundedCornerShape(topStart = 22.dp, topEnd = 22.dp))
                    .background(Warna.Panel)
                    .clickable(interactionSource = null, indication = null) {}
                    .semantics { paneTitle = "Setelan video" }
                    .verticalScroll(rememberScrollState())
                    .navigationBarsPadding()
                    .padding(vertical = 10.dp),
            ) {
                when (last) {
                    Panel.MAIN -> MainPanel(vm, play, opened)
                    Panel.QUALITY -> QualityPanel(vm, play, ::close)
                    Panel.SPEED -> SpeedPanel(vm, ::close)
                    Panel.CAPTIONS -> if (opened != null) CaptionPanel(vm, opened, ::close)
                }
            }
        }
    }
}

/** Kualitas yang dipakai saat [wanted] dikunci: yang terdekat di bawahnya, atau yang paling rendah. */
private fun locked(play: PlayState, wanted: Int): Int? {
    val all = play.choices.map { it.quality }
    return all.filter { it <= wanted }.maxOrNull() ?: all.minOrNull()
}

/** "Otomatis (720p)": angkanya kualitas yang sedang tampil. */
private fun automatic(vm: AppVm, play: PlayState): String {
    val now = play.choices.firstOrNull { it.quality == play.quality }?.label
    return if (now == null || vm.settings.quality != null) "Otomatis" else "Otomatis ($now)"
}

@Composable
private fun MainPanel(vm: AppVm, play: PlayState, opened: Opened?) {
    val settings = vm.settings
    val lock = settings.quality
    val quality = if (lock == null) automatic(vm, play) else play.choices.firstOrNull { it.quality == locked(play, lock) }?.label ?: "${lock}p"
    Entry("Kualitas", quality, Ikon.Kualitas) { vm.watch.panel = Panel.QUALITY }
    if (!play.live) Entry("Kecepatan", if (settings.rate == 1f) "Normal" else rateLabel(settings.rate), Ikon.Kecepatan) { vm.watch.panel = Panel.SPEED }
    if (opened != null && opened.tracks.isNotEmpty()) {
        val track = vm.watch.track(opened, settings)?.let(opened.tracks::getOrNull)
        Entry("Subtitle", track?.name ?: "Mati", Ikon.Subtitel) { vm.watch.panel = Panel.CAPTIONS }
    }
    Entry("Lanjut otomatis", if (settings.autoplay) "Menyala" else "Mati", Ikon.Daftar, opens = false) {
        vm.store.update { it.copy(autoplay = !it.autoplay) }
    }
}

@Composable
private fun QualityPanel(vm: AppVm, play: PlayState, onDone: () -> Unit) {
    val lock = vm.settings.quality
    Head(vm, "Kualitas")
    Option(automatic(vm, play), on = lock == null) {
        vm.store.update { it.copy(quality = null) }
        onDone()
    }
    for (choice in play.choices) {
        Option(choice.label, on = lock != null && choice.quality == locked(play, lock)) {
            vm.store.update { it.copy(quality = choice.quality) }
            onDone()
        }
    }
}

@Composable
private fun SpeedPanel(vm: AppVm, onDone: () -> Unit) {
    Head(vm, "Kecepatan")
    for (rate in RATES) {
        Option(if (rate == 1f) "Normal" else rateLabel(rate), on = rate == vm.settings.rate) {
            vm.store.update { it.copy(rate = rate) }
            onDone()
        }
    }
}

@Composable
private fun CaptionPanel(vm: AppVm, opened: Opened, onDone: () -> Unit) {
    val chosen = vm.watch.track(opened, vm.settings)
    Head(vm, "Subtitle")
    Option("Mati", on = chosen == null) {
        vm.watch.pickTrack(opened, null)
        onDone()
    }
    opened.tracks.forEachIndexed { index, track ->
        Option(track.name, on = index == chosen) {
            vm.watch.pickTrack(opened, index)
            onDone()
        }
    }
}

/** Judul bagian lembarnya, dengan tombol kembali ke daftar setelannya. */
@Composable
private fun Head(vm: AppVm, title: String) {
    Row(Modifier.fillMaxWidth().padding(horizontal = 4.dp), verticalAlignment = Alignment.CenterVertically) {
        IconTap(Ikon.Kembali, "Kembali ke setelan video", tint = Warna.Kuat) { vm.watch.panel = Panel.MAIN }
        Text(title, style = gaya(16.5.sp, FontWeight.Bold, Warna.Kuat), modifier = Modifier.padding(start = 4.dp))
    }
}

@Composable
private fun Entry(label: String, value: String, icon: ImageVector, opens: Boolean = true, onClick: () -> Unit) {
    Row(
        Modifier.fillMaxWidth().clickable(role = Role.Button, onClick = onClick).heightIn(min = 54.dp).padding(horizontal = 20.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Icon(icon, contentDescription = null, tint = Warna.Redup, modifier = Modifier.size(22.dp))
        Text(label, style = gaya(15.sp), maxLines = 1, modifier = Modifier.padding(horizontal = 16.dp))
        Text(
            value,
            style = gaya(14.sp, color = Warna.Redup),
            textAlign = TextAlign.End,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
            modifier = Modifier.weight(1f),
        )
        if (opens) Icon(Ikon.Kanan, contentDescription = null, tint = Warna.Samar, modifier = Modifier.padding(start = 4.dp).size(20.dp)) else Spacer(Modifier.width(24.dp))
    }
}

@Composable
private fun Option(label: String, on: Boolean, onClick: () -> Unit) {
    Row(
        Modifier.fillMaxWidth().selectable(selected = on, role = Role.RadioButton, onClick = onClick).heightIn(min = 48.dp).padding(horizontal = 20.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Box(Modifier.width(38.dp)) {
            if (on) Icon(Ikon.Centang, contentDescription = null, tint = Warna.AksenTeks, modifier = Modifier.size(20.dp))
        }
        Text(label, style = gaya(15.sp, if (on) FontWeight.SemiBold else FontWeight.Normal, if (on) Warna.AksenTeks else Warna.Teks), maxLines = 1, overflow = TextOverflow.Ellipsis)
    }
}
