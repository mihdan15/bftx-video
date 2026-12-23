package site.bftx.video.ui

import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.tween
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import site.bftx.video.data.CaptionBacking
import site.bftx.video.data.CaptionEdge
import site.bftx.video.data.CaptionInk
import site.bftx.video.data.CaptionLook
import site.bftx.video.data.CaptionSize
import site.bftx.video.data.CaptionSpot
import site.bftx.video.data.LookPart

private const val CONTOH = "Contoh subtitle, seperti ini tampilannya."

/** Warna gambar di belakang huruf contoh, di antara terang dan gelap. */
private val Gambar = Color(0xFF7E92CF)

/** Contoh subtitle sebesar di halaman tonton. Tingginya dari [modifier]. */
@Composable
fun LookPreview(look: CaptionLook, modifier: Modifier = Modifier) {
    BoxWithConstraints(
        modifier.fillMaxWidth().clip(RoundedCornerShape(14.dp)).drawBehind { pemandangan() },
        contentAlignment = if (look.spot == CaptionSpot.TOP) Alignment.TopCenter else Alignment.BottomCenter,
    ) {
        CaptionLines(listOf(CONTOH), look, 14.sp, maxWidth * 0.86f, Modifier.padding(vertical = 12.dp))
    }
}

/** Malam bersalju, yang punya bagian terang dan gelap. */
private fun DrawScope.pemandangan() {
    fun at(x: Float, y: Float) = Offset(x * size.width, y * size.height)
    fun triangle(tip: Offset, right: Offset, left: Offset, color: Color) {
        val path = Path()
        path.moveTo(tip.x, tip.y)
        path.lineTo(right.x, right.y)
        path.lineTo(left.x, left.y)
        path.close()
        drawPath(path, color)
    }
    drawRect(Color(0xFF1D285C))
    drawCircle(Color(0xFFF4E8C4), size.height * 0.1f, at(0.84f, 0.24f))
    fun mountain(left: Float, peak: Float, right: Float, height: Float) =
        triangle(at(peak, height), at(right, 0.72f), at(left, 0.72f), Color(0xFF364690))
    mountain(0f, 0.15f, 0.36f, 0.34f)
    mountain(0.2f, 0.44f, 0.7f, 0.16f)
    mountain(0.58f, 0.8f, 1f, 0.42f)
    drawRect(Color(0xFFE2E9FA), at(0f, 0.68f), Size(size.width, size.height * 0.32f))
    fun pine(x: Float, foot: Float, height: Float) {
        // Tiga tingkat, makin ke atas makin kecil.
        for ((step, share) in listOf(0f to 1f, 0.3f to 0.76f, 0.58f to 0.5f)) {
            val half = Offset(height * share * 0.34f * size.height, 0f)
            val base = at(x, foot - height * step)
            triangle(at(x, foot - height * (step + 0.46f)), base + half, base - half, Color(0xFF121A3D))
        }
    }
    pine(0.06f, 0.8f, 0.34f)
    pine(0.13f, 0.9f, 0.42f)
    pine(0.38f, 0.84f, 0.3f)
    pine(0.66f, 0.92f, 0.44f)
    pine(0.75f, 0.8f, 0.3f)
    pine(0.94f, 0.88f, 0.4f)
}

/** Deretan pilihan tampilan subtitle, masing-masing dengan contohnya. */
@Composable
fun LookOptions(look: CaptionLook, modifier: Modifier = Modifier, onChange: (CaptionLook) -> Unit) {
    Column(modifier) {
        LookRow("Ukuran", CaptionSize.entries, look.size, { onChange(look.copy(size = it)) }) { Letter(16.5f * it.scale) }
        LookRow("Warna", CaptionInk.entries, look.ink, { onChange(look.copy(ink = it)) }) {
            Box(Modifier.size(20.dp).background(Color(it.argb), CircleShape))
        }
        LookRow("Latar", CaptionBacking.entries, look.backing, { onChange(look.copy(backing = it)) }) {
            Box(Modifier.size(33.dp).background(Gambar, RoundedCornerShape(6.dp)), contentAlignment = Alignment.Center) {
                Box(Modifier.size(23.dp).background(Color.Black.copy(alpha = it.alpha), RoundedCornerShape(3.dp)))
                Letter(14f)
            }
        }
        LookRow("Tepi huruf", CaptionEdge.entries, look.edge, { onChange(look.copy(edge = it)) }) {
            Box(Modifier.size(33.dp).background(Gambar, RoundedCornerShape(6.dp)), contentAlignment = Alignment.Center) { Letter(19f, it) }
        }
        LookRow("Letak", CaptionSpot.entries, look.spot, { onChange(look.copy(spot = it)) }) {
            Box(
                Modifier.size(29.dp, 21.dp).border(1.5.dp, Warna.Redup, RoundedCornerShape(4.dp)).padding(vertical = 4.5.dp),
                contentAlignment = if (it == CaptionSpot.TOP) Alignment.TopCenter else Alignment.BottomCenter,
            ) {
                Box(Modifier.size(16.dp, 2.5.dp).background(Color.White, CircleShape))
            }
        }
    }
}

/** Huruf contoh. Ukurannya tidak ikut ukuran huruf sistem, karena kotaknya juga tidak. */
@Composable
private fun Letter(size: Float, edge: CaptionEdge = CaptionEdge.NONE) {
    val scale = LocalDensity.current.fontScale
    Lettering("A", (size / scale).sp, Color.White, edge)
}

/** Satu bagian tampilan. Di layar sempit kotak-kotaknya turun ke bawah judulnya. */
@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun <T : LookPart> LookRow(title: String, all: List<T>, current: T, onPick: (T) -> Unit, sample: @Composable (T) -> Unit) {
    FlowRow(
        Modifier.fillMaxWidth().padding(vertical = 5.dp),
        horizontalArrangement = Arrangement.SpaceBetween,
        verticalArrangement = Arrangement.spacedBy(6.dp),
        itemVerticalAlignment = Alignment.CenterVertically,
    ) {
        Column(Modifier.padding(end = 8.dp)) {
            Text(title, style = Gaya.Utama, maxLines = 1)
            Text(current.label, style = Gaya.Kecil, maxLines = 1)
        }
        Row(Modifier.selectableGroup(), horizontalArrangement = Arrangement.spacedBy(5.dp)) {
            for (value in all) LookTile("$title: ${value.label}", value == current, { onPick(value) }) { sample(value) }
        }
    }
}

@Composable
private fun LookTile(description: String, on: Boolean, onClick: () -> Unit, sample: @Composable () -> Unit) {
    val shape = RoundedCornerShape(11.dp)
    val ring by animateColorAsState(if (on) Warna.Aksen else Color.Transparent, tween(Gerak.WARNA), label = "tanda pilihan")
    Box(
        Modifier
            .size(44.dp)
            .clip(shape)
            .background(LocalAlas.current)
            .border(2.dp, ring, shape)
            .selectable(selected = on, role = Role.RadioButton, onClick = onClick)
            .semantics { contentDescription = description },
        contentAlignment = Alignment.Center,
    ) {
        Box(Modifier.clearAndSetSemantics {}, contentAlignment = Alignment.Center) { sample() }
    }
}
