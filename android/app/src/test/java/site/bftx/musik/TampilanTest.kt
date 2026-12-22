package site.bftx.musik

import androidx.compose.ui.graphics.Color
import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertSame
import org.junit.Assert.assertTrue
import org.junit.Test
import site.bftx.musik.data.Json
import site.bftx.musik.data.LyricLine
import site.bftx.musik.data.Lyrics
import site.bftx.musik.data.LyricsSize
import site.bftx.musik.data.Mood
import site.bftx.musik.data.PaletJson
import site.bftx.musik.data.Settings
import site.bftx.musik.data.Store
import site.bftx.musik.data.Translation
import site.bftx.musik.ui.SETTING_ENTRIES
import site.bftx.musik.ui.SETTING_GROUPS
import site.bftx.musik.ui.Section
import site.bftx.musik.ui.bandLabel
import site.bftx.musik.ui.decibels
import site.bftx.musik.ui.findSettings
import site.bftx.musik.ui.halfStep
import site.bftx.musik.ui.lyricsSource
import site.bftx.musik.ui.sameGains

/** Pengaturan, tema, dan bentuk jawaban mesin yang baru. Semua datanya karangan. */
class TampilanTest {
    @Test
    fun settingsRoundTrip() {
        val settings = Settings(
            autoplay = false,
            normalize = false,
            theme = "laut",
            accent = "hijau",
            blurredBackdrop = false,
            equalizer = true,
            gains = listOf(1.5f, -3f, 0f, 12f),
            translate = true,
            translateTo = "en",
            latin = true,
            lyricsSize = LyricsSize.LARGE,
            checkUpdates = false,
            updateChecked = 1_800_000_000,
            updateFound = "9.9.9",
        )
        assertEquals(settings, Store.settings(JSONObject(Store.settingsJson(settings).toString())))
        assertEquals(Settings(), Store.settings(JSONObject(Store.settingsJson(Settings()).toString())))
    }

    @Test
    fun settingsFromTheOldVersionKeepTheirChoices() {
        // Versi 0.3.0 hanya menulis dua isian ini.
        val old = Store.settings(JSONObject("""{"autoplay": false, "normalize": true}"""))
        assertEquals(Settings(autoplay = false), old)
        assertEquals(LyricsSize.MEDIUM, Store.settings(JSONObject("""{"lyricsSize": "raksasa"}""")).lyricsSize)
    }

    @Test
    fun gainsReachThePlayerOnlyWhileTheEqualizerIsOn() {
        val settings = Settings(gains = listOf(3f, -2f))
        assertTrue(settings.appliedGains(10).all { it == 0f })
        assertEquals(listOf(3f, -2f, 0f, 0f), settings.copy(equalizer = true).appliedGains(4).toList())
    }

    private fun palette(tint: Long, dark: Boolean, picture: JSONObject? = null): JSONObject {
        val o = JSONObject().put("dark", dark).put("picture", picture ?: JSONObject.NULL)
        val names = listOf(
            "accent", "onAccent", "accentText", "bg", "panel", "surface", "surfaceHigh", "line", "strong", "text", "muted",
            "faint", "warn", "danger", "shade",
        )
        names.forEachIndexed { index, name -> o.put(name, tint + index) }
        return o
    }

    @Test
    fun themesAreRead() {
        val over = palette(0xFF202020, dark = true)
        val palet = PaletJson.palet(palette(0xFFF0F0F0, dark = false, picture = over))
        assertEquals(Color(0xFFF0F0F0), palet.accent)
        assertEquals(Color(0xFFF0F0F3), palet.bg)
        assertEquals(false, palet.dark)
        assertEquals(PaletJson.palet(over), palet.picture)
        assertNull(palet.picture!!.picture)

        val looks = PaletJson.looks(
            JSONObject()
                .put("themes", JSONArray().put(JSONObject().put("id", "malam").put("name", "Malam").put("palette", over)))
                .put(
                    "accents",
                    JSONArray()
                        .put(JSONObject().put("id", JSONObject.NULL).put("name", "Bawaan tema").put("color", 0xFFEC4899))
                        .put(JSONObject().put("id", "biru").put("name", "Biru").put("color", 0xFF3B82F6)),
                ),
        )
        assertEquals(listOf("Malam"), looks.themes.map { it.name })
        assertEquals(listOf(null, "biru"), looks.accents.map { it.id })
    }

    @Test
    fun themesMoveTowardEachOther() {
        val night = PaletJson.palet(palette(0xFF000000, dark = true))
        val day = PaletJson.palet(palette(0xFFF0F0F0, dark = false, picture = palette(0xFF101010, dark = true)))
        assertSame(night, night.toward(day, 0f))
        assertSame(day, night.toward(day, 1f))
        assertSame(night, night.toward(night.copy(), 0.5f))
        val half = night.toward(day, 0.6f)
        assertEquals(false, half.dark)
        assertTrue(half.bg.red in 0.1f..0.9f)
        // Isi di atas gambar tetap terang selama temanya berpindah ke tema terang.
        assertEquals(true, half.picture!!.dark)
    }

    @Test
    fun translationsKeepTheirGaps() {
        val found = Json.translation(JSONObject("""{"from": "Jepang", "lines": ["satu", null, "tiga"]}"""))
        assertEquals(Translation("Jepang", listOf("satu", null, "tiga")), found)
        assertEquals(false, found.isEmpty)
        val same = Json.translation(JSONObject("""{"from": null, "lines": [null, null]}"""))
        assertNull(same.from)
        assertTrue(same.isEmpty)
        assertTrue(Json.lyrics(JSONObject("""{"kind": "plain", "lines": [], "source": "lrclib", "foreign": true}""")).foreign)
    }

    @Test
    fun exploreIsRead() {
        val mood = Mood("Santai", "ggMPkarangan", 0xFF336699)
        val explore = Json.explore(
            JSONObject()
                .put("moods", JSONArray().put(Json.moodJson(mood)).put(JSONObject().put("title", "Tanpa penanda")))
                .put("shelves", JSONArray()),
        )
        assertEquals(listOf(mood), explore.moods)
        assertTrue(explore.shelves.isEmpty())
    }

    @Test
    fun catalogIsRead() {
        val catalog = Json.catalog(
            JSONObject(
                """{"languages": [{"code": "id", "name": "Indonesia"}, {"code": "en", "name": "Inggris"}],
                    "bands": [31, 16000], "presets": [{"name": "Datar", "gains": [0, 0]}], "maxGain": 12,
                    "version": "1.2.3", "website": "https://contoh.test"}""",
            ),
        )
        assertEquals("Inggris", catalog.language("en"))
        assertEquals("Indonesia", catalog.language("bahasa lama"))
        assertEquals(listOf(31f, 16000f), catalog.bands)
        assertEquals(listOf(0f, 0f), catalog.presets.single().gains)
    }

    @Test
    fun everySectionIsListedOnceAndCanBeSearched() {
        val listed = SETTING_GROUPS.flatMap { it.second }
        assertEquals(Section.entries.toSet(), listed.toSet())
        assertEquals(Section.entries.size, listed.size)
        for (section in Section.entries) assertTrue("$section", SETTING_ENTRIES.any { it.section == section })
        assertEquals("judulnya tidak boleh kembar", SETTING_ENTRIES.size, SETTING_ENTRIES.distinctBy { it.title }.size)
    }

    @Test
    fun settingsAreFoundByTitleOrOtherWords() {
        assertEquals(listOf("Bacaan Latin"), findSettings("romaji").map { it.title })
        assertEquals(listOf("Tema"), findSettings("  Dark  MODE ").map { it.title })
        assertTrue(findSettings("riwayat hapus").any { it.title == "Riwayat putar" })
        assertTrue(findSettings("lirik").all { it.section == Section.LYRICS })
        assertTrue(findSettings("kulkas").isEmpty())
        assertTrue(findSettings("   ").isEmpty())
    }

    @Test
    fun gainsReadWithASign() {
        assertEquals("0", decibels(0f))
        assertEquals("+3", decibels(3f))
        assertEquals("-2,5", decibels(-2.5f))
        assertEquals("0", decibels(-0.04f))
        assertEquals("500", bandLabel(500f))
        assertEquals("16k", bandLabel(16_000f))
        assertEquals(2.5f, halfStep(2.4f, 12f), 0f)
        assertEquals(0f, halfStep(0.2f, 12f), 0f)
        assertEquals(12f, halfStep(40f, 12f), 0f)
        assertTrue(sameGains(emptyList(), listOf(0f, 0f)))
        assertTrue(!sameGains(listOf(1f), listOf(1f, 2f)))
    }

    @Test
    fun lyricsNameTheirSources() {
        val lyrics = Lyrics("synced", listOf(LyricLine(0, "baris karangan")), "lrclib", null)
        assertEquals("Lirik dari LRCLIB", lyricsSource(lyrics, latin = false, translation = null))
        assertEquals(
            "Lirik dari LRCLIB. Diterjemahkan dari bahasa Jepang oleh Google Terjemahan.",
            lyricsSource(lyrics, latin = true, translation = Translation("Jepang", listOf("x"))),
        )
        val youtube = lyrics.copy(source = "youtube", credit = "Sumber: Contoh.")
        assertEquals(
            "Lirik dari YouTube Music. Sumber: Contoh. Bacaan Latin dari Google Terjemahan.",
            lyricsSource(youtube, latin = true, translation = null),
        )
    }
}
