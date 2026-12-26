package site.bftx.musik.ui

import androidx.activity.compose.BackHandler
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.slideInVertically
import androidx.compose.animation.slideOutVertically
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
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
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.platform.LocalWindowInfo
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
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
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.withTimeoutOrNull
import site.bftx.musik.data.OwnPlaylist
import site.bftx.musik.data.OwnPlaylists
import site.bftx.musik.data.Song

const val ADD_TO_PLAYLIST = "Tambah ke playlist"
const val NEW_PLAYLIST = "Playlist baru"

/** Lagu pertama ada di bawah kepala halaman dan petunjuknya. */
private const val FIRST_ROW = 2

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
    val known = remember(playlist.songs) { playlist.songs.movable() }
    val mover = rememberMover(list, known, FIRST_ROW) { from, to -> vm.moveInPlaylist(id, known[from].song.id, to) }
    val rows = mover.order ?: known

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
            itemsIndexed(rows, key = { _, row -> row.key }) { index, row ->
                val song = row.song
                SongRow(
                    song = song,
                    current = song.id == actions.playing,
                    liked = actions.isLiked(song.id),
                    onClick = { actions.play(rows.map { it.song }, index) },
                    onLike = { actions.like(song) },
                    modifier = moving(mover, row.key),
                    actions = actions,
                    onRemove = { vm.removeFromPlaylist(id, song) },
                    handle = if (rows.size < 2) null else ({ MoveHandle(mover, row, index, rows.size) }),
                )
            }
        }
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
