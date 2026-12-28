package site.bftx.musik

import android.app.ActivityManager
import android.app.Application
import android.content.ComponentCallbacks2
import coil.ImageLoader
import coil.ImageLoaderFactory
import coil.disk.DiskCache
import coil.imageLoader
import coil.memory.MemoryCache
import java.io.File
import site.bftx.musik.data.Offline
import site.bftx.musik.data.Store
import site.bftx.musik.data.Vault
import site.bftx.musik.play.Net

/** Benda yang dipakai bersama tampilan dan layanan pemutar, dalam satu proses. */
class MusikApp : Application(), ImageLoaderFactory {
    lateinit var store: Store
        private set
    lateinit var vault: Vault
        private set
    lateinit var offline: Offline
        private set

    /** User-Agent untuk mengambil audio, dari mesin. */
    val userAgent: String by lazy { runCatching { site.bftx.musik.data.Repo.userAgent() }.getOrDefault("") }

    override fun onCreate() {
        super.onCreate()
        instance = this
        store = Store(filesDir)
        vault = Vault(File(filesDir, "akun.bin"))
        // Tidak ikut dicadangkan: kuncinya tidak bisa pindah ke HP lain.
        offline = Offline(File(noBackupFilesDir, "offline"), Net::picture)
        offline.tidy(all = true)
    }

    /**
     * Begitu aplikasinya tidak tampil, sampul yang tidak sedang dipakai dilepas dari memori. Musiknya
     * tetap berjalan, dan sampulnya dibaca lagi dari penyimpanan HP saat dibutuhkan.
     */
    override fun onTrimMemory(level: Int) {
        super.onTrimMemory(level)
        if (level >= ComponentCallbacks2.TRIM_MEMORY_UI_HIDDEN) imageLoader.memoryCache?.clear()
    }

    /**
     * Sampul dari server gambar YouTube, disimpan paling banyak 60 MB di HP. Di memori yang tidak sedang
     * tampil disimpan paling banyak 24 MB, atau seperlima jatah aplikasi di HP yang memorinya kecil.
     */
    override fun newImageLoader(): ImageLoader = ImageLoader.Builder(this)
        .okHttpClient { Net.images }
        .memoryCache {
            val share = (getSystemService(ActivityManager::class.java)?.memoryClass ?: 0) * 1024 * 1024 / 5
            MemoryCache.Builder(this).maxSizeBytes(if (share > 0) minOf(share, PICTURES_KEPT) else PICTURES_KEPT).build()
        }
        .diskCache { DiskCache.Builder().directory(cacheDir.resolve("sampul")).maxSizeBytes(60L * 1024 * 1024).build() }
        .crossfade(true)
        .build()

    companion object {
        lateinit var instance: MusikApp
            private set
        private const val PICTURES_KEPT = 24 * 1024 * 1024
    }
}
