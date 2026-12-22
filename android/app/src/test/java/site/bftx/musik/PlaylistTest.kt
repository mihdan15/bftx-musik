package site.bftx.musik

import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertSame
import org.junit.Assert.assertTrue
import org.junit.Test
import site.bftx.musik.data.OwnPlaylist
import site.bftx.musik.data.OwnPlaylists
import site.bftx.musik.data.Song
import site.bftx.musik.data.addedText
import site.bftx.musik.data.moved

/** Playlist buatan sendiri. Perilakunya sama dengan versi desktop, di crates/app/src/playlists.rs. */
class PlaylistTest {
    private fun song(id: String, thumb: String? = null, seconds: Int? = null) =
        Song(id, "Lagu $id", emptyList(), null, seconds, thumb, explicit = false)

    private fun songs(vararg ids: String) = ids.map { song(it) }

    private fun ids(playlists: OwnPlaylists, id: Long) = playlists.get(id)!!.songs.joinToString("") { it.id }

    @Test
    fun newPlaylistsComeFirstAndHaveTheirOwnId() {
        val (one, first) = OwnPlaylists().created("  Pagi   hari ", emptyList(), 1_000)!!
        val (two, second) = one.created("Lari", emptyList(), 1_000)!!
        assertNotEquals(first, second)
        assertEquals(listOf("Lari", "Pagi hari"), two.list.map { it.name })
        assertNull("nama kosong tidak membuat playlist", two.created("   ", emptyList(), 1_000))
    }

    @Test
    fun longNamesAreCut() {
        assertEquals(OwnPlaylists.NAME_LENGTH, OwnPlaylists.cleanName("a".repeat(200))!!.length)
        assertNull(OwnPlaylists.cleanName("\t \n"))
        // Emoji terdiri dari dua satuan huruf, dan keduanya tetap bersama.
        val notes = "\uD83C\uDFB5".repeat(100)
        assertEquals("\uD83C\uDFB5".repeat(80), OwnPlaylists.cleanName(notes))
    }

    @Test
    fun songsAreAddedOnce() {
        val (made, id) = OwnPlaylists().created("Campur", songs("a", "b", "a"), 5)!!
        assertEquals("ab", ids(made, id))
        val more = made.added(id, songs("b", "c"))
        assertEquals("abc", ids(more, id))
        val playlist = more.get(id)!!
        assertTrue(playlist.containsAll(songs("a", "c")))
        assertFalse(playlist.containsAll(songs("a", "d")))
        assertFalse(playlist.containsAll(emptyList()))
        assertEquals("playlist yang tidak ada dilewati", more, more.added(id + 1, songs("x")))
    }

    @Test
    fun songsMoveAndLeave() {
        val (made, id) = OwnPlaylists().created("Urut", songs("a", "b", "c", "d"), 5)!!
        val down = made.moved(id, "a", 2)
        assertEquals("bcad", ids(down, id))
        val up = down.moved(id, "d", 0)
        assertEquals("dbca", ids(up, id))
        assertEquals("di luar daftar", up, up.moved(id, "d", 4))
        assertEquals("lagu yang tidak ada", up, up.moved(id, "x", 1))
        assertEquals("bca", ids(up.removed(id, "d"), id))
        val list = listOf(1, 2, 3)
        assertSame(list, list.moved(1, 1))
        assertEquals(listOf(3, 1, 2), list.moved(2, 0))
    }

    @Test
    fun namesChangeAndPlaylistsLeave() {
        val (made, id) = OwnPlaylists().created("Lama", emptyList(), 5)!!
        assertEquals("Baru", made.renamed(id, " Baru ").get(id)!!.name)
        assertEquals("Lama", made.renamed(id, "  ").get(id)!!.name)
        assertTrue(made.without(id).list.isEmpty())
        assertEquals(made, made.without(id + 1))
    }

    @Test
    fun summariesAddUpTheLength() {
        fun summary(vararg seconds: Int?) =
            OwnPlaylist(1, "Uji", seconds.mapIndexed { index, length -> song("$index", seconds = length) }).summary
        assertEquals("Belum ada lagu", summary())
        assertEquals("1 lagu", summary(null))
        assertEquals("2 lagu, 7 menit", summary(200, 220))
        assertEquals("1 lagu, 1 jam", summary(3600))
        assertEquals("1 lagu, 1 jam 2 menit", summary(3600 + 125))
    }

    @Test
    fun coversAreOneOrFour() {
        fun covers(vararg urls: String?) = OwnPlaylist(1, "Uji", urls.mapIndexed { index, url -> song("$index", url) }).covers
        assertTrue(covers().isEmpty())
        assertTrue(covers(null).isEmpty())
        assertEquals(listOf("a"), covers(null, "a", "b", "c"))
        assertEquals(listOf("a", "b", "c", "d"), covers("a", "a", "b", "c", "d", "e"))
    }

    @Test
    fun fileRoundTrip() {
        val (one, id) = OwnPlaylists().created("Pagi", listOf(song("a", "https://contoh/a", 61)), 1_800_000_000_123)!!
        val two = one.created("Kosong", emptyList(), 1_800_000_000_124)!!.first
        val read = OwnPlaylists.of(JSONObject(OwnPlaylists.json(two).toString()))
        assertEquals(two, read)
        assertEquals(1_800_000_000_123, id)
        assertEquals(OwnPlaylists(), OwnPlaylists.of(JSONObject("{}")))
        val broken = """{"list": [{"name": "Tanpa pengenal"}, {"id": 7}, {"id": 8, "name": "Utuh", "songs": [{"id": "x"}]}]}"""
        assertEquals(listOf(OwnPlaylist(8, "Utuh")), OwnPlaylists.of(JSONObject(broken)).list)
    }

    @Test
    fun noticesSayWhatWentIn() {
        assertEquals("Lagu ditambahkan ke Pagi.", addedText("Pagi", 1, 1))
        assertEquals("Lagu ini sudah ada di Pagi.", addedText("Pagi", 0, 1))
        assertEquals("12 lagu ditambahkan ke Pagi.", addedText("Pagi", 12, 12))
        assertEquals("5 lagu ditambahkan ke Pagi, 7 sudah ada.", addedText("Pagi", 5, 12))
        assertEquals("Semua lagunya sudah ada di Pagi.", addedText("Pagi", 0, 12))
    }
}
