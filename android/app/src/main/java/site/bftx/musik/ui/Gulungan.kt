package site.bftx.musik.ui

import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import kotlin.math.abs
import kotlin.math.exp
import kotlin.math.min
import kotlin.math.roundToInt
import kotlinx.coroutines.channels.Channel
import site.bftx.musik.data.LyricLine

/*
 * Gerak gulungan lirik, sama dengan versi desktop di crates/app/src/roll.rs.
 *
 * Baris yang dinyanyikan tajam dan paling besar, dan hurufnya menyala satu per satu mengikuti nyanyiannya
 * (Nyala.kt). Baris lain redup, sedikit lebih kecil, dan makin kabur makin jauh darinya (Kabur.kt). Sedikit
 * sebelum giliran baris berikutnya, fokusnya berpindah: baris itu menajam dan menyala, yang lama mengabur,
 * dan semuanya meluncur ke tempat baru bersusulan dari atas ke bawah.
 *
 * Letak lagu dihitung dalam milidetik, dan waktu layar dalam nanodetik.
 */

/** Letak baris yang dinyanyikan di bidang lirik, dihitung dari atas. */
internal const val ANCHOR = 0.38f

/** Baris mulai meluncur dan menyala sedikit sebelum dinyanyikan, supaya sudah terbaca saat gilirannya. */
private const val SCROLL_LEAD = 320f
private const val LIGHT_LEAD = 200f

/** Jeda tanpa vokal sepanjang ini ditandai tiga titik. */
private const val REST_MS = 4_000L

/** Titik-titik jeda terisi sedikit demi sedikit, sesering ini. */
private const val DOTS_MS = 100L

/** Liriknya mengikuti lagu lagi selama ini setelah jari yang menggulungnya diangkat. */
private const val FREE_MS = 3_500L

/** Berapa lama baris yang diketuk dianggap dinyanyikan sambil menunggu pemutar sampai di sana. */
private const val SEEKING_MS = 1_200L

/** Lama lirik yang baru datang memudar masuk. */
private const val FRESH_MS = 300f

/** Selama hanya hurufnya yang menyala, layar 90 dan 120 Hz cukup digambar sesering ini. */
private const val CALM_MS = 13f

/** Dari sejauh mana baris yang baru datang naik ke tempatnya, dihitung dari ukuran hurufnya. Yang lebih jauh mulai lebih jauh. */
private const val ENTRANCE = 0.8f
private const val SPREAD = 0.32f

/** Kekuatan pegas untuk letak barisnya, untuk terang dan kaburnya, dan untuk besarnya. */
internal const val PULL = 9.5f
private const val REFOCUS = 13f
private const val GROW = 11f

/** Selisih waktu berangkat antara satu baris dan baris di bawahnya, untuk sekian baris pertama. */
private const val STAGGER_MS = 40f
private const val STAGGERED = 8

/** Rupa satu baris: terangnya dari 0 sampai 1, kaburnya dari 0 sampai [Kabur.MOST], dan besarnya dari 0 (paling kecil) sampai 1. */
internal data class Look(val light: Float, val blur: Float, val size: Float)

/** Rupa baris yang dinyanyikan, dan isi yang sedang tidak tampil. */
internal val SUNG = Look(1f, 0f, 1f)
private val HIDDEN = Look(0f, 0f, 1f)

/** Baris lain menurut jaraknya dari yang dinyanyikan, mulai dari satu baris. Yang lebih jauh memakai yang terakhir. */
internal val WAITING = listOf(Look(0.38f, 0.8f, 0f), Look(0.34f, 1.4f, 0f), Look(0.30f, 2.0f, 0f), Look(0.26f, 2.5f, 0f))

/** Semua baris selama liriknya digulung sendiri: tajam supaya mudah dibaca. */
private val BROWSED = Look(0.62f, 0f, 0f)

/** Belum ada baris yang dinyanyikan: kosong, tepat sebelum baris pertama. */
private val NOTHING = 0..-1

/** Seberapa jauh baris lain dikecilkan. */
internal const val SMALLER = 0.08f

/** Nilai yang ditarik ke tujuannya seperti pegas yang teredam pas: mulai pelan, lalu berhenti tanpa melewati tujuannya. */
internal class Spring {
    var at = 0f
        private set
    private var speed = 0f

    fun jump(to: Float) {
        at = to
        speed = 0f
    }

    /** Maju [dt] detik menuju [goal]. Jarak [near] sudah dianggap sampai. Benar selama masih bergerak. */
    fun pull(goal: Float, strength: Float, dt: Float, near: Float): Boolean {
        val away = at - goal
        if (abs(away) < near && abs(speed) < near * 20f) {
            jump(goal)
            return false
        }
        val push = speed + strength * away
        val left = exp(-strength * dt)
        at = goal + (away + push * dt) * left
        speed = (speed - strength * push * dt) * left
        return true
    }
}

/** Isi satu baris gulungan. */
internal sealed interface Part {
    /** Baris lirik ke-[line]. */
    data class Words(val line: Int) : Part

    /** Jeda tanpa vokal sampai [until]. */
    data class Rest(val until: Long) : Part

    /** Sesudah baris terakhir selesai dinyanyikan. */
    data object End : Part

    /** Isi di bawah baris terakhir. */
    data object Foot : Part
}

/** Satu baris gulungan. [at] mulainya di lagu, [until] kapan selesai dinyanyikan, dan [apart] benar kalau ada baris kosong di atasnya. */
@Stable
internal class RollRow(val part: Part, val at: Long, val until: Long? = null, val apart: Boolean = false) {
    /** Banyaknya baris lirik sebelum baris ini. */
    var order = 0
    var height = 0f

    /** Tepi atasnya dihitung dari awal lirik. */
    var top = 0f

    /** Tepi atasnya di layar, dihitung dari garis jangkar. */
    val y = Spring()

    /** Tempat yang sedang dituju, dan kapan ia mulai menuju tempat barunya. */
    private var goal = 0f
    private var due: Long? = null
    val light = Spring()
    val blur = Spring()
    val size = Spring()

    /** Terangnya sesaat sebelum mulai dinyanyikan. */
    private var waited = 0f

    /** Kepekatannya di layar, sudah dengan terang dan tepi bidangnya. */
    var alpha = 0f

    /** Bertambah tiap rupanya berubah, jadi yang digambar ulang hanya baris yang berubah. */
    var drawn by mutableIntStateOf(0)
        private set

    /** Gambar kaburnya, dibuat begitu barisnya akan terlihat. */
    var soft by mutableStateOf<Kabur?>(null)

    val isWords: Boolean get() = part is Part.Words
    val bottom: Float get() = top + height

    /** Menuju tempat [target] mulai [delay] milidetik lagi. Maju [dt] detik, dan benar selama belum diam di sana. */
    fun glide(target: Float, delay: Float, now: Long, dt: Float): Boolean {
        if (target == goal) {
            due = null
        } else {
            val leaves = due ?: (now + (delay * 1_000_000f).toLong()).also { due = it }
            if (now >= leaves) {
                goal = target
                due = null
            }
        }
        val moving = y.pull(goal, PULL, dt, 0.4f)
        return moving || due != null
    }

    fun jump(target: Float) {
        y.jump(target)
        goal = target
        due = null
    }

    /** Naik ke [target] dari [below] piksel di bawahnya. */
    fun rise(target: Float, below: Float) {
        jump(target)
        y.jump(target + below)
    }

    /** Berubah menuju rupa [look]. Benar selama belum sama. */
    fun turn(look: Look, dt: Float): Boolean {
        val wasLight = light.at
        val wasBlur = blur.at
        val wasSize = size.at
        var busy = light.pull(look.light, REFOCUS, dt, 0.008f)
        busy = blur.pull(look.blur, REFOCUS, dt, 0.02f) || busy
        busy = size.pull(look.size, GROW, dt, 0.004f) || busy
        if (wasLight != light.at || wasBlur != blur.at || wasSize != size.at) drawn++
        if (look.size < 1f) waited = light.at
        return busy
    }

    fun become(look: Look) {
        light.jump(look.light)
        blur.jump(look.blur)
        size.jump(look.size)
        if (look.size < 1f) waited = look.light
        drawn++
    }

    /**
     * Terang huruf yang belum dinyanyikan, dibanding terang barisnya. Berubah perlahan dari terangnya
     * semula, tanpa ikut bertambah terang bersama barisnya.
     */
    val unsung: Float
        get() = ((waited + (UNSUNG - waited) * size.at.coerceIn(0f, 1f)) / light.at.coerceAtLeast(0.01f)).coerceAtMost(1f)
}

/**
 * Baris gulungan untuk lirik bertimer. Baris kosong yang lama menjadi tiga titik, dan yang sebentar hanya
 * melebarkan jarak. Kosong kalau tidak ada kata-katanya.
 */
internal fun rollRows(lines: List<LyricLine>): List<RollRow> {
    val rows = ArrayList<RollRow>(lines.size + 2)
    // Awal bagian tanpa vokal yang sedang dilewati: awal lagu, atau baris kosong.
    var silent: Long? = 0L
    lines.forEachIndexed { index, line ->
        val at = line.ms ?: return@forEachIndexed
        if (line.text.isBlank()) {
            if (silent == null) silent = at
            return@forEachIndexed
        }
        val from = silent
        val apart = from != null && rows.isNotEmpty()
        if (from != null && at - from >= REST_MS) rows += RollRow(Part.Rest(at), from)
        silent = null
        rows += RollRow(Part.Words(index), at, line.until, apart)
    }
    if (rows.isEmpty()) return rows
    silent?.let { rows += RollRow(Part.End, it) }
    rows += RollRow(Part.Foot, Long.MAX_VALUE, apart = true)
    var order = 0
    for (row in rows) {
        row.order = order
        if (row.isWords) order++
    }
    return rows
}

/** Baris yang sedang berjalan pada [position], atau -1 sebelum baris pertama. */
internal fun List<RollRow>.current(position: Float): Int = indexOfLast { it.at <= position }

/** Baris-baris yang mulai bersamaan dengan baris ke-[index], sampai baris itu sendiri. Lirik dua penyanyi kadang memberi waktu yang sama. */
internal fun List<RollRow>.together(index: Int): IntRange {
    var start = index
    while (start > 0 && this[start - 1].at == this[index].at) start--
    return start..index
}

/**
 * Baris-baris yang sedang dinyanyikan pada [position]: baris ke-[index], yang terakhir mulai, bersama
 * baris-baris sebelumnya yang belum selesai.
 */
internal fun List<RollRow>.sounding(index: Int, position: Float): IntRange {
    var start = together(index).first
    while (start > 0 && (this[start - 1].until ?: 0L) > position) start--
    return start..index
}

/**
 * Berapa baris lirik jauhnya baris ke-[index] dari baris-baris [lit] yang sedang dinyanyikan. Baris di
 * sebelahnya berjarak satu. Sebelum ada yang dinyanyikan, [lit] kosong dan dihitung dari awal lagu.
 */
internal fun List<RollRow>.away(index: Int, lit: IntRange): Int =
    if (index > lit.last) order(index) - order(lit.last + 1) + 1 else order(lit.first) - order(index)

private fun List<RollRow>.order(index: Int): Int = getOrNull(index)?.order ?: size

/** Kepekatan baris dari [top] sampai [bottom] di bidang setinggi [area]: penuh di tengahnya, dan hilang perlahan di tepinya. */
internal fun edgeLight(top: Float, bottom: Float, area: Float, fade: Float): Float {
    val spare = (bottom - top) * 0.25f
    val inside = (min(top + spare, area - bottom + spare) / fade).coerceIn(0f, 1f)
    return inside * inside * (3f - 2f * inside)
}

/**
 * Letak lagu yang berjalan rata. Kabar letak dari pemutar datang sesekali dan bisa meleset beberapa
 * milidetik dari perkiraannya, jadi selisih kecil disusul pelan-pelan supaya nyala hurufnya tidak tersentak.
 */
internal class SongClock {
    private var at = 0f
    private var frame: Long? = null

    fun read(actual: Long, now: Long, playing: Boolean): Float {
        val passed = frame?.let { (now - it) / 1e6f }
        val next = at + (passed ?: 0f)
        val off = actual - next
        at = if (!playing || passed == null || abs(off) > FAR) actual.toFloat() else next + off * (1f - exp(-passed / CATCH_UP))
        frame = now
        return at
    }

    private companion object {
        /** Selisih yang berarti lagunya digeser atau berganti. */
        const val FAR = 200f

        /** Kira-kira lamanya selisih kecil disusul. */
        const val CATCH_UP = 400f
    }
}

/** Baris-baris lirik yang meluncur mengikuti lagunya. Dipakai dari utas tampilan saja. */
@Stable
internal class Roll {
    var rows by mutableStateOf<List<RollRow>>(emptyList())
        private set

    /** Tulisan tiap baris lirik. Kosong untuk baris tanpa kata. */
    var sheets: List<Sheet?> = emptyList()
        private set

    /** Bertambah tiap ada baris yang berpindah atau berganti terang. */
    var moved by mutableIntStateOf(0)
        private set

    /** Letak lagu menurut liriknya. Dibaca sewaktu menggambar baris yang hurufnya menyala. */
    var position by mutableFloatStateOf(0f)
        private set

    /** Baris gulungan yang perlu ada di layar, menurut urutannya. */
    var shown by mutableStateOf<List<Int>>(emptyList())
        private set

    /** Baris yang sedang dinyanyikan. */
    var lit by mutableStateOf(IntRange.EMPTY)
        private set

    /** Liriknya sedang digulung sendiri. */
    var browsing by mutableStateOf(false)
        private set

    /** Membangunkan pemutar geraknya: ada yang berubah di luar jadwalnya. */
    val wake = Channel<Unit>(Channel.CONFLATED)

    /** Tinggi bidangnya, ukuran hurufnya, dan jarak antar baris dengan tambahannya di tempat baris kosong. */
    private var area = 0f
    private var letter = 0f
    var gap = 0f
        private set
    private var pause = 0f

    private enum class Arranged {
        SAME,

        /** Barisnya disusun ulang, misalnya karena bidangnya berubah. */
        AGAIN,

        /** Lirik yang baru datang. */
        FRESH,
    }

    private var arranged = Arranged.SAME

    /** Kapan liriknya mulai tampil. */
    private var fresh: Long? = null

    /** Baris yang sedang dituju. */
    private var aimed = -1

    /** Baris di bawahnya menyusul satu per satu. */
    private var wave = false

    /**
     * Isi yang berada di garis jangkar selama liriknya digulung sendiri, dan kapan jarinya terakhir
     * menggulung. Waktunya diisi di langkah berikutnya.
     */
    private var browse: Float? = null
    private var touched: Long? = null

    /** Waktu baris yang baru diketuk, dan kapan diketuk. */
    private var chosen: Long? = null
    private var chosenAt: Long? = null

    /** Waktu langkah terakhir, dan langkah terakhir selama ada yang bergerak. */
    private var stepped = 0L
    private var moving: Long? = null

    /** Sejauh mana lirik yang baru datang sudah memudar masuk. */
    private var opened = 0f

    private val anchor: Float get() = (area * ANCHOR).roundToInt().toFloat()

    fun resize(height: Int) {
        if (area == height.toFloat()) return
        area = height.toFloat()
        if (arranged == Arranged.SAME) arranged = Arranged.AGAIN
        wake.trySend(Unit)
    }

    /** Tinggi isi di bawah baris terakhir. */
    fun footed(height: Int) {
        val foot = rows.lastOrNull() ?: return
        if (foot.height == height.toFloat()) return
        foot.height = height.toFloat()
        wake.trySend(Unit)
    }

    /**
     * Mengisi gulungannya dengan [lines] yang tulisannya [sheets]. [size] ukuran huruf barisnya dalam
     * piksel. Kalau sudah pernah diisi, yang berganti hanya ukuran atau isi tambahannya, jadi barisnya
     * langsung berada di tempatnya.
     */
    fun fill(lines: List<LyricLine>, sheets: List<Sheet?>, size: Float) {
        val again = rows.isNotEmpty()
        val foot = rows.lastOrNull()?.height ?: 0f
        val next = rollRows(lines)
        for (row in next) {
            row.height = when (val part = row.part) {
                is Part.Words -> sheets[part.line]?.height?.toFloat() ?: 0f
                is Part.Rest -> size
                Part.End -> 0f
                Part.Foot -> foot
            }
        }
        // Baris dengan terjemahan lebih tinggi, jadi jaraknya dilebarkan supaya tetap terbaca sebagai satu
        // baris.
        val taller = sheets.any { it != null && it.below.isNotEmpty() }
        letter = size
        gap = (size * if (taller) 0.85f else 0.6f).roundToInt().toFloat()
        pause = (size * 0.7f).roundToInt().toFloat()
        this.sheets = sheets
        shown = emptyList()
        rows = next
        arranged = if (again) Arranged.AGAIN else Arranged.FRESH
        fresh = null
        opened = 0f
        wake.trySend(Unit)
    }

    /** Jari menggulung liriknya sejauh [delta] piksel. Mengembalikan yang terpakai. */
    fun drag(delta: Float): Float {
        if (rows.none { it.isWords }) return 0f
        if (browse == null) {
            // Mulai dari isi yang sedang berada di garis jangkar.
            arrange(-1)
            browse = rows.minBy { abs(it.y.at) }.let { it.top - it.y.at }
            browsing = true
        }
        val range = bounds()
        val before = (browse ?: 0f).coerceIn(range)
        val focus = (before - delta).coerceIn(range)
        browse = focus
        touched = null
        for (row in rows) row.jump(row.top - focus)
        place()
        wake.trySend(Unit)
        return before - focus
    }

    /** Baris ke-[index] diketuk. Mengembalikan waktunya di lirik. */
    fun choose(index: Int): Long {
        val at = rows[index].at
        chosen = at
        chosenAt = null
        release()
        wake.trySend(Unit)
        return at
    }

    private fun release() {
        browse = null
        browsing = false
        wave = false
    }

    /**
     * Maju ke bingkai pada [now]. [clock] letak lagu menurut liriknya, dan [held] benar selama jari masih
     * menggulung. [still] benar kalau animasi dimatikan di HP. Mengembalikan berapa milidetik lagi langkah
     * berikutnya diperlukan, nol untuk bingkai berikutnya, atau null kalau tidak ada yang berubah sendiri.
     */
    fun step(now: Long, clock: Float, playing: Boolean, held: Boolean, still: Boolean): Long? {
        if (rows.isEmpty() || area <= 0f) return null
        val calm = moving == null && arranged == Arranged.SAME && opened == 1f
        if (calm && now - stepped < CALM_MS * 1e6) return 0
        stepped = now
        val position = position(clock, now)
        val sung = rows.current(position + LIGHT_LEAD)
        val aim = rows.current(position + SCROLL_LEAD)
        // Titik-titik jeda punya tempat selama jedanya berlangsung.
        val resting = if (rows.getOrNull(aim)?.part is Part.Rest) aim else -1
        val idle = if (held) 0 else (now - (touched ?: now)) / 1_000_000
        if (idle == 0L) touched = now
        if (browse != null && playing && idle >= FREE_MS) release()
        arrange(if (browse == null) resting else -1)
        val focus = focus(aim)
        if (aim != aimed) {
            wave = aim.coerceAtLeast(0) - aimed.coerceAtLeast(0) in 0..2
            aimed = aim
        }
        val lit = if (sung < 0) NOTHING else rows.sounding(sung, position)

        val again = still || arranged == Arranged.AGAIN
        val entering = arranged == Arranged.FRESH && !still
        val dt = moving?.let { (now - it) / 1e9f } ?: 0f
        val lead = aim.coerceAtLeast(0)
        val wasMoving = moving != null || arranged != Arranged.SAME
        var busy = false
        rows.forEachIndexed { index, row ->
            val look = look(index, row, lit, resting, sung)
            val goal = row.top - focus
            val behind = (index - lead).coerceIn(0, STAGGERED)
            if (entering) {
                row.become(Look(0f, Kabur.MOST, 0f))
                row.rise(goal, letter * (ENTRANCE + SPREAD * behind))
            }
            // Selama digulung sendiri, barisnya mengikuti jari tanpa tertinggal.
            if (again || browse != null) row.jump(goal) else if (row.glide(goal, if (wave) STAGGER_MS * behind else 0f, now, dt)) busy = true
            if (again) row.become(look) else if (row.turn(look, dt)) busy = true
        }
        moving = if (busy) now else null
        arranged = Arranged.SAME

        val since = fresh ?: now.also { fresh = it }
        val before = opened
        opened = if (still) 1f else ((now - since) / 1e6f / FRESH_MS).coerceIn(0f, 1f)
        if (busy || wasMoving || opened != before) place()
        if (this.lit != lit) this.lit = lit
        this.position = position

        val singing = lit.any { index -> isSinging(index, position) }
        return when {
            busy || opened < 1f -> 0
            !playing -> chosen?.let { SEEKING_MS }
            singing -> 0
            else -> listOfNotNull(
                next(position),
                DOTS_MS.takeIf { resting >= 0 },
                browse?.let { FREE_MS - idle },
                chosen?.let { SEEKING_MS },
            ).minOrNull()?.coerceAtLeast(16)
        }
    }

    private fun isSinging(index: Int, position: Float): Boolean {
        val line = (rows[index].part as? Part.Words)?.line ?: return false
        return sheets[line]?.nyala?.isDone(position) == false
    }

    private fun look(index: Int, row: RollRow, lit: IntRange, resting: Int, sung: Int): Look = when (row.part) {
        is Part.Words -> when {
            index in lit -> SUNG
            browse != null -> BROWSED
            else -> WAITING[rows.away(index, lit).coerceIn(1, WAITING.size) - 1]
        }
        is Part.Rest -> if (index == resting && index == sung) SUNG else HIDDEN
        Part.End -> HIDDEN
        Part.Foot -> SUNG
    }

    /**
     * Letak lagu menurut liriknya. Baris yang baru diketuk dipakai sampai pemutarnya menyusul, supaya
     * liriknya tidak meluncur balik sesaat.
     */
    private fun position(clock: Float, now: Long): Float {
        val at = chosen ?: return clock
        val since = chosenAt ?: now.also { chosenAt = it }
        if (now - since < SEEKING_MS * 1_000_000 && abs(clock - at) > 700f) return at.toFloat()
        chosen = null
        return clock
    }

    /** Berapa lama lagi ada baris yang harus meluncur atau menyala. */
    private fun next(position: Float): Long? = listOf(SCROLL_LEAD, LIGHT_LEAD).mapNotNull { lead ->
        val from = position + lead
        rows.firstOrNull { it.at > from && it.part != Part.Foot }?.let { (it.at - from).toLong() + 1 }
    }.minOrNull()

    /** Menyusun letak barisnya dari atas ke bawah. Dari titik-titik jeda, hanya yang ke-[open] yang punya tempat. */
    internal fun arrange(open: Int) {
        var end: Float? = null
        rows.forEachIndexed { index, row ->
            row.top = end?.let { it + gap + if (row.apart) pause else 0f } ?: 0f
            val closed = row.part == Part.End || (row.part is Part.Rest && index != open)
            if (!closed) end = row.bottom
        }
    }

    /** Tengah baris ke-[index], bersama baris lain yang mulai bersamaan. */
    private fun middle(index: Int): Float {
        val both = rows.together(index)
        return (rows[both.first].top + rows[both.last].bottom) / 2f
    }

    /** Sejauh mana liriknya bisa digulung: dari baris pertama sampai isi di bawah baris terakhir terlihat. */
    private fun bounds(): ClosedFloatingPointRange<Float> {
        val low = middle(rows.indexOfFirst { it.isWords })
        val last = middle(rows.indexOfLast { it.isWords })
        val foot = rows.last().bottom + gap - (area - anchor)
        return low..maxOf(low, last, foot)
    }

    /** Isi yang harus berada di garis jangkar, dibulatkan ke piksel supaya hurufnya tajam. */
    private fun focus(aim: Int): Float {
        val focus = browse?.coerceIn(bounds())?.also { browse = it }
            ?: middle(if (aim >= 0) aim else rows.indexOfFirst { it.isWords })
        return focus.roundToInt().toFloat()
    }

    /** Menghitung kepekatan tiap baris di tempatnya sekarang, dan mencatat yang perlu ada di layar. */
    private fun place() {
        val fade = area * 0.16f
        val seen = ArrayList<Int>(shown.size + 2)
        rows.forEachIndexed { index, row ->
            val top = anchor + row.y.at
            val bottom = top + row.height
            row.alpha = row.light.at * edgeLight(top, bottom, area, fade) * opened
            val near = bottom > -area * 0.1f && top < area * 1.1f
            val present = when (row.part) {
                is Part.Words -> near
                is Part.Rest -> near && row.light.at > 0.01f
                Part.End -> false
                // Selalu ada, supaya tingginya diketahui sebelum terlihat.
                Part.Foot -> true
            }
            if (present) seen += index
        }
        if (seen != shown) shown = seen
        moved++
    }

    /** Tepi atas baris [row] di bidangnya. */
    fun top(row: RollRow): Float = anchor + row.y.at
}
