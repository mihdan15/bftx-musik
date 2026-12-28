package site.bftx.musik.data

import java.io.File
import java.util.concurrent.Executors
import java.util.concurrent.ScheduledFuture
import java.util.concurrent.TimeUnit
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import org.json.JSONArray
import org.json.JSONObject

/** Koleksi di HP ini. Semua daftar urut dari yang terbaru. */
data class LocalLibrary(
    val liked: List<Song> = emptyList(),
    val saved: List<Link> = emptyList(),
    val history: List<Song> = emptyList(),
    val recent: List<Link> = emptyList(),
    /** Pencarian terakhir, tanpa kembar. */
    val searches: List<String> = emptyList(),
) {
    fun isLiked(id: String): Boolean = liked.any { it.id == id }

    fun isSaved(kind: Kind, id: String): Boolean = saved.any { it.kind == kind && it.id == id }

    val isEmpty: Boolean get() = liked.isEmpty() && saved.isEmpty() && history.isEmpty()
}

/** Antrean dan posisi lagu terakhir, untuk dilanjutkan saat aplikasi dibuka lagi. */
data class LastSession(val queue: List<Song>, val index: Int, val positionMs: Long) {
    companion object {
        /**
         * Sesi dari antrean dalam urutan putar. Antrean yang panjang dipotong di sekitar lagu ke-[index].
         * Null kalau [index] di luar antrean.
         */
        fun of(queue: List<Song>, index: Int, positionMs: Long): LastSession? {
            if (index !in queue.indices) return null
            val start = (index - Store.SESSION_SONGS / 2).coerceIn(0, (queue.size - Store.SESSION_SONGS).coerceAtLeast(0))
            val kept = queue.subList(start, (start + Store.SESSION_SONGS).coerceAtMost(queue.size)).toList()
            return LastSession(kept, index - start, positionMs.coerceAtLeast(0))
        }
    }
}

/** Ukuran tulisan lirik. [key] nama yang disimpan, [points] ukuran huruf barisnya. */
enum class LyricsSize(val key: String, val label: String, val points: Float) {
    SMALL("kecil", "Kecil", 16.5f),
    MEDIUM("sedang", "Sedang", 20f),
    LARGE("besar", "Besar", 25f),
    ;

    companion object {
        fun of(key: String): LyricsSize = entries.firstOrNull { it.key == key } ?: MEDIUM
    }
}

/** Musik yang didahulukan di beranda selama belum ada akun. [key] nama yang disimpan dan yang dikenal mesin. */
enum class HomeMusic(val key: String, val label: String) {
    WORLD("world", "Internasional"),
    LOCAL("local", "Lokal"),
    ;

    companion object {
        fun of(key: String): HomeMusic = entries.firstOrNull { it.key == key } ?: WORLD
    }
}

data class Settings(
    /** Setelah antrean habis, lagu serupa diputar. */
    val autoplay: Boolean = true,
    /** Lagu yang lebih nyaring dari acuan YouTube dipelankan. */
    val normalize: Boolean = true,
    /** Pengenal tema di mesin. */
    val theme: String = "malam",
    /** Pengenal warna aksen. Kosong berarti aksen bawaan temanya. */
    val accent: String? = null,
    /** Latar halaman Sedang diputar berupa sampul kabur. Kalau mati, latarnya warna tema. */
    val blurredBackdrop: Boolean = true,
    val homeMusic: HomeMusic = HomeMusic.WORLD,
    /** Equalizer menyala. */
    val equalizer: Boolean = false,
    /** Penguatan tiap pita equalizer dalam dB. Kosong berarti semuanya nol. */
    val gains: List<Float> = emptyList(),
    /** Terjemahan tampil di bawah tiap baris lirik. */
    val translate: Boolean = false,
    /** Kode bahasa tujuan terjemahan lirik. */
    val translateTo: String = "id",
    /** Bacaan Latin tampil di bawah lirik beraksara lain. */
    val latin: Boolean = false,
    val lyricsSize: LyricsSize = LyricsSize.MEDIUM,
    /** Sekali sehari aplikasi memeriksa apakah ada versi baru. */
    val checkUpdates: Boolean = true,
    /** Saat versi baru terakhir diperiksa, dalam detik sejak 1970. */
    val updateChecked: Long = 0,
    /** Versi terbaru yang terakhir ditemukan. */
    val updateFound: String? = null,
    /**
     * Versi yang terakhir dibuka, supaya yang baru diceritakan sekali sesudah diperbarui. Versi sebelum 0.8.0
     * belum mencatatnya.
     */
    val seenVersion: String? = null,
) {
    /** Penguatan [bands] pita yang dikirim ke pemutar: nol semua kalau equalizernya mati. */
    fun appliedGains(bands: Int): FloatArray =
        FloatArray(bands) { if (equalizer) gains.getOrElse(it) { 0f } else 0f }
}

/**
 * Pengaturan, koleksi, dan playlist buatan sendiri di folder aplikasi, sebagai `pengaturan.json`,
 * `koleksi.json`, dan `playlist.json`.
 * Diubah dari utas tampilan saja. Berkas ditulis di utas lain, lewat berkas sementara yang lalu
 * diganti namanya, supaya berkas lama tidak rusak kalau penulisan terputus.
 */
class Store(private val folder: File) {
    private val writer = Executors.newSingleThreadScheduledExecutor { Thread(it, "musik-simpan") }

    /** Penulisan pengaturan yang masih menunggu. */
    private var settingsWrite: ScheduledFuture<*>? = null

    /** Aplikasinya baru dipasang: belum ada yang pernah disimpan. */
    val isNew: Boolean = listOf(LIBRARY, PLAYLISTS, SETTINGS, SESSION).none { File(folder, it).exists() }

    private val _library = MutableStateFlow(readLibrary())
    val library: StateFlow<LocalLibrary> = _library

    private val _playlists = MutableStateFlow(read(PLAYLISTS)?.let { OwnPlaylists.of(it) } ?: OwnPlaylists())
    val playlists: StateFlow<OwnPlaylists> = _playlists

    private val _settings = MutableStateFlow(readSettings())
    val settings: StateFlow<Settings> = _settings

    fun toggleLike(song: Song): Boolean {
        val now = _library.value
        val liked = now.isLiked(song.id)
        val list = if (liked) now.liked.filter { it.id != song.id } else listOf(song) + now.liked
        updateLibrary(now.copy(liked = list))
        return !liked
    }

    fun toggleSave(link: Link): Boolean {
        val now = _library.value
        val saved = now.isSaved(link.kind, link.id)
        val list = if (saved) now.saved.filter { !(it.kind == link.kind && it.id == link.id) } else listOf(link) + now.saved
        updateLibrary(now.copy(saved = list))
        return !saved
    }

    /** Mencatat lagu yang mulai diputar di urutan teratas riwayat, tanpa kembar. */
    fun played(song: Song) {
        val now = _library.value
        if (now.history.firstOrNull()?.id == song.id) return
        updateLibrary(now.copy(history = (listOf(song) + now.history.filter { it.id != song.id }).take(HISTORY_KEPT)))
    }

    /** Mencatat halaman yang dibuka untuk daftar Baru dibuka. */
    fun opened(link: Link) {
        val now = _library.value
        val recent = listOf(link) + now.recent.filter { !(it.kind == link.kind && it.id == link.id) }
        updateLibrary(now.copy(recent = recent.take(RECENT_KEPT)))
    }

    fun clearHistory() = updateLibrary(_library.value.copy(history = emptyList()))

    /** Mencatat pencarian di urutan teratas riwayat cari, tanpa kembar. */
    fun searched(query: String) {
        val text = query.trim()
        if (text.isEmpty()) return
        val now = _library.value
        val searches = listOf(text) + now.searches.filter { !it.equals(text, ignoreCase = true) }
        if (searches.take(SEARCHES_KEPT) == now.searches) return
        updateLibrary(now.copy(searches = searches.take(SEARCHES_KEPT)))
    }

    fun clearSearches() = updateLibrary(_library.value.copy(searches = emptyList()))

    /** Mengubah playlist buatan sendiri. Mengembalikan isinya sesudah diubah. */
    fun updatePlaylists(change: (OwnPlaylists) -> OwnPlaylists): OwnPlaylists {
        val next = change(_playlists.value)
        if (next != _playlists.value) {
            _playlists.value = next
            writer.execute { write(PLAYLISTS, OwnPlaylists.json(next).toString()) }
        }
        return next
    }

    /** Menyimpan sesi terakhir. Disusun dan ditulis di utas penyimpan. */
    fun saveSession(session: LastSession) = writer.execute { write(SESSION, sessionJson(session).toString()) }

    /** Sesi terakhir, kalau ada. Membaca berkas, jadi sebaiknya tidak sering dipanggil. */
    fun loadSession(): LastSession? = read(SESSION)?.let(::session)

    /**
     * Mengubah pengaturan. Berlaku saat itu juga, dan berkasnya ditulis setelah tidak ada perubahan
     * lagi sebentar, karena menggeser pita equalizer mengubahnya puluhan kali per detik.
     */
    fun update(change: (Settings) -> Settings) {
        val next = change(_settings.value)
        if (next == _settings.value) return
        _settings.value = next
        settingsWrite?.cancel(false)
        settingsWrite = writer.schedule(
            { write(SETTINGS, settingsJson(next).toString()) },
            SETTINGS_SETTLE_MS,
            TimeUnit.MILLISECONDS,
        )
    }

    private fun updateLibrary(next: LocalLibrary) {
        _library.value = next
        writer.execute { write(LIBRARY, libraryJson(next).toString()) }
    }

    private fun write(name: String, text: String) {
        runCatching {
            folder.mkdirs()
            val temporary = File(folder, "$name.tmp")
            temporary.writeText(text)
            if (!temporary.renameTo(File(folder, name))) {
                File(folder, name).delete()
                temporary.renameTo(File(folder, name))
            }
        }
    }

    private fun read(name: String): JSONObject? {
        val file = File(folder, name)
        if (!file.exists()) return null
        return runCatching { JSONObject(file.readText()) }.getOrElse {
            // Berkas yang rusak disisihkan supaya tidak tertimpa berkas kosong.
            file.renameTo(File(folder, "$name.rusak"))
            null
        }
    }

    private fun readLibrary(): LocalLibrary {
        val o = read(LIBRARY) ?: return LocalLibrary()
        return LocalLibrary(
            liked = Json.songs(o.optJSONArray("liked")),
            saved = Json.links(o.optJSONArray("saved")),
            history = Json.songs(o.optJSONArray("history")),
            recent = Json.links(o.optJSONArray("recent")),
            searches = o.optJSONArray("searches")?.let { list ->
                (0 until list.length()).mapNotNull { list.optString(it).takeIf(String::isNotBlank) }
            } ?: emptyList(),
        )
    }

    private fun readSettings(): Settings = read(SETTINGS)?.let(::settings) ?: Settings()

    companion object {
        const val LIBRARY = "koleksi.json"
        const val PLAYLISTS = "playlist.json"
        const val SETTINGS = "pengaturan.json"
        const val SESSION = "sesi.json"
        const val SEARCHES_KEPT = 10
        const val SESSION_SONGS = 500
        const val HISTORY_KEPT = 200
        const val RECENT_KEPT = 12

        /** Pengaturan ditulis setelah tidak berubah selama ini. */
        private const val SETTINGS_SETTLE_MS = 400L

        fun settingsJson(s: Settings): JSONObject = JSONObject()
            .put("autoplay", s.autoplay)
            .put("normalize", s.normalize)
            .put("theme", s.theme)
            .put("accent", s.accent ?: JSONObject.NULL)
            .put("blurredBackdrop", s.blurredBackdrop)
            .put("homeMusic", s.homeMusic.key)
            .put("equalizer", s.equalizer)
            .put("gains", JSONArray(s.gains.map { it.toDouble() }))
            .put("translate", s.translate)
            .put("translateTo", s.translateTo)
            .put("latin", s.latin)
            .put("lyricsSize", s.lyricsSize.key)
            .put("checkUpdates", s.checkUpdates)
            .put("updateChecked", s.updateChecked)
            .put("updateFound", s.updateFound ?: JSONObject.NULL)
            .put("seenVersion", s.seenVersion ?: JSONObject.NULL)

        /** Isian yang tidak ada, misalnya dari versi lama, memakai nilai bawaan. */
        fun settings(o: JSONObject): Settings {
            val usual = Settings()
            return Settings(
                autoplay = o.optBoolean("autoplay", usual.autoplay),
                normalize = o.optBoolean("normalize", usual.normalize),
                theme = Json.str(o, "theme") ?: usual.theme,
                accent = Json.str(o, "accent"),
                blurredBackdrop = o.optBoolean("blurredBackdrop", usual.blurredBackdrop),
                homeMusic = HomeMusic.of(o.optString("homeMusic")),
                equalizer = o.optBoolean("equalizer", usual.equalizer),
                gains = o.optJSONArray("gains")?.let(Json::floats) ?: usual.gains,
                translate = o.optBoolean("translate", usual.translate),
                translateTo = Json.str(o, "translateTo") ?: usual.translateTo,
                latin = o.optBoolean("latin", usual.latin),
                lyricsSize = LyricsSize.of(o.optString("lyricsSize")),
                checkUpdates = o.optBoolean("checkUpdates", usual.checkUpdates),
                updateChecked = o.optLong("updateChecked", usual.updateChecked),
                updateFound = Json.str(o, "updateFound"),
                seenVersion = Json.str(o, "seenVersion"),
            )
        }

        fun libraryJson(library: LocalLibrary): JSONObject = JSONObject()
            .put("liked", JSONArray(library.liked.map(Json::songJson)))
            .put("saved", JSONArray(library.saved.map(Json::linkJson)))
            .put("history", JSONArray(library.history.map(Json::songJson)))
            .put("recent", JSONArray(library.recent.map(Json::linkJson)))
            .put("searches", JSONArray(library.searches))

        fun sessionJson(session: LastSession): JSONObject = JSONObject()
            .put("queue", JSONArray(session.queue.map(Json::songJson)))
            .put("index", session.index)
            .put("positionMs", session.positionMs)

        fun session(o: JSONObject): LastSession? =
            LastSession.of(Json.songs(o.optJSONArray("queue")), o.optInt("index", -1), o.optLong("positionMs"))
    }
}
