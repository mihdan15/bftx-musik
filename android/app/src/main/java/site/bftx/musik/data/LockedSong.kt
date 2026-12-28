package site.bftx.musik.data

import java.io.Closeable
import java.io.File
import java.io.IOException
import java.io.RandomAccessFile
import java.nio.ByteBuffer
import java.security.GeneralSecurityException
import javax.crypto.Cipher
import javax.crypto.spec.GCMParameterSpec
import javax.crypto.spec.SecretKeySpec
import org.json.JSONException
import org.json.JSONObject

/**
 * Lagu offline yang dikunci mesin, dengan susunan yang ditulis di `crates/core/src/offline.rs`. Bagian mana
 * pun bisa dibaca tanpa membuka yang lain, jadi pemutar bisa melompat. Dipakai dari satu utas.
 */
class LockedSong(file: File, key: ByteArray) : Closeable {
    /** Satu potongan HLS: panjangnya, dan letaknya di audionya. */
    class Segment(val lengthUs: Long, val from: Long, val size: Long)

    private val input = RandomAccessFile(file, "r")
    private val secret = SecretKeySpec(key, "AES")
    private val cipher = Cipher.getInstance(AES_GCM)
    private val header = ByteArray(HEADER)

    /** Isi berkas yang sudah dibuka: bagian ke-[opened]. */
    private var plain = ByteArray(0)
    private var opened = -1L

    /** Panjang seluruh isinya, dan awal audionya di sana. */
    private val length: Long
    private val start: Long

    /** Selisih kenyaringannya terhadap acuan YouTube dalam dB, kalau diketahui. */
    val loudness: Double?

    /** Potongan-potongannya. Kosong kalau audionya satu berkas MP4. */
    val segments: List<Segment>

    /** Banyaknya byte audio. */
    val size: Long get() = length - start

    init {
        try {
            input.readFully(header)
            if (!header.copyOf(MAGIC.size).contentEquals(MAGIC)) throw IOException("bukan lagu aplikasi ini")
            length = ByteBuffer.wrap(header).getLong(MAGIC.size)
            val front = readAll(0, 4)
            val listed = ByteBuffer.wrap(front).int
            if (listed !in 0..MAX_LIST) throw IOException("daftarnya tidak dikenal")
            start = 4L + listed
            val list = JSONObject(String(readAll(4, listed), Charsets.UTF_8))
            loudness = if (list.isNull("loudness")) null else list.getInt("loudness") / 100.0
            val parts = list.getJSONArray("segments")
            var at = 0L
            segments = (0 until parts.length()).map { index ->
                val part = parts.getJSONArray(index)
                Segment(part.getLong(0), at, part.getLong(1)).also { at += it.size }
            }
            if (segments.isNotEmpty() && at != size) throw IOException("audionya terpotong")
        } catch (error: Exception) {
            input.close()
            throw if (error is JSONException) IOException("daftarnya tidak terbaca", error) else error
        }
    }

    /** Membaca audio mulai dari byte ke-[at], paling banyak [count] byte. Mengembalikan jumlahnya. */
    fun read(at: Long, target: ByteArray, offset: Int, count: Int): Int = readPlain(start + at, target, offset, count)

    override fun close() = input.close()

    private fun readAll(at: Long, count: Int): ByteArray {
        val bytes = ByteArray(count)
        var done = 0
        while (done < count) {
            val read = readPlain(at + done, bytes, done, count - done)
            if (read <= 0) throw IOException("isinya terpotong")
            done += read
        }
        return bytes
    }

    private fun readPlain(at: Long, target: ByteArray, offset: Int, count: Int): Int {
        if (at >= length) return 0
        val part = at / PART
        if (part != opened) open(part)
        val from = (at % PART).toInt()
        val size = minOf(count, plain.size - from)
        plain.copyInto(target, offset, from, from + size)
        return size
    }

    private fun open(part: Long) {
        val sealed = ByteArray(minOf(PART.toLong(), length - part * PART).toInt() + TAG_BITS / 8)
        input.seek(HEADER + part * (PART + TAG_BITS / 8))
        input.readFully(sealed)
        val nonce = ByteBuffer.allocate(12).put(header, 12, 8).putInt(part.toInt()).array()
        plain = try {
            cipher.init(Cipher.DECRYPT_MODE, secret, GCMParameterSpec(TAG_BITS, nonce))
            cipher.updateAAD(header)
            cipher.doFinal(sealed)
        } catch (error: GeneralSecurityException) {
            throw IOException("isinya berubah atau kuncinya lain", error)
        }
        opened = part
    }

    private companion object {
        val MAGIC = "BMO1".toByteArray()
        const val HEADER = 20
        const val PART = 64 * 1024

        /** Daftar potongan terpanjang yang masuk akal. */
        const val MAX_LIST = 1 shl 20
    }
}
