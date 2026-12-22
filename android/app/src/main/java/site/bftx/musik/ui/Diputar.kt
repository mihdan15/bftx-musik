package site.bftx.musik.ui

import android.os.SystemClock
import androidx.compose.animation.Crossfade
import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.tween
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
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
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.Slider
import androidx.compose.material3.SliderDefaults
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.blur
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.min
import androidx.compose.ui.unit.sp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.media3.common.Player
import coil.compose.AsyncImage
import kotlin.math.abs
import kotlinx.coroutines.delay
import site.bftx.musik.data.Kind
import site.bftx.musik.data.Lyrics
import site.bftx.musik.data.Song
import site.bftx.musik.data.lyricLineAt
import site.bftx.musik.play.PlayState
import site.bftx.musik.play.QueueCommands
import site.bftx.musik.play.Sleep
import site.bftx.musik.play.SleepTimer

const val NOTHING_PLAYING = "Belum ada lagu yang diputar. Pilih lagu dari Beranda atau dari hasil pencarian."

/** Halaman Sedang diputar: sampul besar, lirik, atau antrean, dan tombol pemutar di bawahnya. */
@Composable
fun NowPlaying(vm: AppVm, play: PlayState, error: String?, actions: Actions) {
    val song = play.song
    var tab by rememberSaveable { mutableIntStateOf(0) }
    Box(Modifier.fillMaxSize().background(Warna.Latar)) {
        if (song?.thumb != null) {
            AsyncImage(
                model = Images.sized(song.thumb, 160),
                contentDescription = null,
                contentScale = ContentScale.Crop,
                modifier = Modifier.fillMaxSize().blur(60.dp).alpha(0.6f),
            )
        }
        Box(
            Modifier.fillMaxSize().background(
                Brush.verticalGradient(listOf(Warna.Latar.copy(alpha = 0.5f), Warna.Latar.copy(alpha = 0.97f))),
            ),
        )
        Column(Modifier.fillMaxSize().systemBarsPadding()) {
            Row(Modifier.fillMaxWidth().padding(end = 12.dp), verticalAlignment = Alignment.CenterVertically) {
                IconButton(onClick = { vm.back() }) {
                    Icon(Ikon.Turun, contentDescription = "Tutup halaman Sedang diputar", tint = Color.White)
                }
                Spacer(Modifier.weight(1f))
                listOf("Lagu", "Lirik", "Antrean").forEachIndexed { index, label ->
                    TabPill(label, tab == index) { tab = index }
                }
            }
            if (song == null) {
                Note(NOTHING_PLAYING)
                return@Column
            }
            Box(Modifier.weight(1f).fillMaxWidth()) {
                Crossfade(targetState = tab, animationSpec = tween(Gerak.HALAMAN), label = "tab") { shown ->
                    when (shown) {
                        1 -> LyricsView(vm, song, play)
                        2 -> QueueView(vm, play, actions)
                        else -> BoxWithConstraints(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
                            val side = min(maxWidth - 48.dp, maxHeight - 24.dp).coerceAtMost(440.dp)
                            // Sampul lagu yang berganti memudar masuk.
                            Crossfade(targetState = song.thumb, animationSpec = tween(Gerak.HALAMAN), label = "sampul") { thumb ->
                                Cover(thumb, side, corner = 18.dp)
                            }
                        }
                    }
                }
            }
            Controls(vm, play, song, error, actions)
        }
    }
}

@Composable
private fun TabPill(label: String, active: Boolean, onClick: () -> Unit) {
    val back by animateColorAsState(
        if (active) Color.White.copy(alpha = 0.16f) else Color.Transparent,
        tween(Gerak.WARNA),
        label = "latar tab",
    )
    val ink by animateColorAsState(if (active) Warna.Teks else Warna.Redup, tween(Gerak.WARNA), label = "teks tab")
    Box(
        Modifier
            .padding(start = 6.dp)
            .clip(RoundedCornerShape(50))
            .background(back)
            .selectable(selected = active, role = Role.Tab, onClick = onClick)
            .padding(horizontal = 14.dp, vertical = 8.dp),
    ) {
        Text(label, style = gaya(14.sp, FontWeight.SemiBold, ink))
    }
}

@Composable
private fun Controls(vm: AppVm, play: PlayState, song: Song, error: String?, actions: Actions) {
    val sleep by SleepTimer.state.collectAsStateWithLifecycle()
    val left = secondsLeft(sleep)
    Column(Modifier.padding(start = 24.dp, end = 12.dp, bottom = 16.dp)) {
        Row(verticalAlignment = Alignment.CenterVertically) {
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
                    Sleep.EndOfSong -> Text("Musik berhenti di akhir lagu ini", style = Gaya.Kecil.copy(color = Warna.Aksen))
                    is Sleep.At -> Text("Musik berhenti dalam ${clock(left)}", style = Gaya.Kecil.copy(color = Warna.Aksen))
                }
            }
            SleepButton(vm, sleep, left)
            var menu by remember { mutableStateOf(false) }
            Box {
                IconButton(onClick = { menu = true }) {
                    Icon(Ikon.Lainnya, contentDescription = "Menu lagu yang sedang diputar", tint = Warna.Redup)
                }
                SongMenu(song, actions, menu, onDismiss = { menu = false })
            }
            val liked = actions.isLiked(song.id)
            IconButton(onClick = { actions.like(song) }) {
                HeartIcon(
                    liked = liked,
                    description = if (liked) "Batal menyukai lagu yang sedang diputar" else "Sukai lagu yang sedang diputar",
                    tint = if (liked) Warna.Pink else Warna.Redup,
                )
            }
        }
        if (error != null) {
            Text(error, style = Gaya.Kecil.copy(color = Warna.Peringatan))
        }
        SeekBar(play) { vm.hub.seekTo(it) }
        Row(
            Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.SpaceBetween,
            verticalAlignment = Alignment.CenterVertically,
        ) {
            IconButton(onClick = { vm.hub.toggleShuffle() }) {
                Icon(
                    Ikon.Acak,
                    contentDescription = if (play.shuffle) "Matikan acak" else "Acak antrean",
                    tint = if (play.shuffle) Warna.Pink else Warna.Redup,
                )
            }
            IconButton(onClick = { vm.hub.previous() }) {
                Icon(Ikon.Sebelumnya, contentDescription = "Lagu sebelumnya", tint = Color.White, modifier = Modifier.size(32.dp))
            }
            Box(
                Modifier
                    .size(68.dp)
                    .clip(CircleShape)
                    .background(Warna.Pink)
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
                        0 -> CircularProgressIndicator(color = Color.White, strokeWidth = 3.dp, modifier = Modifier.size(30.dp))
                        1 -> Icon(Ikon.Jeda, contentDescription = null, tint = Color.White, modifier = Modifier.size(36.dp))
                        else -> Icon(Ikon.Putar, contentDescription = null, tint = Color.White, modifier = Modifier.size(36.dp))
                    }
                }
            }
            val hasNext = play.hasNext
            IconButton(onClick = { vm.hub.next() }, enabled = hasNext) {
                Icon(
                    Ikon.Berikutnya,
                    contentDescription = "Lagu berikutnya",
                    tint = if (hasNext) Color.White else Warna.Samar,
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
                    tint = if (play.repeat != Player.REPEAT_MODE_OFF) Warna.Pink else Warna.Redup,
                )
            }
        }
    }
}

/** Detik yang tersisa sebelum timer tidur menjeda musik, diperbarui tiap detik. */
@Composable
private fun secondsLeft(sleep: Sleep?): Long {
    val at = (sleep as? Sleep.At)?.atMs
    var now by remember { mutableLongStateOf(SystemClock.elapsedRealtime()) }
    LaunchedEffect(at) {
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
        IconButton(onClick = { open = true }) {
            Icon(
                Ikon.Tidur,
                contentDescription = when (sleep) {
                    null -> "Timer tidur"
                    Sleep.EndOfSong -> "Timer tidur: musik berhenti di akhir lagu ini"
                    is Sleep.At -> "Timer tidur: musik berhenti dalam ${clock(left)}"
                },
                tint = if (sleep != null) Warna.Pink else Warna.Redup,
            )
        }
        DropdownMenu(
            expanded = open,
            onDismissRequest = { open = false },
            shape = RoundedCornerShape(14.dp),
            containerColor = Warna.Permukaan,
        ) {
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
private fun SeekBar(play: PlayState, onSeek: (Long) -> Unit) {
    val duration = play.durationMs
    var dragging by remember { mutableStateOf<Float?>(null) }
    var sent by remember { mutableStateOf<Pair<Float, Long>?>(null) }
    val actual = if (duration > 0) (play.positionMs.toFloat() / duration).coerceIn(0f, 1f) else 0f
    val pending = sent?.takeIf { (target, at) -> abs(target - actual) > 0.01f && SystemClock.uptimeMillis() - at < 2_000 }
    val shown = dragging ?: pending?.first ?: actual
    Slider(
        value = shown,
        onValueChange = { dragging = it },
        onValueChangeFinished = {
            dragging?.let { target ->
                sent = target to SystemClock.uptimeMillis()
                onSeek((target * duration).toLong())
            }
            dragging = null
        },
        enabled = duration > 0,
        colors = SliderDefaults.colors(
            thumbColor = Color.White,
            activeTrackColor = Warna.Pink,
            inactiveTrackColor = Color.White.copy(alpha = 0.18f),
            disabledThumbColor = Warna.Samar,
            disabledInactiveTrackColor = Color.White.copy(alpha = 0.12f),
        ),
        modifier = Modifier.semantics { contentDescription = "Posisi lagu" },
    )
    Row(Modifier.fillMaxWidth()) {
        Text(clock((shown * duration / 1000).toLong()), style = Gaya.Waktu)
        Spacer(Modifier.weight(1f))
        Text(clock(duration / 1000), style = Gaya.Waktu)
    }
}

@Composable
private fun LyricsView(vm: AppVm, song: Song, play: PlayState) {
    val missing = vm.lyrics[song.id] == null
    LaunchedEffect(song.id, missing) { if (missing) vm.needLyrics(song, play.durationMs) }
    when (val load = vm.lyrics[song.id]) {
        null, Load.Loading -> Busy("Mencari lirik")
        is Load.Failed -> Note(
            if (load.offline) "Tidak bisa terhubung ke LRCLIB. Periksa sambungan internet, lalu coba lagi." else "Lirik tidak bisa dimuat.",
            action = "Coba lagi",
        ) { vm.retryLyrics(song) }
        is Load.Ready -> {
            val lyrics = load.value
            when {
                lyrics == null -> Note("LRCLIB dan YouTube Music belum punya lirik lagu ini.")
                lyrics.kind == "instrumental" -> Note("Lagu ini instrumental, tanpa lirik.")
                lyrics.synced -> SyncedLyrics(vm, song, lyrics, play)
                else -> PlainLyrics(lyrics)
            }
        }
    }
}

@Composable
private fun SyncedLyrics(vm: AppVm, song: Song, lyrics: Lyrics, play: PlayState) {
    val shift = vm.lyricShift[song.id] ?: 0
    val current = lyricLineAt(lyrics.lines, play.positionMs + shift * 100L)
    val state = rememberLazyListState()
    LaunchedEffect(current) { if (current >= 0) state.animateScrollToItem((current - 2).coerceAtLeast(0)) }
    val last = lyrics.lines.lastOrNull()?.ms ?: 0
    val longer = play.durationMs > 0 && last > play.durationMs
    LazyColumn(state = state, modifier = Modifier.fillMaxSize(), contentPadding = PaddingValues(horizontal = 24.dp, vertical = 8.dp)) {
        itemsIndexed(lyrics.lines) { index, line ->
            val active = index == current
            val color = when {
                active -> Warna.Teks
                index < current -> Warna.Redup.copy(alpha = 0.55f)
                else -> Warna.Redup
            }
            Text(
                line.text.ifEmpty { "\u266A" },
                style = gaya(if (active) 22.sp else 19.sp, FontWeight.Bold, color),
                modifier = Modifier
                    .fillMaxWidth()
                    .clickable(enabled = line.ms != null) { line.ms?.let { vm.hub.seekTo(it - shift * 100L) } }
                    .padding(vertical = 7.dp),
            )
        }
        item(key = "kaki") {
            Column(Modifier.padding(top = 16.dp)) {
                if (longer) {
                    Text(
                        "Waktu lirik ini dibuat untuk versi lagu yang lebih panjang, jadi barisnya bisa tidak pas. Geser waktunya dengan tombol di bawah ini.",
                        style = Gaya.Kecil.copy(color = Warna.Peringatan),
                    )
                    Spacer(Modifier.height(8.dp))
                }
                Text(source(lyrics), style = Gaya.Kecil)
                Spacer(Modifier.height(10.dp))
                Shifter(vm, song, shift)
            }
        }
    }
}

@Composable
private fun PlainLyrics(lyrics: Lyrics) {
    LazyColumn(Modifier.fillMaxSize(), contentPadding = PaddingValues(horizontal = 24.dp, vertical = 8.dp)) {
        item(key = "catatan") {
            Text("Lirik ini tanpa waktu, jadi tidak mengikuti lagu.", style = Gaya.Kecil, modifier = Modifier.padding(bottom = 10.dp))
        }
        itemsIndexed(lyrics.lines) { _, line ->
            Text(line.text, style = gaya(17.sp, color = Warna.Teks), modifier = Modifier.padding(vertical = 3.dp))
        }
        item(key = "kaki") { Text(source(lyrics), style = Gaya.Kecil, modifier = Modifier.padding(top = 16.dp)) }
    }
}

private fun source(lyrics: Lyrics): String = when {
    lyrics.source == "lrclib" -> "Lirik dari LRCLIB"
    lyrics.credit != null -> "Lirik dari YouTube Music. ${lyrics.credit}"
    else -> "Lirik dari YouTube Music"
}

@Composable
private fun Shifter(vm: AppVm, song: Song, shift: Int) {
    val seconds = "${abs(shift) / 10},${abs(shift) % 10}"
    val label = when {
        shift == 0 -> "Kalau lirik tidak pas dengan lagu, geser waktunya:"
        shift > 0 -> "Lirik digeser $seconds detik lebih cepat."
        else -> "Lirik digeser $seconds detik lebih lambat."
    }
    Text(label, style = Gaya.Kecil)
    Spacer(Modifier.height(8.dp))
    FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Pill("Lebih cepat", look = PillLook.Quiet, description = "Tampilkan lirik setengah detik lebih cepat") { vm.shiftLyrics(song, 5) }
        Pill("Lebih lambat", look = PillLook.Quiet, description = "Tampilkan lirik setengah detik lebih lambat") { vm.shiftLyrics(song, -5) }
        if (shift != 0) {
            Pill("Kembalikan", look = PillLook.Quiet, description = "Kembalikan waktu lirik") { vm.shiftLyrics(song, 0) }
        }
    }
}

@Composable
private fun QueueView(vm: AppVm, play: PlayState, actions: Actions) {
    if (play.queue.isEmpty()) {
        Note("Antrean kosong.")
        return
    }
    // Lagu sesudah lagu yang diputar bisa dihapus sekaligus.
    val upcoming = play.queue.size - play.index - 1
    val state = rememberLazyListState(initialFirstVisibleItemIndex = (play.index - 2).coerceAtLeast(0))
    // Acak menaruh lagu yang diputar paling depan, dan tanpa acak urutan asli kembali, jadi daftar
    // digulung ke lagu yang diputar.
    var shuffled by remember { mutableStateOf(play.shuffle) }
    LaunchedEffect(play.shuffle) {
        if (play.shuffle == shuffled) return@LaunchedEffect
        shuffled = play.shuffle
        state.scrollToItem(if (play.shuffle) 0 else (play.index - 2).coerceAtLeast(0))
    }
    Column(Modifier.fillMaxSize()) {
        if (upcoming > 0) {
            Row(
                Modifier.fillMaxWidth().padding(start = 16.dp, end = 16.dp, top = 2.dp, bottom = 8.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Text("$upcoming lagu lagi", style = Gaya.Biasa, modifier = Modifier.weight(1f))
                Pill("Hapus lagu berikutnya", look = PillLook.Quiet, description = "Hapus lagu berikutnya dari antrean") {
                    vm.clearUpcoming()
                }
            }
        }
        // Kunci tiap baris tetap walaupun urutannya berubah, supaya baris yang dipindah, dihapus,
        // atau ditambah bergerak ke tempatnya. Lagu yang muncul dua kali dibedakan urutan munculnya.
        val keys = remember(play.queue) {
            val seen = HashMap<String, Int>()
            play.queue.map { song ->
                val count = (seen[song.id] ?: 0) + 1
                seen[song.id] = count
                "${song.id}#$count"
            }
        }
        LazyColumn(state = state, modifier = Modifier.weight(1f).fillMaxWidth()) {
            itemsIndexed(play.queue, key = { index, _ -> keys[index] }) { index, song ->
                SongRow(
                    song = song,
                    current = index == play.index,
                    liked = actions.isLiked(song.id),
                    onClick = { vm.jumpTo(index) },
                    onLike = { actions.like(song) },
                    modifier = Modifier.animateItem(),
                    actions = actions,
                    queued = index.takeIf { it != play.index },
                )
            }
            item(key = "jarak") { Spacer(Modifier.width(1.dp).height(8.dp)) }
        }
    }
}
