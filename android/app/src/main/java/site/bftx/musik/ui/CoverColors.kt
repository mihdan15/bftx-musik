package site.bftx.musik.ui

import android.content.Context
import android.graphics.Bitmap
import androidx.core.graphics.drawable.toBitmap
import coil.imageLoader
import coil.request.ImageRequest
import coil.request.SuccessResult
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import site.bftx.musik.data.Repo

/** Warna utama sampul, dihitung mesin dari gambar kecilnya. Dipakai dari utas tampilan saja. */
class CoverColors(private val context: Context) {
    private val known = LinkedHashMap<String, Long>()

    /** Warna sampul di [url], atau null kalau gambarnya tidak bisa dimuat. */
    suspend fun of(url: String): Long? {
        known[url]?.let { return it }
        val request = ImageRequest.Builder(context)
            .data(Images.sized(url, FETCHED))
            .size(FETCHED)
            .allowHardware(false)
            .build()
        val picture = (context.imageLoader.execute(request) as? SuccessResult)?.drawable ?: return null
        val color = withContext(Dispatchers.Default) {
            val small = picture.toBitmap(SAMPLE, SAMPLE, Bitmap.Config.ARGB_8888)
            val pixels = IntArray(SAMPLE * SAMPLE)
            small.getPixels(pixels, 0, SAMPLE, 0, 0, SAMPLE, SAMPLE)
            Repo.coverColor(pixels)
        }
        if (known.size >= KEPT) known.clear()
        known[url] = color
        return color
    }

    private companion object {
        /** Sisi gambar yang diminta, dan sisi contoh yang cukup untuk mesin, dalam piksel. */
        const val FETCHED = 96
        const val SAMPLE = 24
        const val KEPT = 100
    }
}
