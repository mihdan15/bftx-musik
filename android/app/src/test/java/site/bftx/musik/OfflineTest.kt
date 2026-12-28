package site.bftx.musik

import java.io.ByteArrayOutputStream
import java.io.File
import java.io.IOException
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertThrows
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import site.bftx.musik.data.Kept
import site.bftx.musik.data.LockedSong
import site.bftx.musik.data.OfflineList
import site.bftx.musik.data.Song
import site.bftx.musik.ui.Images

/** Daftar lagu offline, dan berkas terkunci yang ditulis mesin. Isinya karangan. */
class OfflineTest {
    @get:Rule
    val folder = TemporaryFolder()

    private val key = ByteArray(32) { 7 }

    /** `contoh.lagu` ditulis uji di crates/core/src/offline.rs, dengan lima potongan seperti ini. */
    private fun sample(): File = folder.newFile().apply {
        writeBytes(checkNotNull(OfflineTest::class.java.getResourceAsStream("/contoh.lagu")).use { it.readBytes() })
    }

    private fun segment(index: Int): ByteArray =
        "ID3".toByteArray() + byteArrayOf(4, 0, 0, 0, 0, 0, 0, 0xFF.toByte(), 0xF1.toByte()) +
            ByteArray(30_000 + 700 * index) { (it * 31 + index * 7).toByte() }

    private val audio: ByteArray = ByteArrayOutputStream().also { out -> repeat(5) { out.write(segment(it)) } }.toByteArray()

    private fun LockedSong.all(from: Long, step: Int): ByteArray {
        val out = ByteArrayOutputStream()
        val buffer = ByteArray(step)
        var at = from
        while (true) {
            val count = read(at, buffer, 0, step)
            if (count <= 0) return out.toByteArray()
            out.write(buffer, 0, count)
            at += count
        }
    }

    @Test
    fun songsLockedByTheEngineAreRead() {
        LockedSong(sample(), key).use { song ->
            assertEquals(listOf(5_000_000L, 5_000_000L, 4_992_290L, 5_015_510L, 2_500_000L), song.segments.map { it.lengthUs })
            assertEquals(audio.size.toLong(), song.size)
            assertEquals(-7.12, song.loudness!!, 1e-9)
            for ((index, part) in song.segments.withIndex()) {
                val bytes = ByteArray(part.size.toInt())
                var done = 0
                while (done < bytes.size) done += song.read(part.from + done, bytes, done, minOf(8192, bytes.size - done))
                assertArrayEquals("potongan $index", segment(index), bytes)
            }
            // Dari mana saja, juga mundur dan melewati batas bagian yang dikunci.
            for (from in listOf(150_000, 65_000, 131_071, 0, audio.size - 1)) {
                assertArrayEquals("mulai $from", audio.copyOfRange(from, audio.size), song.all(from.toLong(), 50_000))
            }
            assertEquals(0, song.read(song.size, ByteArray(4), 0, 4))
        }
    }

    @Test
    fun songsWithAnotherKeyOrChangedAreRefused() {
        assertThrows(IOException::class.java) { LockedSong(sample(), ByteArray(32) { 8 }) }
        val changed = sample().apply { writeBytes(readBytes().also { it[100_000] = (it[100_000] + 1).toByte() }) }
        LockedSong(changed, key).use { song ->
            assertThrows("bagian yang berubah", IOException::class.java) { song.all(0, 4096) }
        }
        val cut = sample().apply { writeBytes(readBytes().copyOf(90_000)) }
        LockedSong(cut, key).use { song -> assertThrows(IOException::class.java) { song.all(0, 4096) } }
        assertThrows(IOException::class.java) { LockedSong(folder.newFile().apply { writeText("bukan lagu yang dikunci") }, key) }
        assertThrows(IOException::class.java) { LockedSong(folder.newFile(), key) }
    }

    private fun song(id: String) = Song(id, "Lagu $id", emptyList(), null, 180, null, false)

    @Test
    fun songsAreKeptInTheOrderTheyWereAsked() {
        var list = listOf("satu", "dua", "dua", "tiga").fold(OfflineList()) { list, id -> list.asked(song(id)) }
        assertEquals(listOf("tiga", "dua", "satu"), list.songs.map { it.id })
        assertEquals("satu", list.next?.id)
        assertFalse(list.hasSongs)
        list = list.copy(saving = "satu")
        assertEquals(listOf(Kept.SAVING, Kept.WAITING, Kept.NO), listOf("satu", "dua", "lain").map(list::of))
        list = list.copy(saving = null).kept("satu")
        assertEquals(Kept.YES, list.of("satu"))
        assertEquals("dua", list.next?.id)
        assertTrue(list.hasSongs)

        assertEquals(listOf("satu"), list.settled().songs.map { it.id })
        assertNull(list.settled().next)
        val stopped = list.copy(saving = "dua").without("dua")
        assertEquals(listOf("tiga", "satu"), stopped.songs.map { it.id })
        assertEquals(listOf("tiga"), stopped.waiting)
        assertNull(stopped.saving)
    }

    @Test
    fun sizesOfOnePictureShareAName() {
        val cover = "https://lh3.googleusercontent.com/abc=w120-h120-l90-rj"
        for (pixels in listOf(60, 544, 1024)) assertEquals(Images.nameOf(cover), Images.nameOf(Images.sized(cover, pixels)))
        assertNotEquals(Images.nameOf(cover), Images.nameOf("https://lh3.googleusercontent.com/abd=w120-h120-l90-rj"))
        val video = "https://i.ytimg.com/vi/abcdefghijk/hqdefault.jpg?sqp=-oaymwEWCJADEOEB&rs=AMzJL3k"
        for (address in Images.addresses(video, 1024)) assertEquals(Images.nameOf(video), Images.nameOf(address))
        assertEquals(120, Images.sideOf(cover))
        assertEquals(88, Images.sideOf("https://yt3.ggpht.com/abc=s88-c-k"))
        assertNull(Images.sideOf(video))
        assertNull(Images.sideOf("https://lh3.googleusercontent.com/abc"))
    }
}
