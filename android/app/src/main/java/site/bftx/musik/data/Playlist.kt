package site.bftx.musik.data

import org.json.JSONArray
import org.json.JSONObject

/**
 * Playlist buatan pengguna. [id] tidak berubah walaupun namanya diganti. [songs] urut seperti
 * disusun pengguna, tanpa kembar.
 */
data class OwnPlaylist(val id: Long, val name: String, val songs: List<Song> = emptyList()) {
    /** Semua [others] sudah ada di playlist ini. */
    fun containsAll(others: List<Song>): Boolean {
        val known = songs.mapTo(HashSet()) { it.id }
        return others.isNotEmpty() && others.all { it.id in known }
    }

    /** Jumlah lagu dan lama semuanya, misalnya `12 lagu, 48 menit`. */
    val summary: String
        get() {
            if (songs.isEmpty()) return "Belum ada lagu"
            val count = "${songs.size} lagu"
            val seconds = songs.sumOf { (it.duration ?: 0).toLong() }
            val hours = seconds / 3600
            val minutes = seconds % 3600 / 60
            return when {
                hours == 0L && minutes == 0L -> count
                hours == 0L -> "$count, $minutes menit"
                minutes == 0L -> "$count, $hours jam"
                else -> "$count, $hours jam $minutes menit"
            }
        }

    /**
     * Sampul untuk gambar playlist: empat sampul pertama yang berbeda, atau satu saja kalau
     * jumlahnya kurang dari empat.
     */
    val covers: List<String>
        get() {
            val covers = songs.asSequence().mapNotNull { it.thumb }.distinct().take(4).toList()
            return if (covers.size == 4) covers else covers.take(1)
        }
}

/** Semua playlist buatan pengguna, yang terbaru dibuat lebih dulu. */
data class OwnPlaylists(val list: List<OwnPlaylist> = emptyList()) {
    fun get(id: Long): OwnPlaylist? = list.firstOrNull { it.id == id }

    /**
     * Playlist baru berisi [songs] di urutan teratas, dan pengenalnya. Null kalau namanya kosong.
     * [now] waktu sekarang dalam milidetik.
     */
    fun created(name: String, songs: List<Song>, now: Long): Pair<OwnPlaylists, Long>? {
        val clean = cleanName(name) ?: return null
        // Dua playlist yang dibuat pada milidetik yang sama tetap berbeda.
        var id = now
        while (get(id) != null) id++
        return OwnPlaylists(listOf(OwnPlaylist(id, clean, songs.distinctBy { it.id })) + list) to id
    }

    fun renamed(id: Long, name: String): OwnPlaylists {
        val clean = cleanName(name) ?: return this
        return change(id) { it.copy(name = clean) }
    }

    fun without(id: Long): OwnPlaylists = OwnPlaylists(list.filter { it.id != id })

    /** Menambahkan [songs] di belakang. Lagu yang sudah ada dilewati. */
    fun added(id: Long, songs: List<Song>): OwnPlaylists = change(id) { it.copy(songs = (it.songs + songs).distinctBy(Song::id)) }

    /** Mengeluarkan lagu [songId]. */
    fun removed(id: Long, songId: String): OwnPlaylists =
        change(id) { playlist -> playlist.copy(songs = playlist.songs.filter { it.id != songId }) }

    /** Memindahkan lagu [songId] supaya menjadi lagu ke-[to]. */
    fun moved(id: Long, songId: String, to: Int): OwnPlaylists = change(id) { playlist ->
        playlist.copy(songs = playlist.songs.moved(playlist.songs.indexOfFirst { it.id == songId }, to))
    }

    private fun change(id: Long, change: (OwnPlaylist) -> OwnPlaylist): OwnPlaylists =
        OwnPlaylists(list.map { if (it.id == id) change(it) else it })

    companion object {
        /** Panjang nama playlist paling banyak, dalam huruf. */
        const val NAME_LENGTH = 80

        /** Nama tanpa spasi berlebih, dipotong kalau terlalu panjang. Null kalau tidak ada isinya. */
        fun cleanName(name: String): String? =
            shortened(name.split(Regex("\\s+")).filter { it.isNotEmpty() }.joinToString(" ")).trim().ifEmpty { null }

        /** [NAME_LENGTH] huruf pertama dari [name]. Emoji tidak terpotong di tengahnya. */
        fun shortened(name: String): String {
            val letters = name.codePointCount(0, name.length)
            return if (letters <= NAME_LENGTH) name else name.substring(0, name.offsetByCodePoints(0, NAME_LENGTH))
        }

        fun json(playlists: OwnPlaylists): JSONObject = JSONObject().put(
            "list",
            JSONArray(
                playlists.list.map {
                    JSONObject().put("id", it.id).put("name", it.name).put("songs", JSONArray(it.songs.map(Json::songJson)))
                },
            ),
        )

        /** Playlist tanpa pengenal atau nama dilewati. */
        fun of(o: JSONObject): OwnPlaylists {
            val list = o.optJSONArray("list") ?: return OwnPlaylists()
            return OwnPlaylists(
                (0 until list.length()).mapNotNull { index ->
                    val item = list.optJSONObject(index) ?: return@mapNotNull null
                    val id = item.optLong("id").takeIf { it > 0 } ?: return@mapNotNull null
                    val name = Json.str(item, "name") ?: return@mapNotNull null
                    OwnPlaylist(id, name, Json.songs(item.optJSONArray("songs")).distinctBy { it.id })
                }.distinctBy { it.id },
            )
        }
    }
}

/** Daftar ini dengan isi ke-[from] dipindah menjadi yang ke-[to]. Urutan di luar daftar diabaikan. */
fun <T> List<T>.moved(from: Int, to: Int): List<T> =
    if (from == to || from !in indices || to !in indices) this else toMutableList().apply { add(to, removeAt(from)) }

/** Keterangan setelah [total] lagu dimasukkan ke playlist [name], dan [added] di antaranya benar-benar masuk. */
fun addedText(name: String, added: Int, total: Int): String = when {
    added == 0 && total == 1 -> "Lagu ini sudah ada di $name."
    added == 0 -> "Semua lagunya sudah ada di $name."
    total == 1 -> "Lagu ditambahkan ke $name."
    added == total -> "$total lagu ditambahkan ke $name."
    else -> "$added lagu ditambahkan ke $name, ${total - added} sudah ada."
}
