package site.bftx.musik.ui

import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import site.bftx.musik.data.Card
import site.bftx.musik.data.Shelf
import site.bftx.musik.data.Song

/**
 * Yang terkait dengan [song]: lagu-lagunya sebagai daftar, lalu penyanyi, album, dan playlistnya sebagai
 * deretan kartu. Diminta saat halamannya pertama kali terlihat.
 */
@Composable
internal fun RelatedView(vm: AppVm, song: Song, actions: Actions) {
    val load = vm.related[song.id]
    LaunchedEffect(song.id, load == null) { if (load == null) vm.needRelated(song) }
    when (load) {
        null, Load.Loading -> Busy("Mencari lagu terkait")
        is Load.Failed -> Failure("Lagu terkait tidak bisa dimuat.", load, onRetry = { vm.retryRelated(song) })
        is Load.Ready -> {
            val shelves = load.value
            if (shelves.isEmpty()) Note("YouTube Music belum punya lagu terkait untuk lagu ini.") else key(song.id) { Related(shelves, actions) }
        }
    }
}

@Composable
private fun Related(shelves: List<Shelf>, actions: Actions) {
    val state = rememberSaveable(saver = LazyListState.Saver) { LazyListState() }
    val parts = remember(shelves) { shelves.map { shelf -> shelf to shelf.cards.mapNotNull { (it as? Card.OfSong)?.song }.takeIf { it.size == shelf.cards.size } } }
    // Judul bagian yang sedang dilihat ada di samping tombol tutup. Judul bagian lain tampil di daftarnya,
    // dan naik ke sana begitu tergulung lewat.
    val passed = remember(parts) {
        var row = 0
        parts.mapIndexed { index, (_, songs) ->
            val start = row
            row += if (songs == null) 2 else songs.size + if (index == 0) 0 else 1
            if (index == 0 && songs != null) 0 else start + 1
        }
    }
    val title by remember(parts) {
        derivedStateOf { shelves.getOrNull(passed.indexOfLast { it <= state.firstVisibleItemIndex })?.title.orEmpty() }
    }
    Column(Modifier.fillMaxSize()) {
        Row(Modifier.fillMaxWidth().height(TOP_ROW).padding(start = CLOSE_SPACE, end = 16.dp), verticalAlignment = Alignment.CenterVertically) {
            Text(
                title,
                style = gaya(16.sp, FontWeight.Bold),
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
                modifier = Modifier.semantics { heading() },
            )
        }
        LazyColumn(state = state, modifier = Modifier.weight(1f).fillMaxWidth()) {
            parts.forEachIndexed { index, (shelf, songs) ->
                if (songs == null) {
                    shelf(shelf, actions, "terkait-$index")
                } else {
                    if (index > 0) item(key = "judul-$index") { SectionTitle(shelf.title) }
                    songList(songs, actions, "terkait-$index")
                }
            }
            item(key = "jarak") { Spacer(Modifier.height(8.dp)) }
        }
    }
}
