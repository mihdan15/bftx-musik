package site.bftx.musik.data

import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import java.security.KeyStore
import java.security.KeyStoreException
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec

/** Penyandian untuk semua yang dikunci aplikasi ini. */
internal const val AES_GCM = "AES/GCM/NoPadding"

/** Panjang tanda pemeriksanya. */
internal const val TAG_BITS = 128

/**
 * Kunci bernama [alias] di Android Keystore. Kuncinya tidak bisa dikeluarkan dari HP ini, jadi berkas yang
 * disalin ke tempat lain tidak terbaca. Keystore kadang gagal untuk sementara, lihat [patiently].
 */
internal class DeviceKey(private val alias: String) {
    /** Mengunci [plain]. Kuncinya dibuat kalau belum ada. */
    fun lock(plain: ByteArray): ByteArray {
        val cipher = Cipher.getInstance(AES_GCM)
        cipher.init(Cipher.ENCRYPT_MODE, existing() ?: new())
        val iv = cipher.iv
        return byteArrayOf(iv.size.toByte()) + iv + cipher.doFinal(plain)
    }

    /** Membuka hasil [lock]. */
    fun unlock(sealed: ByteArray): ByteArray {
        val start = 1 + sealed[0]
        val cipher = Cipher.getInstance(AES_GCM)
        val key = existing() ?: throw KeyStoreException("kuncinya tidak ada")
        cipher.init(Cipher.DECRYPT_MODE, key, GCMParameterSpec(TAG_BITS, sealed.copyOfRange(1, start)))
        return cipher.doFinal(sealed, start, sealed.size - start)
    }

    private fun existing(): SecretKey? =
        KeyStore.getInstance(KEYSTORE).apply { load(null) }.getKey(alias, null) as? SecretKey

    private fun new(): SecretKey {
        val generator = KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, KEYSTORE)
        generator.init(
            KeyGenParameterSpec.Builder(alias, KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT)
                .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
                .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
                .setKeySize(256)
                .build(),
        )
        return generator.generateKey()
    }

    private companion object {
        const val KEYSTORE = "AndroidKeyStore"
    }
}

/** Jeda sebelum Keystore dicoba lagi. */
private val RETRY_WAITS_MS = longArrayOf(200, 800)

/** Hasil [work]. Yang gagal diulang setelah jeda sebentar. Null kalau tetap gagal. */
internal fun <T> patiently(work: () -> T): T? {
    for (wait in RETRY_WAITS_MS) {
        runCatching(work).onSuccess { return it }
        Thread.sleep(wait)
    }
    return runCatching(work).getOrNull()
}
