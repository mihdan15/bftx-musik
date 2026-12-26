package site.bftx.musik.ui

import android.graphics.Paint
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.Orientation
import androidx.compose.foundation.gestures.rememberScrollableState
import androidx.compose.foundation.gestures.scrollable
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Modifier
import androidx.compose.ui.MotionDurationScale
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Canvas
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.CompositingStrategy
import androidx.compose.ui.graphics.TransformOrigin
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.clipRect
import androidx.compose.ui.graphics.drawscope.drawIntoCanvas
import androidx.compose.ui.graphics.drawscope.translate
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.luminance
import androidx.compose.ui.graphics.nativeCanvas
import androidx.compose.ui.graphics.toArgb
import androidx.compose.ui.layout.layout
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.text
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.TextLayoutResult
import androidx.compose.ui.text.TextMeasurer
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.drawText
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.rememberTextMeasurer
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.TextUnit
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import kotlin.math.roundToInt
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.withContext
import kotlinx.coroutines.withTimeoutOrNull
import site.bftx.musik.data.LyricLine
import site.bftx.musik.data.Lyrics
import site.bftx.musik.play.Hub

/** Jarak tulisannya dari tepi layar, dan jarak tepi sorotan barisnya dari tulisannya. */
private val EDGE = 24.dp
private val INSET = 12.dp

/** Baris sejauh ini dari yang terlihat sudah punya gambar kabur, supaya siap saat masuk layar. */
private const val AHEAD = 2

/** Terang bacaan Latin dan terjemahan, dibanding baris liriknya. */
private const val LATIN_LIGHT = 0.8f
private const val TRANSLATION_LIGHT = 0.86f

/**
 * Di batas dua lipatan sebaris lirik, cahaya keduanya bergantian sedikit demi sedikit sejauh ini, dihitung
 * dari ukuran hurufnya, dalam sekian langkah.
 */
private const val SEAM = 0.3f
private const val SEAM_STEPS = 6

/** Tulisan yang lebih kecil di bawah sebaris lirik, mulai [top] piksel dari atasnya. */
internal class Below(val text: TextLayoutResult, val top: Float, val light: Float)

/** Sebaris lirik yang siap digambar: tulisannya, bacaan Latin dan terjemahannya, dan nyala hurufnya. */
internal class Sheet(val words: TextLayoutResult, val below: List<Below>, val nyala: Nyala?) {
    val width: Int = maxOf(words.size.width, below.maxOfOrNull { it.text.size.width } ?: 0)
    val height: Int = words.size.height + below.sumOf { it.text.size.height }
}

/** Menyusun tulisan tiap baris lirik selebar [width] piksel. Dipakai dari utas latar. */
internal class Typesetter(
    private val measurer: TextMeasurer,
    private val width: Int,
    /** Ukuran huruf barisnya dalam piksel. */
    val size: Float,
    private val words: TextStyle,
    private val latin: TextStyle,
    private val translation: TextStyle,
) {
    fun sheet(line: LyricLine, extras: Extras, index: Int): Sheet? {
        if (line.text.isBlank()) return null
        val space = Constraints(maxWidth = width)
        val main = measurer.measure(line.text, words, constraints = space)
        var top = main.size.height.toFloat()
        val below = ArrayList<Below>(2)
        for ((text, style, light) in listOf(
            Triple(extras.latinOf(index), latin, LATIN_LIGHT),
            Triple(extras.translationOf(index), translation, TRANSLATION_LIGHT),
        )) {
            if (text.isNullOrBlank()) continue
            val small = measurer.measure(text, style, constraints = space)
            below += Below(small, top, light)
            top += small.size.height
        }
        return Sheet(main, below, Nyala.of(line, main, size))
    }

    /** Gambar kabur baris yang sama. Tulisannya disusun sendiri, supaya tidak dipakai dua utas sekaligus. */
    fun soft(line: LyricLine, extras: Extras, index: Int): Kabur? {
        val sheet = sheet(line, extras, index) ?: return null
        return Kabur.of(sheet.width, sheet.height, size) { canvas ->
            write(canvas, sheet.words, 1f)
            for (small in sheet.below) {
                canvas.save()
                canvas.translate(0f, small.top)
                write(canvas, small.text, small.light)
                canvas.restore()
            }
        }
    }

    private fun write(canvas: Canvas, text: TextLayoutResult, light: Float) =
        text.multiParagraph.paint(canvas, Color.White.copy(alpha = light))
}

/**
 * Lirik bertimer yang bergulir mengikuti lagu di [hub]. [shift] geseran waktunya dalam milidetik, positif
 * kalau liriknya lebih cepat. Menggulungnya dengan jari menghentikannya sebentar, dan mengetuk sebuah
 * baris memutar lagu dari sana. [foot] isi di bawah baris terakhir.
 */
@Composable
internal fun LyricRoll(
    hub: Hub,
    lyrics: Lyrics,
    extras: Extras,
    playing: Boolean,
    shift: Long,
    modifier: Modifier = Modifier,
    foot: @Composable () -> Unit,
) {
    val roll = remember(lyrics) { Roll() }
    val density = LocalDensity.current
    val measurer = rememberTextMeasurer(cacheSize = 0)
    var width by remember { mutableIntStateOf(0) }
    val setter = remember(measurer, density, width, extras.points) {
        val small = (extras.points * 0.66f).coerceAtLeast(13f).sp
        with(density) {
            Typesetter(
                measurer,
                (width - 2 * EDGE.roundToPx()).coerceAtLeast(0),
                extras.points.sp.toPx(),
                words = lettering(extras.points.sp, FontWeight.Bold),
                latin = lettering(small, FontWeight.Normal),
                translation = lettering(small, FontWeight.SemiBold),
            )
        }
    }
    LaunchedEffect(roll, setter, extras.latin, extras.translation) {
        if (width == 0) return@LaunchedEffect
        val sheets = withContext(Dispatchers.Default) {
            lyrics.lines.mapIndexed { index, line ->
                ensureActive()
                setter.sheet(line, extras, index)
            }
        }
        roll.fill(lyrics.lines, sheets, setter.size)
        // Selama digulung sendiri semua barisnya tajam, jadi gambar kaburnya belum diperlukan.
        snapshotFlow { if (roll.browsing) emptyList() else roll.shown }.collect { shown ->
            val lines = shown.filter { roll.rows[it].isWords }
            if (lines.isEmpty()) return@collect
            val near = lines.first() - AHEAD..lines.last() + AHEAD
            roll.rows.forEachIndexed { index, row ->
                val part = row.part as? Part.Words ?: return@forEachIndexed
                if (index !in near) {
                    row.soft = null
                } else if (row.soft == null) {
                    row.soft = withContext(Dispatchers.Default) { setter.soft(lyrics.lines[part.line], extras, part.line) }
                }
            }
        }
    }

    val scrolling = rememberScrollableState { roll.drag(it) }
    // Selama dijeda, letak lagunya hanya berubah kalau digeser.
    WhileShown(roll, hub) { hub.moment.collect { roll.wake.trySend(Unit) } }
    WhileShown(roll, hub, playing, shift) {
        val clock = SongClock()
        val still = coroutineContext[MotionDurationScale]?.scaleFactor == 0f
        while (true) {
            val wait = withFrameNanos { now ->
                val position = clock.read(hub.positionMs() + shift, now, playing)
                roll.step(now, position, playing, scrolling.isScrollInProgress, still)
            }
            when {
                wait == null -> roll.wake.receive()
                wait > 0 -> withTimeoutOrNull(wait) { roll.wake.receive() }
            }
        }
    }

    val ink = Warna.Kuat
    // Tulisan gelap di tema terang tidak bercahaya.
    val shines = ink.luminance() > 0.5f
    Box(
        modifier
            .onSizeChanged {
                width = it.width
                roll.resize(it.height)
            }
            .clipToBounds()
            .scrollable(scrolling, Orientation.Vertical),
    ) {
        for (index in roll.shown) {
            val row = roll.rows.getOrNull(index) ?: continue
            key(row) {
                when (val part = row.part) {
                    is Part.Words -> roll.sheets[part.line]?.let { sheet ->
                        val sung by remember { derivedStateOf { index in roll.lit } }
                        LineRow(roll, row, sheet, width, ink, shines, sung) {
                            hub.seekTo((roll.choose(index) - shift).coerceAtLeast(0))
                        }
                    }
                    is Part.Rest -> RestRow(roll, row, part, width, ink)
                    Part.End -> {}
                    Part.Foot -> Box(
                        Modifier
                            .graphicsLayer {
                                roll.moved
                                translationY = roll.top(row)
                                alpha = row.alpha
                            }
                            .onSizeChanged { roll.footed(it.height) },
                    ) { foot() }
                }
            }
        }
    }
}

/** Huruf lirik tanpa warna. Warnanya diberikan sewaktu menggambar. */
private fun lettering(size: TextUnit, weight: FontWeight) = TextStyle(fontFamily = Jakarta, fontSize = size, fontWeight = weight)

/** Menaruh baris [row] di tempatnya: sedikit lebih tinggi dari tulisannya, supaya mudah diketuk. */
private fun Modifier.placed(roll: Roll, row: RollRow, width: Int): Modifier = this
    .layout { measurable, _ ->
        val margin = (EDGE - INSET).roundToPx()
        val size = Constraints.fixed((width - 2 * margin).coerceAtLeast(0), (row.height + roll.gap).roundToInt())
        val placeable = measurable.measure(size)
        layout(placeable.width, placeable.height) { placeable.place(margin, 0) }
    }
    .graphicsLayer {
        roll.moved
        translationY = roll.top(row) - roll.gap / 2f
        alpha = row.alpha.coerceIn(0f, 1f)
        val scale = 1f - SMALLER * (1f - row.size.at)
        scaleX = scale
        scaleY = scale
        // Barisnya mengecil ke arah tepi kiri tulisannya.
        transformOrigin = TransformOrigin(if (size.width > 0f) INSET.toPx() / size.width else 0f, 0.5f)
        compositingStrategy = CompositingStrategy.ModulateAlpha
    }

@Composable
private fun LineRow(
    roll: Roll,
    row: RollRow,
    sheet: Sheet,
    width: Int,
    ink: Color,
    shines: Boolean,
    sung: Boolean,
    onClick: () -> Unit,
) {
    val paint = remember { Paint(Paint.FILTER_BITMAP_FLAG) }
    val spoken = remember(sheet) {
        AnnotatedString((listOf(sheet.words) + sheet.below.map { it.text }).joinToString("\n") { it.layoutInput.text.text })
    }
    Box(
        Modifier
            .placed(roll, row, width)
            .drawBehind { translate(INSET.toPx(), roll.gap / 2f) { words(roll, row, sheet, ink, shines, paint) } }
            .clip(RoundedCornerShape(12.dp))
            .clickable(onClickLabel = "Putar dari baris ini", onClick = onClick)
            .semantics {
                text = spoken
                selected = sung
            },
    )
}

/** Tiga titik di jeda tanpa vokal, yang terisi sedikit demi sedikit. */
@Composable
private fun RestRow(roll: Roll, row: RollRow, part: Part.Rest, width: Int, ink: Color) {
    Box(
        Modifier
            .placed(roll, row, width)
            .semantics { contentDescription = "Jeda tanpa vokal" }
            .drawBehind {
                val passed = (roll.position - row.at) / (part.until - row.at).coerceAtLeast(100L)
                val step = row.height
                for (dot in 0 until 3) {
                    val filled = (passed * 3f - dot).coerceIn(0f, 1f)
                    val center = Offset(INSET.toPx() + step * (0.15f + dot * 0.62f), size.height / 2f)
                    drawCircle(ink.copy(alpha = 0.28f + 0.72f * filled), radius = step * 0.15f, center = center)
                }
            },
    )
}

/** Menggambar tulisan baris [row] dengan kabur dan nyalanya sekarang. Kepekatan seluruh barisnya diatur lapisannya. */
private fun DrawScope.words(roll: Roll, row: RollRow, sheet: Sheet, ink: Color, shines: Boolean, paint: Paint) {
    row.drawn
    val soft = row.soft
    // Yang baru selesai dinyanyikan memudar dengan semua hurufnya menyala.
    val nyala = sheet.nyala?.takeIf { row.size.at > 0f }
    val front = nyala?.front(roll.position) ?: 0f
    val unsung = if (nyala != null) row.unsung else 1f
    if (nyala != null && soft != null && shines) glow(nyala, soft, front, row.size.at.coerceIn(0f, 1f), ink, sheet, paint)

    val blur = if (soft == null) 0f else row.blur.at.coerceIn(0f, Kabur.MOST)
    val level = blur.toInt()
    val between = blur - level
    // Lapisan yang lebih kabur digambar dulu. Kepekatannya dihitung supaya keduanya bersama-sama tetap
    // sepekat satu lapisan.
    val upper = 1f - between
    val lower = if (between > 0f) between / (1f - row.alpha * upper).coerceAtLeast(0.001f) else 0f
    val average = nyala?.average(front, unsung) ?: 1f
    val blurred = { which: Int, strength: Float ->
        paint.color = ink.copy(alpha = (strength * average).coerceIn(0f, 1f)).toArgb()
        drawIntoCanvas { soft?.draw(it.nativeCanvas, which, paint) }
    }
    if (lower > 0.004f) blurred(level + 1, lower)
    if (upper <= 0.004f) return
    if (level > 0) blurred(level, upper) else sharp(sheet, nyala, front, unsung, ink, upper)
}

/** Tulisannya sendiri. Huruf yang sudah dinyanyikan menyala, dan yang belum seterang [unsung]. */
private fun DrawScope.sharp(sheet: Sheet, nyala: Nyala?, front: Float, unsung: Float, ink: Color, strength: Float) {
    if (nyala == null) {
        drawText(sheet.words, ink.copy(alpha = strength))
    } else {
        val bright = ink.copy(alpha = strength)
        val dim = ink.copy(alpha = strength * unsung)
        for (strip in nyala.strips) {
            within(strip, nyala.strips.size, size.width) {
                when (nyala.whole(strip, front)) {
                    true -> drawText(sheet.words, bright)
                    false -> drawText(sheet.words, dim)
                    null -> {
                        val (from, to) = nyala.fading(strip, front)
                        val colors = if (from <= to) listOf(bright, dim) else listOf(dim, bright)
                        // Kepekatannya disebut, karena tanpa itu yang dipakai sisa dari gambar sebelumnya.
                        drawText(sheet.words, Brush.horizontalGradient(colors, minOf(from, to), maxOf(from, to)), alpha = 1f)
                    }
                }
            }
        }
    }
    for (small in sheet.below) drawText(small.text, ink.copy(alpha = strength * small.light), Offset(0f, small.top))
}

/** Menggambar hanya di [strip], kalau tulisannya dilipat menjadi beberapa baris. */
private inline fun DrawScope.within(strip: Strip, strips: Int, width: Float, draw: DrawScope.() -> Unit) {
    if (strips == 1) draw() else clipRect(-width, strip.top, 2f * width, strip.bottom) { draw() }
}

/** Cahaya di sekitar huruf yang dinyanyikan, paling terang di huruf yang sedang dilewati. */
private fun DrawScope.glow(nyala: Nyala, soft: Kabur, front: Float, strength: Float, ink: Color, sheet: Sheet, paint: Paint) {
    if (strength < 0.004f) return
    val far = size.width
    nyala.strips.forEachIndexed { index, strip ->
        val (from, to) = nyala.halo(strip, front)
        val stops = Nyala.HALO_STOPS
        val order = if (from <= to) stops.indices else stops.indices.reversed()
        val colors = IntArray(stops.size)
        val places = FloatArray(stops.size)
        for ((slot, stop) in order.withIndex()) {
            colors[slot] = ink.copy(alpha = (strength * nyala.glow(stops[stop], front)).coerceIn(0f, 1f)).toArgb()
            val along = (stops[stop] + Nyala.HALO_WIDE) / (2f * Nyala.HALO_WIDE)
            places[slot] = if (from <= to) along else 1f - along
        }
        paint.color = android.graphics.Color.WHITE
        paint.shader = soft.colors(minOf(from, to), maxOf(from, to), colors, places)
        val piece = { top: Float, bottom: Float, share: Float ->
            paint.alpha = (255f * share * share * (3f - 2f * share)).roundToInt()
            clipRect(-far, top, 2f * far, bottom) { drawIntoCanvas { soft.shade(it.nativeCanvas, paint) } }
        }
        // Lipatan pertama dan terakhir sampai ke tepi gambar kaburnya. Terjemahannya tidak ikut bercahaya.
        val first = index == 0
        val last = index == nyala.strips.lastIndex && sheet.below.isEmpty()
        val seam = nyala.size * SEAM
        val thick = 2f * seam / SEAM_STEPS
        piece(if (first) -far else strip.top + seam, if (last) far + sheet.height else strip.bottom - seam, 1f)
        repeat(SEAM_STEPS) { step ->
            val share = (step + 0.5f) / SEAM_STEPS
            val offset = step * thick - seam
            if (!first) piece(strip.top + offset, strip.top + offset + thick, share)
            if (!last) piece(strip.bottom + offset, strip.bottom + offset + thick, 1f - share)
        }
    }
    paint.shader = null
}
