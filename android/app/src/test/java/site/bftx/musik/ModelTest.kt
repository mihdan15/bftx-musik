package site.bftx.musik

import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test
import site.bftx.musik.data.Card
import site.bftx.musik.data.Json
import site.bftx.musik.data.Kind
import site.bftx.musik.data.LocalLibrary
import site.bftx.musik.data.LyricLine
import site.bftx.musik.data.Store
import site.bftx.musik.data.lyricLineAt
import site.bftx.musik.ui.Images
import site.bftx.musik.ui.clock
import site.bftx.musik.ui.parseCookies

/** Data karangan: tidak ada lagu, akun, atau kuki sungguhan di uji ini. */
class ModelTest {
    private val songJson = """
        {"id": "aaaaaaaaaa1", "title": "Jalan Pulang",
         "artists": [{"name": "Senja Kala", "id": "UCsenja"}, {"name": "Rana", "id": null}],
         "album": null, "duration": 243, "thumb": "https://lh3.googleusercontent.com/a=w120-h120", "explicit": false}
    """.trimIndent()

    @Test
    fun songsRoundTrip() {
        val song = Json.song(JSONObject(songJson))!!
        assertEquals("Senja Kala, Rana", song.artistLine)
        assertNull(song.album)
        assertNull(song.artists[1].id)
        assertEquals(243, song.duration)
        assertEquals(song, Json.song(Json.songJson(song)))
        assertNull(Json.song(JSONObject("""{"id": "x"}""")))
    }

    @Test
    fun shelvesSkipUnknownCards() {
        val shelf = Json.shelf(
            JSONObject(
                """{"title": "Rak", "cards": [
                    {"song": $songJson},
                    {"link": {"kind": "playlist", "id": "VLPLrekaan", "title": "Teman Perjalanan", "subtitle": "Playlist", "thumb": null}},
                    {"link": {"kind": "podcast", "id": "x", "title": "y"}}
                ]}""",
            ),
        )!!
        assertEquals(2, shelf.cards.size)
        val link = (shelf.cards[1] as Card.OfLink).link
        assertEquals(Kind.PLAYLIST, link.kind)
        assertNull(link.thumb)
        assertNull(Json.shelf(JSONObject("""{"title": "Kosong", "cards": []}""")))
    }

    @Test
    fun libraryFileRoundTrip() {
        val song = Json.song(JSONObject(songJson))!!
        val link = Json.link(JSONObject("""{"kind": "album", "id": "MPREb_x", "title": "Rumah Kayu", "subtitle": "Album"}"""))!!
        val library = LocalLibrary(liked = listOf(song), saved = listOf(link), history = listOf(song), recent = listOf(link))
        val text = Store.libraryJson(library).toString()
        val back = JSONObject(text)
        assertEquals(listOf(song), Json.songs(back.getJSONArray("liked")))
        assertEquals(listOf(link), Json.links(back.getJSONArray("saved")))
    }

    @Test
    fun lyricsLineFollowsTheTime() {
        val lines = listOf(LyricLine(10_000, "satu"), LyricLine(20_000, "dua"), LyricLine(30_000, ""))
        assertEquals(-1, lyricLineAt(lines, 9_999))
        assertEquals(0, lyricLineAt(lines, 10_000))
        assertEquals(1, lyricLineAt(lines, 29_999))
        assertEquals(2, lyricLineAt(lines, 99_000))
        assertEquals(-1, lyricLineAt(listOf(LyricLine(null, "tanpa waktu")), 5_000))
    }

    @Test
    fun imagesAreResizedLikeTheEngine() {
        assertEquals(
            "https://lh3.googleusercontent.com/abc_DEF-123=w544-h544-l90-rj",
            Images.sized("https://lh3.googleusercontent.com/abc_DEF-123=w120-h120-l90-rj", 544),
        )
        assertEquals("https://yt3.ggpht.com/foto=s96", Images.sized("https://yt3.ggpht.com/foto=s48", 96))
        val video = "https://i.ytimg.com/vi/aaaaaaaaaa1/hqdefault.jpg"
        assertEquals(video, Images.sized(video, 544))
        assertEquals("https://contoh.test/a=w120-h120", Images.sized("https://contoh.test/a=w120-h120", 544))
        assertEquals(true, Images.isVideoPicture(video))
        assertEquals(false, Images.isVideoPicture("https://lh3.googleusercontent.com/a=w1"))
    }

    @Test
    fun clockText() {
        assertEquals("0:00", clock(0))
        assertEquals("3:07", clock(187))
        assertEquals("1:02:03", clock(3723))
    }

    @Test
    fun cookiesAndYoutubePages() {
        assertEquals(
            listOf("SAPISID" to "kunci/abc", "PREF" to "f6=4&hl=id"),
            parseCookies("SAPISID=kunci/abc; PREF=f6=4&hl=id; ;=kosong"),
        )
        assertEquals(emptyList<Pair<String, String>>(), parseCookies(null))
    }
}
