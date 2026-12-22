package site.bftx.video.ui

import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ProvideTextStyle
import androidx.compose.material3.darkColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.Font
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.TextUnit
import androidx.compose.ui.unit.sp
import site.bftx.video.R

/** Warna BFTX Video, sama dengan versi Windows. */
object Warna {
    val Latar = Color(0xFF060817)
    val Panel = Color(0xFF0D1027)
    val Permukaan = Color(0xFF171B3B)
    val PermukaanTinggi = Color(0xFF222752)
    val Garis = Color(0xFF1C2146)
    val Kuat = Color.White
    val Teks = Color(0xFFF4F6FF)
    val Redup = Color(0xFFA3AACF)
    val Samar = Color(0xFF676F98)
    val Aksen = Color(0xFFEC4899)

    /** Aksen yang terbaca sebagai tulisan. */
    val AksenTeks = Color(0xFFF9A8D4)
    val Peringatan = Color(0xFFFFA8B8)

    /** Peredup gambar supaya tulisan di atasnya terbaca. */
    val Bayang = Color(0xFF02030A)
}

val Jakarta = FontFamily(
    Font(R.font.plus_jakarta_sans_regular, FontWeight.Normal),
    Font(R.font.plus_jakarta_sans_semibold, FontWeight.SemiBold),
    Font(R.font.plus_jakarta_sans_bold, FontWeight.Bold),
)

fun gaya(size: TextUnit, weight: FontWeight = FontWeight.Normal, color: Color = Warna.Teks, line: TextUnit = TextUnit.Unspecified): TextStyle =
    TextStyle(fontFamily = Jakarta, fontSize = size, fontWeight = weight, color = color, lineHeight = line)

object Gaya {
    val Judul = gaya(28.sp, FontWeight.Bold, Warna.Kuat)
    val JudulBagian = gaya(19.sp, FontWeight.Bold, Warna.Kuat)
    val JudulVideo = gaya(18.sp, FontWeight.Bold, Warna.Kuat, 25.sp)
    val Utama = gaya(14.5.sp, FontWeight.SemiBold, line = 20.sp)
    val Biasa = gaya(14.sp, color = Warna.Redup, line = 20.sp)
    val Kecil = gaya(12.5.sp, color = Warna.Redup, line = 17.sp)
}

@Composable
fun TemaVideo(content: @Composable () -> Unit) {
    val colors = darkColorScheme(
        primary = Warna.Aksen,
        onPrimary = Color.White,
        secondary = Warna.AksenTeks,
        onSecondary = Warna.Latar,
        background = Warna.Latar,
        onBackground = Warna.Teks,
        surface = Warna.Panel,
        onSurface = Warna.Teks,
        surfaceVariant = Warna.Permukaan,
        onSurfaceVariant = Warna.Redup,
        surfaceContainer = Warna.Panel,
        surfaceContainerHigh = Warna.Permukaan,
        surfaceContainerHighest = Warna.PermukaanTinggi,
        outline = Warna.Samar,
        outlineVariant = Warna.Garis,
        error = Warna.Peringatan,
    )
    MaterialTheme(colorScheme = colors) { ProvideTextStyle(gaya(14.sp), content) }
}
