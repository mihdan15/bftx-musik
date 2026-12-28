package site.bftx.musik

import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import site.bftx.musik.data.Account
import site.bftx.musik.data.Card
import site.bftx.musik.data.Json
import site.bftx.musik.data.Kind
import site.bftx.musik.data.LastSession
import site.bftx.musik.data.LocalLibrary
import site.bftx.musik.data.LyricLine
import site.bftx.musik.data.SavedAccount
import site.bftx.musik.data.Shelf
import site.bftx.musik.data.Song
import site.bftx.musik.data.Store
import site.bftx.musik.data.Word
import site.bftx.musik.data.radioQueue
import site.bftx.musik.data.songLink
import site.bftx.musik.play.PlayOrder
import site.bftx.musik.ui.Ikon
import site.bftx.musik.ui.Images
import site.bftx.musik.ui.Stop
import site.bftx.musik.ui.clock
import site.bftx.musik.ui.isComplete
import site.bftx.musik.ui.isSignedIn
import site.bftx.musik.ui.isVideoShelf
import site.bftx.musik.ui.parseCookies
import site.bftx.musik.ui.suggestionList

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
        val library = LocalLibrary(
            liked = listOf(song),
            saved = listOf(link),
            history = listOf(song),
            recent = listOf(link),
            searches = listOf("senja kala", "rana"),
        )
        val text = Store.libraryJson(library).toString()
        val back = JSONObject(text)
        assertEquals(listOf(song), Json.songs(back.getJSONArray("liked")))
        assertEquals(listOf(link), Json.links(back.getJSONArray("saved")))
        val searches = back.getJSONArray("searches")
        assertEquals(listOf("senja kala", "rana"), (0 until searches.length()).map { searches.getString(it) })
    }

    private fun made(id: String): Song = Json.song(JSONObject(songJson))!!.copy(id = id, title = "Lagu $id")

    @Test
    fun lastSessionKeepsSongsAroundTheCurrentOne() {
        val queue = (0 until 1200).map { made("lagu$it") }
        val session = LastSession.of(queue, 1000, 61_000)!!
        assertEquals(Store.SESSION_SONGS, session.queue.size)
        assertEquals("lagu1000", session.queue[session.index].id)
        assertEquals(61_000, session.positionMs)
        // Antrean pendek disimpan utuh, dan berkasnya terbaca lagi.
        val short = LastSession.of(queue.take(3), 2, 5_000)!!
        assertEquals(short, Store.session(JSONObject(Store.sessionJson(short).toString())))
        assertNull(LastSession.of(queue.take(3), 3, 0))
        assertNull(Store.session(JSONObject("""{"queue": [], "index": 0, "positionMs": 0}""")))
    }

    @Test
    fun playOrderFollowsQueueEdits() {
        // Urutan acak 2, 0, 3, 1 dengan butir 0 sedang diputar.
        val order = listOf(2, 0, 3, 1)
        assertEquals(listOf(0, 2, 1), PlayOrder.afterRemove(order, 2))
        // Butir baru di nomor 1 diputar tepat sesudah butir 0.
        assertEquals(listOf(3, 0, 1, 4, 2), PlayOrder.afterInsert(order, 1, 0))
        assertEquals(listOf(3, 1), PlayOrder.upcoming(order, 0))
        assertEquals(emptyList<Int>(), PlayOrder.upcoming(order, 1))
        assertEquals(emptyList<Int>(), PlayOrder.upcoming(order, 9))
    }

    @Test
    fun radioStartsWithItsSongOnce() {
        val similar = listOf(made("a"), made("b"), made("a"), made("c"))
        assertEquals(listOf("a", "b", "c"), radioQueue(made("a"), similar).map { it.id })
        assertEquals("https://music.youtube.com/watch?v=aaaaaaaaaa1", songLink("aaaaaaaaaa1"))
    }

    @Test
    fun suggestionsPutPastSearchesFirst() {
        val past = listOf("senja kala", "rana", "senja hari")
        // Kolom kosong: riwayat cari saja.
        assertEquals(past.map { it to true }, suggestionList("", past, null))
        // Riwayat yang cocok dulu, lalu saran untuk teks yang sama, tanpa kembar.
        val found = "Senja" to listOf("senja", "SENJA KALA", "senja di pelabuhan")
        assertEquals(
            listOf("senja kala" to true, "senja hari" to true, "senja" to false, "senja di pelabuhan" to false),
            suggestionList("senja", past, found),
        )
        // Saran untuk teks lain tidak dipakai.
        assertEquals(listOf("rana" to true), suggestionList("ra", past, found))
    }

    @Test
    fun iconsParse() {
        assertEquals(48, Ikon.all.size)
        assert(Ikon.all.all { it.root.size > 0 })
    }

    @Test
    fun lyricsCarryTheTimeOfEachWord() {
        val found = Json.lyrics(
            JSONObject(
                """{"kind": "synced", "source": "lrclib", "credit": null, "foreign": false, "lines": [
                    {"ms": 10500, "text": "Lampu kota", "words": [10500, 0, 11200, 6], "until": 12000},
                    {"ms": 13000, "text": "", "words": [], "until": null}]}""",
            ),
        )
        assertTrue(found.synced)
        assertEquals(LyricLine(10_500, "Lampu kota", listOf(Word(10_500, 0), Word(11_200, 6)), 12_000), found.lines[0])
        assertEquals(LyricLine(13_000, ""), found.lines[1])
        val plain = Json.lyrics(JSONObject("""{"kind": "plain", "source": "youtube", "lines": [{"ms": null, "text": "a"}]}"""))
        assertEquals(LyricLine(null, "a"), plain.lines.single())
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
    fun videoPicturesComeInTheSizeTheyAreShown() {
        val small = "https://i.ytimg.com/vi/aaaaaaaaaa1/hqdefault.jpg?sqp=-oaymwEWCJADEOEB&rs=AMzJL3k"
        assertEquals(listOf(small), Images.addresses(small, 160))
        assertEquals(listOf("https://i.ytimg.com/vi/aaaaaaaaaa1/sddefault.jpg", small), Images.addresses(small, 352))
        assertEquals(listOf("https://i.ytimg.com/vi/aaaaaaaaaa1/hq720.jpg", small), Images.addresses(small, 960))
        // Yang bukan gambar video tidak punya versi lain.
        assertEquals(
            listOf("https://lh3.googleusercontent.com/a=w960-h960-l90-rj"),
            Images.addresses("https://lh3.googleusercontent.com/a=w120-h120-l90-rj", 960),
        )
        for (url in listOf("https://i.ytimg.com/vi/pendek/hqdefault.jpg", "https://i.ytimg.com/an/aaaaaaaaaa1/x.jpg")) {
            assertEquals(listOf(url), Images.addresses(url, 960))
        }
    }

    @Test
    fun aFewVideosDoNotMakeAVideoShelf() {
        val song = made("a")
        val video = made("b").copy(thumb = "https://i.ytimg.com/vi/aaaaaaaaaa1/hqdefault.jpg")
        val shelf = { cards: List<Song> -> Shelf("Rak", cards.map { Card.OfSong(it) }) }
        assertTrue(isVideoShelf(shelf(listOf(video, video, song))))
        assertFalse(isVideoShelf(shelf(listOf(video, song))))
        assertFalse(isVideoShelf(shelf(listOf(song))))
        val link = Card.OfLink(Json.link(JSONObject("""{"kind": "album", "id": "MPREb_x", "title": "Rumah Kayu", "subtitle": "Album"}"""))!!)
        assertFalse("raknya bukan rak lagu", isVideoShelf(Shelf("Rak", listOf(Card.OfSong(video), link))))
    }

    @Test
    fun clockText() {
        assertEquals("0:00", clock(0))
        assertEquals("3:07", clock(187))
        assertEquals("1:02:03", clock(3723))
    }

    @Test
    fun cookiesFromTheSignInPage() {
        val cookies = parseCookies("SAPISID=kunci/abc; PREF=f6=4&hl=id; ;=kosong")
        assertEquals(listOf("SAPISID" to "kunci/abc", "PREF" to "f6=4&hl=id"), cookies)
        assertEquals(emptyList<Pair<String, String>>(), parseCookies(null))

        // LOGIN_INFO dipasang youtube.com paling akhir. Sebelum itu sesinya belum dikenali.
        assertTrue(isSignedIn(cookies))
        assertFalse(isComplete(cookies))
        assertTrue(isComplete(cookies + ("LOGIN_INFO" to "rekaan")))
        assertTrue(isSignedIn(listOf("__Secure-3PAPISID" to "kunci/abc")))
        assertFalse(isSignedIn(listOf("SAPISID" to "", "PREF" to "hl=id")))
        assertFalse(isComplete(listOf("LOGIN_INFO" to "rekaan")))
    }

    @Test
    fun pagesOnTheWayToYoutubeMusic() {
        val pages = mapOf(
            "https://accounts.google.com/v3/signin/identifier?continue=https://music.youtube.com/" to Stop.GOOGLE,
            "https://music.youtube.com" to Stop.MUSIC,
            "https://music.youtube.com/?cbrd=1" to Stop.MUSIC,
            "https://www.youtube.com/?app=desktop&hl=id" to Stop.YOUTUBE_HOME,
            "https://m.youtube.com/" to Stop.YOUTUBE_HOME,
            "https://www.youtube.com#" to Stop.YOUTUBE_HOME,
            "https://www.youtube.com/signin?action_handle_signin=true" to Stop.OTHER,
            "https://www.youtube.com/channel_switcher" to Stop.OTHER,
            "https://accounts.youtube.com/accounts/SetSID" to Stop.OTHER,
            "http://music.youtube.com/" to Stop.OTHER,
            "https://music.youtube.com.contoh.net/" to Stop.OTHER,
            "https://contoh.net/?next=https://music.youtube.com/" to Stop.OTHER,
            "about:blank" to Stop.OTHER,
            null to Stop.OTHER,
        )
        for ((url, stop) in pages) assertEquals(url, stop, Stop.of(url))
    }

    @Test
    fun savedAccountsSurviveUpdates() {
        val account = Account("Nama Rekaan", "@rekaan", null)
        val saved = SavedAccount(listOf("SAPISID" to "kunci/abc", "LOGIN_INFO" to "a=b"), account, rejected = true)
        assertEquals(saved, Json.savedAccount(JSONObject(Json.savedAccountJson(saved).toString())))
        assertFalse("kukinya tidak ikut tertulis di catatan", "kunci" in saved.toString())

        val old = """{"cookies": [["SAPISID", "kunci/abc"]], "account": {"name": "Nama Rekaan", "handle": null, "photo": null}}"""
        assertEquals(
            SavedAccount(listOf("SAPISID" to "kunci/abc"), Account("Nama Rekaan", null, null), rejected = false),
            Json.savedAccount(JSONObject(old)),
        )
    }
}
