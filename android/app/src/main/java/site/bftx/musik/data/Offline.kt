package site.bftx.musik.data

import java.io.File
import java.io.IOException
import java.security.MessageDigest
import java.security.SecureRandom
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.async
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableSharedFlow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.SharedFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import org.json.JSONArray
import org.json.JSONObject
import site.bftx.musik.EngineError
import site.bftx.musik.engineCall
import site.bftx.musik.ui.Images

/** Lagu yang bisa disimpan offline paling banyak, dan sisi sampul yang ikut disimpan. Sama dengan di Windows. */
const val OFFLINE_LIMIT = 150
const val OFFLINE_COVER = 1024

/** Keadaan sebuah lagu offline. */
enum class Kept {
    NO,

    /** Menunggu giliran atau menunggu internet. */
    WAITING,

    /** Sedang diambil. */
    SAVING,
    YES,
}

/** Lagu-lagu offline. */
data class OfflineList(
    /** Semua lagunya, yang terakhir diminta lebih dulu. */
    val songs: List<Song> = emptyList(),
    /** ID lagu yang belum tersimpan, yang paling dulu diminta lebih dulu. */
    val waiting: List<String> = emptyList(),
    /** ID lagu yang sedang diambil. */
    val saving: String? = null,
) {
    fun of(id: String): Kept = when {
        id == saving -> Kept.SAVING
        id in waiting -> Kept.WAITING
        songs.any { it.id == id } -> Kept.YES
        else -> Kept.NO
    }

    /** Ada lagu yang sudah bisa didengar tanpa internet. */
    val hasSongs: Boolean get() = songs.size > waiting.size

    /** Lagu yang disimpan berikutnya. */
    val next: Song? get() = waiting.firstOrNull()?.let { id -> songs.firstOrNull { it.id == id } }

    fun asked(song: Song): OfflineList =
        if (of(song.id) != Kept.NO) this else copy(songs = listOf(song) + songs, waiting = waiting + song.id)

    fun kept(id: String): OfflineList = copy(waiting = waiting - id)

    fun without(id: String): OfflineList =
        copy(songs = songs.filter { it.id != id }, waiting = waiting - id, saving = saving.takeIf { it != id })

    /** Tanpa semua yang belum tersimpan. */
    fun settled(): OfflineList = OfflineList(songs.filter { it.id !in waiting })
}

/**
 * Lagu yang disimpan untuk didengar tanpa internet, di [folder]: daftarnya, dan untuk tiap lagu audionya yang
 * terkunci (lihat [LockedSong]), sampulnya, dan liriknya. Kunci audionya dibuat di HP ini dan dikunci lagi
 * dengan [DeviceKey]. [picture] mengambil gambar dari internet.
 *
 * Daftarnya diubah dari utas tampilan saja. Lagu yang diminta bersamaan disimpan satu per satu.
 */
class Offline(private val folder: File, private val picture: (String) -> ByteArray?) {
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main.immediate)

    /** Satu utas, supaya daftarnya ditulis menurut urutan perubahannya. */
    private val disk = Dispatchers.IO.limitedParallelism(1)
    private val device = DeviceKey("bftx_musik_offline")

    private val _list = MutableStateFlow(read())
    val list: StateFlow<OfflineList> = _list

    /** Bagian lagu yang sedang diambil, dari 0 sampai 1. */
    private val _part = MutableStateFlow(0f)
    val part: StateFlow<Float> = _part

    /** Kalimat untuk pengguna tentang lagu yang gagal disimpan. */
    private val _notes = MutableSharedFlow<String>(extraBufferCapacity = 4)
    val notes: SharedFlow<String> = _notes

    private var worker: Job? = null

    @Volatile
    private var key: ByteArray? = null

    /** Meminta [song] disimpan. Salah kalau sudah penuh. */
    fun ask(song: Song): Boolean {
        val now = _list.value
        if (now.of(song.id) != Kept.NO) return true
        if (now.songs.size >= OFFLINE_LIMIT) return false
        change(now.asked(song))
        // Yang sedang menunggu internet langsung dicoba lagi.
        if (now.saving == null) {
            worker?.cancel()
            start(0)
        }
        return true
    }

    /** Menghapus lagu [id], atau membatalkan penyimpanannya. */
    fun remove(id: String) {
        val running = _list.value.saving == id
        if (running) runCatching { engineCall("offline_stop", JSONObject().put("id", id)) }
        val first = _list.value.waiting.firstOrNull() == id
        change(_list.value.without(id))
        if (first) {
            worker?.cancel()
            start(0)
        }
        tidy()
    }

    /** Menyimpan lagu-lagu yang menunggu mulai [after] milidetik lagi, kalau belum berjalan. */
    fun start(after: Long) {
        if (worker?.isActive == true || _list.value.waiting.isEmpty()) return
        worker = scope.launch {
            delay(after)
            var failures = 0
            var refusals = 0
            while (true) {
                val song = _list.value.next ?: return@launch
                _part.value = 0f
                _list.value = _list.value.copy(saving = song.id)
                val trouble = save(song)
                _list.value = _list.value.copy(saving = null)
                if (trouble == NETWORK) {
                    delay(UNREACHED_MS)
                    continue
                }
                if (trouble == CUT || (trouble == REFUSED && ++refusals < REFUSALS)) {
                    delay((RETRY_MS shl failures.coerceAtMost(8)).coerceAtMost(LONGEST_MS))
                    failures++
                    continue
                }
                when (trouble) {
                    null -> change(_list.value.kept(song.id))
                    DISK -> {
                        change(_list.value.settled())
                        _notes.tryEmit("Lagu tidak bisa disimpan di HP ini.")
                    }
                    else -> {
                        change(_list.value.without(song.id))
                        _notes.tryEmit("${song.title} tidak bisa disimpan offline.")
                    }
                }
                failures = 0
                refusals = 0
                delay(BETWEEN_MS)
            }
        }
    }

    /**
     * Menghapus berkas yang bukan milik lagu di daftarnya. Dengan [all], juga sisa penyimpanan yang terputus,
     * jadi hanya boleh sebelum ada yang disimpan.
     */
    fun tidy(all: Boolean = false) {
        scope.launch(disk) {
            val names = _list.value.songs.flatMapTo(HashSet()) { song ->
                listOf(name(song.id, SONG), name(song.id, LYRICS)) + listOfNotNull(song.thumb?.let { name(Images.nameOf(it), COVER) })
            }
            val kinds = if (all) setOf(SONG, LYRICS, COVER, "tmp") else setOf(SONG, LYRICS, COVER)
            folder.listFiles()?.filter { it.extension in kinds && it.name !in names }?.forEach { it.delete() }
        }
    }

    /** Lagu [id] yang siap dibaca pemutar, kalau tersimpan. */
    fun open(id: String): LockedSong? {
        if (_list.value.of(id) != Kept.YES) return null
        return try {
            LockedSong(file(id, SONG), key() ?: return null)
        } catch (_: IOException) {
            null
        }
    }

    fun has(id: String): Boolean = _list.value.of(id) == Kept.YES

    /** Lirik lagu [id], kalau tersimpan. */
    fun lyrics(id: String): Lyrics? = runCatching { Json.lyrics(JSONObject(file(id, LYRICS).readText())) }.getOrNull()

    /** Sampul yang tersimpan untuk gambar di [url]. */
    fun cover(url: String): ByteArray? = file(Images.nameOf(url), COVER).takeIf { it.exists() }?.let { runCatching(it::readBytes).getOrNull() }

    /** Mengambil dan menyimpan [song]. Mengembalikan jenis galatnya, atau null kalau berhasil. */
    private suspend fun save(song: Song): String? = coroutineScope {
        val meter = launch {
            while (true) {
                delay(METER_MS)
                val part = runCatching { engineCall("offline_progress", JSONObject().put("id", song.id)) }.getOrNull()
                if (part is Number) _part.value = part.toFloat()
            }
        }
        val cover = async(Dispatchers.IO) { song.thumb?.let(::keepCover) }
        val trouble = withContext(Dispatchers.IO) {
            folder.mkdirs()
            val key = keyOrNew() ?: return@withContext DISK
            val args = JSONObject().put("id", song.id).put("path", file(song.id, SONG).path).put("key", key.toHex())
            try {
                keepLyrics(song, (engineCall("offline_save", args) as JSONObject).getLong("lengthMs"))
                null
            } catch (error: EngineError) {
                error.kind
            }
        }
        cover.await()
        meter.cancel()
        trouble
    }

    private fun keepCover(url: String) {
        val file = file(Images.nameOf(url), COVER)
        if (file.exists()) return
        folder.mkdirs()
        val bytes = Images.addresses(url, OFFLINE_COVER).firstNotNullOfOrNull(picture) ?: return
        runCatching { file.replaceWith(bytes) }
    }

    /** Tanpa lirik pun lagunya sudah bisa didengar. */
    private fun keepLyrics(song: Song, lengthMs: Long) {
        val args = JSONObject().put("song", Json.songJson(song)).put("lengthMs", lengthMs)
        val found = runCatching { engineCall("lyrics", args) }.getOrNull() as? JSONObject ?: return
        runCatching { file(song.id, LYRICS).replaceWith(found.toString().toByteArray()) }
    }

    @Synchronized
    private fun key(): ByteArray? {
        key?.let { return it }
        val file = File(folder, KEY)
        if (!file.exists()) return null
        return patiently { device.unlock(file.readBytes()) }?.also { key = it }
    }

    /** Kunci audionya, dibuat kalau belum ada. Kunci yang masih dipakai lagu lain tidak pernah diganti. */
    @Synchronized
    private fun keyOrNew(): ByteArray? {
        key()?.let { return it }
        if (_list.value.hasSongs) return null
        val fresh = ByteArray(32).also { SecureRandom().nextBytes(it) }
        patiently { File(folder, KEY).replaceWith(device.lock(fresh)) } ?: return null
        key = fresh
        return fresh
    }

    private fun change(next: OfflineList) {
        _list.value = next
        scope.launch(disk) {
            runCatching {
                folder.mkdirs()
                File(folder, LIST).replaceWith(json(next).toString().toByteArray())
            }
        }
    }

    /** Daftar yang tersimpan, tanpa lagu yang berkasnya sudah tidak ada. */
    private fun read(): OfflineList {
        val o = runCatching { JSONObject(File(folder, LIST).readText()) }.getOrNull() ?: return OfflineList()
        val waiting = o.optJSONArray("waiting")?.let { Json.texts(it).filterNotNull() } ?: emptyList()
        val songs = Json.songs(o.optJSONArray("songs")).filter { it.id in waiting || file(it.id, SONG).exists() }
        return OfflineList(songs, waiting.filter { id -> songs.any { it.id == id } })
    }

    private fun file(what: String, kind: String) = File(folder, name(what, kind))

    companion object {
        private const val LIST = "daftar.json"
        private const val KEY = "kunci.bin"

        /** Akhiran berkas audio, lirik, dan sampul. */
        private const val SONG = "lagu"
        private const val LYRICS = "lirik"
        private const val COVER = "gambar"

        /** Jenis galat mesin yang bisa dicoba lagi, dan yang berarti berkasnya tidak bisa ditulis. */
        private const val NETWORK = "network"
        private const val CUT = "cut"
        private const val REFUSED = "refused"
        private const val DISK = "disk"

        /** Jeda antar lagu yang disimpan, supaya permintaannya tidak beruntun. */
        private const val BETWEEN_MS = 2_000L

        /** Jeda sebelum mencoba lagi selama tidak ada internet, supaya lagunya cepat tersimpan begitu internetnya kembali. */
        private const val UNREACHED_MS = 10_000L

        /** Jeda sebelum lagu yang putus di tengah jalan atau ditolak dicoba lagi, berlipat dua sampai [LONGEST_MS]. */
        private const val RETRY_MS = 30_000L
        private const val LONGEST_MS = 5 * 60_000L

        /** Lagu yang ditolak YouTube sebanyak ini tidak dicoba lagi. */
        private const val REFUSALS = 3

        /** Kemajuannya dilihat sesering ini. */
        private const val METER_MS = 150L

        /** Nama berkas berjenis [kind] milik [what]. */
        private fun name(what: String, kind: String): String {
            val hash = MessageDigest.getInstance("SHA-256").digest(what.toByteArray())
            return "${hash.copyOf(16).toHex()}.$kind"
        }

        private fun ByteArray.toHex(): String = joinToString("") { "%02x".format(it) }

        private fun json(list: OfflineList): JSONObject = JSONObject()
            .put("songs", JSONArray(list.songs.map(Json::songJson)))
            .put("waiting", JSONArray(list.waiting))
    }
}
