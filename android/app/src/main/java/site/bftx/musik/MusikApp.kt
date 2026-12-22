package site.bftx.musik

import android.app.Application
import android.content.ComponentCallbacks2
import coil.ImageLoader
import coil.ImageLoaderFactory
import coil.disk.DiskCache
import coil.imageLoader
import coil.memory.MemoryCache
import java.io.File
import site.bftx.musik.data.Store
import site.bftx.musik.data.Vault
import site.bftx.musik.play.Net

/** Benda yang dipakai bersama tampilan dan layanan pemutar, dalam satu proses. */
class MusikApp : Application(), ImageLoaderFactory {
    lateinit var store: Store
        private set
    lateinit var vault: Vault
        private set

    /** User-Agent untuk mengambil audio, dari mesin. */
    val userAgent: String by lazy { runCatching { site.bftx.musik.data.Repo.userAgent() }.getOrDefault("") }

    override fun onCreate() {
        super.onCreate()
        instance = this
        store = Store(filesDir)
        vault = Vault(File(filesDir, "akun.bin"))
    }

    /**
     * Begitu aplikasinya tidak tampil, sampul yang tidak sedang dipakai dilepas dari memori. Musiknya
     * tetap berjalan, dan sampulnya dibaca lagi dari penyimpanan HP saat dibutuhkan.
     */
    override fun onTrimMemory(level: Int) {
        super.onTrimMemory(level)
        if (level >= ComponentCallbacks2.TRIM_MEMORY_UI_HIDDEN) imageLoader.memoryCache?.clear()
    }

    /** Sampul dari server gambar YouTube, disimpan paling banyak 60 MB di HP. */
    override fun newImageLoader(): ImageLoader = ImageLoader.Builder(this)
        .okHttpClient { Net.images }
        .memoryCache { MemoryCache.Builder(this).maxSizePercent(0.2).build() }
        .diskCache { DiskCache.Builder().directory(cacheDir.resolve("sampul")).maxSizeBytes(60L * 1024 * 1024).build() }
        .crossfade(true)
        .build()

    companion object {
        lateinit var instance: MusikApp
            private set
    }
}
