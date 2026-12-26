package site.bftx.video.play

import android.app.PendingIntent
import android.app.RemoteAction
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.graphics.drawable.Icon
import androidx.annotation.DrawableRes
import site.bftx.video.R

/**
 * Tombol di gambar kecil di atas aplikasi lain. Tombol bawaan sistem tidak punya pilihan suara saja,
 * dan begitu ada yang dipasang di sini, semuanya diganti. Sistem hanya memberi tempat untuk tiga.
 */
enum class PictureButton(@DrawableRes private val icon: Int, private val title: String) {
    /** Gambarnya ditutup dan suaranya jalan terus. */
    SOUND(R.drawable.ic_suara_saja, "Suara saja"),
    PLAY(R.drawable.ic_putar, "Putar"),
    PAUSE(R.drawable.ic_jeda, "Jeda"),
    NEXT(R.drawable.ic_berikutnya, "Video berikutnya"),
    ;

    private val action = "site.bftx.video.GAMBAR_KECIL_$name"

    private fun remote(context: Context): RemoteAction {
        val press = Intent(action).setPackage(context.packageName)
        return RemoteAction(
            Icon.createWithResource(context, icon),
            title,
            title,
            PendingIntent.getBroadcast(context, 0, press, PendingIntent.FLAG_IMMUTABLE),
        )
    }

    companion object {
        /** Tombol yang cocok untuk keadaan [play], dari kiri. */
        fun row(context: Context, play: PlayState): List<RemoteAction> =
            listOfNotNull(SOUND, if (play.wanted) PAUSE else PLAY, NEXT.takeIf { play.hasNext }).map { it.remote(context) }

        val filter: IntentFilter get() = IntentFilter().apply { entries.forEach { addAction(it.action) } }

        fun receiver(onPress: (PictureButton) -> Unit) = object : BroadcastReceiver() {
            override fun onReceive(context: Context, intent: Intent) {
                entries.firstOrNull { it.action == intent.action }?.let(onPress)
            }
        }
    }
}
