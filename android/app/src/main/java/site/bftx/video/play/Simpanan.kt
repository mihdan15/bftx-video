package site.bftx.video.play

import androidx.media3.common.util.UnstableApi
import androidx.media3.database.StandaloneDatabaseProvider
import androidx.media3.datasource.DataSource
import androidx.media3.datasource.cache.CacheDataSource
import androidx.media3.datasource.cache.LeastRecentlyUsedCacheEvictor
import androidx.media3.datasource.cache.SimpleCache
import java.io.File
import java.security.MessageDigest
import site.bftx.video.VideoApp

/**
 * Berkas sementara Shorts. Shorts diputar berulang-ulang dan sering digeser balik, jadi yang sudah
 * terunduh tidak diminta lagi.
 */
@UnstableApi
object Simpanan {
    private const val MOST_BYTES = 48L * 1024 * 1024

    /** Disiapkan saat pertama dipakai, di utas unduhan. */
    private val cache by lazy {
        val app = VideoApp.instance
        val folder = File(app.cacheDir, "shorts")
        val database = StandaloneDatabaseProvider(app)
        // Alamat videonya baru lagi setiap kali aplikasinya dibuka, jadi sisa yang lama tidak terpakai.
        SimpleCache.delete(folder, database)
        SimpleCache(folder, LeastRecentlyUsedCacheEvictor(MOST_BYTES), database)
    }

    /** [source] yang hasil unduhannya disimpan. */
    fun over(source: DataSource): DataSource = CacheDataSource.Factory()
        .setCache(cache)
        .setUpstreamDataSourceFactory { source }
        .setCacheKeyFactory { key(it.uri.toString()) }
        .setFlags(CacheDataSource.FLAG_IGNORE_CACHE_ON_ERROR)
        .createDataSource()

    /** Alamat video memuat alamat IP pengguna, jadi yang tertulis di berkas hanya sidiknya. */
    fun key(address: String): String =
        MessageDigest.getInstance("SHA-256").digest(address.toByteArray()).joinToString("") { "%02x".format(it) }
}
