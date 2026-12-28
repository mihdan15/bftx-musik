package site.bftx.musik.data

import java.io.File
import java.io.FileOutputStream
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.NonCancellable
import kotlinx.coroutines.withContext
import org.json.JSONObject

/** Menyimpan sesi akun Google di `akun.bin`, dikunci dengan kunci HP ini (lihat [DeviceKey]). */
class Vault(private val file: File) {
    private val key = DeviceKey("bftx_musik_akun")

    /** Satu utas, supaya berkasnya dibaca dan ditulis menurut urutan permintaannya. */
    private val turn = Dispatchers.IO.limitedParallelism(1)

    /**
     * Akun yang tersimpan. Null kalau tidak ada atau tidak bisa dibaca. Berkas yang tidak bisa dibaca
     * dibiarkan, karena Keystore kadang gagal untuk sementara dan berkasnya bisa terbaca lagi nanti.
     */
    suspend fun load(): SavedAccount? = inTurn { read() }

    /** Menyimpan akun. Salah kalau gagal, misalnya karena Keystore di HP ini bermasalah. */
    suspend fun save(saved: SavedAccount): Boolean = inTurn { write(saved) }

    /** Mengubah akun yang tersimpan, kalau ada. Salah kalau gagal. */
    suspend fun update(change: (SavedAccount) -> SavedAccount): Boolean = inTurn {
        !file.exists() || read()?.let { write(change(it)) } == true
    }

    suspend fun clear() {
        inTurn {
            file.delete()
            File(file.parentFile, "${file.name}.tmp").delete()
        }
    }

    private suspend fun <T> inTurn(work: () -> T): T = withContext(NonCancellable + turn) { work() }

    private fun read(): SavedAccount? {
        if (!file.exists()) return null
        return patiently { Json.savedAccount(JSONObject(String(key.unlock(file.readBytes()), Charsets.UTF_8))) }
    }

    private fun write(saved: SavedAccount): Boolean = patiently {
        file.replaceWith(key.lock(Json.savedAccountJson(saved).toString().toByteArray(Charsets.UTF_8)))
        true
    } ?: false
}

/**
 * Mengganti isi berkas ini lewat berkas sementara, dan menunggu sampai isinya ada di penyimpanan, supaya
 * tetap utuh kalau HP-nya mati mendadak.
 */
internal fun File.replaceWith(bytes: ByteArray) {
    val temporary = File(parentFile, "$name.tmp")
    FileOutputStream(temporary).use { out ->
        out.write(bytes)
        out.fd.sync()
    }
    if (!temporary.renameTo(this)) {
        delete()
        check(temporary.renameTo(this)) { "berkasnya tidak bisa diganti" }
    }
}
