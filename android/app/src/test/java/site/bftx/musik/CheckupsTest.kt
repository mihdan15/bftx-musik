package site.bftx.musik

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import site.bftx.musik.data.Checkups

/** Kapan sesi akun ditanyakan lagi. Perilakunya sama dengan versi Windows, di crates/app/src/checkup.rs. */
class CheckupsTest {
    private val minute = 60_000L

    @Test
    fun aDoubtIsSettledByAskingOnce() {
        val checkups = Checkups()
        assertTrue(checkups.doubt(0))
        checkups.asked()
        assertFalse("pertanyaannya sedang dikirim", checkups.doubt(0))
        assertTrue("halamannya dimuat ulang sekali", checkups.recognized(0))
        assertFalse("halaman yang tetap begitu tidak dimuat ulang terus", checkups.doubt(minute))
        assertTrue(checkups.doubt(6 * minute))
        checkups.asked()
        checkups.recognized(6 * minute)
        checkups.asked()
        assertFalse("tidak ada yang meragukan", checkups.recognized(7 * minute))
    }

    @Test
    fun failuresAreAskedAgainEverLessOften() {
        val checkups = Checkups()
        val waits = List(5) {
            checkups.asked()
            checkups.failed() / 1000
        }
        assertEquals(listOf(30L, 300L, 1_800L, 21_600L, 21_600L), waits)
        checkups.recognized(0)
        assertEquals("hitungannya mulai lagi", 30_000L, checkups.failed())
    }
}
