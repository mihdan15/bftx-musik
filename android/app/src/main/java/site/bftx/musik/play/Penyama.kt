package site.bftx.musik.play

import androidx.media3.common.C
import androidx.media3.common.audio.AudioProcessor.AudioFormat
import androidx.media3.common.audio.AudioProcessor.StreamMetadata
import androidx.media3.common.audio.AudioProcessor.UnhandledAudioFormatException
import androidx.media3.common.audio.BaseAudioProcessor
import androidx.media3.common.util.UnstableApi
import java.nio.ByteBuffer
import kotlin.math.PI
import kotlin.math.hypot
import kotlin.math.pow
import kotlin.math.roundToInt
import kotlin.math.sqrt
import kotlin.math.tan

/** Penguatan tiap pita dalam dB, dan pengali suara supaya nada terkuatnya tidak melewati batas. */
class EqualizerSetting(wanted: FloatArray, bands: FloatArray) {
    /** Angka yang tidak wajar menjadi nol atau batas terdekat. Tambahan nol mengubah -0 menjadi 0. */
    val gains = FloatArray(bands.size) { band ->
        val gain = wanted.getOrElse(band) { 0f }
        if (gain.isNaN()) 0f else gain.coerceIn(-MAX_GAIN, MAX_GAIN) + 0f
    }

    /** Penguatan terbesar di seluruh rentang suara, sebagai pengali amplitudo. Paling kecil 1. */
    val peak: Float = EqualizerFilter.peak(bands, gains)
    val level: Float = 1f / peak

    private companion object {
        const val MAX_GAIN = 12f
    }
}

/**
 * Equalizer untuk satu aliran suara, dengan hitungan yang sama dengan crates/core/src/equalizer.rs:
 * tiap pita saringan variabel keadaan berbentuk lonceng selebar satu oktaf. Penguatannya didekatkan
 * sedikit demi sedikit, jadi menggeser pita selagi lagu berjalan tidak menimbulkan bunyi klik.
 */
class EqualizerFilter(bands: FloatArray, rate: Int, private val channels: Int, start: EqualizerSetting) {
    private val g = FloatArray(bands.size) { tuning(bands[it], rate.toFloat()) }
    private val current = start.gains.copyOf()
    private val a1 = FloatArray(bands.size)
    private val a2 = FloatArray(bands.size)
    private val a3 = FloatArray(bands.size)
    private val mix = FloatArray(bands.size)

    /** Dua ingatan untuk tiap pita dan kanal. */
    private val memory = FloatArray(2 * bands.size * channels)
    private var level = start.level

    init {
        for (band in bands.indices) coefficients(band)
    }

    /** Semua pita sudah nol dan akan tetap nol: sampel boleh lewat tanpa diolah. */
    fun idle(target: EqualizerSetting): Boolean =
        level == 1f && target.level == 1f && current.all { it == 0f } && target.gains.all { it == 0f }

    /** Melupakan suara sebelumnya. */
    fun clear() = memory.fill(0f)

    /** Mengolah [count] sampel pertama di [samples], berselang-seling per kanal, menuju setelan [target]. */
    fun process(samples: FloatArray, count: Int, target: EqualizerSetting) {
        var from = 0
        while (from < count) {
            val settled = level == target.level && current.contentEquals(target.gains)
            val to = if (settled) count else minOf(count, from + STEP_FRAMES * channels)
            run(samples, from, to)
            if (!settled) step(target)
            from = to
        }
    }

    private fun run(samples: FloatArray, from: Int, to: Int) {
        for (band in g.indices) {
            val a1 = a1[band]
            val a2 = a2[band]
            val a3 = a3[band]
            val mix = mix[band]
            for (channel in 0 until channels) {
                val slot = 2 * (band * channels + channel)
                var m0 = memory[slot]
                var m1 = memory[slot + 1]
                var index = from + channel
                while (index < to) {
                    val input = samples[index]
                    val rest = input - m1
                    val middle = a1 * m0 + a2 * rest
                    val low = m1 + a2 * m0 + a3 * rest
                    m0 = 2f * middle - m0
                    m1 = 2f * low - m1
                    samples[index] = input + mix * middle
                    index += channels
                }
                memory[slot] = m0
                memory[slot + 1] = m1
            }
        }
        if (level != 1f) for (index in from until to) samples[index] *= level
    }

    /** Mendekatkan penguatan dan pengali suara ke [target], satu langkah kecil. */
    private fun step(target: EqualizerSetting) {
        for (band in current.indices) {
            val missing = target.gains[band] - current[band]
            if (missing != 0f) {
                current[band] += missing.coerceIn(-STEP_DB, STEP_DB)
                coefficients(band)
            }
        }
        level += (target.level - level).coerceIn(-STEP_LEVEL, STEP_LEVEL)
    }

    private fun coefficients(band: Int) {
        // Pita yang dilewati tidak boleh mengubah suara.
        val amplitude = amplitude(if (g[band] == 0f) 0f else current[band])
        val k = 1f / (Q * amplitude)
        a1[band] = 1f / (1f + g[band] * (g[band] + k))
        a2[band] = g[band] * a1[band]
        a3[band] = g[band] * a2[band]
        mix[band] = k * (amplitude * amplitude - 1f)
    }

    companion object {
        /** Lebar pita satu oktaf. */
        private val Q = sqrt(2f)

        /** Penguatan berubah paling banyak sekian dB per langkah, dan pengali suara sekian per langkah. */
        private const val STEP_DB = 0.03f
        private const val STEP_LEVEL = 0.002f

        /** Banyaknya sampel per kanal di antara dua langkah. */
        private const val STEP_FRAMES = 4

        /** Pita yang frekuensinya terlalu dekat dengan batas laju sampel dilewati. */
        private const val HIGHEST = 0.45f

        private fun tuning(hz: Float, rate: Float): Float = if (hz > rate * HIGHEST) 0f else tan(PI.toFloat() * hz / rate)

        private fun amplitude(gain: Float): Float = 10f.pow(gain / 40f)

        /** Pengali amplitudo satu pita pada frekuensi [hz]. */
        private fun response(center: Float, gain: Float, hz: Float, rate: Float): Float {
            val g = tuning(center, rate)
            if (g == 0f) return 1f
            val amplitude = amplitude(gain)
            val w = tan(PI.toFloat() * hz / rate) / g
            val edge = 1f - w * w
            return hypot(edge, w * amplitude / Q) / hypot(edge, w / (amplitude * Q))
        }

        fun peak(bands: FloatArray, gains: FloatArray): Float {
            val rate = 48_000f
            // Delapan titik per oktaf, dari 20 Hz sampai 20 kHz.
            return (0 until 80).maxOf { index ->
                val hz = 20f * 2f.pow(index / 8f)
                bands.indices.fold(1f) { all, band -> all * response(bands[band], gains[band], hz, rate) }
            }.coerceAtLeast(1f)
        }
    }
}

/**
 * Equalizer di jalur suara Media3. Selalu terpasang supaya bisa dinyalakan selagi lagu berjalan,
 * dan selama semua pitanya nol sampelnya disalin tanpa diolah.
 */
@UnstableApi
class Penyama(private val bands: FloatArray) : BaseAudioProcessor() {
    /** Diganti utuh dari utas utama, dibaca utas suara. */
    @Volatile
    private var target = EqualizerSetting(FloatArray(bands.size), bands)
    private var filter: EqualizerFilter? = null
    private var filterFor = AudioFormat.NOT_SET
    private var samples = FloatArray(0)

    /** Penguatan terbesar setelan sekarang. Suara dipelankan sebesar ini supaya tidak pecah. */
    val peak: Float get() = target.peak

    fun set(gains: FloatArray) {
        target = EqualizerSetting(gains, bands)
    }

    override fun onConfigure(inputAudioFormat: AudioFormat): AudioFormat {
        if (inputAudioFormat.encoding != C.ENCODING_PCM_16BIT && inputAudioFormat.encoding != C.ENCODING_PCM_FLOAT) {
            throw UnhandledAudioFormatException(inputAudioFormat)
        }
        return inputAudioFormat
    }

    override fun onFlush(streamMetadata: StreamMetadata) {
        val format = inputAudioFormat
        val same = format.sampleRate == filterFor.sampleRate && format.channelCount == filterFor.channelCount
        // Lagu berikutnya dengan format yang sama meneruskan saringannya, jadi sambungannya mulus.
        if (filter == null || !same) {
            filter = if (format == AudioFormat.NOT_SET) {
                null
            } else {
                EqualizerFilter(bands, format.sampleRate, format.channelCount, target)
            }
            filterFor = format
        }
    }

    override fun onReset() {
        filter = null
        filterFor = AudioFormat.NOT_SET
        samples = FloatArray(0)
    }

    override fun queueInput(inputBuffer: ByteBuffer) {
        val size = inputBuffer.remaining()
        if (size == 0) return
        val output = replaceOutputBuffer(size)
        val filter = filter
        val target = target
        if (filter == null || filter.idle(target)) {
            filter?.clear()
            output.put(inputBuffer)
        } else if (inputAudioFormat.encoding == C.ENCODING_PCM_FLOAT) {
            val count = size / 4
            read(count) { inputBuffer.getFloat(inputBuffer.position() + 4 * it) }
            filter.process(samples, count, target)
            for (index in 0 until count) output.putFloat(samples[index])
        } else {
            val count = size / 2
            read(count) { inputBuffer.getShort(inputBuffer.position() + 2 * it) / 32768f }
            filter.process(samples, count, target)
            for (index in 0 until count) {
                output.putShort((samples[index] * 32768f).roundToInt().coerceIn(-32768, 32767).toShort())
            }
        }
        inputBuffer.position(inputBuffer.limit())
        output.flip()
    }

    private inline fun read(count: Int, sample: (Int) -> Float) {
        if (samples.size < count) samples = FloatArray(count)
        for (index in 0 until count) samples[index] = sample(index)
    }
}
