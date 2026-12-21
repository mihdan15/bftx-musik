package site.bftx.musik.ui

/** Alamat gambar YouTube dalam ukuran yang pas, sama dengan `images::sized` di mesin. */
object Images {
    private const val MAX_SIDE = 2048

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
