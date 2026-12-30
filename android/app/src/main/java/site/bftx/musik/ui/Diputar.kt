package site.bftx.musik.ui

import android.os.SystemClock
import androidx.activity.compose.BackHandler
import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.Crossfade
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.slideInVertically
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.systemBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.pager.HorizontalPager
import androidx.compose.foundation.pager.PagerState
import androidx.compose.foundation.pager.rememberPagerState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicText
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.Slider
import androidx.compose.material3.SliderDefaults
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.blur
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.lerp
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.rememberTextMeasurer
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.min
import androidx.compose.ui.unit.sp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.media3.common.Player
import coil.compose.AsyncImage
import kotlin.math.abs
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import site.bftx.musik.data.Kept
import site.bftx.musik.data.Kind
import site.bftx.musik.data.Settings
import site.bftx.musik.data.Song
import site.bftx.musik.play.PlayState
import site.bftx.musik.play.QueueCommands
import site.bftx.musik.play.Sleep
import site.bftx.musik.play.SleepTimer

const val NOTHING_PLAYING = "Belum ada lagu yang diputar. Pilih lagu dari Beranda atau dari hasil pencarian."

/** Halaman Sedang diputar memakai sampul lagunya yang dikaburkan sebagai latar. */
fun overCover(settings: Settings, play: PlayState): Boolean = settings.blurredBackdrop && play.song?.thumb != null

/** Halaman yang bisa digeser di Sedang diputar, dan nomor halamannya. */
private val PAGES = listOf("Lagu", "Lirik", "Antrean", "Terkait")
private const val LYRICS = 1
private const val QUEUE = 2
private const val RELATED = 3

/** Baris paling atas tiap halamannya, dan tempat tombol tutup di kirinya. */
internal val TOP_ROW = 48.dp
internal val CLOSE_SPACE = 56.dp

/** Selama ini sesudah tombol acak ditekan, urutan antreannya masih bisa berganti sekali lagi. */
private const val SHUFFLE_SETTLES_MS = 600L

/** Lebar tiap tombol di samping judul lagu. Lebih rapat dari biasanya, supaya judulnya mendapat tempat. */
private val BESIDE_TITLE = Modifier.width(42.dp)

/** Di layar mendatar mulai selebar ini, tombol pemutarnya di samping halamannya. */
private val SIDE_BY_SIDE = 600.dp

/** Halaman Sedang diputar: sampul besar, lirik, antrean, atau yang terkait, dan tombol pemutar di bawahnya. */
@Composable
fun NowPlaying(vm: AppVm, play: PlayState, error: String?, actions: Actions) {
    val settings by vm.store.settings.collectAsStateWithLifecycle()
    // Disimpan di sini, supaya tidak hilang waktu latarnya berganti.
    val pager = rememberPagerState { PAGES.size }
    var enlarged by rememberSaveable { mutableStateOf(false) }
    val content = @Composable { Playing(vm, play, error, actions, pager, enlarged) { enlarged = it } }
    val thumb = play.song?.thumb
    if (thumb != null && overCover(settings, play)) {
        Box(Modifier.fillMaxSize().background(Warna.Bayang)) {
            AsyncImage(
                model = Images.sized(thumb, 160),
                contentDescription = null,
                contentScale = ContentScale.Crop,
                modifier = Modifier.fillMaxSize().blur(60.dp).alpha(0.6f),
            )
            // Peredup supaya tulisan di atas sampulnya terbaca.
            Box(
                Modifier.fillMaxSize().background(
                    Brush.verticalGradient(listOf(Warna.Bayang.copy(alpha = 0.5f), Warna.Bayang.copy(alpha = 0.97f))),
                ),
            )
            DiAtasGambar(content)
        }
    } else {
        Box(Modifier.fillMaxSize().background(Warna.Latar)) { content() }
    }
}

@Composable
private fun Playing(
    vm: AppVm,
    play: PlayState,
    error: String?,
    actions: Actions,
    pager: PagerState,
    enlarged: Boolean,
    onEnlarge: (Boolean) -> Unit,
) {
    val song = play.song
    val large = enlarged && pager.currentPage == LYRICS && song != null
    // Tombol kembali mengecilkan liriknya dulu.
    BackHandler(enabled = large) { onEnlarge(false) }
    AnimatedContent(
        targetState = large,
        transitionSpec = {
            (fadeIn(tween(Gerak.HALAMAN)) + slideInVertically(tween(Gerak.HALAMAN)) { it / 24 }) togetherWith fadeOut(tween(Gerak.HILANG))
        },
        label = "lirik besar",
    ) { shown ->
        Box(Modifier.fillMaxSize().systemBarsPadding()) {
            when {
                song == null -> Note(NOTHING_PLAYING)
                shown -> LargeLyrics(vm, play, song, error) { onEnlarge(false) }
                else -> Pages(vm, play, song, error, actions, pager) { onEnlarge(true) }
            }
            if (!shown) {
                Box(Modifier.size(CLOSE_SPACE, TOP_ROW), contentAlignment = Alignment.Center) {
                    IconButton(onClick = { vm.back() }) {
                        Icon(Ikon.Turun, contentDescription = "Tutup halaman Sedang diputar", tint = Warna.Kuat)
                    }
                }
            }
        }
    }
}

/**
 * Lirik yang dibesarkan sampai mengisi layar, dengan pemutar kecil di bawahnya. Selama lagunya berjalan
 * layar HP tidak mati sendiri, karena orang yang membaca lirik tidak menyentuh layarnya.
 */
@Composable
private fun LargeLyrics(vm: AppVm, play: PlayState, song: Song, error: String?, onShrink: () -> Unit) {
    val view = LocalView.current
    DisposableEffect(view, play.playing) {
        view.keepScreenOn = play.playing
        onDispose { view.keepScreenOn = false }
    }
    Column(Modifier.fillMaxSize()) {
        Box(Modifier.weight(1f).fillMaxWidth()) { LyricsView(vm, song, play, large = true, onResize = onShrink) }
        SmallPlayer(play, error, vm, previous = true)
    }
}

/**
 * Sampul, lirik, antrean, dan yang terkait sebagai halaman yang bisa digeser ke samping. Tombol pemutar dan pilihan
 * halamannya ada di bawah, dekat ibu jari, atau di sampingnya kalau layarnya mendatar.
 */
@Composable
private fun Pages(
    vm: AppVm,
    play: PlayState,
    song: Song,
    error: String?,
    actions: Actions,
    pager: PagerState,
    onEnlarge: () -> Unit,
) {
    val pages = @Composable { modifier: Modifier ->
        HorizontalPager(pager, modifier) { page ->
            when (page) {
                LYRICS -> LyricsView(vm, song, play, large = false, onResize = onEnlarge)
                QUEUE -> QueueView(vm, play, actions)
                RELATED -> RelatedView(vm, song, actions)
                else -> LargeCover(song)
            }
        }
    }
    BoxWithConstraints(Modifier.fillMaxSize()) {
        if (maxWidth > maxHeight && maxWidth >= SIDE_BY_SIDE) {
            Row(Modifier.fillMaxSize(), verticalAlignment = Alignment.CenterVertically) {
                pages(Modifier.weight(1f).fillMaxHeight())
                Column(Modifier.weight(1f)) {
                    Controls(vm, play, song, error, actions)
                    PageChoice(pager)
                }
            }
        } else {
            Column(Modifier.fillMaxSize()) {
                pages(Modifier.weight(1f).fillMaxWidth())
                Controls(vm, play, song, error, actions)
                PageChoice(pager)
            }
        }
    }
}

/** Sampul lagu yang diputar, sebesar yang muat. */
@Composable
private fun LargeCover(song: Song) {
    BoxWithConstraints(Modifier.fillMaxSize().padding(top = TOP_ROW), contentAlignment = Alignment.Center) {
        val side = min(maxWidth - 48.dp, maxHeight - 16.dp).coerceIn(64.dp, 440.dp)
        // Sampul lagu yang berganti memudar masuk.
        Crossfade(targetState = song.thumb, animationSpec = tween(Gerak.HALAMAN), label = "sampul") { thumb ->
            Cover(thumb, side, corner = 18.dp)
        }
    }
}

/** Pilihan halaman. Sorotannya mengikuti jari selagi halamannya digeser. */
@Composable
private fun PageChoice(pager: PagerState) {
    val scope = rememberCoroutineScope()
    val (strong, muted) = Warna.Kuat to Warna.Redup
    val (back, mark) = strong.copy(alpha = 0.08f) to strong.copy(alpha = 0.17f)
    // Dibaca waktu menggambar saja, jadi menggeser halaman tidak menyusun ulang barisnya.
    val place = { pager.currentPage + pager.currentPageOffsetFraction }
    BoxWithConstraints(Modifier.padding(start = 24.dp, end = 24.dp, bottom = 12.dp).fillMaxWidth().height(44.dp)) {
        val label = fitting(gaya(14.sp, FontWeight.SemiBold), PAGES, maxWidth / PAGES.size - 20.dp)
        Row(
            Modifier
                .fillMaxSize()
                .clip(RoundedCornerShape(50))
                .background(back)
                .drawBehind {
                    val wide = size.width / PAGES.size
                    val edge = 4.dp.toPx()
                    val shape = Size(wide - 2 * edge, size.height - 2 * edge)
                    drawRoundRect(mark, Offset(place() * wide + edge, edge), shape, CornerRadius(shape.height / 2))
                }
                .selectableGroup(),
        ) {
            PAGES.forEachIndexed { index, name ->
                Box(
                    Modifier
                        .weight(1f)
                        .fillMaxHeight()
                        .clip(RoundedCornerShape(50))
                        .selectable(selected = index == pager.currentPage, role = Role.Tab) {
                            scope.launch { pager.animateScrollToPage(index) }
                        },
                    contentAlignment = Alignment.Center,
                ) {
                    BasicText(
                        name,
                        style = label,
                        maxLines = 1,
                        color = { lerp(strong, muted, abs(index - place()).coerceAtMost(1f)) },
                    )
                }
            }
        }
    }
}

/**
 * [style] dengan huruf yang dikecilkan sampai yang terpanjang dari [names] muat selebar [room], supaya semuanya
 * sama besar, juga di layar kecil dan dengan huruf HP yang diperbesar.
 */
@Composable
private fun fitting(style: TextStyle, names: List<String>, room: Dp): TextStyle {
    val measurer = rememberTextMeasurer(cacheSize = 0)
    val density = LocalDensity.current
    return remember(style, names, room, density) {
        val widest = names.maxOf { measurer.measure(it, style, maxLines = 1).size.width }
        with(density) {
            val shrink = room.toPx() / widest
            if (shrink < 1f) style.copy(fontSize = (style.fontSize.toPx() * shrink).toSp()) else style
        }
    }
}

@Composable
private fun Controls(vm: AppVm, play: PlayState, song: Song, error: String?, actions: Actions) {
    val sleep by SleepTimer.state.collectAsStateWithLifecycle()
    val left = secondsLeft(sleep)
    Column(Modifier.padding(bottom = 14.dp)) {
        Row(Modifier.padding(start = 24.dp, end = 12.dp), verticalAlignment = Alignment.CenterVertically) {
            Column(Modifier.weight(1f)) {
                Text(song.title, style = gaya(21.sp, FontWeight.Bold), maxLines = 2, overflow = TextOverflow.Ellipsis)
                // Nama penyanyi membuka halaman penyanyi pertama yang punya halaman.
                val artist = song.artists.firstOrNull { it.id != null }
                Text(
                    song.artistLine,
                    style = gaya(15.sp, color = Warna.Redup),
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                    modifier = if (artist != null) {
                        Modifier.clickable(onClickLabel = "Buka ${artist.name}") { actions.openNamed(Kind.ARTIST, artist) }
                    } else {
                        Modifier
                    },
                )
                when (val timer = sleep) {
                    null -> {}
                    Sleep.EndOfSong -> Text("Musik berhenti di akhir lagu ini", style = Gaya.Kecil.copy(color = Warna.AksenTeks))
                    is Sleep.At -> Text("Musik berhenti dalam ${clock(left)}", style = Gaya.Kecil.copy(color = Warna.AksenTeks))
                }
            }
            SleepButton(vm, sleep, left)
            var menu by remember { mutableStateOf(false) }
            Box {
                IconButton(onClick = { menu = true }, BESIDE_TITLE) {
                    Icon(Ikon.Lainnya, contentDescription = "Menu lagu yang sedang diputar", tint = Warna.Redup)
                }
                SongMenu(song, actions, menu, onDismiss = { menu = false })
            }
            KeepButton(song, actions)
            val liked = actions.isLiked(song.id)
            IconButton(onClick = { actions.like(song) }, BESIDE_TITLE) {
                HeartIcon(
                    liked = liked,
                    description = if (liked) "Batal menyukai lagu yang sedang diputar" else "Sukai lagu yang sedang diputar",
                    tint = if (liked) Warna.Aksen else Warna.Redup,
                )
            }
        }
        if (error != null) {
            Text(error, style = Gaya.Kecil.copy(color = Warna.Peringatan), modifier = Modifier.padding(horizontal = 24.dp))
        }
        SeekBar(vm)
        Row(
            Modifier.fillMaxWidth().padding(horizontal = 12.dp),
            horizontalArrangement = Arrangement.SpaceBetween,
            verticalAlignment = Alignment.CenterVertically,
        ) {
            IconButton(onClick = { vm.hub.toggleShuffle() }) {
                Icon(
                    Ikon.Acak,
                    contentDescription = if (play.shuffle) "Matikan acak" else "Acak antrean",
                    tint = if (play.shuffle) Warna.Aksen else Warna.Redup,
                )
            }
            IconButton(onClick = { vm.hub.previous() }) {
                Icon(Ikon.Sebelumnya, contentDescription = "Lagu sebelumnya", tint = Warna.Kuat, modifier = Modifier.size(32.dp))
            }
            Box(
                Modifier
                    .size(68.dp)
                    .clip(CircleShape)
                    .background(Warna.Aksen)
                    .clickable { vm.hub.togglePause() }
                    .semantics { contentDescription = if (play.playing) "Jeda" else "Putar" },
                contentAlignment = Alignment.Center,
            ) {
                // Ikon putar, jeda, dan tanda memuat saling memudar.
                val face = when {
                    play.loading -> 0
                    play.playing -> 1
                    else -> 2
                }
                Crossfade(targetState = face, animationSpec = tween(Gerak.WARNA), label = "tombol putar") { shown ->
                    when (shown) {
                        0 -> CircularProgressIndicator(color = Warna.DiAksen, strokeWidth = 3.dp, modifier = Modifier.size(30.dp))
                        1 -> Icon(Ikon.Jeda, contentDescription = null, tint = Warna.DiAksen, modifier = Modifier.size(36.dp))
                        else -> Icon(Ikon.Putar, contentDescription = null, tint = Warna.DiAksen, modifier = Modifier.size(36.dp))
                    }
                }
            }
            val hasNext = play.hasNext
            IconButton(onClick = { vm.hub.next() }, enabled = hasNext) {
                Icon(
                    Ikon.Berikutnya,
                    contentDescription = "Lagu berikutnya",
                    tint = if (hasNext) Warna.Kuat else Warna.Samar,
                    modifier = Modifier.size(32.dp),
                )
            }
            IconButton(onClick = { vm.hub.cycleRepeat() }) {
                Icon(
                    if (play.repeat == Player.REPEAT_MODE_ONE) Ikon.UlangSatu else Ikon.Ulang,
                    contentDescription = when (play.repeat) {
                        Player.REPEAT_MODE_ALL -> "Ulang semua, ganti ke ulang satu lagu"
                        Player.REPEAT_MODE_ONE -> "Ulang satu lagu, ganti ke tanpa ulang"
                        else -> "Ulang antrean"
                    },
                    tint = if (play.repeat != Player.REPEAT_MODE_OFF) Warna.Aksen else Warna.Redup,
                )
            }
        }
    }
}

/**
 * Tombol untuk menyimpan [song] offline. Selama disimpan, tombolnya membatalkannya. Lagu yang sudah tersimpan
 * dihapus lewat menunya, supaya tidak hilang karena salah ketuk.
 */
@Composable
private fun KeepButton(song: Song, actions: Actions) {
    var menu by remember(song.id) { mutableStateOf(false) }
    val kept = actions.kept(song.id)
    Box {
        val tap = {
            when (kept) {
                Kept.NO -> actions.keep(song)
                Kept.YES -> menu = true
                else -> actions.drop(song)
            }
        }
        IconButton(onClick = tap, BESIDE_TITLE) {
            val label = when (kept) {
                Kept.NO -> KEEP_OFFLINE
                Kept.YES -> "Tersimpan offline"
                else -> "Batal simpan offline"
            }
            KeepIcon(kept, actions.part, 24.dp, Warna.Redup, label)
        }
        Menu(menu && kept == Kept.YES, onDismiss = { menu = false }) { KeepItem(song, actions) { menu = false } }
    }
}

/** Detik yang tersisa sebelum timer tidur menjeda musik, diperbarui tiap detik. */
@Composable
private fun secondsLeft(sleep: Sleep?): Long {
    val at = (sleep as? Sleep.At)?.atMs
    var now by remember { mutableLongStateOf(SystemClock.elapsedRealtime()) }
    WhileShown(at) {
        while (at != null) {
            now = SystemClock.elapsedRealtime()
            delay(1000)
        }
    }
    return if (at == null) 0 else ((at - now + 999) / 1000).coerceAtLeast(0)
}

/** Tombol timer tidur dan menunya. */
@Composable
private fun SleepButton(vm: AppVm, sleep: Sleep?, left: Long) {
    var open by remember { mutableStateOf(false) }
    Box {
        IconButton(onClick = { open = true }, BESIDE_TITLE) {
            Icon(
                Ikon.Tidur,
                contentDescription = when (sleep) {
                    null -> "Timer tidur"
                    Sleep.EndOfSong -> "Timer tidur: musik berhenti di akhir lagu ini"
                    is Sleep.At -> "Timer tidur: musik berhenti dalam ${clock(left)}"
                },
                tint = if (sleep != null) Warna.Aksen else Warna.Redup,
            )
        }
        Menu(open, onDismiss = { open = false }) {
            MenuNote(
                when (sleep) {
                    null -> "Hentikan musik setelah"
                    Sleep.EndOfSong -> "Musik berhenti di akhir lagu ini"
                    is Sleep.At -> "Musik berhenti dalam ${clock(left)}"
                },
            )
            for ((minutes, label) in listOf(15 to "15 menit", 30 to "30 menit", 45 to "45 menit", 60 to "1 jam")) {
                MenuItem(label, Ikon.Timer) {
                    open = false
                    vm.setSleep(minutes)
                }
            }
            MenuItem("Akhir lagu ini", Ikon.Nada) {
                open = false
                vm.setSleep(QueueCommands.END_OF_SONG)
            }
            if (sleep != null) {
                MenuLine()
                MenuItem("Matikan timer", Ikon.Tutup) {
                    open = false
                    vm.setSleep(0)
                }
            }
        }
    }
}

/** Batang posisi. Posisi yang baru dipilih tetap tampil sampai pemutar sampai di sana. */
@Composable
private fun SeekBar(vm: AppVm) {
    val moment by vm.hub.moment.collectAsStateWithLifecycle()
    val duration = moment.durationMs
    var dragging by remember { mutableStateOf<Float?>(null) }
    var sent by remember { mutableStateOf<Pair<Float, Long>?>(null) }
    val actual = moment.fraction
    val pending = sent?.takeIf { (target, at) -> abs(target - actual) > 0.01f && SystemClock.uptimeMillis() - at < 2_000 }
    val shown = dragging ?: pending?.first ?: actual
    Slider(
        value = shown,
        onValueChange = { dragging = it },
        onValueChangeFinished = {
            dragging?.let { target ->
                sent = target to SystemClock.uptimeMillis()
                vm.hub.seekTo((target * duration).toLong())
            }
            dragging = null
        },
        enabled = duration > 0,
        colors = SliderDefaults.colors(
            thumbColor = Warna.Kuat,
            activeTrackColor = Warna.Aksen,
            inactiveTrackColor = Warna.Kuat.copy(alpha = 0.18f),
            disabledThumbColor = Warna.Samar,
            disabledInactiveTrackColor = Warna.Kuat.copy(alpha = 0.12f),
        ),
        // Batangnya sendiri menjorok 2 dp.
        modifier = Modifier.padding(horizontal = 22.dp).semantics { contentDescription = "Posisi lagu" },
    )
    Row(Modifier.fillMaxWidth().padding(horizontal = 24.dp)) {
        Text(clock((shown * duration / 1000).toLong()), style = Gaya.Waktu)
        Spacer(Modifier.weight(1f))
        Text(clock(duration / 1000), style = Gaya.Waktu)
    }
}

@Composable
private fun QueueView(vm: AppVm, play: PlayState, actions: Actions) {
    if (play.queue.isEmpty()) return Note("Antrean kosong.")
    // Lagu sesudah lagu yang diputar bisa dihapus sekaligus.
    val upcoming = play.queue.size - play.index - 1
    val state = rememberLazyListState(initialFirstVisibleItemIndex = (play.index - 2).coerceAtLeast(0))
    val known = remember(play.queue) { play.queue.movable() }
    val mover = rememberMover(state, known, first = 0) { from, to -> vm.moveInQueue(from, to) }
    // Selagi ada yang digeser, urutan di layar sudah berbeda dari antreannya.
    val places = remember(known) { known.withIndex().associate { (place, row) -> row.key to place } }
    val rows = mover.order ?: known
    // Acak menaruh lagu yang diputar paling depan, dan tanpa acak urutan asli kembali, jadi daftar
    // digulung ke lagu yang diputar. Urutan barunya kadang menyusul sesaat sesudah tombolnya ditekan.
    var shuffled by remember { mutableStateOf(play.shuffle) }
    var turned by remember { mutableLongStateOf(Long.MIN_VALUE / 2) }
    LaunchedEffect(play.shuffle, play.queue) {
        val now = SystemClock.uptimeMillis()
        if (play.shuffle != shuffled) {
            shuffled = play.shuffle
            turned = now
        }
        if (now - turned < SHUFFLE_SETTLES_MS) state.scrollToItem(if (play.shuffle) 0 else (play.index - 2).coerceAtLeast(0))
    }
    Column(Modifier.fillMaxSize()) {
        BoxWithConstraints {
            // Di layar sempit tombolnya cukup "Hapus", supaya jumlah lagu di sampingnya tetap muat.
            val roomy = maxWidth / LocalDensity.current.fontScale >= 340.dp
            Row(Modifier.fillMaxWidth().height(TOP_ROW).padding(start = CLOSE_SPACE, end = 16.dp), verticalAlignment = Alignment.CenterVertically) {
                if (upcoming > 0) {
                    Text("$upcoming lagu lagi", style = Gaya.Biasa, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f))
                    val label = if (roomy) "Hapus lagu berikutnya" else "Hapus"
                    Pill(label, look = PillLook.Quiet, description = "Hapus lagu berikutnya dari antrean") { vm.clearUpcoming() }
                }
            }
        }
        LazyColumn(state = state, modifier = Modifier.weight(1f).fillMaxWidth()) {
            itemsIndexed(rows, key = { _, row -> row.key }) { index, row ->
                val (song, place) = row.song to places[row.key]
                SongRow(
                    song = song,
                    current = place == play.index,
                    liked = actions.isLiked(song.id),
                    onClick = { if (place != null) vm.jumpTo(place) },
                    onLike = { actions.like(song) },
                    modifier = moving(mover, row.key),
                    actions = actions,
                    queued = place?.takeIf { it != play.index },
                    handle = if (rows.size < 2) null else ({ MoveHandle(mover, row, index, rows.size) }),
                )
            }
            item(key = "jarak") { Spacer(Modifier.width(1.dp).height(8.dp)) }
        }
    }
}
