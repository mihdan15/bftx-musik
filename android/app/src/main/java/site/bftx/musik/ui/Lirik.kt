package site.bftx.musik.ui

import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.tween
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.collectIsDraggedAsState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.TransformOrigin
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import kotlin.math.abs
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.first
import site.bftx.musik.data.LyricLine
import site.bftx.musik.data.Lyrics
import site.bftx.musik.data.Repo
import site.bftx.musik.data.Song
import site.bftx.musik.data.Translation
import site.bftx.musik.data.lyricLineAt
import site.bftx.musik.play.PlayState

/** Daftar lirik mulai mengikuti lagu lagi selama ini setelah jari yang menggulungnya diangkat. */
private const val BROWSE_MS = 3_000L

/** Baris yang sedang dinyanyikan dicari lagi sesering ini selama lagu berjalan. */
private const val LINE_CHECK_MS = 80L

/**
 * Lirik lagu yang diputar, diminta saat pertama kali ditampilkan. Di bawah tiap barisnya bisa
 * tampil bacaan Latin dan terjemahan. Kalau keduanya gagal, liriknya tetap tampil seperti biasa.
 */
@Composable
fun LyricsView(vm: AppVm, song: Song, play: PlayState) {
    val missing = vm.lyrics[song.id] == null
    LaunchedEffect(song.id, missing) { if (missing) vm.needLyrics(song, vm.hub.moment.value.durationMs) }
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
                else -> key(song.id) { Words(vm, song, lyrics, play) }
            }
        }
    }
}

/** Yang tampil di bawah tiap baris lirik, dan ukuran huruf barisnya. */
private class Extras(val latin: List<String?>?, val translation: Translation?, val points: Float) {
    fun latinOf(index: Int): String? = latin?.getOrNull(index)

    fun translationOf(index: Int): String? = translation?.lines?.getOrNull(index)
}

private fun chipState(on: Boolean, load: Load<*>?): ChipState = when {
    !on -> ChipState.OFF
    load is Load.Ready -> ChipState.ON
    load is Load.Failed -> ChipState.FAILED
    else -> ChipState.BUSY
}

@Composable
private fun Words(vm: AppVm, song: Song, lyrics: Lyrics, play: PlayState) {
    val settings by vm.store.settings.collectAsStateWithLifecycle()
    val wantsLatin = settings.latin && lyrics.foreign
    val latin = if (wantsLatin) vm.latin[song.id] else null
    LaunchedEffect(wantsLatin, latin == null) {
        if (wantsLatin && latin == null) vm.needLatin(song, lyrics)
    }
    val to = settings.translateTo
    val translation = if (settings.translate) vm.translation(song, to) else null
    LaunchedEffect(settings.translate, to, translation == null) {
        if (settings.translate && translation == null) vm.needTranslation(song, lyrics, to)
    }

    val language = Repo.catalog.language(to)
    val failure = (translation as? Load.Failed) ?: (latin as? Load.Failed)
    val found = (translation as? Load.Ready)?.value
    val extras = remember(latin, translation, settings.lyricsSize) {
        Extras(
            latin = (latin as? Load.Ready)?.value,
            translation = found?.takeUnless { it.isEmpty },
            points = settings.lyricsSize.points,
        )
    }
    Column(Modifier.fillMaxSize()) {
        Row(
            Modifier.fillMaxWidth().padding(start = 24.dp, end = 24.dp, top = 2.dp, bottom = 8.dp),
            horizontalArrangement = Arrangement.spacedBy(8.dp, Alignment.End),
        ) {
            if (lyrics.foreign) {
                val hint = if (settings.latin) "Sembunyikan bacaan Latin" else "Tampilkan cara baca dalam huruf Latin"
                Chip("Latin", chipState(settings.latin, latin), hint) { vm.store.update { it.copy(latin = !it.latin) } }
            }
            val hint = if (settings.translate) "Sembunyikan terjemahan" else "Terjemahkan lirik ke bahasa $language"
            Chip("Terjemahan", chipState(settings.translate, translation), hint) {
                vm.store.update { it.copy(translate = !it.translate) }
            }
        }
        if (failure != null) {
            Column(Modifier.padding(start = 24.dp, end = 24.dp, bottom = 8.dp)) {
                Text(failure.message, style = Gaya.Kecil)
                Spacer(Modifier.height(8.dp))
                Pill("Coba lagi", look = PillLook.Quiet, description = "Coba terjemahkan lagi") { vm.retryTranslation() }
            }
        } else if (found?.isEmpty == true) {
            Text(
                "Lirik ini sudah berbahasa $language.",
                style = Gaya.Kecil,
                modifier = Modifier.padding(start = 24.dp, end = 24.dp, bottom = 8.dp),
            )
        }
        if (lyrics.synced) SyncedLyrics(vm, song, lyrics, play, extras) else PlainLyrics(lyrics, extras)
    }
}

/**
 * Lirik bertimer. Baris yang sedang dinyanyikan terang dan daftarnya bergulir mengikutinya, kecuali
 * selagi pengguna menggulungnya sendiri. Mengetuk sebuah baris memutar lagu dari sana.
 */
@Composable
private fun SyncedLyrics(vm: AppVm, song: Song, lyrics: Lyrics, play: PlayState, extras: Extras) {
    val shift = vm.lyricShift[song.id] ?: 0
    val lineNow = { lyricLineAt(lyrics.lines, vm.hub.positionMs() + shift * 100L) }
    var current by remember { mutableIntStateOf(lineNow()) }
    WhileShown(play.playing, shift) {
        if (play.playing) {
            while (true) {
                current = lineNow()
                delay(LINE_CHECK_MS)
            }
        } else {
            // Selama dijeda, posisinya hanya berubah kalau digeser.
            vm.hub.moment.collect { current = lineNow() }
        }
    }
    val state = rememberLazyListState()
    val dragged by state.interactionSource.collectIsDraggedAsState()
    var browsing by remember { mutableStateOf(false) }
    LaunchedEffect(dragged) {
        if (dragged) {
            browsing = true
        } else if (browsing) {
            delay(BROWSE_MS)
            browsing = false
        }
    }
    var placed by remember { mutableStateOf(false) }
    LaunchedEffect(current, browsing, extras.points, extras.latin != null, extras.translation != null) {
        if (current < 0 || browsing) return@LaunchedEffect
        // Baris yang dinyanyikan ada di sekitar sepertiga dari atas.
        val above = snapshotFlow { state.layoutInfo.viewportSize.height }.first { it > 0 } / 3
        if (placed) {
            state.animateScrollToItem(current, -above)
        } else {
            placed = true
            state.scrollToItem(current, -above)
        }
    }
    val last = lyrics.lines.lastOrNull()?.ms ?: 0
    val moment = vm.hub.moment.collectAsStateWithLifecycle()
    val longer by remember(last) { derivedStateOf { moment.value.durationMs in 1 until last } }
    LazyColumn(state = state, modifier = Modifier.fillMaxSize(), contentPadding = PaddingValues(horizontal = 16.dp, vertical = 8.dp)) {
        itemsIndexed(lyrics.lines) { index, line ->
            SyncedLine(line, index == current, index < current, extras, index) {
                line.ms?.let {
                    browsing = false
                    vm.hub.seekTo((it - shift * 100L).coerceAtLeast(0))
                }
            }
        }
        item(key = "kaki") {
            Column(Modifier.padding(start = 8.dp, end = 8.dp, top = 16.dp)) {
                if (longer) {
                    Text(
                        "Waktu lirik ini dibuat untuk versi lagu yang lebih panjang, jadi barisnya bisa tidak pas. Geser waktunya dengan tombol di bawah ini.",
                        style = Gaya.Kecil.copy(color = Warna.Peringatan),
                    )
                    Spacer(Modifier.height(8.dp))
                }
                Text(lyricsSource(lyrics, extras.latin != null, extras.translation), style = Gaya.Kecil)
                Spacer(Modifier.height(10.dp))
                Shifter(vm, song, shift)
            }
        }
    }
}

@Composable
private fun SyncedLine(line: LyricLine, active: Boolean, past: Boolean, extras: Extras, index: Int, onClick: () -> Unit) {
    // Baris yang dinyanyikan menjadi terang dan membesar sedikit. Ukurannya diubah saat digambar,
    // jadi baris di bawahnya tidak ikut bergeser.
    val lit by animateFloatAsState(if (active) 1f else 0f, tween(Gerak.HALAMAN), label = "baris lirik")
    val rest = if (past) 0.42f else 0.58f
    LineText(
        text = line.text.ifEmpty { "\u266A" },
        latin = extras.latinOf(index),
        translation = extras.translationOf(index),
        points = extras.points,
        weight = FontWeight.Bold,
        ink = Warna.Kuat.copy(alpha = rest + (1f - rest) * lit),
        modifier = Modifier
            .fillMaxWidth()
            .clip(RoundedCornerShape(10.dp))
            .clickable(enabled = line.ms != null, onClickLabel = "Putar dari baris ini", onClick = onClick)
            .padding(horizontal = 8.dp, vertical = 7.dp)
            .graphicsLayer {
                scaleX = 0.94f + 0.06f * lit
                scaleY = scaleX
                transformOrigin = TransformOrigin(0f, 0.5f)
            },
    )
}

/** Sebaris lirik, lalu bacaan Latin dan terjemahannya dengan huruf yang lebih kecil. */
@Composable
private fun LineText(
    text: String,
    latin: String?,
    translation: String?,
    points: Float,
    weight: FontWeight,
    ink: Color,
    modifier: Modifier = Modifier,
) {
    val small = (points * 0.66f).coerceAtLeast(13f).sp
    Column(modifier) {
        Text(text, style = gaya(points.sp, weight, ink))
        if (latin != null) Text(latin, style = gaya(small, color = ink.copy(alpha = ink.alpha * 0.8f)))
        if (translation != null) {
            Text(translation, style = gaya(small, FontWeight.SemiBold, ink.copy(alpha = ink.alpha * 0.86f)))
        }
    }
}

@Composable
private fun PlainLyrics(lyrics: Lyrics, extras: Extras) {
    LazyColumn(Modifier.fillMaxSize(), contentPadding = PaddingValues(horizontal = 24.dp, vertical = 8.dp)) {
        item(key = "catatan") {
            Text("Lirik ini tanpa waktu, jadi tidak mengikuti lagu.", style = Gaya.Kecil, modifier = Modifier.padding(bottom = 10.dp))
        }
        itemsIndexed(lyrics.lines) { index, line ->
            LineText(
                text = line.text,
                latin = extras.latinOf(index),
                translation = extras.translationOf(index),
                points = extras.points * 0.85f,
                weight = FontWeight.SemiBold,
                ink = Warna.Teks,
                modifier = Modifier.padding(vertical = 4.dp),
            )
        }
        item(key = "kaki") {
            Text(
                lyricsSource(lyrics, extras.latin != null, extras.translation),
                style = Gaya.Kecil,
                modifier = Modifier.padding(top = 16.dp),
            )
        }
    }
}

/** Keterangan di bawah lirik: dari mana liriknya, dan dari mana terjemahan atau bacaan Latinnya. */
fun lyricsSource(lyrics: Lyrics, latin: Boolean, translation: Translation?): String {
    val source = when {
        lyrics.source == "lrclib" -> "Lirik dari LRCLIB"
        lyrics.credit != null -> "Lirik dari YouTube Music. ${lyrics.credit}"
        else -> "Lirik dari YouTube Music"
    }
    val credit = when {
        translation?.from != null -> "Diterjemahkan dari bahasa ${translation.from} oleh Google Terjemahan"
        translation != null -> "Diterjemahkan oleh Google Terjemahan"
        latin -> "Bacaan Latin dari Google Terjemahan"
        else -> return source
    }
    return "${source.trimEnd('.')}. $credit."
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
