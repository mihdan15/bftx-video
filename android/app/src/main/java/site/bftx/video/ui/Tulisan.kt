package site.bftx.video.ui

import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.LinkAnnotation
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.TextLinkStyles
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.style.TextOverflow

/** Bagian sebuah tulisan panjang yang bisa diketuk. */
sealed interface Spot {
    /** Alamat situs. */
    data class Address(val url: String) : Spot

    /** Waktu di video, dalam detik. */
    data class Time(val seconds: Int) : Spot

    /** Kata berawalan `#`. */
    data class Tag(val word: String) : Spot
}

/** Mencari alamat, waktu, dan tagar di sebuah tulisan, dengan aturan yang sama dengan versi Windows. */
object Tulisan {
    data class Found(val range: IntRange, val spot: Spot)

    private val WORD = Regex("""\S+""")

    /** `1:23` atau `1:02:03`. Titik tidak dipakai, supaya angka desimal tidak dianggap waktu. */
    private val TIME = Regex("""(?:(\d{1,2}):)?(\d{1,2}):(\d{2})""")
    private val TAG = Regex("""#[\p{L}\p{N}_]+""")

    /** [length] panjang videonya dalam detik. Waktu yang lebih jauh dari itu dibiarkan jadi tulisan biasa. */
    fun spots(text: String, length: Long = Long.MAX_VALUE): List<Found> = WORD.findAll(text).mapNotNull { match ->
        val open = match.value.takeWhile { it in "([\"'" }.length
        val word = match.value.drop(open).trimEnd { it in ")]\"',.;!?" }
        val spot = read(word) ?: return@mapNotNull null
        if (spot is Spot.Time && spot.seconds >= length) return@mapNotNull null
        val start = match.range.first + open
        Found(start until start + word.length, spot)
    }.toList()

    private fun read(word: String): Spot? {
        if (word.startsWith("https://") || word.startsWith("http://")) return Spot.Address(word)
        if (TAG.matches(word)) return Spot.Tag(word)
        val (hours, minutes, seconds) = TIME.matchEntire(word)?.destructured ?: return null
        return Spot.Time(((hours.toIntOrNull() ?: 0) * 60 + minutes.toInt()) * 60 + seconds.toInt())
    }
}

/**
 * Tulisan dengan alamat, waktu, dan tagar yang bisa diketuk. [onCut] dipanggil dengan benar kalau
 * tulisannya terpotong di baris ke-[lines].
 */
@Composable
fun RichText(
    text: String,
    style: TextStyle,
    modifier: Modifier = Modifier,
    length: Long = Long.MAX_VALUE,
    lines: Int = Int.MAX_VALUE,
    onCut: (Boolean) -> Unit = {},
    onSpot: (Spot) -> Unit,
) {
    val act by rememberUpdatedState(onSpot)
    val marked = remember(text, length) {
        buildAnnotatedString {
            append(text)
            for (found in Tulisan.spots(text, length)) {
                val link = LinkAnnotation.Clickable("bagian", TextLinkStyles(SpanStyle(color = Warna.AksenTeks))) { act(found.spot) }
                addLink(link, found.range.first, found.range.last + 1)
            }
        }
    }
    Text(marked, style = style, maxLines = lines, overflow = TextOverflow.Ellipsis, onTextLayout = { onCut(it.hasVisualOverflow) }, modifier = modifier)
}
