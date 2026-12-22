package site.bftx.musik.ui

import android.content.Context
import android.content.Intent
import android.net.Uri
import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.requiredSize
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.LazyHorizontalGrid
import androidx.compose.foundation.lazy.grid.itemsIndexed
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.res.colorResource
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import coil.compose.AsyncImage
import site.bftx.musik.R
import site.bftx.musik.data.Card
import site.bftx.musik.data.Kind
import site.bftx.musik.data.Link
import site.bftx.musik.data.Named
import site.bftx.musik.data.Shelf
import site.bftx.musik.data.Song

const val OFFLINE = "Tidak bisa terhubung ke YouTube. Periksa sambungan internet, lalu coba lagi."

/** Waktu seperti 3:07 atau 1:02:03. */
fun clock(seconds: Long): String {
    val s = seconds.coerceAtLeast(0)
    val h = s / 3600
    val m = (s % 3600) / 60
    val rest = s % 60
    return if (h > 0) "%d:%02d:%02d".format(h, m, rest) else "%d:%02d".format(m, rest)
}

/** Ukuran gambar yang diminta, dibulatkan ke kelipatan 32 piksel supaya simpanannya terpakai ulang. */
@Composable
fun pixels(side: Dp): Int {
    val px = with(LocalDensity.current) { side.roundToPx() }
    return ((px + 31) / 32 * 32).coerceIn(64, 1024)
}

@Composable
fun Cover(url: String?, side: Dp, modifier: Modifier = Modifier, round: Boolean = false, corner: Dp = 10.dp) {
    val shape = if (round) CircleShape else RoundedCornerShape(corner)
    val px = pixels(side)
    Box(modifier.size(side).clip(shape).background(Warna.Permukaan)) {
        if (url != null) {
            AsyncImage(
                model = Images.sized(url, px),
                contentDescription = null,
                contentScale = ContentScale.Crop,
                modifier = Modifier.fillMaxSize(),
            )
        }
    }
}

/** Gambar playlist buatan sendiri dari [covers]: satu sampul, empat sampul, atau nada kalau belum ada. */
@Composable
fun Mosaic(covers: List<String>, side: Dp, corner: Dp = 12.dp) {
    if (covers.size < 4) {
        Box(contentAlignment = Alignment.Center) {
            Cover(covers.firstOrNull(), side, corner = corner)
            if (covers.isEmpty()) Icon(Ikon.Nada, contentDescription = null, tint = Warna.Samar, modifier = Modifier.size(side * 0.4f))
        }
        return
    }
    val px = pixels(side / 2)
    Column(Modifier.size(side).clip(RoundedCornerShape(corner)).background(Warna.Permukaan)) {
        for (pair in covers.chunked(2)) {
            Row(Modifier.weight(1f)) {
                for (url in pair) {
                    AsyncImage(
                        model = Images.sized(url, px),
                        contentDescription = null,
                        contentScale = ContentScale.Crop,
                        modifier = Modifier.weight(1f).fillMaxHeight(),
                    )
                }
            }
        }
    }
}

@Composable
fun Busy(text: String, modifier: Modifier = Modifier) {
    Column(
        modifier.fillMaxSize().padding(24.dp),
        verticalArrangement = Arrangement.Center,
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        CircularProgressIndicator(color = Warna.Aksen, strokeWidth = 3.dp, modifier = Modifier.size(28.dp))
        Spacer(Modifier.height(12.dp))
        Text(text, style = Gaya.Biasa, textAlign = TextAlign.Center)
    }
}

@Composable
fun Note(text: String, modifier: Modifier = Modifier, action: String? = null, onAction: () -> Unit = {}) {
    Column(
        modifier.fillMaxSize().padding(32.dp),
        verticalArrangement = Arrangement.Center,
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        Text(text, style = Gaya.Biasa, textAlign = TextAlign.Center)
        if (action != null) {
            Spacer(Modifier.height(16.dp))
            Pill(action, onClick = onAction)
        }
    }
}

/** Isi yang gagal dimuat, dengan tombol untuk mencoba lagi. */
@Composable
fun Failure(text: String, failed: Load.Failed, onRetry: () -> Unit, modifier: Modifier = Modifier) {
    Note(if (failed.offline) OFFLINE else text, modifier, action = "Coba lagi", onAction = onRetry)
}

@Composable
fun SectionTitle(text: String, modifier: Modifier = Modifier) {
    Text(
        text,
        style = Gaya.JudulBagian,
        maxLines = 1,
        overflow = TextOverflow.Ellipsis,
        modifier = modifier.padding(start = 16.dp, end = 16.dp, top = 22.dp, bottom = 8.dp),
    )
}

/** Satu baris keterangan di bawah judul bagian. */
@Composable
fun SectionNote(text: String, busy: Boolean = false) {
    Row(Modifier.padding(horizontal = 16.dp, vertical = 4.dp), verticalAlignment = Alignment.CenterVertically) {
        if (busy) {
            CircularProgressIndicator(color = Warna.Aksen, strokeWidth = 2.dp, modifier = Modifier.size(16.dp))
            Spacer(Modifier.width(10.dp))
        }
        Text(text, style = Gaya.Biasa)
    }
}

enum class PillLook {
    Primary,
    Outline,
    Quiet,

    /** Merah, untuk menghapus sesuatu yang tidak bisa dikembalikan. */
    Danger,
}

@Composable
fun Pill(
    label: String,
    modifier: Modifier = Modifier,
    icon: ImageVector? = null,
    look: PillLook = PillLook.Primary,
    description: String = label,
    enabled: Boolean = true,
    onClick: () -> Unit,
) {
    val shape = RoundedCornerShape(50)
    val base = modifier.height(40.dp).alpha(if (enabled) 1f else 0.45f).clip(shape)
    val styled = when (look) {
        PillLook.Primary -> base.background(Warna.Aksen)
        PillLook.Outline -> base.border(1.dp, Warna.Samar, shape)
        PillLook.Quiet -> base.background(Warna.Permukaan)
        PillLook.Danger -> base.background(Warna.Bahaya)
    }
    val ink = when (look) {
        PillLook.Primary -> Warna.DiAksen
        PillLook.Danger -> Color.White
        else -> Warna.Teks
    }
    Row(
        styled.clickable(enabled, onClick = onClick).semantics { contentDescription = description }.padding(horizontal = 18.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        if (icon != null) {
            Icon(icon, contentDescription = null, tint = ink, modifier = Modifier.size(18.dp))
            Spacer(Modifier.width(6.dp))
        }
        Text(label, style = gaya(14.sp, FontWeight.SemiBold, ink), maxLines = 1)
    }
}

enum class ChipState {
    OFF,

    /** Menyala, tetapi isinya masih dimuat. */
    BUSY,
    ON,

    /** Menyala, tetapi isinya gagal dimuat. */
    FAILED,
}

/**
 * Sakelar kecil berbentuk lonjong. [single] untuk salah satu dari beberapa pilihan, yang tidak bisa
 * dimatikan dengan mengetuknya lagi.
 */
@Composable
fun Chip(label: String, state: ChipState, description: String = label, single: Boolean = false, onClick: () -> Unit) {
    val on = state == ChipState.ON || state == ChipState.BUSY
    val shape = RoundedCornerShape(50)
    val back by animateColorAsState(if (on) Warna.Aksen else Warna.Kuat.copy(alpha = 0.09f), tween(Gerak.WARNA), label = "latar chip")
    val ink = when (state) {
        ChipState.OFF -> Warna.Kuat.copy(alpha = 0.82f)
        ChipState.FAILED -> Warna.Peringatan
        else -> Warna.DiAksen
    }
    val touch = if (single) {
        Modifier.selectable(selected = on, role = Role.RadioButton, onClick = onClick)
    } else {
        Modifier.toggleable(value = state != ChipState.OFF, role = Role.Switch) { onClick() }
    }
    Box(
        Modifier
            .height(34.dp)
            .clip(shape)
            .background(back)
            .then(if (state == ChipState.FAILED) Modifier.border(1.dp, ink.copy(alpha = 0.7f), shape) else Modifier)
            .then(touch)
            .semantics { contentDescription = description }
            .padding(horizontal = 15.dp),
        contentAlignment = Alignment.Center,
    ) {
        // Selagi memuat tulisannya tetap di tempat, jadi lebar chipnya tidak berubah.
        val busy = state == ChipState.BUSY
        Text(label, style = gaya(13.5.sp, FontWeight.SemiBold, if (busy) ink.copy(alpha = 0.4f) else ink), maxLines = 1)
        if (busy) CircularProgressIndicator(color = ink, strokeWidth = 2.dp, modifier = Modifier.size(16.dp))
    }
}

/** Logo BFTX Musik, gambar yang sama dengan ikon aplikasinya di tema apa pun. */
@Composable
fun Logo(side: Dp) {
    Box(
        Modifier.size(side).clip(RoundedCornerShape(side * 0.23f)).background(colorResource(R.color.pink)),
        contentAlignment = Alignment.Center,
    ) {
        // Bidang ikon peluncur lebih lebar dari petak pinknya, 446 banding 236.
        Image(
            painterResource(R.drawable.ic_launcher_foreground),
            contentDescription = null,
            modifier = Modifier.requiredSize(side * (446f / 236f)),
        )
    }
}

/** Judul halaman utama dengan tombol akun di kanannya. */
@Composable
fun RootTitle(vm: AppVm, title: String, modifier: Modifier = Modifier) {
    Row(modifier.fillMaxWidth().padding(start = 16.dp, end = 4.dp, top = 8.dp), verticalAlignment = Alignment.CenterVertically) {
        Text(title, style = Gaya.Judul, modifier = Modifier.weight(1f))
        AccountButton(vm)
    }
}

/** Menggulung [list] ke atas setiap kali tab yang sedang terbuka diketuk lagi. */
@Composable
fun TopOnTap(vm: AppVm, list: LazyListState) {
    var seen by remember { mutableIntStateOf(vm.tapped) }
    LaunchedEffect(vm.tapped) {
        if (seen != vm.tapped) {
            seen = vm.tapped
            list.animateScrollToItem(0)
        }
    }
}

/**
 * Peredup di belakang lembar dan dialog. Mengetuknya menutup lembar itu. Pembaca layar memakai tombol
 * silangnya, jadi peredup ini bukan tombol.
 */
@Composable
fun Scrim(onTap: () -> Unit) {
    Box(
        Modifier
            .fillMaxSize()
            .background(Color.Black.copy(alpha = if (LocalPalet.current.dark) 0.62f else 0.42f))
            .pointerInput(Unit) { detectTapGestures { onTap() } },
    )
}

/** Ketukan di sela-sela isi lembar atau dialog tidak menembus ke peredup dan halaman di bawahnya. */
fun Modifier.holdTaps(): Modifier = pointerInput(Unit) { detectTapGestures {} }

/** Membuka [url] di peramban. */
fun openUrl(context: Context, url: String) {
    runCatching { context.startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(url))) }
}

/**
 * Satu baris lagu: sampul atau nomor, judul, penyanyi, tanda hati, dan tombol menu lagu. Menu
 * juga terbuka dengan menekan barisnya lama. [queued] berisi urutan lagu itu di antrean kalau
 * lagunya bisa dihapus dari sana. Di playlist buatan sendiri, [onRemove] mengeluarkan lagunya, dan
 * [handle] pegangan untuk menggeser barisnya, sebagai ganti tanda hati.
 */
@Composable
fun SongRow(
    song: Song,
    current: Boolean,
    liked: Boolean,
    onClick: () -> Unit,
    onLike: () -> Unit,
    modifier: Modifier = Modifier,
    number: Int? = null,
    actions: Actions? = null,
    queued: Int? = null,
    onRemove: (() -> Unit)? = null,
    handle: (@Composable () -> Unit)? = null,
) {
    var menu by remember { mutableStateOf(false) }
    // Sorotan lagu yang diputar berpindah perlahan dari baris ke baris.
    val back by animateColorAsState(
        if (current) Warna.Aksen.copy(alpha = 0.12f) else Color.Transparent,
        tween(Gerak.WARNA),
        label = "sorotan baris",
    )
    Row(
        modifier
            .fillMaxWidth()
            .combinedClickable(
                onClick = onClick,
                onLongClick = if (actions != null) ({ menu = true }) else null,
                onLongClickLabel = if (actions != null) "Buka menu lagu" else null,
            )
            .background(back)
            .padding(start = 16.dp, top = 6.dp, bottom = 6.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        if (number != null) {
            Text(
                "$number",
                style = Gaya.Waktu.copy(color = if (current) Warna.AksenTeks else Warna.Samar),
                textAlign = TextAlign.Center,
                modifier = Modifier.width(32.dp),
            )
        } else {
            Cover(song.thumb, 48.dp, corner = 8.dp)
        }
        Spacer(Modifier.width(12.dp))
        Column(Modifier.weight(1f)) {
            Text(
                song.title,
                style = Gaya.Utama.copy(color = if (current) Warna.AksenTeks else Warna.Teks),
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
            val detail = listOfNotNull(song.artistLine.ifEmpty { null }, song.duration?.let { clock(it.toLong()) })
            Text(detail.joinToString(" \u00B7 "), style = Gaya.Kecil, maxLines = 1, overflow = TextOverflow.Ellipsis)
        }
        if (handle != null) {
            handle()
        } else {
            IconButton(onClick = onLike) {
                HeartIcon(
                    liked = liked,
                    description = if (liked) "Batal menyukai ${song.title}" else "Sukai ${song.title}",
                    tint = if (liked) Warna.Aksen else Warna.Samar,
                    size = 20.dp,
                )
            }
        }
        if (actions != null) {
            Box {
                IconButton(onClick = { menu = true }) {
                    Icon(Ikon.Lainnya, contentDescription = "Menu ${song.title}", tint = Warna.Samar, modifier = Modifier.size(20.dp))
                }
                SongMenu(song, actions, menu, onDismiss = { menu = false }, queued = queued, onRemove = onRemove, like = handle != null)
            }
        }
    }
}

/** Menu yang muncul di dekat tombolnya. */
@Composable
fun Menu(expanded: Boolean, onDismiss: () -> Unit, content: @Composable ColumnScope.() -> Unit) {
    DropdownMenu(
        expanded = expanded,
        onDismissRequest = onDismiss,
        shape = RoundedCornerShape(14.dp),
        containerColor = Warna.Permukaan,
        content = content,
    )
}

/**
 * Menu sebuah lagu: putar berikutnya, tambah ke antrean atau playlist, radio, album, penyanyi, dan
 * tautannya. [queued] berisi urutan lagu itu di antrean kalau lagunya bisa dihapus dari sana, dan
 * [onRemove] mengeluarkannya dari playlist buatan sendiri. [like] benar kalau di barisnya tidak ada
 * tanda hati.
 */
@Composable
fun SongMenu(
    song: Song,
    actions: Actions,
    expanded: Boolean,
    onDismiss: () -> Unit,
    queued: Int? = null,
    onRemove: (() -> Unit)? = null,
    like: Boolean = false,
) {
    Menu(expanded, onDismiss) {
        val choose = { action: () -> Unit ->
            onDismiss()
            action()
        }
        MenuItem("Putar berikutnya", Ikon.Berikutnya) { choose { actions.playNext(song) } }
        MenuItem("Tambah ke antrean", Ikon.Tambah) { choose { actions.enqueue(song) } }
        if (queued != null) MenuItem("Hapus dari antrean", Ikon.Tutup) { choose { actions.remove(queued) } }
        MenuItem(ADD_TO_PLAYLIST, Ikon.KePlaylist) { choose { actions.addToPlaylist(listOf(song)) } }
        if (onRemove != null) MenuItem("Hapus dari playlist", Ikon.Tutup) { choose(onRemove) }
        if (like) {
            val liked = actions.isLiked(song.id)
            MenuItem(if (liked) "Batal menyukai" else "Sukai", if (liked) Ikon.Hati else Ikon.HatiKosong) {
                choose { actions.like(song) }
            }
        }
        MenuItem("Putar radio lagu ini", Ikon.Radio) { choose { actions.radio(song) } }
        val album = song.album?.takeIf { it.id != null }
        val artists = song.artists.filter { it.id != null }.take(3)
        if (album != null || artists.isNotEmpty()) MenuLine()
        if (album != null) MenuItem("Buka album", Ikon.Album) { choose { actions.openNamed(Kind.ALBUM, album) } }
        for (artist in artists) {
            MenuItem("Buka ${artist.name}", Ikon.Penyanyi) { choose { actions.openNamed(Kind.ARTIST, artist) } }
        }
        MenuLine()
        MenuItem("Salin tautan", Ikon.Salin) { choose { actions.copyLink(song) } }
    }
}

/** Satu pilihan di menu. */
@Composable
fun MenuItem(text: String, icon: ImageVector?, onClick: () -> Unit) {
    DropdownMenuItem(
        text = { Text(text, style = gaya(14.sp), maxLines = 1, overflow = TextOverflow.Ellipsis) },
        leadingIcon = icon?.let { { Icon(it, contentDescription = null, tint = Warna.Redup, modifier = Modifier.size(20.dp)) } },
        onClick = onClick,
    )
}

/** Keterangan di menu yang tidak bisa diketuk, misalnya judulnya. */
@Composable
fun MenuNote(text: String) {
    Text(
        text,
        style = gaya(12.5.sp, FontWeight.SemiBold, Warna.Redup),
        modifier = Modifier.padding(horizontal = 16.dp, vertical = 8.dp),
    )
}

@Composable
fun MenuLine() {
    HorizontalDivider(color = Warna.Garis, modifier = Modifier.padding(vertical = 4.dp))
}

/**
 * Kartu bersampul untuk album, playlist, penyanyi, atau lagu, dengan tombol putar di sampulnya.
 * [covers] sampul playlist buatan sendiri, sebagai ganti [thumb].
 */
@Composable
fun CoverCard(
    title: String,
    subtitle: String,
    thumb: String?,
    round: Boolean,
    onClick: () -> Unit,
    onPlay: (() -> Unit)?,
    modifier: Modifier = Modifier,
    width: Dp = 148.dp,
    onLongClick: (() -> Unit)? = null,
    covers: List<String>? = null,
) {
    Column(
        modifier
            .width(width)
            .clip(RoundedCornerShape(12.dp))
            .combinedClickable(onClick = onClick, onLongClick = onLongClick)
            .semantics { contentDescription = if (subtitle.isEmpty()) title else "$title, $subtitle" }
            .padding(6.dp),
    ) {
        Box {
            if (covers != null) Mosaic(covers, width - 12.dp) else Cover(thumb, width - 12.dp, round = round, corner = 12.dp)
            if (onPlay != null) {
                Box(
                    Modifier
                        .align(Alignment.BottomEnd)
                        .padding(8.dp)
                        .size(36.dp)
                        .clip(CircleShape)
                        .background(Warna.Aksen)
                        .clickable(onClick = onPlay)
                        .semantics { contentDescription = "Putar $title" },
                    contentAlignment = Alignment.Center,
                ) {
                    Icon(Ikon.Putar, contentDescription = null, tint = Warna.DiAksen, modifier = Modifier.size(20.dp))
                }
            }
        }
        Spacer(Modifier.height(8.dp))
        Text(title, style = gaya(14.sp, FontWeight.SemiBold), maxLines = 2, overflow = TextOverflow.Ellipsis)
        if (subtitle.isNotEmpty()) {
            Text(subtitle, style = Gaya.Kecil, maxLines = 1, overflow = TextOverflow.Ellipsis)
        }
    }
}

/** Kartu lebar untuk video musik. */
@Composable
fun VideoCard(song: Song, current: Boolean, onClick: () -> Unit, onLongClick: (() -> Unit)? = null) {
    Column(
        Modifier
            .width(232.dp)
            .clip(RoundedCornerShape(12.dp))
            .combinedClickable(onClick = onClick, onLongClick = onLongClick)
            .semantics { contentDescription = "${song.title}, ${song.artistLine}" }
            .padding(6.dp),
    ) {
        Box(Modifier.fillMaxWidth().aspectRatio(16f / 9f).clip(RoundedCornerShape(12.dp)).background(Warna.Permukaan)) {
            if (song.thumb != null) {
                AsyncImage(
                    model = song.thumb,
                    contentDescription = null,
                    contentScale = ContentScale.Crop,
                    modifier = Modifier.fillMaxSize(),
                )
            }
        }
        Spacer(Modifier.height(8.dp))
        Text(
            song.title,
            style = gaya(14.sp, FontWeight.SemiBold, if (current) Warna.AksenTeks else Warna.Teks),
            maxLines = 2,
            overflow = TextOverflow.Ellipsis,
        )
        Text(song.artistLine, style = Gaya.Kecil, maxLines = 1, overflow = TextOverflow.Ellipsis)
    }
}

/** Tindakan yang dipakai potongan tampilan di semua halaman. */
class Actions(
    val playing: String?,
    val isLiked: (String) -> Boolean,
    val play: (List<Song>, Int) -> Unit,
    val like: (Song) -> Unit,
    val open: (Link) -> Unit,
    val playLink: (Link) -> Unit,
    val playNext: (Song) -> Unit = {},
    val enqueue: (Song) -> Unit = {},
    val radio: (Song) -> Unit = {},
    /** Hapus lagu ke-n dalam urutan putar dari antrean. */
    val remove: (Int) -> Unit = {},
    val openNamed: (Kind, Named) -> Unit = { _, _ -> },
    val copyLink: (Song) -> Unit = {},
    /** Menanyakan playlist mana yang menerima lagu-lagu itu. */
    val addToPlaylist: (List<Song>) -> Unit = {},
)

/** Kartu tautan untuk album, playlist, dan penyanyi. */
@Composable
fun LinkCard(link: Link, actions: Actions) {
    CoverCard(
        title = link.title,
        subtitle = link.subtitle,
        thumb = link.thumb,
        round = link.kind == Kind.ARTIST,
        onClick = { actions.open(link) },
        onPlay = { actions.playLink(link) },
    )
}

/** Deretan kartu tautan dengan judul. */
fun LazyListScope.linkShelf(title: String, links: List<Link>, actions: Actions, key: String) {
    if (links.isEmpty()) return
    item(key = "$key-judul") { SectionTitle(title) }
    item(key = "$key-isi") {
        LazyRow(contentPadding = PaddingValues(horizontal = 10.dp)) {
            items(links, key = { "${it.kind.key}:${it.id}" }) { LinkCard(it, actions) }
        }
    }
}

/**
 * Satu rak dari YouTube. Lagu bersampul persegi menjadi kolom empat baris, video menjadi kartu
 * lebar, dan sisanya kartu bersampul. Klik lagu memutar semua lagu di rak itu.
 */
fun LazyListScope.shelf(shelf: Shelf, actions: Actions, key: String) {
    val songs = shelf.cards.mapNotNull { (it as? Card.OfSong)?.song }
    val allSongs = songs.size == shelf.cards.size
    val squareSongs = allSongs && songs.none { Images.isVideoPicture(it.thumb) }
    item(key = "$key-judul") { SectionTitle(shelf.title) }
    item(key = "$key-isi") {
        if (squareSongs) {
            val rows = songs.size.coerceAtMost(4)
            LazyHorizontalGrid(
                rows = GridCells.Fixed(rows),
                modifier = Modifier.height((60 * rows).dp),
            ) {
                itemsIndexed(songs, key = { index, song -> "$index:${song.id}" }) { index, song ->
                    SongRow(
                        song = song,
                        current = song.id == actions.playing,
                        liked = actions.isLiked(song.id),
                        onClick = { actions.play(songs, index) },
                        onLike = { actions.like(song) },
                        modifier = Modifier.width(320.dp),
                        actions = actions,
                    )
                }
            }
        } else {
            LazyRow(contentPadding = PaddingValues(horizontal = 10.dp)) {
                itemsIndexed(shelf.cards) { _, card ->
                    when (card) {
                        is Card.OfLink -> LinkCard(card.link, actions)
                        is Card.OfSong -> Box {
                            var menu by remember { mutableStateOf(false) }
                            val start = { actions.play(songs, songs.indexOf(card.song).coerceAtLeast(0)) }
                            if (Images.isVideoPicture(card.song.thumb)) {
                                VideoCard(card.song, card.song.id == actions.playing, start, onLongClick = { menu = true })
                            } else {
                                CoverCard(
                                    title = card.song.title,
                                    subtitle = card.song.artistLine,
                                    thumb = card.song.thumb,
                                    round = false,
                                    onClick = start,
                                    onPlay = null,
                                    onLongClick = { menu = true },
                                )
                            }
                            SongMenu(card.song, actions, menu, onDismiss = { menu = false })
                        }
                    }
                }
            }
        }
    }
}

/** Daftar lagu dengan tombol untuk menampilkan semuanya. */
fun LazyListScope.songList(
    songs: List<Song>,
    actions: Actions,
    key: String,
    shown: Int = songs.size,
    numbered: Boolean = false,
) {
    itemsIndexed(songs.take(shown), key = { index, song -> "$key-$index-${song.id}" }) { index, song ->
        SongRow(
            song = song,
            current = song.id == actions.playing,
            liked = actions.isLiked(song.id),
            onClick = { actions.play(songs, index) },
            onLike = { actions.like(song) },
            number = if (numbered) index + 1 else null,
            actions = actions,
        )
    }
}
