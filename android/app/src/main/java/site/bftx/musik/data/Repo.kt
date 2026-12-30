package site.bftx.musik.data

import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import org.json.JSONArray
import org.json.JSONObject
import site.bftx.musik.EngineError
import site.bftx.musik.engineCall

/** Permintaan ke mesin, dijalankan di utas jaringan. */
object Repo {
    private suspend fun <T> io(block: () -> T): T = withContext(Dispatchers.IO) { block() }

    private fun array(value: Any): JSONArray =
        value as? JSONArray ?: throw EngineError("parse", "jawaban mesin tidak berbentuk daftar")

    private fun obj(value: Any): JSONObject =
        value as? JSONObject ?: throw EngineError("parse", "jawaban mesin tidak berbentuk objek")

    /** Menyiapkan sambungan ke YouTube, supaya lagu pertama lebih cepat berbunyi. Benar kalau YouTube menjawab. */
    suspend fun warmUp(): Boolean = io { engineCall("warm_up") == true }

    /** Rak-rak beranda. Tanpa akun, [music] menentukan apa yang didahulukan. */
    suspend fun home(music: HomeMusic): List<Shelf> =
        io { Json.shelves(array(engineCall("home", JSONObject().put("music", music.key)))) }

    suspend fun searchSongs(query: String): List<Song> =
        io { Json.songs(array(engineCall("search_songs", JSONObject().put("query", query)))) }

    /** [kind] `albums`, `artists`, atau `playlists`. */
    suspend fun searchLinks(query: String, kind: String): List<Link> = io {
        Json.links(array(engineCall("search_links", JSONObject().put("query", query).put("kind", kind))))
    }

    suspend fun open(kind: Kind, id: String): Page = io {
        Json.page(obj(engineCall("open", JSONObject().put("kind", kind.key).put("id", id))))
            ?: throw EngineError("parse", "halaman tidak dikenal")
    }

    suspend fun radio(id: String): List<Song> = io { Json.songs(array(engineCall("radio", JSONObject().put("id", id)))) }

    /** Saran pencarian YouTube Music untuk teks yang sedang diketik. */
    suspend fun suggest(text: String): List<String> = io {
        val list = array(engineCall("suggest", JSONObject().put("text", text)))
        (0 until list.length()).mapNotNull { list.optString(it).takeIf(String::isNotBlank) }
    }

    /** Lirik lagu, atau null kalau tidak ada di mana pun. */
    suspend fun lyrics(song: Song, lengthMs: Long?): Lyrics? = io {
        val args = JSONObject().put("song", Json.songJson(song))
        if (lengthMs != null && lengthMs > 0) args.put("lengthMs", lengthMs)
        val value = engineCall("lyrics", args)
        if (value == JSONObject.NULL) null else Json.lyrics(obj(value))
    }

    /** Suasana, rilis baru, dan tangga lagu dari halaman jelajah YouTube Music. */
    suspend fun explore(): Explore = io { Json.explore(obj(engineCall("explore"))) }

    /** Rak yang terkait dengan lagu [id]: lagu yang mirip, lalu penyanyi, album, dan playlistnya. */
    suspend fun related(id: String): List<Shelf> = io { Json.shelves(array(engineCall("related", JSONObject().put("id", id)))) }

    /** Rak-rak satu suasana atau jenis musik. */
    suspend fun mood(mood: Mood): List<Shelf> = io { Json.shelves(array(engineCall("mood", Json.moodJson(mood)))) }

    /** Terjemahan baris-baris lirik ke bahasa [to], dari Google Terjemahan. */
    suspend fun translate(lines: List<String>, to: String): Translation = io {
        Json.translation(obj(engineCall("translate", JSONObject().put("lines", JSONArray(lines)).put("to", to))))
    }

    /** Bacaan Latin baris-baris lirik. Null untuk baris yang sudah berhuruf Latin. */
    suspend fun latin(lines: List<String>): List<String?> = io {
        Json.texts(array(engineCall("latin", JSONObject().put("lines", JSONArray(lines)))))
    }

    /** Versi terbaru di GitHub. */
    suspend fun latest(): Latest = io {
        val found = obj(engineCall("latest"))
        Latest(found.getString("version"), found.getBoolean("newer"))
    }

    /**
     * Akun dari sesi yang sedang dipakai. Galat `signed_out` baru datang setelah YouTube beberapa kali
     * menjawab tidak mengenal sesinya, jadi bisa butuh beberapa detik.
     */
    suspend fun account(): Account = io { Json.account(obj(engineCall("account"))) }

    suspend fun library(): AccountLibrary = io { Json.library(obj(engineCall("library"))) }

    /**
     * Akun dari sesi yang belum dipakai: yang baru didapat, atau yang terakhir ditolak YouTube. Kukinya
     * kembali dalam keadaan terbaru.
     */
    suspend fun recognize(cookies: List<Pair<String, String>>): SavedAccount = io {
        Json.savedAccount(obj(engineCall("recognize", JSONObject().put("cookies", Json.cookiesJson(cookies)))))
    }

    // Yang di bawah ini tidak menunggu jaringan, jadi boleh dipanggil di utas tampilan.

    /** Benar kalau [version] lebih baru daripada aplikasi ini. */
    fun isNewer(version: String): Boolean = engineCall("newer", JSONObject().put("version", version)) == true

    /** Yang baru sejak versi [since] sampai versi ini, yang terbaru lebih dulu. Tanpa [since], semuanya. */
    fun news(since: String?): List<News> = Json.news(array(engineCall("news", JSONObject().put("since", since ?: JSONObject.NULL))))

    /**
     * Yang baru sejak versi [seen] yang terakhir dibuka. Null kalau versi ini sudah pernah dibuka, atau HP ini
     * pernah memakai versi yang lebih baru. Pemasangan baru ([fresh]) tidak diceritakan apa-apa.
     */
    fun untold(seen: String?, fresh: Boolean): List<News>? = when {
        seen == null -> if (fresh) emptyList() else news(null)
        seen == catalog.version || isNewer(seen) -> null
        else -> news(seen)
    }

    /** Pilihan dan angka tetap dari mesin. */
    val catalog: Catalog by lazy { Json.catalog(obj(engineCall("catalog"))) }

    private fun look(theme: String, accent: String?, cover: Long?): JSONObject = JSONObject()
        .put("theme", theme)
        .put("accent", accent ?: JSONObject.NULL)
        .put("cover", cover ?: JSONObject.NULL)

    /** Warna tema [theme] dengan aksen [accent]. [cover] warna utama sampul lagu yang diputar. */
    fun palet(theme: String, accent: String?, cover: Long?): Palet =
        PaletJson.palet(obj(engineCall("palette", look(theme, accent, cover))))

    /** Semua tema dan aksen yang bisa dipilih, dengan warnanya. */
    fun looks(theme: String, accent: String?, cover: Long?): Looks =
        PaletJson.looks(obj(engineCall("themes", look(theme, accent, cover))))

    /** Warna yang paling menonjol di antara [pixels], piksel `0xAARRGGBB` sebuah sampul kecil. */
    fun coverColor(pixels: IntArray): Long {
        val list = JSONArray()
        for (pixel in pixels) list.put(pixel.toLong() and 0xFFFFFFFFL)
        return (engineCall("cover_color", JSONObject().put("pixels", list)) as Number).toLong()
    }

    /** Alamat audio sebuah lagu. Menunggu jaringan di utas pemanggil. */
    fun streamBlocking(id: String): Stream = Json.stream(obj(engineCall("resolve", JSONObject().put("id", id))))

    /** User-Agent yang harus dipakai untuk mengambil audio. */
    fun userAgent(): String = engineCall("ua") as? String ?: ""

    /** Memakai kuki sesi akun Google, atau kembali tanpa akun kalau [cookies] null. */
    fun setSession(cookies: List<Pair<String, String>>?) {
        engineCall("set_session", JSONObject().put("cookies", cookies?.let(Json::cookiesJson) ?: JSONObject.NULL))
    }

    /** Kabar tentang sesi yang dipakai sejak terakhir ditanya. */
    fun sessionNews(): SessionNews = Json.sessionNews(obj(engineCall("session_news")))
}
