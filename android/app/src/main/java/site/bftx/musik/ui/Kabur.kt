package site.bftx.musik.ui

import android.graphics.Bitmap
import android.graphics.BlurMaskFilter
import android.graphics.LinearGradient
import android.graphics.Paint
import android.graphics.RectF
import android.graphics.Shader
import androidx.compose.ui.graphics.Canvas
import androidx.compose.ui.graphics.asImageBitmap
import kotlin.math.ceil

/**
 * Tulisan yang dikaburkan, untuk baris lirik yang tidak sedang dinyanyikan.
 *
 * Tiap baris dikaburkan sekali dalam beberapa tingkat, di luar utas tampilan. Sesudah itu kekaburannya
 * diatur dengan mencampur dua tingkat yang berdekatan. Jadi baris yang menajam atau mengabur murah
 * digambar, juga di Android 11 ke bawah yang tidak punya efek kabur.
 */
internal class Kabur private constructor(private val levels: List<Level>) {
    /** Kepekatan tulisannya, dan letaknya dihitung dari sudut kiri atas tulisan aslinya. */
    private class Level(val picture: Bitmap, val place: RectF)

    /** Menggambar tingkat ke-[level], mulai dari 1, dengan warna [paint]. */
    fun draw(canvas: android.graphics.Canvas, level: Int, paint: Paint) {
        val chosen = levels.getOrNull(level - 1) ?: return
        canvas.drawBitmap(chosen.picture, null, chosen.place, paint)
    }

    /**
     * Warna untuk [shade] yang berganti mendatar: [colors] di bagian [stops] antara [from] dan [to] piksel,
     * dihitung dari tepi kiri tulisannya.
     */
    fun colors(from: Float, to: Float, colors: IntArray, stops: FloatArray): Shader {
        val along = { x: Float -> (x - levels.last().place.left) * SHRUNK }
        return LinearGradient(along(from), 0f, along(to), 0f, colors, stops, Shader.TileMode.CLAMP)
    }

    /** Menggambar tingkat yang paling kabur dengan shader [paint] dari [colors]. */
    fun shade(canvas: android.graphics.Canvas, paint: Paint) {
        val level = levels.last()
        // Kanvasnya yang dibesarkan, bukan gambarnya. Kalau gambarnya, sebagian Android menghitung
        // gradasinya menurut piksel gambar itu, sehingga cahayanya berjalan dua kali lebih cepat.
        canvas.save()
        canvas.translate(level.place.left, level.place.top)
        canvas.scale(1f / SHRUNK, 1f / SHRUNK)
        canvas.drawBitmap(level.picture, 0f, 0f, paint)
        canvas.restore()
    }

    companion object {
        /** Lebar kabur tiap tingkat, dihitung dari ukuran huruf barisnya. Tingkat nol tulisannya sendiri. */
        private val WIDTHS = floatArrayOf(0.045f, 0.095f, 0.17f)

        /** Kekaburan paling besar yang bisa diminta. */
        val MOST = WIDTHS.size.toFloat()

        /** Gambarnya setengah kerapatan layar: kaburnya menghapus rincian yang lebih kecil dari itu. */
        private const val SHRUNK = 0.5f

        /** Mengaburkan tulisan selebar [width] dan setinggi [height] piksel yang digambar [write]. [size] ukuran hurufnya. */
        fun of(width: Int, height: Int, size: Float, write: (Canvas) -> Unit): Kabur? {
            if (width <= 0 || height <= 0) return null
            val sharp = Bitmap.createBitmap(
                ceil(width * SHRUNK).toInt(),
                ceil(height * SHRUNK).toInt(),
                Bitmap.Config.ALPHA_8,
            )
            val canvas = Canvas(sharp.asImageBitmap())
            canvas.scale(SHRUNK, SHRUNK)
            write(canvas)
            val corner = IntArray(2)
            val levels = WIDTHS.map { width ->
                val paint = Paint().apply { maskFilter = BlurMaskFilter(radius(width * size * SHRUNK), BlurMaskFilter.Blur.NORMAL) }
                val picture = sharp.extractAlpha(paint, corner)
                val (left, top) = corner[0] / SHRUNK to corner[1] / SHRUNK
                Level(picture, RectF(left, top, left + picture.width / SHRUNK, top + picture.height / SHRUNK))
            }
            return Kabur(levels)
        }

        /** Android menghitung lebar kurva Gauss dari jari-jarinya dengan rumus ini. */
        private fun radius(width: Float): Float = ((width - 0.5f) / 0.57735f).coerceAtLeast(0.1f)
    }
}
