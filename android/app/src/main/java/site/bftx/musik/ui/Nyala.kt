package site.bftx.musik.ui

import androidx.compose.ui.text.TextLayoutResult
import androidx.compose.ui.text.style.ResolvedTextDirection
import kotlin.math.exp
import site.bftx.musik.data.LyricLine

/** Lebar peralihan dari huruf yang redup ke yang menyala, dan jangkauan cahaya di ujungnya, dihitung dari ukuran hurufnya. */
private const val RAMP = 0.85f
private const val HALO = 1.3f

/** Terang huruf yang belum dinyanyikan, dibanding yang menyala. */
internal const val UNSUNG = 0.42f

/** Cahaya di sekitar huruf yang sudah menyala, dan tambahannya di ujungnya. */
private const val AFTER = 0.24f
private const val AT_FRONT = 0.75f

/** Satu kata menyala paling lama selama ini (milidetik), supaya nyalanya tidak merayap kalau sesudahnya ada jeda. */
private const val LONGEST_WORD = 2_200f

/** Lama huruf-huruf terakhir selesai menyala sesudah barisnya selesai, dalam milidetik. */
private const val TAIL = 250f

/** Sebaris tulisan di layar. Lirik yang panjang dilipat menjadi beberapa. */
internal class Strip(val top: Float, val bottom: Float, val left: Float, val right: Float, val fromRight: Boolean = false) {
    val width: Float get() = right - left

    /** Panjang tulisan di baris-baris sebelumnya. */
    var before: Float = 0f
}

/** Huruf pertama sebuah kata: kapan dinyanyikan, dan letaknya sepanjang tulisannya. */
internal class Step(val ms: Float, val place: Float)

/**
 * Nyala sebaris lirik yang mengikuti nyanyiannya, huruf demi huruf. Di dalam satu kata, nyalanya berjalan
 * rata dari huruf pertama sampai kata berikutnya. Huruf yang sedang dilewati bercahaya, dan yang belum
 * dinyanyikan redup.
 *
 * [size] ukuran hurufnya dalam piksel, dan [until] kapan kata terakhirnya selesai dinyanyikan.
 */
internal class Nyala(val strips: List<Strip>, private val steps: List<Step>, until: Long?, val size: Float) {
    private val total: Float
    private val end = maxOf(until?.toFloat() ?: 0f, steps.last().ms)
    private val ramp = size * RAMP
    private val reach = size * HALO

    init {
        var length = 0f
        for (strip in strips) {
            strip.before = length
            length += strip.width
        }
        total = length
    }

    /** Sejauh mana nyalanya pada [at], letak lagu dalam milidetik, dihitung sepanjang tulisannya. */
    fun front(at: Float): Float {
        if (at < steps.first().ms) return 0f
        if (at >= end) return total + ramp * ((at - end) / TAIL).coerceAtMost(1f)
        val index = steps.indexOfLast { it.ms <= at }
        val start = steps[index]
        val next = steps.getOrNull(index + 1)
        val length = ((next?.ms ?: end) - start.ms).coerceIn(1f, LONGEST_WORD)
        return start.place + ((next?.place ?: total) - start.place) * ((at - start.ms) / length).coerceAtMost(1f)
    }

    /** Semua hurufnya sudah menyala. */
    fun isDone(at: Float): Boolean = at >= end + TAIL

    /** Letak mendatar titik [place] sepanjang tulisannya, kalau ada di [strip]. */
    private fun Strip.x(place: Float): Float = if (fromRight) right - (place - before) else left + (place - before)

    /** Tempat [strip] mulai meredup dan tempat hurufnya mulai benar-benar redup, untuk nyala sejauh [front]. */
    fun fading(strip: Strip, front: Float): Pair<Float, Float> = strip.x(front - ramp) to strip.x(front)

    /** Semua huruf di [strip] menyala penuh, atau belum ada yang menyala. Null kalau nyalanya sedang di sana. */
    fun whole(strip: Strip, front: Float): Boolean? = when {
        front - ramp >= strip.before + strip.width -> true
        front <= strip.before -> false
        else -> null
    }

    /** Terang rata-rata seluruh barisnya, untuk gambar kaburnya. [unsung] terang huruf yang belum dinyanyikan. */
    fun average(front: Float, unsung: Float): Float = unsung + (1f - unsung) * (front / total.coerceAtLeast(1f)).coerceIn(0f, 1f)

    /** Tempat cahaya di [strip] dihitung: satu titik untuk tiap [HALO_STOPS]. */
    fun halo(strip: Strip, front: Float): Pair<Float, Float> {
        val middle = front - ramp / 2f
        return strip.x(middle - HALO_WIDE * reach) to strip.x(middle + HALO_WIDE * reach)
    }

    /** Kekuatan cahaya sejauh [away] jangkauan dari ujung nyalanya. Di belakang ujungnya nilainya negatif. */
    fun glow(away: Float, front: Float): Float {
        // Cahaya di ujungnya padam begitu barisnya selesai.
        val left = ((total + ramp - front) / ramp).coerceIn(0f, 1f)
        return AFTER * (0.5f - away * 0.5f).coerceIn(0f, 1f) + AT_FRONT * left * exp(-away * away * 2f)
    }

    companion object {
        /** Cahayanya dihitung sampai sejauh ini dari ujungnya, di titik-titik ini. */
        const val HALO_WIDE = 2f
        val HALO_STOPS = floatArrayOf(-2f, -1f, -0.5f, 0f, 0.5f, 1f, 2f)

        /** Nyala untuk [line] dengan tulisan [layout]. Null kalau waktu katanya tidak ada. */
        fun of(line: LyricLine, layout: TextLayoutResult, size: Float): Nyala? {
            val strips = List(layout.lineCount) { index ->
                val fromRight = layout.getParagraphDirection(layout.getLineStart(index)) == ResolvedTextDirection.Rtl
                Strip(layout.getLineTop(index), layout.getLineBottom(index), layout.getLineLeft(index), layout.getLineRight(index), fromRight)
            }
            var length = 0f
            val before = strips.map { strip -> length.also { length += strip.width } }
            val steps = line.words.filter { it.from < line.text.length }.map { word ->
                val index = layout.getLineForOffset(word.from)
                val strip = strips[index]
                val x = layout.getHorizontalPosition(word.from, usePrimaryDirection = true)
                val along = if (strip.fromRight) strip.right - x else x - strip.left
                Step(word.ms.toFloat(), before[index] + along.coerceIn(0f, strip.width.coerceAtLeast(0f)))
            }
            return if (steps.isEmpty()) null else Nyala(strips, steps, line.until, size)
        }
    }
}
