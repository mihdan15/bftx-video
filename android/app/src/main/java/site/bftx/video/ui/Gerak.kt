package site.bftx.video.ui

import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.RepeatMode
import androidx.compose.animation.core.Spring
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.spring
import androidx.compose.animation.core.tween
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Icon
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp

/**
 * Lama animasi kecil di aplikasi. Semuanya pendek supaya terasa halus tanpa membuat pengguna
 * menunggu. Kalau animasi dimatikan di Opsi pengembang atau Aksesibilitas, Compose langsung
 * menyelesaikannya.
 */
object Gerak {
    /** Halaman atau isi tab yang berganti. */
    const val HALAMAN = 220

    /** Isi yang hilang, sedikit lebih cepat dari yang muncul. */
    const val HILANG = 150

    /** Lembar Pengaturan yang naik dari bawah. */
    const val LEMBAR = 280

    /** Warna atau sorotan yang berpindah. */
    const val WARNA = 180

    /** Kendali video yang muncul dan hilang. */
    const val KENDALI = 160

    /** Video besar di beranda yang berganti. */
    const val BESAR = 500
}

/** Ikon yang membesar sesaat setiap kali [on] berubah karena ditekan. */
@Composable
fun BouncyIcon(on: Boolean, icon: ImageVector, description: String?, tint: Color, size: Dp = 22.dp) {
    val scale = remember { Animatable(1f) }
    var last by remember { mutableStateOf(on) }
    LaunchedEffect(on) {
        if (on != last) {
            last = on
            scale.animateTo(1.28f, tween(110))
            scale.animateTo(1f, spring(dampingRatio = Spring.DampingRatioMediumBouncy, stiffness = Spring.StiffnessMedium))
        }
    }
    Icon(
        icon,
        contentDescription = description,
        tint = tint,
        modifier = Modifier.size(size).graphicsLayer {
            scaleX = scale.value
            scaleY = scale.value
        },
    )
}

/** Bentuk pengganti selama isinya dimuat, terang redup perlahan. */
@Composable
fun Blank(modifier: Modifier, corner: Dp = 12.dp) {
    val pulse by rememberInfiniteTransition(label = "menunggu").animateFloat(
        initialValue = 0.45f,
        targetValue = 1f,
        animationSpec = infiniteRepeatable(tween(850), RepeatMode.Reverse),
        label = "terang",
    )
    Box(modifier.graphicsLayer { alpha = pulse }.clip(RoundedCornerShape(corner)).background(Warna.Permukaan))
}
