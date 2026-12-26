package site.bftx.musik.ui

import androidx.compose.animation.core.animate
import androidx.compose.animation.core.tween
import androidx.compose.foundation.background
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.gestures.drag
import androidx.compose.foundation.gestures.scrollBy
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyItemScope
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.material3.Icon
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.SideEffect
import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.input.pointer.positionChange
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.CustomAccessibilityAction
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.customActions
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import androidx.compose.ui.zIndex
import kotlin.math.abs
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import site.bftx.musik.data.Song
import site.bftx.musik.data.moved

/** Daftar menggulung sendiri selama baris yang digeser sedekat ini dengan tepinya. */
private val EDGE = 64.dp

/** Kecepatan menggulungnya di tepi, per detik. */
private val EDGE_SPEED = 900.dp

/** Urutan baru yang tidak juga dipakai setelah selama ini dikembalikan. */
private const val UNUSED_MS = 1_000L

/** Baris lagu yang bisa digeser. [key] tetap sama walaupun urutannya berubah. */
data class Movable(val key: String, val song: Song)

/** Baris untuk tiap lagu. Lagu yang muncul dua kali dibedakan urutan munculnya. */
fun List<Song>.movable(): List<Movable> {
    val seen = HashMap<String, Int>()
    return map { song ->
        val count = (seen[song.id] ?: 0) + 1
        seen[song.id] = count
        Movable(if (count == 1) song.id else "${song.id}#$count", song)
    }
}

/**
 * Lagu yang sedang digeser di sebuah daftar. Barisnya mengikuti jari, dan baris lain memberi tempat.
 * [first] nomor baris lagu pertama di daftarnya, dan [onMove] dipanggil dengan urutan lama dan urutan
 * baru setelah jari diangkat.
 */
@Stable
class Mover internal constructor(
    private val list: LazyListState,
    private val scope: CoroutineScope,
    private val edge: Float,
    private val speed: Float,
    private val first: Int,
) {
    /** Isi daftar yang sebenarnya. */
    internal var known: List<Movable> = emptyList()
    internal var onMove: (Int, Int) -> Unit = { _, _ -> }

    /** Urutan di layar selama ada yang digeser, sampai urutan barunya menjadi isi daftarnya. */
    var order by mutableStateOf<List<Movable>?>(null)
        internal set

    /** Kunci baris yang digeser, atau yang baru dilepas dan sedang bergerak ke tempatnya. */
    var moving by mutableStateOf<String?>(null)
        private set

    /** Jarinya masih menempel. */
    var held by mutableStateOf(false)
        private set

    /** Letak atas baris yang digeser di layar daftar, dan jarak barisnya dari tempatnya setelah dilepas. */
    private var top by mutableFloatStateOf(0f)
    private var rest by mutableFloatStateOf(0f)
    private var height = 0

    /** Jarak jari dari letak awalnya. */
    private var dragged = 0f
    private var settling: Job? = null

    private val rows get() = order ?: known

    /** Jarak baris yang digeser dari tempatnya di daftar, dalam piksel. */
    val shift: Float
        get() {
            if (!held) return rest
            val slot = list.layoutInfo.visibleItemsInfo.firstOrNull { it.key == moving } ?: return 0f
            return top - slot.offset
        }

    fun lift(key: String) {
        val slot = list.layoutInfo.visibleItemsInfo.firstOrNull { it.key == key } ?: return
        settling?.cancel()
        top = slot.offset.toFloat()
        height = slot.size
        dragged = 0f
        moving = key
        held = true
    }

    fun drag(change: Float) {
        if (!held) return
        dragged += change
        top += change
        place()
    }

    fun drop() {
        val key = moving ?: return
        if (!held) return
        rest = shift
        held = false
        put(key, rows.indexOfFirst { it.key == key })
        settling = scope.launch {
            animate(rest, 0f, animationSpec = tween(Gerak.HILANG)) { value, _ -> rest = value }
            moving = null
            delay(UNUSED_MS)
            order = null
        }
    }

    /** Memindahkan baris [key] ke urutan ke-[to]. */
    fun put(key: String, to: Int) {
        val from = known.indexOfFirst { it.key == key }
        if (from >= 0 && to in known.indices && from != to) onMove(from, to)
    }

    /**
     * Menggulung daftar selama baris yang digeser berada di dekat tepinya. [seconds] lama sejak
     * bingkai sebelumnya.
     */
    internal suspend fun follow(seconds: Float) {
        val info = list.layoutInfo
        val above = info.viewportStartOffset + edge - top
        val below = top + height - (info.viewportEndOffset - edge)
        val highest = info.visibleItemsInfo.firstOrNull { it.index == first }
        val pull = when {
            // Di atas lagu pertama tidak ada tempat lagi, jadi kepala halamannya tidak perlu digulung.
            dragged < 0f && above > 0f && (highest == null || highest.offset < info.viewportStartOffset) -> -above / edge
            dragged > 0f && below > 0f -> below / edge
            else -> return
        }
        val step = pull.coerceIn(-1f, 1f) * speed * seconds
        list.scrollBy(step.coerceIn(-height / 2f, height / 2f))
        place()
    }

    /** Menaruh lagu yang digeser di urutan baris yang paling dekat dengan letaknya sekarang. */
    private fun place() {
        val from = rows.indexOfFirst { it.key == moving }
        val shown = list.layoutInfo.visibleItemsInfo.filter { it.index - first in rows.indices }
        // Tata letaknya belum menyusul urutan yang baru, jadi ditunggu sampai bingkai berikutnya.
        val slot = shown.firstOrNull { it.key == moving }
        if (from < 0 || (slot != null && slot.index - first != from)) return
        val middle = top + height / 2f
        val to = (shown.minByOrNull { abs(it.offset + it.size / 2f - middle) } ?: return).index - first
        if (to == from) return
        // Daftar menahan letaknya pada baris teratas. Kalau baris itu ikut berpindah, urutannya yang ditahan.
        val highest = list.firstVisibleItemIndex
        if (highest == from + first || highest == to + first) list.requestScrollToItem(highest, list.firstVisibleItemScrollOffset)
        order = rows.moved(from, to)
    }
}

/** Penggeser untuk daftar [list] berisi [known], yang lagu pertamanya ada di baris nomor [first]. */
@Composable
fun rememberMover(list: LazyListState, known: List<Movable>, first: Int, onMove: (Int, Int) -> Unit): Mover {
    val scope = rememberCoroutineScope()
    val density = LocalDensity.current
    val mover = remember(list, density, first) {
        with(density) { Mover(list, scope, EDGE.toPx(), EDGE_SPEED.toPx(), first) }
    }
    SideEffect {
        mover.known = known
        mover.onMove = onMove
    }
    // Isi daftar yang baru berganti menggantikan urutan yang masih di layar.
    LaunchedEffect(mover, known) { if (mover.order != null) mover.order = known.takeIf { mover.held } }
    LaunchedEffect(mover, mover.held) {
        if (!mover.held) return@LaunchedEffect
        var before = withFrameNanos { it }
        while (true) {
            val time = withFrameNanos { it }
            mover.follow((time - before) / 1e9f)
            before = time
        }
    }
    return mover
}

/** Baris [key] di daftar yang bisa digeser: mengikuti jari, atau bergerak memberi tempat. */
@Composable
fun LazyItemScope.moving(mover: Mover, key: String): Modifier =
    if (mover.moving == key) {
        Modifier.zIndex(1f).graphicsLayer { translationY = mover.shift }.background(Warna.PermukaanTinggi)
    } else {
        Modifier.animateItem()
    }

/** Pegangan untuk menggeser [row], yang sekarang di urutan ke-[index] dari [count]. */
@Composable
fun MoveHandle(mover: Mover, row: Movable, index: Int, count: Int) {
    Box(
        Modifier
            .size(48.dp)
            .pointerInput(row.key, mover) {
                awaitEachGesture {
                    // Sentuhannya diambil sejak awal, supaya daftar tidak ikut menggulung dan menu lagu
                    // tidak terbuka karena barisnya ditekan lama.
                    val down = awaitFirstDown(requireUnconsumed = false)
                    down.consume()
                    mover.lift(row.key)
                    try {
                        drag(down.id) { change ->
                            mover.drag(change.positionChange().y)
                            change.consume()
                        }
                    } finally {
                        mover.drop()
                    }
                }
            }
            .semantics(mergeDescendants = true) {
                contentDescription = "Ubah urutan ${row.song.title}"
                val move = { label: String, to: Int ->
                    CustomAccessibilityAction(label) {
                        mover.put(row.key, to)
                        true
                    }
                }
                customActions = listOfNotNull(
                    if (index > 0) move("Pindah ke atas", index - 1) else null,
                    if (index < count - 1) move("Pindah ke bawah", index + 1) else null,
                )
            },
        contentAlignment = Alignment.Center,
    ) {
        Icon(Ikon.Pegangan, contentDescription = null, tint = Warna.Samar, modifier = Modifier.size(22.dp))
    }
}
