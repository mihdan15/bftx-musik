package site.bftx.musik.ui

import androidx.activity.compose.BackHandler
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.core.animate
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.slideInVertically
import androidx.compose.animation.slideOutVertically
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.gestures.drag
import androidx.compose.foundation.gestures.scrollBy
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.systemBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.SideEffect
import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.input.pointer.positionChange
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalWindowInfo
import androidx.compose.ui.semantics.CustomAccessibilityAction
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.customActions
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.paneTitle
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextRange
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.text.input.TextFieldValue
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.zIndex
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import kotlin.math.abs
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.launch
import kotlinx.coroutines.withTimeoutOrNull
import site.bftx.musik.data.OwnPlaylist
import site.bftx.musik.data.OwnPlaylists
import site.bftx.musik.data.Song
import site.bftx.musik.data.moved

const val ADD_TO_PLAYLIST = "Tambah ke playlist"
const val NEW_PLAYLIST = "Playlist baru"

/** Lagu pertama ada di bawah kepala halaman dan petunjuknya. */
private const val FIRST_ROW = 2

/** Daftar menggulung sendiri selama baris yang digeser sedekat ini dengan tepinya. */
private val EDGE = 64.dp

/** Kecepatan menggulungnya di tepi, per detik. */
private val EDGE_SPEED = 900.dp

/**
 * Urutan lagu di layar, dan baris yang sedang digeser. Baris itu mengikuti jari, dan baris lain
 * memberi tempat. [onDrop] dipanggil dengan ID lagu dan urutan barunya setelah jari diangkat.
 */
@Stable
private class Mover(
    private val list: LazyListState,
    private val scope: CoroutineScope,
    private val edge: Float,
    private val speed: Float,
    songs: List<Song>,
    private val onDrop: (String, Int) -> Unit,
) {
    var songs by mutableStateOf(songs)

    /** ID lagu yang barisnya digeser, atau yang baru dilepas dan sedang bergerak ke tempatnya. */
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

    /** Jarak baris yang digeser dari tempatnya di daftar, dalam piksel. */
    val shift: Float
        get() {
            if (!held) return rest
            val slot = list.layoutInfo.visibleItemsInfo.firstOrNull { it.key == moving } ?: return 0f
            return top - slot.offset
        }

    fun lift(id: String) {
        val slot = list.layoutInfo.visibleItemsInfo.firstOrNull { it.key == id } ?: return
        settling?.cancel()
        top = slot.offset.toFloat()
        height = slot.size
        dragged = 0f
        moving = id
        held = true
    }

    fun drag(change: Float) {
        if (!held) return
        dragged += change
        top += change
        place()
    }

    fun drop() {
        val id = moving ?: return
        if (!held) return
        rest = shift
        held = false
        onDrop(id, songs.indexOfFirst { it.id == id })
        settling = scope.launch {
            animate(rest, 0f, animationSpec = tween(Gerak.HILANG)) { value, _ -> rest = value }
            moving = null
        }
    }

    /**
     * Menggulung daftar selama baris yang digeser berada di dekat tepinya. [seconds] lama sejak
     * bingkai sebelumnya.
     */
    suspend fun follow(seconds: Float) {
        val info = list.layoutInfo
        val above = info.viewportStartOffset + edge - top
        val below = top + height - (info.viewportEndOffset - edge)
        val first = info.visibleItemsInfo.firstOrNull { it.index == FIRST_ROW }
        val pull = when {
            // Di atas lagu pertama tidak ada tempat lagi, jadi kepala halamannya tidak perlu digulung.
            dragged < 0f && above > 0f && (first == null || first.offset < info.viewportStartOffset) -> -above / edge
            dragged > 0f && below > 0f -> below / edge
            else -> return
        }
        val step = pull.coerceIn(-1f, 1f) * speed * seconds
        list.scrollBy(step.coerceIn(-height / 2f, height / 2f))
        place()
    }

    /** Menaruh lagu yang digeser di urutan baris yang paling dekat dengan letaknya sekarang. */
    private fun place() {
        val from = songs.indexOfFirst { it.id == moving }
        val rows = list.layoutInfo.visibleItemsInfo.filter { it.index - FIRST_ROW in songs.indices }
        // Tata letaknya belum menyusul urutan yang baru, jadi ditunggu sampai bingkai berikutnya.
        val slot = rows.firstOrNull { it.key == moving }
        if (from < 0 || (slot != null && slot.index - FIRST_ROW != from)) return
        val middle = top + height / 2f
        val to = (rows.minByOrNull { abs(it.offset + it.size / 2f - middle) } ?: return).index - FIRST_ROW
        if (to == from) return
        // Daftar menahan letaknya pada baris teratas. Kalau baris itu ikut berpindah, urutannya yang ditahan.
        val shown = list.firstVisibleItemIndex
        if (shown == from + FIRST_ROW || shown == to + FIRST_ROW) list.requestScrollToItem(shown, list.firstVisibleItemScrollOffset)
        songs = songs.moved(from, to)
    }
}

/** Halaman sebuah playlist buatan sendiri. */
@Composable
fun OwnScreen(vm: AppVm, id: Long, actions: Actions) {
    val playlists by vm.store.playlists.collectAsStateWithLifecycle()
    val now = playlists.get(id)
    // Setelah playlistnya dihapus, isi terakhirnya tetap digambar selagi halamannya memudar keluar.
    var last by remember { mutableStateOf(now) }
    SideEffect { if (now != null) last = now }
    val playlist = now ?: last ?: return

    val list = rememberLazyListState()
    val scope = rememberCoroutineScope()
    val density = LocalDensity.current
    val mover = remember(list, density) {
        with(density) {
            Mover(list, scope, EDGE.toPx(), EDGE_SPEED.toPx(), playlist.songs) { song, to -> vm.moveInPlaylist(id, song, to) }
        }
    }
    LaunchedEffect(playlist.songs) { mover.songs = playlist.songs }
    LaunchedEffect(mover.held) {
        if (!mover.held) return@LaunchedEffect
        var before = withFrameNanos { it }
        while (true) {
            val time = withFrameNanos { it }
            mover.follow((time - before) / 1e9f)
            before = time
        }
    }

    Column(Modifier.fillMaxSize()) {
        PageBar(playlist.name, onBack = { vm.back() }) {
            Box {
                var menu by remember { mutableStateOf(false) }
                IconButton(onClick = { menu = true }) {
                    Icon(Ikon.Lainnya, contentDescription = "Ganti nama atau hapus playlist", tint = Warna.Kuat)
                }
                OwnMenu(vm, id, menu, onDismiss = { menu = false })
            }
        }
        LazyColumn(Modifier.fillMaxSize(), list, contentPadding = PaddingValues(bottom = 16.dp)) {
            item(key = "kepala") {
                PageHead(playlist.name, playlist.summary, picture = { Mosaic(playlist.covers, 208.dp, corner = 16.dp) }) {
                    if (playlist.songs.isNotEmpty()) {
                        Pill("Putar", icon = Ikon.Putar, description = "Putar ${playlist.name}") { vm.play(playlist.songs, 0) }
                        Pill("Acak", icon = Ikon.Acak, look = PillLook.Outline, description = "Putar acak ${playlist.name}") {
                            vm.hub.playShuffled(playlist.songs)
                        }
                    }
                }
            }
            item(key = "petunjuk") {
                when (playlist.songs.size) {
                    0 -> Column {
                        SectionNote("Cari lagu yang Anda suka, lalu pilih \"$ADD_TO_PLAYLIST\" di menu tiga titiknya.")
                        Box(Modifier.padding(start = 16.dp, top = 8.dp)) {
                            Pill("Cari lagu", icon = Ikon.Cari, look = PillLook.Quiet) { vm.selectTab(Tab.CARI) }
                        }
                    }
                    1 -> {}
                    else -> SectionNote("Geser tanda dua garis di kanan lagu untuk mengubah urutannya.")
                }
            }
            itemsIndexed(mover.songs, key = { _, song -> song.id }) { index, song ->
                val lifted = mover.moving == song.id
                SongRow(
                    song = song,
                    current = song.id == actions.playing,
                    liked = actions.isLiked(song.id),
                    onClick = { actions.play(mover.songs, index) },
                    onLike = { actions.like(song) },
                    modifier = if (lifted) {
                        Modifier.zIndex(1f).graphicsLayer { translationY = mover.shift }.background(Warna.PermukaanTinggi)
                    } else {
                        Modifier.animateItem()
                    },
                    actions = actions,
                    onRemove = { vm.removeFromPlaylist(id, song) },
                    handle = if (mover.songs.size < 2) null else ({ Handle(vm, id, song, index, mover) }),
                )
            }
        }
    }
}

/** Pegangan untuk menggeser baris [song] ke urutan lain. */
@Composable
private fun Handle(vm: AppVm, playlist: Long, song: Song, index: Int, mover: Mover) {
    val count = mover.songs.size
    Box(
        Modifier
            .size(48.dp)
            .pointerInput(song.id, mover) {
                awaitEachGesture {
                    // Sentuhannya diambil sejak awal, supaya daftar tidak ikut menggulung dan menu lagu
                    // tidak terbuka karena barisnya ditekan lama.
                    val down = awaitFirstDown(requireUnconsumed = false)
                    down.consume()
                    mover.lift(song.id)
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
                contentDescription = "Ubah urutan ${song.title}"
                val move = { label: String, to: Int ->
                    CustomAccessibilityAction(label) {
                        vm.moveInPlaylist(playlist, song.id, to)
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

/** Menu sebuah playlist: ganti nama dan hapus. */
@Composable
private fun OwnMenu(vm: AppVm, id: Long, expanded: Boolean, onDismiss: () -> Unit) {
    Menu(expanded, onDismiss) {
        MenuItem("Ganti nama", Ikon.Ubah) {
            onDismiss()
            vm.ask(Ask.Rename(id))
        }
        MenuItem("Hapus playlist", Ikon.Hapus) {
            onDismiss()
            vm.ask(Ask.Delete(id))
        }
    }
}

/** Rak playlist buatan sendiri di Koleksi. Kartu yang ditekan lama membuka menunya. */
fun LazyListScope.ownShelf(vm: AppVm, playlists: List<OwnPlaylist>) {
    if (playlists.isEmpty()) return
    item(key = "sendiri-judul") { SectionTitle("Playlist saya") }
    item(key = "sendiri-isi") {
        LazyRow(contentPadding = PaddingValues(horizontal = 10.dp)) {
            items(playlists, key = { it.id }) { playlist ->
                Box {
                    var menu by remember { mutableStateOf(false) }
                    CoverCard(
                        title = playlist.name,
                        subtitle = playlist.summary,
                        thumb = null,
                        round = false,
                        onClick = { vm.openOwn(playlist.id) },
                        onPlay = if (playlist.songs.isEmpty()) null else ({ vm.play(playlist.songs, 0) }),
                        onLongClick = { menu = true },
                        covers = playlist.covers,
                    )
                    OwnMenu(vm, playlist.id, menu, onDismiss = { menu = false })
                }
            }
        }
    }
}

/** Dialog playlist di atas halaman yang sedang dibuka, kalau ada yang ditanyakan. */
@Composable
fun PlaylistLayer(vm: AppVm) {
    val ask = vm.asking
    // Yang terakhir ditanyakan diingat, supaya dialognya tidak kosong selagi memudar keluar.
    var last by remember { mutableStateOf<Ask?>(null) }
    SideEffect { if (ask != null) last = ask }
    BackHandler(enabled = ask != null) { vm.closeAsk() }
    Box(Modifier.fillMaxSize()) {
        AnimatedVisibility(ask != null, enter = fadeIn(tween(Gerak.HALAMAN)), exit = fadeOut(tween(Gerak.HILANG))) {
            Scrim { vm.closeAsk() }
        }
        AnimatedVisibility(
            ask != null,
            modifier = Modifier.align(Alignment.Center),
            enter = fadeIn(tween(Gerak.HILANG)) + slideInVertically(tween(Gerak.HALAMAN)) { it / 12 },
            exit = fadeOut(tween(Gerak.HILANG)) + slideOutVertically(tween(Gerak.HILANG)) { it / 12 },
        ) {
            (ask ?: last)?.let { AskCard(vm, it) }
        }
    }
}

@Composable
private fun AskCard(vm: AppVm, ask: Ask) {
    val playlists by vm.store.playlists.collectAsStateWithLifecycle()
    val shape = RoundedCornerShape(24.dp)
    val title = when (ask) {
        is Ask.Choose -> ADD_TO_PLAYLIST
        is Ask.Create -> NEW_PLAYLIST
        is Ask.Rename -> "Ganti nama playlist"
        is Ask.Delete -> "Hapus playlist"
    }
    Column(
        Modifier
            .systemBarsPadding()
            .imePadding()
            .padding(20.dp)
            .widthIn(max = 400.dp)
            .fillMaxWidth()
            .clip(shape)
            .background(Warna.Panel)
            .border(1.dp, Warna.Garis, shape)
            .holdTaps()
            .semantics { paneTitle = title }
            .padding(top = 6.dp, bottom = 20.dp),
    ) {
        Row(Modifier.padding(start = 20.dp, end = 6.dp), verticalAlignment = Alignment.CenterVertically) {
            Text(title, style = Gaya.JudulBagian, modifier = Modifier.weight(1f).semantics { heading() })
            IconButton(onClick = { vm.closeAsk() }) {
                Icon(Ikon.Tutup, contentDescription = "Tutup dialog", tint = Warna.Redup)
            }
        }
        when (ask) {
            is Ask.Choose -> {
                AskNote(described(ask.songs))
                Choices(vm, ask.songs, playlists)
            }
            is Ask.Create -> {
                if (ask.songs.isNotEmpty()) AskNote("${described(ask.songs)} langsung masuk ke playlist ini.")
                NameForm("", "Buat", onCancel = { vm.closeAsk() }) { vm.createPlaylist(it, ask.songs) }
            }
            is Ask.Rename -> {
                val name = playlists.get(ask.id)?.name ?: ""
                NameForm(name, "Simpan", onCancel = { vm.closeAsk() }) { vm.renamePlaylist(ask.id, it) }
            }
            is Ask.Delete -> {
                // Namanya diingat, karena playlistnya sudah tidak ada selagi dialognya memudar keluar.
                val name = remember(ask) { playlists.get(ask.id)?.name ?: "" }
                AskNote("Hapus $name? Susunan lagunya ikut hilang dan tidak bisa dikembalikan.")
                Answers("Hapus", PillLook.Danger, enabled = true, onCancel = { vm.closeAsk() }) { vm.deletePlaylist(ask.id) }
            }
        }
    }
}

/** Judul lagu kalau hanya satu, atau jumlahnya. */
private fun described(songs: List<Song>): String = songs.singleOrNull()?.title ?: "${songs.size} lagu"

@Composable
private fun AskNote(text: String) {
    Text(text, style = Gaya.Biasa, maxLines = 4, overflow = TextOverflow.Ellipsis, modifier = Modifier.padding(horizontal = 20.dp))
}

/** Playlist yang bisa dipilih untuk [songs], dengan playlist baru di atasnya. */
@Composable
private fun Choices(vm: AppVm, songs: List<Song>, playlists: OwnPlaylists) {
    LazyColumn(Modifier.padding(top = 10.dp).heightIn(max = 380.dp)) {
        item(key = "baru") {
            Choice(NEW_PLAYLIST, "", enabled = true, onClick = { vm.ask(Ask.Create(songs)) }) {
                Box(
                    Modifier.size(44.dp).clip(RoundedCornerShape(8.dp)).background(Warna.Aksen.copy(alpha = 0.2f)),
                    contentAlignment = Alignment.Center,
                ) { Icon(Ikon.Tambah, contentDescription = null, tint = Warna.AksenTeks) }
            }
        }
        items(playlists.list, key = { it.id }) { playlist ->
            val known = remember(playlist, songs) { playlist.containsAll(songs) }
            Choice(
                playlist.name,
                if (known) "Sudah ada di sini" else playlist.summary,
                enabled = !known,
                onClick = { vm.addToPlaylist(playlist.id, songs) },
            ) { Mosaic(playlist.covers, 44.dp, corner = 8.dp) }
        }
    }
}

@Composable
private fun Choice(name: String, detail: String, enabled: Boolean, onClick: () -> Unit, picture: @Composable () -> Unit) {
    Row(
        Modifier
            .fillMaxWidth()
            .clickable(enabled = enabled, role = Role.Button, onClick = onClick)
            .padding(horizontal = 20.dp, vertical = 7.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        picture()
        Spacer(Modifier.width(14.dp))
        Column {
            val ink = if (enabled) Warna.Teks else Warna.Redup
            Text(name, style = Gaya.Utama.copy(color = ink), maxLines = 1, overflow = TextOverflow.Ellipsis)
            if (detail.isNotEmpty()) Text(detail, style = Gaya.Kecil, maxLines = 1, overflow = TextOverflow.Ellipsis)
        }
    }
}

/** Kolom nama playlist dan tombolnya. Nama lama terpilih semua, jadi bisa langsung diketik ulang. */
@Composable
private fun NameForm(start: String, confirm: String, onCancel: () -> Unit, onDone: (String) -> Unit) {
    var field by rememberSaveable(stateSaver = TextFieldValue.Saver) {
        mutableStateOf(TextFieldValue(start, TextRange(0, start.length)))
    }
    val name = OwnPlaylists.cleanName(field.text)
    val done = { if (name != null) onDone(name) }
    val focus = remember { FocusRequester() }
    val window = LocalWindowInfo.current
    LaunchedEffect(Unit) {
        // Papan ketik baru mau muncul setelah menu yang tadi dibuka tertutup dan jendelanya aktif lagi.
        withTimeoutOrNull(500) { snapshotFlow { window.isWindowFocused }.first { it } }
        focus.requestFocus()
    }
    val shape = RoundedCornerShape(14.dp)
    BasicTextField(
        value = field,
        onValueChange = { field = it.copy(text = OwnPlaylists.shortened(it.text)) },
        singleLine = true,
        textStyle = gaya(15.sp),
        cursorBrush = SolidColor(Warna.AksenTeks),
        keyboardOptions = KeyboardOptions(capitalization = KeyboardCapitalization.Sentences, imeAction = ImeAction.Done),
        keyboardActions = KeyboardActions(onDone = { done() }),
        modifier = Modifier
            .padding(start = 20.dp, end = 20.dp, top = 14.dp)
            .fillMaxWidth()
            .focusRequester(focus)
            .semantics { contentDescription = "Nama playlist" },
        decorationBox = { inner ->
            Box(
                Modifier
                    .height(48.dp)
                    .clip(shape)
                    .background(Warna.Permukaan)
                    .border(1.5.dp, Warna.AksenTeks.copy(alpha = 0.8f), shape)
                    .padding(horizontal = 14.dp),
                contentAlignment = Alignment.CenterStart,
            ) {
                if (field.text.isEmpty()) Text("Nama playlist", style = gaya(15.sp, color = Warna.Samar))
                inner()
            }
        },
    )
    Answers(confirm, PillLook.Primary, enabled = name != null, onCancel = onCancel, onConfirm = done)
}

/** Tombol Batal dan tombol [confirm] di kanan bawah dialog. */
@Composable
private fun Answers(confirm: String, look: PillLook, enabled: Boolean, onCancel: () -> Unit, onConfirm: () -> Unit) {
    Row(
        Modifier.fillMaxWidth().padding(start = 20.dp, end = 20.dp, top = 20.dp),
        horizontalArrangement = Arrangement.spacedBy(10.dp, Alignment.End),
    ) {
        Pill("Batal", look = PillLook.Quiet, onClick = onCancel)
        Pill(confirm, look = look, enabled = enabled, onClick = onConfirm)
    }
}
