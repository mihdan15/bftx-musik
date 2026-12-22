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

    suspend fun home(): List<Shelf> = io { Json.shelves(array(engineCall("home"))) }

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

    /** Alamat audio sebuah lagu. Menunggu jaringan di utas pemanggil. */
    fun streamBlocking(id: String): Stream = Json.stream(obj(engineCall("resolve", JSONObject().put("id", id))))

    /** User-Agent yang harus dipakai untuk mengambil audio. */
    fun userAgent(): String = engineCall("ua") as? String ?: ""

    /** Memakai kuki sesi akun Google, atau kembali tanpa akun kalau [cookies] null. */
    suspend fun setSession(cookies: List<Pair<String, String>>?) = io {
        val args = JSONObject()
        if (cookies == null) {
            args.put("cookies", JSONObject.NULL)
        } else {
            args.put("cookies", JSONArray(cookies.map { JSONArray().put(it.first).put(it.second) }))
        }
        engineCall("set_session", args)
        Unit
    }

    suspend fun account(): Account = io { Json.account(obj(engineCall("account"))) }

    suspend fun library(): AccountLibrary = io { Json.library(obj(engineCall("library"))) }

    /** Benar sekali setelah YouTube menolak sesi akun. Sesinya sudah dilepas mesin. */
    suspend fun sessionRejected(): Boolean = io { engineCall("session_rejected") == true }
}
