package site.bftx.musik.data

import org.json.JSONArray
import org.json.JSONObject

/** Nama yang punya halaman sendiri: penyanyi atau album. */
data class Named(val name: String, val id: String?)

data class Song(
    val id: String,
    val title: String,
    val artists: List<Named>,
    val album: Named?,
    /** Panjang lagu dalam detik, kalau diketahui. */
    val duration: Int?,
    val thumb: String?,
    val explicit: Boolean,
) {
    val artistLine: String get() = artists.joinToString(", ") { it.name }
}

enum class Kind(val key: String) {
    ALBUM("album"),
    PLAYLIST("playlist"),
    ARTIST("artist"),
    ;

    companion object {
        fun of(key: String): Kind? = entries.firstOrNull { it.key == key }
    }
}

/** Tautan ke halaman album, playlist, atau penyanyi. */
data class Link(val kind: Kind, val id: String, val title: String, val subtitle: String, val thumb: String?)

sealed interface Card {
    data class OfSong(val song: Song) : Card

    data class OfLink(val link: Link) : Card
}

data class Shelf(val title: String, val cards: List<Card>)

data class Page(
    val kind: Kind,
    val id: String,
    val title: String,
    val subtitle: String,
    val thumb: String?,
    val songs: List<Song>,
    val shelves: List<Shelf>,
) {
    fun link(): Link = Link(kind, id, title, subtitle, thumb)
}

/** Antrean radio: lagu [song] lebih dulu, lalu lagu serupanya tanpa lagu itu sendiri dan tanpa kembar. */
fun radioQueue(song: Song, similar: List<Song>): List<Song> {
    val seen = hashSetOf(song.id)
    return listOf(song) + similar.filter { seen.add(it.id) }
}

/** Alamat lagu di YouTube Music. */
fun songLink(id: String): String = "https://music.youtube.com/watch?v=$id"

/** Satu baris lirik. [ms] waktu mulai baris, kosong untuk lirik tanpa waktu. */
data class LyricLine(val ms: Long?, val text: String)

/** Lirik: [kind] `synced`, `plain`, atau `instrumental`. [source] `lrclib` atau `youtube`. */
data class Lyrics(val kind: String, val lines: List<LyricLine>, val source: String, val credit: String?) {
    val synced: Boolean get() = kind == "synced"
}

data class Account(val name: String, val handle: String?, val photo: String?)

data class AccountLibrary(
    val playlists: List<Link>,
    val albums: List<Link>,
    val artists: List<Link>,
    val history: List<Song>,
) {
    val isEmpty: Boolean get() = playlists.isEmpty() && albums.isEmpty() && artists.isEmpty() && history.isEmpty()
}

/**
 * Alamat audio sebuah lagu. [hls] alamat daftar audio HLS, [url] berkas utuhnya. Keduanya memuat
 * alamat IP pengguna, jadi jangan ditulis ke log.
 */
data class Stream(
    val id: String,
    val hls: String?,
    val url: String,
    val length: Long?,
    val ua: String,
    val loudness: Double?,
    val duration: Int?,
)

/** Membaca dan menulis bentuk JSON mesin (lihat crates/android/src/dto.rs). */
object Json {
    fun str(o: JSONObject, name: String): String? =
        if (o.isNull(name)) null else o.optString(name).takeIf { it.isNotEmpty() }

    private fun named(o: JSONObject?): Named? {
        if (o == null) return null
        val name = str(o, "name") ?: return null
        return Named(name, str(o, "id"))
    }

    private fun namedJson(n: Named): JSONObject = JSONObject().put("name", n.name).put("id", n.id ?: JSONObject.NULL)

    fun song(o: JSONObject): Song? {
        val id = str(o, "id") ?: return null
        val title = str(o, "title") ?: return null
        val artists = o.optJSONArray("artists")?.let { list ->
            (0 until list.length()).mapNotNull { named(list.optJSONObject(it)) }
        } ?: emptyList()
        return Song(
            id = id,
            title = title,
            artists = artists,
            album = named(o.optJSONObject("album")),
            duration = if (o.isNull("duration")) null else o.optInt("duration"),
            thumb = str(o, "thumb"),
            explicit = o.optBoolean("explicit"),
        )
    }

    fun songJson(s: Song): JSONObject = JSONObject()
        .put("id", s.id)
        .put("title", s.title)
        .put("artists", JSONArray(s.artists.map(::namedJson)))
        .put("album", s.album?.let(::namedJson) ?: JSONObject.NULL)
        .put("duration", s.duration ?: JSONObject.NULL)
        .put("thumb", s.thumb ?: JSONObject.NULL)
        .put("explicit", s.explicit)

    fun songs(a: JSONArray?): List<Song> =
        if (a == null) emptyList() else (0 until a.length()).mapNotNull { a.optJSONObject(it)?.let(::song) }

    fun link(o: JSONObject): Link? {
        val kind = Kind.of(o.optString("kind")) ?: return null
        val id = str(o, "id") ?: return null
        val title = str(o, "title") ?: return null
        return Link(kind, id, title, str(o, "subtitle") ?: "", str(o, "thumb"))
    }

    fun linkJson(l: Link): JSONObject = JSONObject()
        .put("kind", l.kind.key)
        .put("id", l.id)
        .put("title", l.title)
        .put("subtitle", l.subtitle)
        .put("thumb", l.thumb ?: JSONObject.NULL)

    fun links(a: JSONArray?): List<Link> =
        if (a == null) emptyList() else (0 until a.length()).mapNotNull { a.optJSONObject(it)?.let(::link) }

    fun shelf(o: JSONObject): Shelf? {
        val title = str(o, "title") ?: return null
        val list = o.optJSONArray("cards") ?: return null
        val cards = (0 until list.length()).mapNotNull { index ->
            val card = list.optJSONObject(index) ?: return@mapNotNull null
            card.optJSONObject("song")?.let(::song)?.let { Card.OfSong(it) }
                ?: card.optJSONObject("link")?.let(::link)?.let { Card.OfLink(it) }
        }
        return if (cards.isEmpty()) null else Shelf(title, cards)
    }

    fun shelves(a: JSONArray?): List<Shelf> =
        if (a == null) emptyList() else (0 until a.length()).mapNotNull { a.optJSONObject(it)?.let(::shelf) }

    fun page(o: JSONObject): Page? {
        val kind = Kind.of(o.optString("kind")) ?: return null
        val id = str(o, "id") ?: return null
        return Page(
            kind = kind,
            id = id,
            title = str(o, "title") ?: "",
            subtitle = str(o, "subtitle") ?: "",
            thumb = str(o, "thumb"),
            songs = songs(o.optJSONArray("songs")),
            shelves = shelves(o.optJSONArray("shelves")),
        )
    }

    fun lyrics(o: JSONObject): Lyrics {
        val list = o.optJSONArray("lines") ?: JSONArray()
        val lines = (0 until list.length()).mapNotNull { index ->
            val line = list.optJSONObject(index) ?: return@mapNotNull null
            LyricLine(if (line.isNull("ms")) null else line.optLong("ms"), line.optString("text"))
        }
        return Lyrics(o.optString("kind"), lines, o.optString("source"), str(o, "credit"))
    }

    fun account(o: JSONObject): Account = Account(str(o, "name") ?: "", str(o, "handle"), str(o, "photo"))

    fun accountJson(a: Account): JSONObject = JSONObject()
        .put("name", a.name)
        .put("handle", a.handle ?: JSONObject.NULL)
        .put("photo", a.photo ?: JSONObject.NULL)

    fun library(o: JSONObject): AccountLibrary = AccountLibrary(
        playlists = links(o.optJSONArray("playlists")),
        albums = links(o.optJSONArray("albums")),
        artists = links(o.optJSONArray("artists")),
        history = songs(o.optJSONArray("history")),
    )

    fun stream(o: JSONObject): Stream = Stream(
        id = o.getString("id"),
        hls = str(o, "hls"),
        url = o.getString("url"),
        length = if (o.isNull("length")) null else o.optLong("length"),
        ua = o.getString("ua"),
        loudness = if (o.isNull("loudness")) null else o.optDouble("loudness"),
        duration = if (o.isNull("duration")) null else o.optInt("duration"),
    )
}

/**
 * Nomor baris lirik yang sedang dinyanyikan pada [positionMs]: baris terakhir yang waktunya sudah
 * lewat. -1 sebelum baris pertama. Baris tanpa waktu dilewati.
 */
fun lyricLineAt(lines: List<LyricLine>, positionMs: Long): Int {
    var found = -1
    for ((index, line) in lines.withIndex()) {
        val ms = line.ms ?: continue
        if (ms <= positionMs) found = index else break
    }
    return found
}
