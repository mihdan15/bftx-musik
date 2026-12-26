package site.bftx.musik.ui

import androidx.compose.foundation.horizontalScroll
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
import androidx.compose.foundation.rememberScrollState
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import kotlin.math.abs
import site.bftx.musik.data.Lyrics
import site.bftx.musik.data.Repo
import site.bftx.musik.data.Song
import site.bftx.musik.data.Translation
import site.bftx.musik.play.PlayState

/** Huruf lirik yang dibesarkan, dibanding ukuran yang dipilih di Pengaturan. Di layar lebar lebih besar lagi. */
private const val ENLARGED = 1.35f

/**
 * Lirik lagu yang diputar, diminta saat pertama kali ditampilkan. Di bawah tiap barisnya bisa
 * tampil bacaan Latin dan terjemahan. Kalau keduanya gagal, liriknya tetap tampil seperti biasa.
 * [large] benar kalau liriknya sedang dibesarkan, dan [onResize] membesarkan atau mengecilkannya.
 */
@Composable
fun LyricsView(vm: AppVm, song: Song, play: PlayState, large: Boolean, onResize: () -> Unit) {
    val load = vm.lyrics[song.id]
    LaunchedEffect(song.id, load == null) { if (load == null) vm.needLyrics(song, vm.hub.moment.value.durationMs) }
    val lyrics = (load as? Load.Ready)?.value
    if (lyrics != null && lyrics.kind != "instrumental") {
        key(song.id) { Words(vm, song, lyrics, play, large, onResize) }
        return
    }
    Column(Modifier.fillMaxSize()) {
        // Tanpa lirik tidak ada yang bisa dibesarkan, tetapi yang sudah besar tetap bisa dikecilkan.
        if (large) Buttons(large = true, onResize) {}
        when (load) {
            null, Load.Loading -> Busy("Mencari lirik")
            is Load.Failed -> Note(
                if (load.offline) "Tidak bisa terhubung ke LRCLIB. Periksa sambungan internet, lalu coba lagi." else "Lirik tidak bisa dimuat.",
                action = "Coba lagi",
            ) { vm.retryLyrics(song) }
            is Load.Ready -> Note(
                if (lyrics == null) "LRCLIB dan YouTube Music belum punya lirik lagu ini." else "Lagu ini instrumental, tanpa lirik.",
            )
        }
    }
}

/**
 * Baris di atas lirik, rata kanan: [switches], lalu satu tombol untuk membesarkan lirik sampai mengisi
 * layar dan mengecilkannya lagi. Sakelar yang tidak muat bisa digeser. Di kirinya ada tombol tutup
 * halamannya, kecuali kalau liriknya [large].
 */
@Composable
private fun Buttons(large: Boolean, onResize: () -> Unit, switches: @Composable () -> Unit) {
    Row(
        Modifier.fillMaxWidth().padding(start = if (large) 24.dp else CLOSE_SPACE, end = 12.dp),
        horizontalArrangement = Arrangement.spacedBy(8.dp, Alignment.End),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Row(
            Modifier.weight(1f, fill = false).horizontalScroll(rememberScrollState()),
            horizontalArrangement = Arrangement.spacedBy(8.dp),
        ) { switches() }
        IconButton(onClick = onResize) {
            Icon(
                if (large) Ikon.Kecilkan else Ikon.Besarkan,
                contentDescription = if (large) "Kecilkan lirik" else "Besarkan lirik",
                tint = Warna.Kuat,
            )
        }
    }
}

/** Yang tampil di bawah tiap baris lirik, dan ukuran huruf barisnya. */
internal class Extras(val latin: List<String?>?, val translation: Translation?, val points: Float) {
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
private fun Words(vm: AppVm, song: Song, lyrics: Lyrics, play: PlayState, large: Boolean, onResize: () -> Unit) {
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
    val screen = LocalConfiguration.current
    val scale = if (large) ENLARGED * (minOf(screen.screenWidthDp, screen.screenHeightDp) / 400f).coerceIn(1f, 1.5f) else 1f
    val extras = remember(latin, translation, settings.lyricsSize, scale) {
        Extras(
            latin = (latin as? Load.Ready)?.value,
            translation = found?.takeUnless { it.isEmpty },
            points = settings.lyricsSize.points * scale,
        )
    }
    Column(Modifier.fillMaxSize()) {
        Buttons(large, onResize) {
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

/** Lirik bertimer yang bergulir mengikuti lagu, dengan penggeser waktunya di bawah baris terakhir. */
@Composable
private fun SyncedLyrics(vm: AppVm, song: Song, lyrics: Lyrics, play: PlayState, extras: Extras) {
    val shift = vm.lyricShift[song.id] ?: 0
    val last = lyrics.lines.lastOrNull()?.ms ?: 0
    val moment = vm.hub.moment.collectAsStateWithLifecycle()
    val longer by remember(last) { derivedStateOf { moment.value.durationMs in 1 until last } }
    LyricRoll(vm.hub, lyrics, extras, play.playing, shift * 100L, Modifier.fillMaxSize()) {
        Column(Modifier.fillMaxWidth().padding(horizontal = 24.dp)) {
            if (longer) {
                Text(
                    "Waktu lirik ini dibuat untuk versi lagu yang lebih panjang, jadi barisnya bisa tidak pas. Geser waktunya dengan tombol di bawah ini.",
                    style = Gaya.Kecil.copy(color = Warna.Peringatan),
                )
                Spacer(Modifier.height(8.dp))
            }
            Shifter(vm, song, shift)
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
            val points = extras.points * 0.85f
            val small = (points * 0.66f).coerceAtLeast(13f).sp
            Column(Modifier.padding(vertical = 4.dp)) {
                Text(line.text, style = gaya(points.sp, FontWeight.SemiBold))
                extras.latinOf(index)?.let { Text(it, style = gaya(small, color = Warna.Teks.copy(alpha = 0.8f))) }
                extras.translationOf(index)?.let {
                    Text(it, style = gaya(small, FontWeight.SemiBold, Warna.Teks.copy(alpha = 0.86f)))
                }
            }
        }
    }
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
