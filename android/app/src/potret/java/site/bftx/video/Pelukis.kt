package site.bftx.video

import android.content.Context
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.Canvas
import android.graphics.Paint
import android.graphics.Path
import android.graphics.drawable.BitmapDrawable
import coil.decode.DataSource
import coil.intercept.Interceptor
import coil.request.ImageResult
import coil.request.SuccessResult
import java.io.File
import kotlin.math.PI
import kotlin.math.sin

/**
 * Pemuat gambar yang melukis sendiri menurut alamat gambarnya, tanpa jaringan. Gambar video berupa
 * pemandangan melebar, foto kanal berupa bentuk di latar polos.
 */
class Pelukis(private val context: Context) : Interceptor {
    private val painted = HashMap<String, Bitmap>()

    override suspend fun intercept(chain: Interceptor.Chain): ImageResult {
        val url = chain.request.data.toString()
        val picture = synchronized(painted) { painted.getOrPut(url) { paint(url) } }
        return SuccessResult(BitmapDrawable(context.resources, picture), chain.request, DataSource.MEMORY)
    }

    companion object {
        fun paint(url: String): Bitmap {
            still(url)?.let { return it }
            val photo = "ggpht" in url
            val banner = "spanduk" in url
            val upright = url.endsWith("oar2.jpg") || url.endsWith("frame0.jpg")
            // Ukuran gambar video yang berbeda tetap memakai pemandangan yang sama.
            val name = if (photo || banner) url.substringBefore('=') else url.substringBeforeLast('/')
            val seed = name.hashCode() and 0x7fffffff
            return when {
                photo -> face(seed)
                banner -> view(seed, 1060, 176)
                upright -> view(seed, 360, 640)
                else -> view(seed, 640, 360)
            }
        }

        /** Potongan adegan film Blender dari folder `-PpotretFilm`, untuk gambar di situs unduhan. */
        private fun still(url: String): Bitmap? {
            val folder = System.getProperty("potretFilm") ?: return null
            val id = url.substringAfter("/vi/", "").substringBefore('/').ifEmpty { return null }
            return File(folder, "$id.png").takeIf(File::exists)?.let { BitmapFactory.decodeFile(it.path) }
        }

        private fun brush(color: Int) = Paint(Paint.ANTI_ALIAS_FLAG).also { it.color = color or (0xFF shl 24) }

        private fun face(seed: Int): Bitmap {
            val palette = PALETTES[seed % PALETTES.size]
            val bitmap = Bitmap.createBitmap(176, 176, Bitmap.Config.ARGB_8888)
            val canvas = Canvas(bitmap)
            canvas.drawColor(palette[0] or (0xFF shl 24))
            canvas.drawCircle(88f, 66f, 34f, brush(palette[1]))
            canvas.drawCircle(88f, 176f, 68f, brush(palette[2]))
            return bitmap
        }

        /** Langit, matahari, dan tiga lapis bukit. */
        private fun view(seed: Int, width: Int, height: Int): Bitmap {
            val palette = PALETTES[seed % PALETTES.size]
            val bitmap = Bitmap.createBitmap(width, height, Bitmap.Config.ARGB_8888)
            val canvas = Canvas(bitmap)
            val (w, h) = width.toFloat() to height.toFloat()
            canvas.drawColor(palette[0] or (0xFF shl 24))
            canvas.drawCircle(w * (0.25f + seed / 16 % 50 / 100f), h * 0.34f, minOf(w, h) * 0.15f, brush(palette[1]))
            for (step in 0..2) {
                val wave = Path().apply {
                    moveTo(0f, h)
                    for (x in 0..48) {
                        val along = x / 48f
                        lineTo(along * w, h * (0.52f + step * 0.16f + 0.07f * sin(2 * PI * (along * (1.1 + step * 0.4) + seed % 97 / 97.0 + step * 0.3)).toFloat()))
                    }
                    lineTo(w, h)
                    close()
                }
                canvas.drawPath(wave, brush(palette[1 + (step + 1) % 3]))
            }
            return bitmap
        }

        /** Latar, lalu tiga warna bentuk. */
        private val PALETTES = listOf(
            listOf(0x0E3B43, 0xF2A541, 0xE4572E, 0xF3EFE0),
            listOf(0xF1E9DA, 0x2E294E, 0xD7263D, 0xF4A259),
            listOf(0x1B1B3A, 0xF49CBB, 0x7A5980, 0xF7D6E0),
            listOf(0x1F3A32, 0x8FC0A9, 0xE9D8A6, 0xC8553D),
            listOf(0xEE6C4D, 0x293241, 0xE0FBFC, 0x98C1D9),
            listOf(0xE9C46A, 0x264653, 0x2A9D8F, 0xF4F1DE),
            listOf(0x3D1E3F, 0xF4845F, 0xF7B267, 0xF25C54),
            listOf(0xA8DADC, 0x1D3557, 0xE63946, 0xF1FAEE),
            listOf(0x606C38, 0xFEFAE0, 0xBC6C25, 0xDDA15E),
            listOf(0x0B132B, 0x5BC0BE, 0x3A506B, 0xFFD166),
        )
    }
}
