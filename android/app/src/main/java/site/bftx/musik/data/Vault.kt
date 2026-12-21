package site.bftx.musik.data

import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import java.io.File
import java.security.KeyStore
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec
import org.json.JSONArray
import org.json.JSONObject

/** Sesi akun Google yang tersimpan: kuki untuk music.youtube.com dan akun saat terakhir diperiksa. */
class SavedAccount(val cookies: List<Pair<String, String>>, val account: Account) {
    override fun toString(): String = "SavedAccount(${cookies.size} kuki)"
}

/**
 * Menyimpan sesi akun Google di `akun.bin`, dienkripsi AES-GCM dengan kunci di Android Keystore.
 * Kuncinya tidak bisa dikeluarkan dari HP ini, jadi berkas yang disalin ke tempat lain tidak terbaca.
 */
class Vault(private val file: File) {
    fun load(): SavedAccount? = runCatching {
        if (!file.exists()) return null
        val sealed = file.readBytes()
        val ivLength = sealed[0].toInt()
        val iv = sealed.copyOfRange(1, 1 + ivLength)
        val cipher = Cipher.getInstance(TRANSFORM)
        cipher.init(Cipher.DECRYPT_MODE, key(), GCMParameterSpec(TAG_BITS, iv))
        val plain = String(cipher.doFinal(sealed, 1 + ivLength, sealed.size - 1 - ivLength), Charsets.UTF_8)
        val o = JSONObject(plain)
        val list = o.getJSONArray("cookies")
        val cookies = (0 until list.length()).map { index ->
            val pair = list.getJSONArray(index)
            pair.getString(0) to pair.getString(1)
        }
        SavedAccount(cookies, Json.account(o.getJSONObject("account")))
    }.getOrNull()

    fun save(saved: SavedAccount): Boolean = runCatching {
        val o = JSONObject()
            .put("cookies", JSONArray(saved.cookies.map { JSONArray().put(it.first).put(it.second) }))
            .put("account", Json.accountJson(saved.account))
        val cipher = Cipher.getInstance(TRANSFORM)
        cipher.init(Cipher.ENCRYPT_MODE, key())
        val iv = cipher.iv
        val body = cipher.doFinal(o.toString().toByteArray(Charsets.UTF_8))
        val temporary = File(file.parentFile, "${file.name}.tmp")
        temporary.writeBytes(byteArrayOf(iv.size.toByte()) + iv + body)
        if (!temporary.renameTo(file)) {
            file.delete()
            temporary.renameTo(file)
        }
        true
    }.getOrDefault(false)

    fun clear() {
        file.delete()
        File(file.parentFile, "${file.name}.tmp").delete()
    }

    private fun key(): SecretKey {
        val store = KeyStore.getInstance(KEYSTORE).apply { load(null) }
        (store.getKey(ALIAS, null) as? SecretKey)?.let { return it }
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
    }
}
