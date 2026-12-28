package site.bftx.musik.ui

import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.layout.ContentScale
import coil.compose.AsyncImage

/** Alamat gambar YouTube dalam ukuran yang pas, sama dengan `images::sized` di mesin. */
object Images {
    private const val MAX_SIDE = 2048

    /** Tinggi gambar video dari YouTube, yang selebar 400 piksel, dan tinggi versi 640 pikselnya. */
    private const val VIDEO_HEIGHT = 225
    private const val WIDE_VIDEO_HEIGHT = 360

    /**
     * Server gambar Google menerima ukuran di ujung alamat, misalnya `=w120-h120-l90-rj`. Angka
     * lebar, tinggi, dan sisi diganti [pixels]. Alamat lain dikembalikan apa adanya, termasuk
     * gambar video dari i.ytimg.com yang ukurannya tetap.
     */
    fun sized(url: String, pixels: Int): String {
        val side = pixels.coerceIn(1, MAX_SIDE)
        val host = hostOf(url) ?: return url
        if (!isUnder(host, "googleusercontent.com") && !isUnder(host, "ggpht.com")) return url
        val at = url.lastIndexOf('=')
        if (at < 0) return url
        val options = url.substring(at + 1)
        if (options.any { it in "/?&#" }) return url
        var changed = false
        val parts = options.split('-').map { option ->
            val letter = option.firstOrNull()
            val digits = option.drop(1)
            if (letter != null && letter in "whs" && digits.isNotEmpty() && digits.length <= 5 && digits.all { it.isDigit() }) {
                changed = true
                "$letter$side"
            } else {
                option
            }
        }
        return if (changed) url.substring(0, at) + "=" + parts.joinToString("-") else url
    }

    /**
     * Alamat-alamat untuk gambar [url] yang sisi terpendeknya [pixels], dicoba berurutan. Gambar video
     * punya versi yang lebih besar di alamat lain. Video lama tidak selalu memilikinya, jadi alamat
     * aslinya tetap yang terakhir.
     */
    fun addresses(url: String, pixels: Int): List<String> {
        val larger = videoOf(url)?.let { id ->
            when {
                pixels <= VIDEO_HEIGHT -> null
                pixels <= WIDE_VIDEO_HEIGHT + 24 -> "https://i.ytimg.com/vi/$id/sddefault.jpg"
                else -> "https://i.ytimg.com/vi/$id/hq720.jpg"
            }
        }
        return listOfNotNull(larger, sized(url, pixels))
    }

    /** Sebutan gambar di [url], sama untuk semua ukurannya. */
    fun nameOf(url: String): String = videoOf(url)?.let { "https://i.ytimg.com/vi/$it" } ?: sized(url, 1)

    /** Lebar gambar yang diminta alamat [url], kalau disebutkan. */
    fun sideOf(url: String): Int? = url.substringAfterLast('=', "").split('-').firstNotNullOfOrNull { option ->
        option.drop(1).toIntOrNull()?.takeIf { option.first() in "ws" }
    }

    /** ID video pada alamat gambar `https://i.ytimg.com/vi/<id>/...`. */
    private fun videoOf(url: String): String? {
        val path = url.removePrefix("https://i.ytimg.com/").takeIf { it != url } ?: return null
        val id = path.split('/').takeIf { it.size > 2 && it[0] in setOf("vi", "vi_webp") }?.get(1) ?: return null
        return id.takeIf { it.length == 11 && it.all { letter -> letter.isLetterOrDigit() || letter in "-_" } }
    }

    /** Gambar video dari i.ytimg.com: melebar 16:9, bukan sampul persegi. */
    fun isVideoPicture(url: String?): Boolean {
        val host = url?.let(::hostOf) ?: return false
        return isUnder(host, "ytimg.com")
    }

    private fun hostOf(url: String): String? {
        val rest = url.removePrefix("https://").takeIf { url.startsWith("https://") } ?: return null
        val host = rest.substringBefore('/').substringBefore('?').substringBefore('#')
        val plain = host.isNotEmpty() && host.all { it.isLetterOrDigit() || it == '.' || it == '-' }
        return if (plain) host else null
    }

    private fun isUnder(host: String, domain: String): Boolean =
        host == domain || host.endsWith(".$domain")
}

/** Gambar [url] yang memenuhi bidangnya. [pixels] sisi terpendek bidang itu. Alamat yang gagal digantikan yang berikutnya. */
@Composable
fun Picture(url: String, pixels: Int, modifier: Modifier = Modifier) {
    val addresses = remember(url, pixels) { Images.addresses(url, pixels) }
    var tried by remember(addresses) { mutableIntStateOf(0) }
    AsyncImage(
        model = addresses[tried],
        contentDescription = null,
        contentScale = ContentScale.Crop,
        onError = { if (tried < addresses.lastIndex) tried++ },
        modifier = modifier,
    )
}
