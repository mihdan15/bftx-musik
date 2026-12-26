package site.bftx.musik.play

import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow

/**
 * Perintah antrean dari tampilan ke layanan pemutar. Dikirim sebagai perintah sesi Media3, karena
 * urutan acak hanya bisa diatur di pemutar milik layanan.
 */
object QueueCommands {
    /** Taruh lagu di [SONG] tepat sesudah lagu yang sedang diputar. */
    const val PLAY_NEXT = "site.bftx.musik.PUTAR_BERIKUTNYA"

    /** Tambahkan lagu di [SONG] di akhir antrean. */
    const val ENQUEUE = "site.bftx.musik.TAMBAH_KE_ANTREAN"

    /** Pindahkan butir antrean nomor [ITEM] ke urutan putar ke-[TO]. */
    const val MOVE = "site.bftx.musik.PINDAH_DI_ANTREAN"

    /** Hapus butir antrean nomor [ITEM]. */
    const val REMOVE = "site.bftx.musik.HAPUS_DARI_ANTREAN"

    /** Hapus semua lagu sesudah lagu yang sedang diputar. */
    const val CLEAR_UPCOMING = "site.bftx.musik.HAPUS_LAGU_BERIKUTNYA"

    /** Timer tidur: [MINUTES] lebih dari nol, [END_OF_SONG], atau nol untuk mematikannya. */
    const val SLEEP = "site.bftx.musik.TIMER_TIDUR"

    const val SONG = "lagu"
    const val ITEM = "butir"

    /** ID lagu di butir [ITEM], supaya butir lain tidak ikut kena kalau antreannya baru berubah. */
    const val ID = "id"
    const val TO = "ke"
    const val MINUTES = "menit"
    const val END_OF_SONG = -1

    val all = listOf(PLAY_NEXT, ENQUEUE, MOVE, REMOVE, CLEAR_UPCOMING, SLEEP)
}

/** Timer tidur yang sedang berjalan. */
sealed interface Sleep {
    /** Musik dijeda saat jam sejak HP menyala (elapsedRealtime) mencapai [atMs]. */
    data class At(val atMs: Long) : Sleep

    /** Musik dijeda di akhir lagu yang sedang diputar. */
    data object EndOfSong : Sleep
}

/** Timer tidur yang dipasang layanan pemutar, untuk ditampilkan. Proses yang sama. */
object SleepTimer {
    internal val current = MutableStateFlow<Sleep?>(null)
    val state: StateFlow<Sleep?> = current
}

/** Hitungan urutan putar saat antrean diubah. Urutan berisi nomor butir antrean. */
object PlayOrder {
    /** Urutan setelah butir nomor [removed] dihapus: butir sesudahnya maju satu nomor. */
    fun afterRemove(order: List<Int>, removed: Int): List<Int> =
        order.filter { it != removed }.map { if (it > removed) it - 1 else it }

    /** Urutan setelah butir baru disisipkan di nomor [inserted], dengan butir baru tepat sesudah [after]. */
    fun afterInsert(order: List<Int>, inserted: Int, after: Int): List<Int> {
        val shifted = order.map { if (it >= inserted) it + 1 else it }.toMutableList()
        val current = if (after >= inserted) after + 1 else after
        val at = shifted.indexOf(current)
        shifted.add(if (at < 0) shifted.size else at + 1, inserted)
        return shifted
    }

    /** Nomor butir sesudah butir [current] menurut [order]. */
    fun upcoming(order: List<Int>, current: Int): List<Int> {
        val at = order.indexOf(current)
        return if (at < 0) emptyList() else order.drop(at + 1)
    }
}
