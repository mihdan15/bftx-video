package site.bftx.video.news

import android.app.job.JobInfo
import android.app.job.JobParameters
import android.app.job.JobScheduler
import android.app.job.JobService
import android.content.ComponentName
import android.content.Context
import android.net.ConnectivityManager
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.cancelChildren
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import site.bftx.video.EngineError
import site.bftx.video.VideoApp

/** Pemeriksaan kanal di belakang layar. Android menjalankannya berkala, selama ada lonceng yang menyala. */
class NewsJob : JobService() {
    // Bukan Main.immediate: selesainya tidak boleh dilaporkan sebelum onStartJob kembali.
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main)

    override fun onStartJob(params: JobParameters): Boolean {
        val metered = getSystemService(ConnectivityManager::class.java).isActiveNetworkMetered
        scope.launch {
            check(application as VideoApp, metered)
            jobFinished(params, false)
        }
        return true
    }

    override fun onStopJob(params: JobParameters): Boolean {
        scope.coroutineContext.cancelChildren()
        return false
    }

    override fun onDestroy() {
        scope.cancel()
        super.onDestroy()
    }

    companion object {
        private const val ID = 1
        private const val HOUR = 3_600L

        /** Android menjalankannya sekali di setiap jarak ini, kira-kira di jam terakhirnya. */
        private const val EVERY = 2 * HOUR * 1_000
        private const val FLEX = HOUR * 1_000

        /** Yang baru diperiksa sebelum selama ini dibiarkan, misalnya karena aplikasinya baru dibuka. */
        private const val ENOUGH = HOUR
        private const val ENOUGH_METERED = 6 * HOUR

        /** Kanal yang ditanya sekali jalan. */
        private const val MOST = 60

        /** Menjadwalkan pemeriksaannya, atau membatalkannya kalau tidak ada lonceng yang menyala. */
        fun schedule(context: Context, on: Boolean) {
            val jobs = context.getSystemService(JobScheduler::class.java)
            val waiting = jobs.getPendingJob(ID)
            when {
                !on -> if (waiting != null) jobs.cancel(ID)
                waiting?.intervalMillis != EVERY -> jobs.schedule(
                    JobInfo.Builder(ID, ComponentName(context, NewsJob::class.java))
                        .setPeriodic(EVERY, FLEX)
                        .setRequiredNetworkType(JobInfo.NETWORK_TYPE_ANY)
                        .setRequiresBatteryNotLow(true)
                        .setPersisted(true)
                        .build(),
                )
            }
        }

        /** Satu pemeriksaan: kanal akun selama memakainya, atau kanal di HP ini. */
        internal suspend fun check(app: VideoApp, metered: Boolean) {
            val store = app.store
            val lists = withContext(Dispatchers.IO) { app.vault.load() }?.lists ?: store.library.value.lists
            val ringing = lists.channels.filter { store.settings.value.rings(it.id) }
            store.note { news -> news.following(ringing.map { it.id }) }
            schedule(app, on = ringing.isNotEmpty())
            val age = System.currentTimeMillis() / 1000 - store.news.value.checked
            if (ringing.isNotEmpty() && age !in 0 until if (metered) ENOUGH_METERED else ENOUGH) {
                try {
                    app.checker.check(ringing, MOST)
                } catch (_: EngineError) {
                    // Diperiksa lagi di jadwal berikutnya.
                }
            }
            // Prosesnya bisa dihentikan segera setelah ini.
            store.flush()
        }
    }
}
