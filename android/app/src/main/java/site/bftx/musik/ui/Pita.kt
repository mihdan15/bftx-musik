package site.bftx.musik.ui

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.gestures.detectVerticalDragGestures
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.semantics.ProgressBarRangeInfo
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.disabled
import androidx.compose.ui.semantics.progressBarRangeInfo
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.setProgress
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import kotlin.math.abs
import kotlin.math.roundToInt

/** Penguatan sebagai teks: `+3`, `-2,5`, atau `0`. */
fun decibels(gain: Float): String {
    val tenths = (gain * 10).roundToInt()
    val sign = if (tenths > 0) "+" else if (tenths < 0) "-" else ""
    val whole = abs(tenths) / 10
    val part = abs(tenths) % 10
    return if (part == 0) "$sign$whole" else "$sign$whole,$part"
}

/** Nama pendek pita, supaya sepuluh pita muat bersebelahan: `500` atau `16k`. */
fun bandLabel(hz: Float): String = if (hz >= 1000) "${(hz / 1000).roundToInt()}k" else "${hz.roundToInt()}"

/** Dibulatkan ke setengah dB, supaya nol mudah dicapai. */
fun halfStep(gain: Float, limit: Float): Float = ((gain * 2).roundToInt() / 2f).coerceIn(-limit, limit)

/** Pita-pita equalizer bersebelahan. [onChange] menerima nomor pita dan penguatannya yang baru. */
@Composable
fun Faders(
    bands: List<Float>,
    gains: List<Float>,
    limit: Float,
    enabled: Boolean,
    modifier: Modifier = Modifier,
    onChange: (Int, Float) -> Unit,
) {
    Row(modifier.fillMaxWidth().height(236.dp).padding(horizontal = 6.dp, vertical = 12.dp)) {
        bands.forEachIndexed { band, hz ->
            Fader(hz, gains.getOrElse(band) { 0f }, limit, enabled, Modifier.weight(1f)) { onChange(band, it) }
        }
    }
}

/**
 * Satu pita equalizer. Nilainya berubah sejauh jarinya bergeser, jadi menyentuhnya saja tidak
 * mengubah apa-apa. Ketuk dua kali mengembalikannya ke nol.
 */
@Composable
private fun Fader(hz: Float, value: Float, limit: Float, enabled: Boolean, modifier: Modifier, onChange: (Float) -> Unit) {
    val now by rememberUpdatedState(value)
    val change by rememberUpdatedState(onChange)
    val name = if (hz >= 1000) "${(hz / 1000).roundToInt()} kHz" else "${hz.roundToInt()} Hz"
    val rail = Warna.Kuat.copy(alpha = 0.16f)
    val middle = Warna.Kuat.copy(alpha = 0.28f)
    val fill = if (enabled) Warna.Aksen else Warna.Samar.copy(alpha = 0.5f)
    val knob = when {
        !enabled -> Warna.Samar
        LocalPalet.current.dark -> Warna.Kuat
        else -> Warna.Aksen
    }
    val small = { color: androidx.compose.ui.graphics.Color -> TextStyle(fontFamily = Mono, fontSize = 11.sp, color = color) }
    Column(modifier, horizontalAlignment = Alignment.CenterHorizontally) {
        Text(decibels(value), style = small(if (enabled) Warna.Teks else Warna.Samar), maxLines = 1, softWrap = false)
        Canvas(
            Modifier
                .weight(1f)
                .fillMaxWidth()
                .padding(vertical = 4.dp)
                .semantics {
                    contentDescription = name
                    stateDescription = "${decibels(value)} dB"
                    progressBarRangeInfo = ProgressBarRangeInfo(value, -limit..limit, steps = (limit * 4).toInt() - 1)
                    if (enabled) {
                        setProgress { target ->
                            change(halfStep(target, limit))
                            true
                        }
                    } else {
                        disabled()
                    }
                }
                .pointerInput(enabled) { if (enabled) detectTapGestures(onDoubleTap = { change(0f) }) }
                .pointerInput(enabled, limit) {
                    if (!enabled) return@pointerInput
                    var raw = 0f
                    detectVerticalDragGestures(onDragStart = { raw = now }) { input, by ->
                        input.consume()
                        val half = (size.height / 2f - KNOB.toPx()).coerceAtLeast(1f)
                        raw = (raw - by / half * limit).coerceIn(-limit, limit)
                        val next = halfStep(raw, limit)
                        if (next != now) change(next)
                    }
                },
        ) {
            val radius = KNOB.toPx()
            val half = size.height / 2f - radius
            val x = size.width / 2f
            val y = size.height / 2f - value / limit * half
            val width = 4.dp.toPx()
            val round = CornerRadius(width / 2f)
            drawRoundRect(rail, Offset(x - width / 2f, radius), Size(width, 2f * half), round)
            drawLine(middle, Offset(x - 7.dp.toPx(), size.height / 2f), Offset(x + 7.dp.toPx(), size.height / 2f), 1.dp.toPx())
            val from = minOf(y, size.height / 2f)
            drawRoundRect(fill, Offset(x - width / 2f, from), Size(width, abs(y - size.height / 2f)), round)
            drawCircle(knob, radius, Offset(x, y))
        }
        Text(bandLabel(hz), style = small(Warna.Redup), maxLines = 1, softWrap = false)
    }
}

/** Jari-jari pegangan pita. */
private val KNOB = 8.dp
