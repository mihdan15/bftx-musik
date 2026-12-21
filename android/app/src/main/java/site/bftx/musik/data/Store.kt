package site.bftx.musik.data

import java.io.File
import java.util.concurrent.Executors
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
) {
    fun isLiked(id: String): Boolean = liked.any { it.id == id }

    fun isSaved(kind: Kind, id: String): Boolean = saved.any { it.kind == kind && it.id == id }

    val isEmpty: Boolean get() = liked.isEmpty() && saved.isEmpty() && history.isEmpty()
}

data class Settings(
    /** Setelah antrean habis, lagu serupa diputar. */
    val autoplay: Boolean = true,
    /** Lagu yang lebih nyaring dari acuan YouTube dipelankan. */
    val normalize: Boolean = true,
)

/**
 * Pengaturan dan koleksi di folder aplikasi, sebagai `pengaturan.json` dan `koleksi.json`.
 * Diubah dari utas tampilan saja. Berkas ditulis di utas lain, lewat berkas sementara yang lalu
 * diganti namanya, supaya berkas lama tidak rusak kalau penulisan terputus.
 */
class Store(private val folder: File) {
    private val writer = Executors.newSingleThreadExecutor { Thread(it, "musik-simpan") }

    private val _library = MutableStateFlow(readLibrary())
    val library: StateFlow<LocalLibrary> = _library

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

    fun setAutoplay(on: Boolean) = updateSettings(_settings.value.copy(autoplay = on))

    fun setNormalize(on: Boolean) = updateSettings(_settings.value.copy(normalize = on))

    private fun updateLibrary(next: LocalLibrary) {
        _library.value = next
        val text = libraryJson(next).toString()
        writer.execute { write(LIBRARY, text) }
    }

    private fun updateSettings(next: Settings) {
        _settings.value = next
        val text = JSONObject().put("autoplay", next.autoplay).put("normalize", next.normalize).toString()
        writer.execute { write(SETTINGS, text) }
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
        )
    }

    private fun readSettings(): Settings {
        val o = read(SETTINGS) ?: return Settings()
        return Settings(autoplay = o.optBoolean("autoplay", true), normalize = o.optBoolean("normalize", true))
    }

    companion object {
        const val LIBRARY = "koleksi.json"
        const val SETTINGS = "pengaturan.json"
        const val HISTORY_KEPT = 200
        const val RECENT_KEPT = 12

        fun libraryJson(library: LocalLibrary): JSONObject = JSONObject()
            .put("liked", JSONArray(library.liked.map(Json::songJson)))
            .put("saved", JSONArray(library.saved.map(Json::linkJson)))
            .put("history", JSONArray(library.history.map(Json::songJson)))
            .put("recent", JSONArray(library.recent.map(Json::linkJson)))
    }
}
