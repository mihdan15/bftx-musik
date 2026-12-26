package site.bftx.musik

import kotlin.math.abs
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import site.bftx.musik.data.LyricLine
import site.bftx.musik.ui.Look
import site.bftx.musik.ui.Nyala
import site.bftx.musik.ui.PULL
import site.bftx.musik.ui.Part
import site.bftx.musik.ui.Roll
import site.bftx.musik.ui.RollRow
import site.bftx.musik.ui.SUNG
import site.bftx.musik.ui.SongClock
import site.bftx.musik.ui.Spring
import site.bftx.musik.ui.Step
import site.bftx.musik.ui.Strip
import site.bftx.musik.ui.UNSUNG
import site.bftx.musik.ui.WAITING
import site.bftx.musik.ui.away
import site.bftx.musik.ui.current
import site.bftx.musik.ui.edgeLight
import site.bftx.musik.ui.rollRows
import site.bftx.musik.ui.sounding
import site.bftx.musik.ui.together

/** Gerak gulungan lirik dan nyala hurufnya, seperti uji versi desktop di roll.rs dan sing.rs. Liriknya karangan. */
class GulunganTest {
    private fun line(seconds: Double, text: String, until: Double? = null) =
        LyricLine((seconds * 1000).toLong(), text, until = until?.let { (it * 1000).toLong() })

    private fun parts(rows: List<RollRow>) = rows.map { it.part }

    @Test
    fun longSilenceBecomesARestAndShortSilenceOnlySpace() {
        val rows = rollRows(
            listOf(line(9.0, "satu"), line(12.0, ""), line(13.5, "dua"), line(20.0, ""), line(31.0, "tiga"), line(35.0, "")),
        )
        assertEquals(
            "sebelum baris pertama dan di jeda sebelas detik ada titik-titiknya",
            listOf(Part.Rest(9_000), Part.Words(0), Part.Words(2), Part.Rest(31_000), Part.Words(4), Part.End, Part.Foot),
            parts(rows),
        )
        assertEquals(listOf(false, false, true, false, true, false), rows.dropLast(1).map { it.apart })
        assertEquals("jedanya mulai di baris kosongnya", 20_000L, rows[3].at)
        // Lagu yang langsung mulai, dan lirik yang tidak punya kata-kata.
        assertEquals(listOf(Part.Words(0), Part.Foot), parts(rollRows(listOf(line(1.0, "satu")))))
        assertTrue(rollRows(listOf(line(1.0, ""), line(8.0, " "))).isEmpty())
    }

    @Test
    fun linesThatStartTogetherAreSungTogether() {
        val rows = rollRows(listOf(line(1.0, "a"), line(3.0, "b"), line(3.0, "c"), line(5.0, "d")))
        assertEquals(-1, rows.current(500f))
        assertEquals(0, rows.current(1_000f))
        assertEquals(2, rows.current(4_900f))
        assertEquals("isi di bawahnya tidak pernah dinyanyikan", 3, rows.current(9e9f))
        assertEquals(1..2, rows.together(2))
        assertEquals(0..0, rows.together(0))
        assertEquals("di kedua sisinya", listOf(1, 1), listOf(0, 3).map { rows.away(it, 1..2) })
    }

    @Test
    fun aLineStaysLitUntilItIsFinished() {
        // Baris kedua mulai sebelum baris pertama selesai.
        val rows = rollRows(listOf(line(1.0, "satu", 4.0), line(3.0, "dua", 5.0), line(6.0, "tiga", 8.0)))
        assertEquals(0..1, rows.sounding(1, 3_500f))
        assertEquals(1..1, rows.sounding(1, 4_200f))
        assertEquals(2..2, rows.sounding(2, 5_900f))
    }

    @Test
    fun distanceCountsOnlyTheLines() {
        val rows = rollRows(listOf(line(6.0, "satu"), line(8.0, ""), line(20.0, "dua"), line(22.0, "tiga"), line(24.0, "")))
        val from = { lit: IntRange -> listOf(1, 3, 4).map { rows.away(it, lit) } }
        assertEquals("belum ada yang dinyanyikan", listOf(1, 2, 3), from(0..-1))
        assertEquals("jeda sebelum baris pertama", listOf(1, 2, 3), from(0..0))
        assertEquals("jeda di tengah lagu", listOf(1, 1, 2), from(2..2))
        assertEquals("sesudah baris terakhir", listOf(3, 2, 1), from(5..5))
    }

    @Test
    fun springsArriveWithoutPassingTheirGoal() {
        // Hasilnya sama di layar 60 Hz, di layar 144 Hz, dan dalam satu langkah panjang.
        val after = { steps: Int ->
            val spring = Spring().apply { jump(100f) }
            var before = spring.at
            repeat(steps) {
                spring.pull(0f, PULL, 0.5f / steps, 0.2f)
                assertTrue("tidak melewati tujuannya atau berbalik", spring.at in 0f..before)
                before = spring.at
            }
            spring.at
        }
        assertEquals(after(30), after(72), 0.5f)
        assertEquals(after(30), after(1), 0.5f)
        assertTrue("setengah detik hampir sampai", after(30) < 6f)
        val spring = Spring().apply { jump(100f) }
        repeat(120) { spring.pull(0f, PULL, 1f / 60f, 0.2f) }
        assertEquals("akhirnya benar-benar diam", 0f, spring.at, 0f)
        assertFalse(spring.pull(0f, PULL, 1f / 60f, 0.2f))
    }

    @Test
    fun unsungLettersDoNotFlashWhenTheirLineStarts() {
        val row = RollRow(Part.Words(0), 0)
        row.become(WAITING[0])
        var before = WAITING[0].light
        repeat(60) {
            row.turn(SUNG, 1f / 60f)
            val unsung = row.light.at * row.unsung
            assertTrue("$unsung terlalu terang", unsung <= UNSUNG + 0.005f)
            assertTrue("berubah perlahan: $before ke $unsung", abs(unsung - before) < 0.09f)
            before = unsung
        }
        assertEquals(UNSUNG, before, 0.01f)
        assertEquals(1f, row.size.at, 0.01f)
    }

    @Test
    fun rowsFadeAtTheEdges() {
        assertEquals(1f, edgeLight(300f, 340f, 700f, 50f), 0f)
        assertEquals("di luar bidangnya", 0f, edgeLight(-60f, -20f, 700f, 50f), 0f)
        assertEquals(0f, edgeLight(700f, 740f, 700f, 50f), 0f)
        assertTrue(edgeLight(10f, 50f, 700f, 50f) in 0.2f..0.6f)
    }

    /** Baris "Lampu kota" selebar 100 piksel yang katanya mulai pada detik 10 dan 11, selesai pada detik 12. */
    private fun nyala(vararg strips: Strip = arrayOf(Strip(0f, 20f, 0f, 100f)), second: Float = 11_000f, until: Long = 12_000) =
        Nyala(strips.toList(), listOf(Step(10_000f, 0f), Step(second, 60f)), until, size = 20f)

    @Test
    fun lettersLightUpInTurn() {
        val line = nyala()
        val strip = line.strips.single()
        assertEquals("belum mulai", false, line.whole(strip, line.front(9_900f)))
        assertEquals("saat kata kedua mulai, nyalanya tepat di huruf pertamanya", 60f, line.front(11_000f), 0.01f)
        assertEquals(80f, line.front(11_500f), 0.01f)
        assertNull(line.whole(strip, line.front(11_000f)))
        assertFalse(line.isDone(12_000f))
        assertTrue(line.isDone(12_300f))
        assertEquals("semuanya menyala", true, line.whole(strip, line.front(12_300f)))
        assertEquals(1f, line.average(line.front(12_300f), 0.4f), 0f)
    }

    @Test
    fun theLightGoesOnInTheNextStrip() {
        val line = nyala(Strip(0f, 20f, 0f, 60f), Strip(20f, 40f, 0f, 40f))
        val front = line.front(11_500f)
        assertEquals(true, line.whole(line.strips[0], front))
        val (from, to) = line.fading(line.strips[1], front)
        assertEquals("nyalanya sampai di tengah baris kedua", 20f, to, 0.01f)
        assertTrue(from < to)
    }

    @Test
    fun wordsFromTheRightLightUpTheOtherWay() {
        val line = nyala(Strip(0f, 20f, 0f, 100f, fromRight = true))
        val (from, to) = line.fading(line.strips.single(), line.front(11_000f))
        assertEquals(40f, to, 0.01f)
        assertTrue("yang sudah menyala ada di kanan", from > to)
    }

    @Test
    fun aWordBeforeAPauseDoesNotCrawl() {
        val line = nyala(second = 20_000f, until = 21_000)
        assertEquals("kata pertamanya sudah menyala semua", 60f, line.front(13_000f), 0.01f)
    }

    @Test
    fun theGlowFollowsTheFront() {
        val line = nyala()
        val front = line.front(11_000f)
        assertTrue(line.glow(0f, front) > line.glow(-2f, front) + 0.2f)
        assertTrue(line.glow(-2f, front) > 0.15f)
        assertTrue(line.glow(2f, front) < 0.05f)
        assertTrue("di ujungnya padam sesudah selesai", line.glow(0f, line.front(12_300f)) < 0.2f)
    }

    @Test
    fun theSongClockSmoothsSmallCorrections() {
        val clock = SongClock()
        var now = 0L
        val read = { actual: Long, ms: Long ->
            now += ms * 1_000_000
            clock.read(actual, now, playing = true)
        }
        assertEquals(5_000f, read(5_000, 0), 0f)
        assertEquals(5_016f, read(5_016, 16), 0.1f)
        // Pemutar meralat letaknya 40 milidetik ke belakang: jalannya melambat, tidak mundur.
        var before = 5_016f
        repeat(100) { step ->
            val next = read(5_016L + (step + 1) * 16 - 40, 16)
            assertTrue("mundur dari $before ke $next", next > before)
            before = next
        }
        assertEquals(5_016f + 1_600 - 40, before, 2f)
        assertEquals("digeser jauh", 90_000f, read(90_000, 16), 0f)
        assertEquals("dijeda", 90_500f, clock.read(90_500, now + 16_000_000, playing = false), 0f)
    }

    /** Gulungan setinggi 1000 piksel dengan baris setinggi 40 piksel, dijalankan 60 bingkai sedetik. */
    private inner class Show(lines: List<LyricLine>) {
        val roll = Roll()
        var now = 1_000_000_000L
        var position = 0f
        var playing = true
        var held = false
        var wait: Long? = 0

        init {
            roll.resize(1000)
            roll.fill(lines, lines.map { null }, size = 40f)
            for (row in roll.rows) row.height = if (row.isWords) 40f else 0f
        }

        fun frames(count: Int) = repeat(count) {
            wait = roll.step(now, position, playing, held, still = false)
            now += 16_666_667
            if (playing) position += 16.67f
        }

        fun top(index: Int) = roll.top(roll.rows[index])
    }

    private val song = (0 until 12).map { line(2.0 + it * 3, "baris $it") }

    @Test
    fun theSungLineComesToItsPlace() {
        val show = Show(song)
        show.position = 2_000f
        show.frames(60)
        assertEquals(0..0, show.roll.lit)
        assertEquals("tengahnya di garis jangkar", 380f, show.top(0) + 20f, 1f)
        assertEquals(1f, show.roll.rows[0].light.at, 0.01f)
        assertTrue("yang jauh lebih redup dan kabur", show.roll.rows[3].blur.at > show.roll.rows[1].blur.at)
        // Tidak ada yang bergerak lagi sampai baris berikutnya.
        assertTrue("menunggu ${show.wait}", show.wait!! > 500)
        show.position = 5_000f
        show.frames(60)
        assertEquals(1..1, show.roll.lit)
        assertEquals(380f, show.top(1) + 20f, 1f)
        assertTrue(show.roll.rows[0].size.at < 0.05f)
    }

    @Test
    fun lowerLinesFollowOneAfterAnother() {
        val show = Show(song)
        show.position = 2_000f
        show.frames(60)
        val before = (1..4).map { show.top(it) }
        show.position = 5_000f
        show.frames(6)
        val gone = (1..4).map { before[it - 1] - show.top(it) }
        assertEquals("yang atas berangkat lebih dulu: $gone", gone.sortedDescending(), gone)
        assertTrue(gone.first() > 5f && gone.last() < 1f)
    }

    @Test
    fun draggingShowsOtherLinesUntilTheSongTakesOver() {
        val show = Show(song)
        show.position = 2_000f
        show.frames(60)
        show.held = true
        assertEquals(-200f, show.roll.drag(-200f), 0.01f)
        assertEquals("langsung mengikuti jari", 180f, show.top(0) + 20f, 1f)
        show.frames(30)
        assertTrue(show.roll.browsing)
        assertTrue("semuanya tajam supaya terbaca", show.roll.rows[4].blur.at < 0.1f)
        // Tidak bisa digulung sampai sebelum baris pertama.
        assertEquals(200f, show.roll.drag(5_000f), 1f)
        show.held = false
        show.frames(120)
        assertTrue("baru dua detik", show.roll.browsing)
        show.frames(150)
        assertFalse(show.roll.browsing)
        assertTrue(show.roll.rows[show.roll.lit.first + 4].blur.at > 1f)
    }

    @Test
    fun pausedLyricsStayWhereTheyWereDragged() {
        val show = Show(song)
        show.playing = false
        show.position = 2_000f
        show.frames(60)
        show.roll.drag(-150f)
        show.frames(400)
        assertTrue(show.roll.browsing)
        assertNull("tidak ada yang berubah sendiri", show.wait)
    }

    @Test
    fun aTappedLineCountsUntilThePlayerGetsThere() {
        val show = Show(song)
        show.position = 2_000f
        show.frames(60)
        assertEquals(20_000L, show.roll.choose(6))
        show.frames(20)
        assertEquals("pemutarnya belum sampai", 6..6, show.roll.lit)
        show.position = 20_050f
        show.frames(5)
        assertEquals(6..6, show.roll.lit)
        // Pemutar yang tidak pernah sampai tidak ditunggu terus.
        show.position = 2_000f
        show.roll.choose(9)
        show.frames(100)
        assertEquals(0..0, show.roll.lit)
    }

    @Test
    fun restsOnlyTakeSpaceWhileTheyLast() {
        val show = Show(listOf(line(6.0, "satu"), line(8.0, ""), line(20.0, "dua"), line(22.0, "")))
        for (row in show.roll.rows) if (row.part is Part.Rest) row.height = 40f
        val tops = { show.roll.rows.dropLast(1).map { it.top } }
        // Jarak antar baris 24, dan 28 lagi di tempat baris kosong.
        show.roll.arrange(-1)
        assertEquals(listOf(0f, 0f, 64f, 92f, 156f), tops())
        show.roll.arrange(0)
        assertEquals(listOf(0f, 64f, 128f, 156f, 220f), tops())
        show.roll.arrange(2)
        assertEquals(listOf(0f, 0f, 64f, 156f, 220f), tops())
    }

    @Test
    fun looksAreOrderedByDistance() {
        assertEquals(WAITING.sortedByDescending { it.light }, WAITING)
        assertEquals(WAITING.sortedBy { it.blur }, WAITING)
        assertEquals(Look(1f, 0f, 1f), SUNG)
    }
}
