package site.bftx.video

import android.app.Application
import android.content.Context
import coil.ImageLoader
import coil.ImageLoaderFactory
import coil.disk.DiskCache
import coil.memory.MemoryCache
import java.io.File
import site.bftx.video.data.Repo
import site.bftx.video.data.Store
import site.bftx.video.data.Vault
import site.bftx.video.data.Video
import site.bftx.video.news.Checker
import site.bftx.video.news.Notices
import site.bftx.video.play.Net
import site.bftx.video.play.Presence
import site.bftx.video.ui.SmallerPicture

/** Benda yang dipakai bersama tampilan, layanan pemutar, dan pemeriksaan di belakang layar, dalam satu proses. */
class VideoApp : Application(), ImageLoaderFactory {
    lateinit var store: Store
        private set
    lateinit var vault: Vault
        private set
    lateinit var checker: Checker
        internal set

    override fun onCreate() {
        super.onCreate()
        instance = this
        store = Store(filesDir)
        vault = Vault(File(filesDir, "akun.bin"))
        checker = Checker(store, Repo, ::tell)
    }

    /** Selama aplikasinya terlihat, jumlah di tab Langganan sudah cukup. */
    internal suspend fun tell(fresh: List<Video>) {
        if (Presence.current.value != Presence.VISIBLE) Notices.show(this, fresh, store.news.value.unseen)
    }

    /** Gambar dari server gambar YouTube, disimpan paling banyak 80 MB di HP. */
    override fun newImageLoader(): ImageLoader = ImageLoader.Builder(this)
        .okHttpClient { Net.images }
        .components { add(SmallerPicture) }
        .memoryCache { MemoryCache.Builder(this).maxSizePercent(0.2).build() }
        .diskCache { DiskCache.Builder().directory(cacheDir.resolve("gambar")).maxSizeBytes(80L * 1024 * 1024).build() }
        .crossfade(true)
        .build()

    companion object {
        lateinit var instance: VideoApp
            private set

        /** Versi aplikasi ini, misalnya 0.3.0. */
        fun version(context: Context): String =
            runCatching { context.packageManager.getPackageInfo(context.packageName, 0).versionName }.getOrNull().orEmpty()
    }
}
