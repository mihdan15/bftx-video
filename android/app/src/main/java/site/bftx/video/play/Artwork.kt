package site.bftx.video.play

import android.content.Context
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.net.Uri
import androidx.core.graphics.drawable.toBitmap
import androidx.media3.common.util.BitmapLoader
import androidx.media3.common.util.UnstableApi
import coil.imageLoader
import coil.request.ErrorResult
import coil.request.ImageRequest
import coil.request.SuccessResult
import com.google.common.util.concurrent.Futures
import com.google.common.util.concurrent.ListenableFuture
import com.google.common.util.concurrent.SettableFuture
import java.io.IOException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch

/** Gambar video untuk kendali media di layar kunci, dari simpanan gambar yang sama dengan tampilan. */
@UnstableApi
class Artwork(private val context: Context) : BitmapLoader {
    override fun supportsMimeType(mimeType: String): Boolean = mimeType.startsWith("image/")

    override fun decodeBitmap(data: ByteArray): ListenableFuture<Bitmap> {
        val bitmap = BitmapFactory.decodeByteArray(data, 0, data.size)
        return if (bitmap != null) Futures.immediateFuture(bitmap) else Futures.immediateFailedFuture(IOException("bukan gambar"))
    }

    override fun loadBitmap(uri: Uri): ListenableFuture<Bitmap> {
        val answer = SettableFuture.create<Bitmap>()
        CoroutineScope(Dispatchers.Default).launch {
            val request = ImageRequest.Builder(context).data(uri.toString()).allowHardware(false).build()
            when (val result = context.imageLoader.execute(request)) {
                is SuccessResult -> answer.set(withoutBars(result.drawable.toBitmap()))
                is ErrorResult -> answer.setException(result.throwable)
            }
        }
        return answer
    }

    /** Gambar video berukuran 4:3 punya pita hitam di atas dan bawah gambarnya. */
    private fun withoutBars(picture: Bitmap): Bitmap {
        val height = picture.width * 9 / 16
        if (picture.width * 3 != picture.height * 4 || height >= picture.height) return picture
        return Bitmap.createBitmap(picture, 0, (picture.height - height) / 2, picture.width, height)
    }
}
