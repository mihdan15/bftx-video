package site.bftx.video.ui

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.geometry.isSpecified
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.drawscope.translate
import androidx.compose.ui.graphics.painter.Painter
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import coil.compose.AsyncImagePainter
import coil.compose.rememberAsyncImagePainter
import coil.request.ImageRequest
import site.bftx.video.data.Board
import site.bftx.video.data.Repo
import site.bftx.video.data.Tile

/** Lembar pratinjau diminta sebesar aslinya, karena yang tampil hanya sepotong kecilnya. */
@Composable
private fun sheet(url: String): AsyncImagePainter {
    val context = LocalContext.current
    return rememberAsyncImagePainter(remember(url) { ImageRequest.Builder(context).data(url).size(coil.size.Size.ORIGINAL).crossfade(false).build() })
}

/** Gambar video di detik [at]. YouTube menyimpannya berjajar di beberapa lembar. */
@Composable
fun BoardPicture(id: String, board: Board, at: Double, length: Double, modifier: Modifier) {
    val tile = remember(id, (at / STEP).toInt(), length) { Repo.tile(id, at, length) } ?: return
    val painter = sheet(tile.url)
    // Selama lembar berikutnya dimuat, gambar sebelumnya tetap tampil.
    var last by remember(id) { mutableStateOf<Pair<Painter, Tile>?>(null) }
    if (painter.state is AsyncImagePainter.State.Success) last = painter to tile
    val (picture, place) = last ?: return
    Canvas(modifier.clipToBounds()) {
        val whole = picture.intrinsicSize
        if (!whole.isSpecified) return@Canvas
        val scale = size.width / board.width
        translate(-place.column * size.width, -place.row * board.height * scale) {
            with(picture) { draw(Size(whole.width * scale, whole.height * scale)) }
        }
    }
}

/** Gambar pratinjau selebar [width] selama garis waktunya ditarik. */
@Composable
fun Preview(id: String, board: Board, at: Double, length: Double, width: Dp, modifier: Modifier = Modifier) {
    val height = width * board.height / board.width.coerceAtLeast(1)
    Box(
        modifier.size(width, height).clip(RoundedCornerShape(8.dp)).background(Warna.Permukaan)
            .border(1.5.dp, Color.White.copy(alpha = 0.85f), RoundedCornerShape(8.dp)),
    ) { BoardPicture(id, board, at, length, Modifier.fillMaxSize()) }
}

/** Gambar pratinjaunya berjarak beberapa detik, jadi tidak ditanyakan untuk setiap geseran kecil. */
private const val STEP = 0.5
