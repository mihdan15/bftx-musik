package site.bftx.musik.data

/**
 * Akun yang tidak dikenali, atau yang belum bisa ditanyakan, ditanyakan lagi setelah jeda-jeda ini,
 * lalu tiap jeda yang terakhir.
 */
private val AGAIN_MS = longArrayOf(30_000L, 5 * 60_000L, 30 * 60_000L, 6 * 60 * 60_000L)

/** Halaman yang meragukan dimuat ulang paling sering sekali dalam selang ini. */
private const val DOUBT_EVERY_MS = 5 * 60_000L

/**
 * Kapan sesi akun Google ditanyakan ke YouTube. Perilakunya sama dengan versi Windows, di
 * crates/app/src/checkup.rs.
 *
 * Satu halaman yang dijawab seolah-olah belum masuk belum berarti sesinya berakhir, jadi akunnya
 * ditanyakan dulu. Sesi yang ternyata tidak dikenali tetap disimpan dan ditanyakan lagi sesekali,
 * karena penolakannya bisa sementara. Semua waktu dalam milidetik.
 */
class Checkups {
    /** Pertanyaannya sedang dikirim. */
    private var asking = false

    /** Ada halaman yang dijawab seolah-olah belum masuk. */
    private var doubted = false

    /** Kapan halaman-halaman seperti itu terakhir dimuat ulang. */
    private var reloaded: Long? = null

    /** Pertanyaan yang gagal sejak terakhir berhasil. */
    private var failures = 0

    /** Sebuah halaman dijawab seolah-olah belum masuk. Benar kalau akunnya perlu ditanyakan sekarang. */
    fun doubt(now: Long): Boolean {
        if (reloaded?.let { now - it < DOUBT_EVERY_MS } == true) return false
        doubted = true
        return !asking
    }

    /** Pertanyaannya dikirim. */
    fun asked() {
        asking = true
    }

    /**
     * YouTube mengenali akunnya. Benar kalau halaman-halaman yang tadi dijawab seolah-olah belum masuk
     * perlu dimuat ulang.
     */
    fun recognized(now: Long): Boolean {
        val again = doubted
        asking = false
        doubted = false
        failures = 0
        if (again) reloaded = now
        return again
    }

    /** Akunnya tidak dikenali, atau YouTube tidak bisa dihubungi. Isinya jeda sampai ditanyakan lagi. */
    fun failed(): Long {
        asking = false
        return AGAIN_MS[minOf(failures++, AGAIN_MS.lastIndex)]
    }
}
