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
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.Shadows.shadowOf
import org.robolectric.annotation.Config
import site.bftx.musik.data.Card
import site.bftx.musik.ui.AppVm
import site.bftx.musik.ui.Load

/** Yang terkait dengan sebuah lagu diminta sekali per lagu, dan yang gagal bisa diminta lagi. Mesinnya tiruan. */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [35])
class TerkaitTest {
    private val app get() = RuntimeEnvironment.getApplication() as MusikApp
    private val asked = ArrayList<String>()
    private var broken = false

    @Before
    fun open() {
        shadowOf(app).declareActionUnbindable(MediaSessionService.SERVICE_INTERFACE)
        engine = { method, args ->
            val o = JSONObject(args)
            when (method) {
                "related" -> {
                    synchronized(asked) { asked += o.getString("id") }
                    val song = """{"song": {"id": "contoh7", "title": "Laut Tenang", "artists": [], "explicit": false}}"""
                    if (broken) {
                        """{"error": {"kind": "network", "message": "putus"}}"""
                    } else {
                        """{"ok": [{"title": "Kamu mungkin juga suka", "cards": [$song]}]}"""
                    }
                }
                "catalog" -> """{"ok": {"languages": [], "bands": [31], "presets": [], "maxGain": 12, "version": "0.8.0", "website": ""}}"""
                "home" -> JSONObject().put("ok", JSONArray()).toString()
                else -> """{"ok": null}"""
            }
        }
    }

    @After
    fun close() {
        engine = { method, args -> Native.call(method, args) }
    }

    private fun settle() = repeat(30) {
        shadowOf(Looper.getMainLooper()).idleFor(20, TimeUnit.MILLISECONDS)
        Thread.sleep(5)
    }

    @Test
    fun diminta_sekali_dan_bisa_dicoba_lagi() {
        val vm = AppVm(app, SavedStateHandle())
        settle()
        val song = Contoh.songs[4]
        assertNull(vm.related[song.id])
        broken = true
        repeat(2) { vm.needRelated(song) }
        settle()
        assertEquals(Load.Failed(true, "putus"), vm.related[song.id])
        assertEquals(listOf(song.id), asked)

        broken = false
        vm.retryRelated(song)
        assertNull(vm.related[song.id])
        repeat(2) { vm.needRelated(song) }
        settle()
        val shelves = (vm.related[song.id] as Load.Ready).value
        assertEquals("Kamu mungkin juga suka", shelves.single().title)
        assertTrue(shelves.single().cards.single() is Card.OfSong)
        assertEquals(listOf(song.id, song.id), asked)
    }
}
