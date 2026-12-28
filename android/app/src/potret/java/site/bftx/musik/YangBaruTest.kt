package site.bftx.musik

import android.os.Looper
import androidx.lifecycle.SavedStateHandle
import androidx.media3.session.MediaSessionService
import java.util.concurrent.TimeUnit
import org.json.JSONArray
import org.json.JSONObject
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.Shadows.shadowOf
import org.robolectric.annotation.Config
import site.bftx.musik.data.Store
import site.bftx.musik.ui.AppVm

/** Yang baru diceritakan sekali sesudah aplikasinya diperbarui. Mesinnya tiruan yang berjalan di versi 0.8.0. */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [35])
class YangBaruTest {
    private val app get() = RuntimeEnvironment.getApplication() as MusikApp
    private val since = ArrayList<String?>()

    @Before
    fun open() {
        shadowOf(app).declareActionUnbindable(MediaSessionService.SERVICE_INTERFACE)
        engine = { method, args ->
            val o = JSONObject(args)
            val answer: Any = when (method) {
                "catalog" -> JSONObject(
                    """{"languages": [{"code": "id", "name": "Indonesia"}], "bands": [31], "presets": [], "maxGain": 12, "version": "0.8.0", "website": ""}""",
                )
                "newer" -> o.getString("version") > "0.8.0"
                "news" -> {
                    synchronized(since) { since += if (o.isNull("since")) null else o.getString("since") }
                    JSONArray("""[{"version": "0.8.0", "changes": [{"mark": "offline", "title": "Karangan", "text": "Keterangan."}]}]""")
                }
                "home" -> JSONArray()
                else -> JSONObject.NULL
            }
            JSONObject().put("ok", answer).toString()
        }
    }

    @After
    fun close() {
        engine = { method, args -> Native.call(method, args) }
    }

    /** Membuka aplikasinya dengan pengaturan yang sekarang, sampai versinya tercatat. */
    private fun opened(): AppVm {
        val vm = AppVm(app, SavedStateHandle())
        repeat(40) {
            shadowOf(Looper.getMainLooper()).idleFor(20, TimeUnit.MILLISECONDS)
            Thread.sleep(5)
        }
        return vm
    }

    private fun seen(version: String?) = app.store.update { it.copy(seenVersion = version) }

    @Test
    fun pemasangan_baru_tidak_diceritakan_apa_apa() {
        assertNull(opened().news)
        assertEquals("0.8.0", app.store.settings.value.seenVersion)
        assertEquals(emptyList<String?>(), since)
    }

    @Test
    fun yang_baru_tampil_sekali_sesudah_diperbarui() {
        seen("0.7.5")
        val vm = opened()
        assertEquals(listOf("0.8.0"), vm.news?.map { it.version })
        assertEquals(listOf<String?>("0.7.5"), since)
        assertEquals("0.8.0", app.store.settings.value.seenVersion)
        vm.closeNews()
        assertNull(opened().news)
        // Dari bagian Tentang masih bisa dibuka lagi.
        vm.showNews()
        assertEquals("Karangan", vm.news!!.single().changes.single().title)
    }

    @Test
    fun versi_lama_yang_belum_mencatat_versinya_dianggap_diperbarui() {
        Store::class.java.getDeclaredField("isNew").apply { isAccessible = true }.set(app.store, false)
        assertEquals(1, opened().news?.size)
        assertEquals(listOf<String?>(null), since)
    }

    @Test
    fun kembali_ke_versi_lama_tidak_diceritakan() {
        seen("0.9.0")
        assertNull(opened().news)
        assertEquals("0.9.0", app.store.settings.value.seenVersion)
    }
}
