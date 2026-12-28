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

/** Satu kata di sebaris lirik: kapan mulai dinyanyikan, dan huruf pertamanya di barisnya. */
data class Word(val ms: Long, val from: Int)

/**
 * Satu baris lirik. [ms] waktu mulai baris, kosong untuk lirik tanpa waktu. [words] waktu tiap katanya,
 * dan [until] kapan kata terakhirnya selesai dinyanyikan.
 */
data class LyricLine(val ms: Long?, val text: String, val words: List<Word> = emptyList(), val until: Long? = null)

/**
 * Lirik: [kind] `synced`, `plain`, atau `instrumental`. [source] `lrclib` atau `youtube`. [foreign]
 * benar kalau ada baris yang bisa diberi bacaan Latin.
 */
data class Lyrics(
    val kind: String,
    val lines: List<LyricLine>,
    val source: String,
    val credit: String?,
    val foreign: Boolean = false,
) {
    val synced: Boolean get() = kind == "synced"
}

/** Terjemahan tiap baris lirik. Baris yang tidak perlu diterjemahkan null. [from] nama bahasa aslinya, kalau dikenal. */
data class Translation(val from: String?, val lines: List<String?>) {
    /** Tidak ada baris yang perlu diterjemahkan. */
    val isEmpty: Boolean get() = lines.all { it == null }
}

/** Satu suasana atau jenis musik di halaman Jelajahi. [params] penanda halamannya, [color] warna `0xAARRGGBB`. */
data class Mood(val title: String, val params: String, val color: Long)

data class Explore(val moods: List<Mood>, val shelves: List<Shelf>)

data class Language(val code: String, val name: String)

/** Setelan equalizer siap pakai. [gains] dalam dB, satu per pita. */
data class Preset(val name: String, val gains: List<Float>)

/** Pilihan dan angka tetap dari mesin. */
data class Catalog(
    val languages: List<Language>,
    /** Frekuensi tiap pita equalizer dalam Hz. */
    val bands: List<Float>,
    val presets: List<Preset>,
    /** Penguatan terbesar tiap pita dalam dB. */
    val maxGain: Float,
    val version: String,
    /** Halaman unduhan. */
    val website: String,
) {
    /** Nama bahasa untuk [code], atau bahasa pertama kalau kodenya tidak dikenal. */
    fun language(code: String): String = (languages.firstOrNull { it.code == code } ?: languages.first()).name
}

/** Versi terbaru di GitHub. [newer] benar kalau lebih baru daripada aplikasi ini. */
data class Latest(val version: String, val newer: Boolean)

/** Satu perubahan di versi baru. [mark] nama gambarnya, [text] di mana menemukannya. */
data class Change(val mark: String, val title: String, val text: String)

/** Yang baru di versi [version]. */
data class News(val version: String, val changes: List<Change>)

data class Account(val name: String, val handle: String?, val photo: String?)

/**
 * Sesi akun Google yang tersimpan: kuki untuk music.youtube.com dan akun saat terakhir diperiksa.
 * [rejected] benar kalau YouTube terakhir kali tidak mengenali sesinya. Penolakannya bisa sementara,
 * jadi sesinya masih disimpan.
 */
data class SavedAccount(val cookies: List<Pair<String, String>>, val account: Account, val rejected: Boolean = false) {
    override fun toString(): String = "SavedAccount(${cookies.size} kuki)"
}

/**
 * Kabar tentang sesi akun yang dipakai mesin. [doubted] benar kalau ada permintaan yang dijawab
 * seolah-olah belum masuk. [cookies] kuki sesinya, kalau YouTube memperbaruinya.
 */
class SessionNews(val doubted: Boolean, val cookies: List<Pair<String, String>>?)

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

    private fun long(o: JSONObject, name: String): Long? = if (o.isNull(name)) null else o.optLong(name)

    /** Waktu dan huruf pertama tiap kata, bergantian dalam satu daftar. */
    private fun words(a: JSONArray?): List<Word> =
        if (a == null) emptyList() else (0 until a.length() / 2).map { Word(a.optLong(2 * it), a.optInt(2 * it + 1)) }

    fun lyrics(o: JSONObject): Lyrics {
        val list = o.optJSONArray("lines") ?: JSONArray()
        val lines = (0 until list.length()).mapNotNull { index ->
            val line = list.optJSONObject(index) ?: return@mapNotNull null
            LyricLine(long(line, "ms"), line.optString("text"), words(line.optJSONArray("words")), long(line, "until"))
        }
        return Lyrics(o.optString("kind"), lines, o.optString("source"), str(o, "credit"), o.optBoolean("foreign"))
    }

    /** Daftar teks yang sebagian barisnya bisa null. */
    fun texts(a: JSONArray): List<String?> = (0 until a.length()).map { if (a.isNull(it)) null else a.optString(it) }

    fun translation(o: JSONObject): Translation =
        Translation(str(o, "from"), texts(o.optJSONArray("lines") ?: JSONArray()))

    fun moodJson(m: Mood): JSONObject =
        JSONObject().put("title", m.title).put("params", m.params).put("color", m.color)

    fun explore(o: JSONObject): Explore {
        val moods = o.optJSONArray("moods") ?: JSONArray()
        return Explore(
            moods = (0 until moods.length()).mapNotNull { index ->
                val mood = moods.optJSONObject(index) ?: return@mapNotNull null
                Mood(str(mood, "title") ?: return@mapNotNull null, str(mood, "params") ?: return@mapNotNull null, mood.optLong("color"))
            },
            shelves = shelves(o.optJSONArray("shelves")),
        )
    }

    fun floats(a: JSONArray): List<Float> = (0 until a.length()).map { a.optDouble(it, 0.0).toFloat() }

    fun catalog(o: JSONObject): Catalog {
        val languages = o.getJSONArray("languages")
        val presets = o.getJSONArray("presets")
        return Catalog(
            languages = (0 until languages.length()).map { index ->
                languages.getJSONObject(index).let { Language(it.getString("code"), it.getString("name")) }
            },
            bands = floats(o.getJSONArray("bands")),
            presets = (0 until presets.length()).map { index ->
                presets.getJSONObject(index).let { Preset(it.getString("name"), floats(it.getJSONArray("gains"))) }
            },
            maxGain = o.getDouble("maxGain").toFloat(),
            version = o.getString("version"),
            website = o.getString("website"),
        )
    }

    fun news(a: JSONArray): List<News> = (0 until a.length()).map { index ->
        val news = a.getJSONObject(index)
        val changes = news.getJSONArray("changes")
        News(
            news.getString("version"),
            (0 until changes.length()).map { number ->
                changes.getJSONObject(number).let { Change(it.getString("mark"), it.getString("title"), it.getString("text")) }
            },
        )
    }

    fun account(o: JSONObject): Account = Account(str(o, "name") ?: "", str(o, "handle"), str(o, "photo"))

    fun accountJson(a: Account): JSONObject = JSONObject()
        .put("name", a.name)
        .put("handle", a.handle ?: JSONObject.NULL)
        .put("photo", a.photo ?: JSONObject.NULL)

    /** Pasangan nama dan nilai kuki. */
    fun cookies(list: JSONArray): List<Pair<String, String>> = (0 until list.length()).map { index ->
        val pair = list.getJSONArray(index)
        pair.getString(0) to pair.getString(1)
    }

    fun cookiesJson(cookies: List<Pair<String, String>>): JSONArray =
        JSONArray(cookies.map { JSONArray().put(it.first).put(it.second) })

    /** Berkas dari versi 0.5.0 belum punya tanda ditolak. */
    fun savedAccount(o: JSONObject): SavedAccount =
        SavedAccount(cookies(o.getJSONArray("cookies")), account(o.getJSONObject("account")), o.optBoolean("rejected"))

    fun savedAccountJson(saved: SavedAccount): JSONObject = JSONObject()
        .put("cookies", cookiesJson(saved.cookies))
        .put("account", accountJson(saved.account))
        .put("rejected", saved.rejected)

    fun sessionNews(o: JSONObject): SessionNews = SessionNews(o.getBoolean("doubted"), o.optJSONArray("cookies")?.let(::cookies))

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
