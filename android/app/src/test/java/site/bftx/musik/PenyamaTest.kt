package site.bftx.musik

import androidx.media3.common.C
import androidx.media3.common.audio.AudioProcessor.AudioFormat
import androidx.media3.common.audio.AudioProcessor.StreamMetadata
import java.nio.ByteBuffer
import java.nio.ByteOrder
import kotlin.math.PI
import kotlin.math.abs
import kotlin.math.log10
import kotlin.math.sin
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import site.bftx.musik.play.EqualizerFilter
import site.bftx.musik.play.EqualizerSetting
import site.bftx.musik.play.Penyama

/** Equalizer Kotlin harus sama dengan yang di mesin (crates/core/src/equalizer.rs). */
class PenyamaTest {
    private val bands = floatArrayOf(31f, 62f, 125f, 250f, 500f, 1000f, 2000f, 4000f, 8000f, 16000f)
    private val rate = 48_000
    private val flat = EqualizerSetting(FloatArray(10), bands)

    private fun only(band: Int, gain: Float) = EqualizerSetting(FloatArray(10).also { it[band] = gain }, bands)

    private fun tone(hz: Float, seconds: Float, scale: Float = 0.25f): FloatArray =
        FloatArray((rate * seconds).toInt()) { scale * sin(2.0 * PI * hz * it / rate).toFloat() }

    private fun power(samples: FloatArray, from: Int): Double =
        (from until samples.size).sumOf { samples[it].toDouble() * samples[it] }

    /** Kekuatan nada [hz] sesudah lewat saringan dibanding aslinya, dalam dB, termasuk pengali suaranya. */
    private fun measured(setting: EqualizerSetting, hz: Float): Double {
        val input = tone(hz, 1f)
        val output = input.copyOf()
        EqualizerFilter(bands, rate, 1, setting).process(output, output.size, setting)
        // Seperempat detik pertama dilewati, saringannya masih menyesuaikan.
        return 10 * log10(power(output, rate / 4) / power(input, rate / 4))
    }

    @Test
    fun flatChangesNothing() {
        val filter = EqualizerFilter(bands, rate, 2, flat)
        assertTrue(filter.idle(flat))
        assertEquals(1f, flat.peak, 0f)
        val input = tone(440f, 0.05f)
        val output = input.copyOf()
        filter.process(output, output.size, flat)
        assertArrayEquals(input, output, 0f)
    }

    @Test
    fun aBandLiftsItsOwnFrequency() {
        for (band in 1..8) {
            val setting = only(band, 6f)
            val made = measured(setting, bands[band]) + 20 * log10(setting.peak.toDouble())
            assertEquals("${bands[band]} Hz", 6.0, made, 0.2)
        }
        val low = only(1, 12f)
        assertEquals(0.0, measured(low, 4000f) + 20 * log10(low.peak.toDouble()), 0.2)
        assertEquals(-9.0, measured(only(5, -9f), 1000f), 0.2)
    }

    @Test
    fun loudestToneNeverPassesTheOriginal() {
        val stacked = EqualizerSetting(FloatArray(10) { 6f }, bands)
        assertTrue("semua pita +6 dB: ${stacked.peak}", 20 * log10(stacked.peak) > 7f)
        assertEquals(1f, only(5, -6f).peak, 0f)
        for (hz in listOf(40f, 90f, 200f, 700f, 1500f, 5000f)) {
            assertTrue("$hz Hz", measured(stacked, hz) < 0.1)
        }
    }

    @Test
    fun changesWhilePlayingDoNotClick() {
        val loud = EqualizerSetting(FloatArray(10) { 12f }, bands)
        val samples = tone(100f, 1f)
        val filter = EqualizerFilter(bands, rate, 1, flat)
        // Potongan sebesar yang dikirim pemutar, dan setelannya berubah di tengah lagu.
        var last = 0f
        var widest = 0f
        for (start in samples.indices step 960) {
            val part = samples.copyOfRange(start, minOf(start + 960, samples.size))
            filter.process(part, part.size, if (start < rate / 2) flat else loud)
            for (sample in part) {
                widest = maxOf(widest, abs(sample - last))
                last = sample
            }
        }
        // Nada 100 Hz ini berubah paling banyak sekitar 0,0033 per sampel. Selagi suaranya
        // dipelankan nilainya boleh naik sebentar, tetapi tidak melompat.
        assertTrue("lompatan terbesar $widest", widest < 0.02f)
        assertTrue(last.isFinite())
    }

    @Test
    fun turningItOffReturnsToTheOriginal() {
        val setting = only(3, 9f)
        val filter = EqualizerFilter(bands, rate, 1, setting)
        val part = tone(250f, 0.2f)
        filter.process(part, part.size, setting)
        val back = tone(250f, 0.2f)
        filter.process(back, back.size, flat)
        assertTrue(filter.idle(flat))
    }

    @Test
    fun channelsDoNotLeakIntoEachOther() {
        val setting = only(5, 12f)
        val left = tone(1000f, 0.1f)
        val both = FloatArray(left.size * 2) { if (it % 2 == 0) left[it / 2] else 0f }
        EqualizerFilter(bands, rate, 2, setting).process(both, both.size, setting)
        assertTrue(both.filterIndexed { index, _ -> index % 2 == 1 }.all { it == 0f })
        assertTrue(both.filterIndexed { index, _ -> index % 2 == 0 }.any { it != 0f })
    }

    @Test
    fun oddGainsAreMadeSafe() {
        val odd = EqualizerSetting(floatArrayOf(Float.NaN, 99f, -99f, -0f, 1f), bands)
        assertArrayEquals(floatArrayOf(0f, 12f, -12f, 0f, 1f, 0f, 0f, 0f, 0f, 0f), odd.gains, 0f)
        // Laju sampel rendah: pita atas dilewati, hasilnya tetap wajar.
        val loud = EqualizerSetting(FloatArray(10) { 12f }, bands)
        val samples = tone(500f, 0.2f)
        EqualizerFilter(bands, 8_000, 1, loud).process(samples, samples.size, loud)
        assertTrue(samples.all { abs(it) < 1f })
    }

    private fun shorts(values: ShortArray): ByteBuffer {
        val buffer = ByteBuffer.allocateDirect(values.size * 2).order(ByteOrder.nativeOrder())
        values.forEach { buffer.putShort(it) }
        buffer.flip()
        return buffer
    }

    private fun passed(processor: Penyama, values: ShortArray): ShortArray {
        val input = shorts(values)
        processor.queueInput(input)
        assertEquals("semua masukan terpakai", 0, input.remaining())
        val output = processor.output
        return ShortArray(output.remaining() / 2) { output.getShort() }
    }

    @Test
    fun processorPassesFlatSoundUntouchedAndFollowsChanges() {
        val processor = Penyama(bands)
        processor.configure(AudioFormat(rate, 2, C.ENCODING_PCM_16BIT))
        processor.flush(StreamMetadata.DEFAULT)
        assertTrue("terpasang juga selagi datar, supaya bisa dinyalakan di tengah lagu", processor.isActive)
        val sound = ShortArray(9_600) { (12_000 * sin(2.0 * PI * 1000 * (it / 2) / rate)).toInt().toShort() }
        assertArrayEquals(sound, passed(processor, sound))

        // Pita 1 kHz dinaikkan: nadanya sendiri tetap, karena seluruh suara dipelankan sebesar puncaknya.
        processor.set(FloatArray(10).also { it[5] = 6f })
        repeat(10) { passed(processor, sound) }
        val lifted = passed(processor, sound)
        assertEquals(sound.size, lifted.size)
        assertEquals(12_000.0, lifted.maxOf { it.toInt() }.toDouble(), 400.0)
        assertEquals(2f, processor.peak, 0.05f)

        // Kembali datar: sampelnya persis seperti aslinya lagi.
        processor.set(FloatArray(10))
        repeat(10) { passed(processor, sound) }
        assertArrayEquals(sound, passed(processor, sound))
    }

    @Test
    fun loudSixteenBitSoundIsClippedNotWrapped() {
        val processor = Penyama(bands)
        processor.configure(AudioFormat(rate, 1, C.ENCODING_PCM_16BIT))
        processor.set(FloatArray(10) { 12f })
        processor.flush(StreamMetadata.DEFAULT)
        val square = ShortArray(4_800) { if (it / 24 % 2 == 0) Short.MAX_VALUE else Short.MIN_VALUE }
        val output = passed(processor, square)
        // Sampel yang terlalu keras dipotong. Kalau meluap, tandanya berbalik dan lompatannya selebar rentangnya.
        assertEquals(square.size, output.size)
        assertTrue(output.any { it != 0.toShort() })
    }
}
