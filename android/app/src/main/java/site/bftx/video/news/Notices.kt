package site.bftx.video.news

import android.annotation.SuppressLint
import android.app.Notification
import android.app.PendingIntent
import android.content.Context
import android.content.Intent
import android.graphics.Bitmap
import android.media.AudioManager
import android.net.Uri
import android.service.notification.StatusBarNotification
import androidx.compose.ui.graphics.toArgb
import androidx.core.app.NotificationChannelCompat
import androidx.core.app.NotificationCompat
import androidx.core.app.NotificationManagerCompat
import coil.transform.CircleCropTransformation
import kotlinx.coroutines.async
import kotlinx.coroutines.awaitAll
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.withTimeoutOrNull
import site.bftx.video.MainActivity
import site.bftx.video.R
import site.bftx.video.data.Video
import site.bftx.video.data.owners
import site.bftx.video.play.bitmap
import site.bftx.video.ui.Images
import site.bftx.video.ui.Warna

/** Notifikasi Android tentang video baru dari kanal langganan. */
object Notices {
    /** Kelompok notifikasinya, di pengaturan HP dan di daftar notifikasi. */
    private const val CHANNEL = "video-baru"

    /** Nomor notifikasi tiap video, yang dibedakan dengan ID videonya, dan nomor ringkasannya. */
    private const val EACH = 1
    private const val SUMMARY = 2

    /** Sebanyak ini yang punya notifikasinya sendiri, dari yang terbaru. Sisanya terhitung di ringkasan. */
    private const val MOST = 8

    /** Ukuran gambarnya, dalam piksel, dan berapa lama ditunggu. */
    private const val PICTURE = 640
    private const val PHOTO = 160
    private const val PATIENCE_MS = 15_000L

    /** Notifikasinya tidak dimatikan di pengaturan HP. */
    fun areAllowed(context: Context): Boolean {
        val manager = NotificationManagerCompat.from(context)
        val importance = manager.getNotificationChannelCompat(CHANNEL)?.importance
        return manager.areNotificationsEnabled() && importance != NotificationManagerCompat.IMPORTANCE_NONE
    }

    /** Memberitahukan [fresh]. Ringkasannya tentang [unseen], semua yang belum dilihat. */
    @SuppressLint("MissingPermission")
    suspend fun show(context: Context, fresh: List<Video>, unseen: List<Video>) {
        val manager = NotificationManagerCompat.from(context)
        val channel = NotificationChannelCompat.Builder(CHANNEL, NotificationManagerCompat.IMPORTANCE_DEFAULT)
        manager.createNotificationChannel(channel.setName("Video baru").setDescription("Unggahan dari kanal langganan").build())
        if (!areAllowed(context)) return
        val shown = coroutineScope { fresh.take(MOST).map { video -> async { video to dressed(context, video) } }.awaitAll() }
        // Yang lama memberi tempat. Android tidak lagi menampilkan yang baru kalau jumlahnya puluhan.
        val ids = shown.mapTo(HashSet()) { (video) -> video.id }
        val older = manager.singles().filter { it.tag !in ids }.sortedByDescending { it.notification.`when` }
        for (extra in older.drop(MOST - shown.size)) manager.cancel(extra.tag, EACH)
        // Yang terbaru dikirim terakhir, supaya tampil paling atas.
        for ((video, notification) in shown.asReversed()) manager.notify(video.id, EACH, notification)
        // Lagu atau video yang sedang diputar tidak disela.
        manager.notify(SUMMARY, summary(context, unseen, silent = context.getSystemService(AudioManager::class.java).isMusicActive))
    }

    /** Video [id] sudah dibuka. [unseen] yang masih belum dilihat. */
    @SuppressLint("MissingPermission")
    fun clear(context: Context, id: String, unseen: List<Video>) {
        val manager = NotificationManagerCompat.from(context)
        manager.cancel(id, EACH)
        val left = manager.posted().filter { it.tag != id }
        when {
            // Ringkasan tanpa isi tidak ditutup Android sendiri.
            unseen.isEmpty() || left.none { it.id == EACH } -> clear(context)
            left.any { it.id == SUMMARY } -> manager.notify(SUMMARY, summary(context, unseen, silent = true))
        }
    }

    /** Daftarnya sudah dilihat. */
    fun clear(context: Context) {
        val manager = NotificationManagerCompat.from(context)
        for (one in manager.posted()) manager.cancel(one.tag, one.id)
    }

    /** Yang sedang tampil, dengan ringkasannya. */
    private fun NotificationManagerCompat.posted(): List<StatusBarNotification> = activeNotifications.filter { it.notification.channelId == CHANNEL }

    /** Yang sedang tampil, tanpa ringkasannya. */
    private fun NotificationManagerCompat.singles(): List<StatusBarNotification> = posted().filter { it.id == EACH }

    private fun builder(context: Context, tap: Intent): NotificationCompat.Builder =
        NotificationCompat.Builder(context, CHANNEL)
            .setSmallIcon(R.drawable.ic_notif)
            .setColor(Warna.Aksen.toArgb())
            .setGroup(CHANNEL)
            .setAutoCancel(true)
            // Bunyinya sekali saja untuk semuanya.
            .setGroupAlertBehavior(NotificationCompat.GROUP_ALERT_SUMMARY)
            .setContentIntent(
                PendingIntent.getActivity(
                    context,
                    0,
                    tap.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK),
                    PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
                ),
            )

    private suspend fun dressed(context: Context, video: Video): Notification = coroutineScope {
        val picture = async { load(context, Images.video(video.id, PICTURE)) }
        val photo = async { video.owner.avatar?.let { load(context, Images.sized(it, PHOTO), round = true) } }
        val watch = Intent(Intent.ACTION_VIEW, Uri.parse(video.address), context, MainActivity::class.java)
        builder(context, watch)
            .setContentTitle(video.title)
            .setContentText(video.owner.name)
            .setLargeIcon(photo.await())
            .setStyle(picture.await()?.let { NotificationCompat.BigPictureStyle().bigPicture(it).showBigPictureWhenCollapsed(true) })
            .apply { video.time?.let { setWhen(it * 1000).setShowWhen(true) } }
            .build()
    }

    private fun summary(context: Context, unseen: List<Video>, silent: Boolean): Notification {
        val title = "${unseen.size} video baru"
        val lines = NotificationCompat.InboxStyle().setSummaryText(title)
        for (video in unseen.take(MOST)) lines.addLine("${video.owner.name}: ${video.title}")
        return builder(context, Intent(MainActivity.SHOW_UPLOADS, null, context, MainActivity::class.java))
            .setContentTitle(title)
            .setContentText(owners(unseen))
            .setStyle(lines)
            .setGroupSummary(true)
            .setSilent(silent)
            .build()
    }

    private suspend fun load(context: Context, url: String, round: Boolean = false): Bitmap? = withTimeoutOrNull(PATIENCE_MS) {
        bitmap(context, url) { if (round) transformations(CircleCropTransformation()) }.getOrNull()
    }
}
