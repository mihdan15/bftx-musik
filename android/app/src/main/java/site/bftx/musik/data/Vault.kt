package site.bftx.musik.data

import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import java.io.File
import java.io.FileOutputStream
import java.security.KeyStore
import java.security.KeyStoreException
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.NonCancellable
import kotlinx.coroutines.withContext
import org.json.JSONObject

/**
 * Menyimpan sesi akun Google di `akun.bin`, dienkripsi AES-GCM dengan kunci di Android Keystore.
 * Kuncinya tidak bisa dikeluarkan dari HP ini, jadi berkas yang disalin ke tempat lain tidak terbaca.
 */
class Vault(private val file: File) {
    private val temporary = File(file.parentFile, "${file.name}.tmp")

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
            temporary.delete()
        }
    }

    private suspend fun <T> inTurn(work: () -> T): T = withContext(NonCancellable + turn) { work() }

    private fun read(): SavedAccount? {
        if (!file.exists()) return null
        return patiently {
            val sealed = file.readBytes()
            val start = 1 + sealed[0]
            val cipher = Cipher.getInstance(TRANSFORM)
            val key = existingKey() ?: throw KeyStoreException("kuncinya tidak ada")
            cipher.init(Cipher.DECRYPT_MODE, key, GCMParameterSpec(TAG_BITS, sealed.copyOfRange(1, start)))
            val plain = String(cipher.doFinal(sealed, start, sealed.size - start), Charsets.UTF_8)
            Json.savedAccount(JSONObject(plain))
        }
    }

    private fun write(saved: SavedAccount): Boolean = patiently {
        val cipher = Cipher.getInstance(TRANSFORM)
        cipher.init(Cipher.ENCRYPT_MODE, existingKey() ?: newKey())
        val iv = cipher.iv
        val body = cipher.doFinal(Json.savedAccountJson(saved).toString().toByteArray(Charsets.UTF_8))
        // Ditunggu sampai ada di penyimpanan, supaya tetap utuh kalau HP-nya mati mendadak.
        FileOutputStream(temporary).use { out ->
            out.write(byteArrayOf(iv.size.toByte()) + iv + body)
            out.fd.sync()
        }
        if (!temporary.renameTo(file)) {
            file.delete()
            check(temporary.renameTo(file)) { "berkasnya tidak bisa diganti" }
        }
        true
    } ?: false

    /** Hasil [work]. Yang gagal diulang setelah jeda sebentar. Null kalau tetap gagal. */
    private fun <T> patiently(work: () -> T): T? {
        for (wait in RETRY_WAITS_MS) {
            runCatching(work).onSuccess { return it }
            Thread.sleep(wait)
        }
        return runCatching(work).getOrNull()
    }

    private fun existingKey(): SecretKey? =
        KeyStore.getInstance(KEYSTORE).apply { load(null) }.getKey(ALIAS, null) as? SecretKey

    private fun newKey(): SecretKey {
        val generator = KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, KEYSTORE)
        generator.init(
            KeyGenParameterSpec.Builder(ALIAS, KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT)
                .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
                .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
                .setKeySize(256)
                .build(),
        )
        return generator.generateKey()
    }

    private companion object {
        const val KEYSTORE = "AndroidKeyStore"
        const val ALIAS = "bftx_musik_akun"
        const val TRANSFORM = "AES/GCM/NoPadding"
        const val TAG_BITS = 128

        /** Jeda sebelum Keystore dicoba lagi. */
        val RETRY_WAITS_MS = longArrayOf(200, 800)
    }
}
