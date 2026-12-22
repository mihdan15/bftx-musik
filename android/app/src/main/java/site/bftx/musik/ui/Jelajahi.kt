package site.bftx.musik.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.lerp
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import site.bftx.musik.data.Mood

/** Baris suasana yang tampil sebelum diminta tampil semua. */
private const val MOOD_ROWS = 4
private val TILE_SMALLEST = 150.dp
private val TILE_GAP = 10.dp

/** Halaman Jelajahi: suasana dan jenis musik, lalu rilis baru dan tangga lagu dari YouTube Music. */
@Composable
fun ExploreScreen(vm: AppVm, actions: Actions) {
    val load = vm.explore
    LaunchedEffect(load == null) { if (load == null) vm.loadExplore() }
    if (load !is Load.Ready) {
        Column(Modifier.fillMaxSize()) {
            RootTitle(vm, "Jelajahi")
            if (load is Load.Failed) {
                Failure("Halaman Jelajahi tidak bisa dimuat.", load, onRetry = { vm.loadExplore() })
            } else {
                Busy("Memuat Jelajahi")
            }
        }
        return
    }
    val explore = load.value
    var all by rememberSaveable { mutableStateOf(false) }
    val list = rememberLazyListState()
    TopOnTap(vm, list)
    LazyColumn(Modifier.fillMaxSize(), list, contentPadding = PaddingValues(bottom = 16.dp)) {
        item(key = "kepala") { RootTitle(vm, "Jelajahi") }
        if (explore.moods.isNotEmpty()) {
            item(key = "suasana-judul") { SectionTitle("Suasana dan jenis musik") }
            item(key = "suasana") { Moods(explore.moods, all, onShowAll = { all = true }, onOpen = { vm.openMood(it) }) }
        }
        explore.shelves.forEachIndexed { index, shelf -> shelf(shelf, actions, "rak$index") }
    }
}

@Composable
private fun Moods(moods: List<Mood>, all: Boolean, onShowAll: () -> Unit, onOpen: (Mood) -> Unit) {
    BoxWithConstraints(Modifier.fillMaxWidth().padding(horizontal = 16.dp)) {
        val columns = ((maxWidth + TILE_GAP) / (TILE_SMALLEST + TILE_GAP)).toInt().coerceAtLeast(1)
        // Satu baris yang tersisa langsung ditampilkan saja.
        val whole = all || moods.size <= columns * (MOOD_ROWS + 1)
        Column(verticalArrangement = Arrangement.spacedBy(TILE_GAP)) {
            for (row in (if (whole) moods else moods.take(columns * MOOD_ROWS)).chunked(columns)) {
                Row(horizontalArrangement = Arrangement.spacedBy(TILE_GAP)) {
                    for (mood in row) MoodTile(mood, Modifier.weight(1f)) { onOpen(mood) }
                    repeat(columns - row.size) { Spacer(Modifier.weight(1f)) }
                }
            }
            if (!whole) Pill("Tampilkan ${moods.size} pilihan", look = PillLook.Quiet, onClick = onShowAll)
        }
    }
}

/** Satu suasana: bidang bernada warnanya, dengan garis warna itu di kirinya. */
@Composable
private fun MoodTile(mood: Mood, modifier: Modifier, onClick: () -> Unit) {
    val color = Color(mood.color)
    Row(
        modifier
            .height(54.dp)
            .clip(RoundedCornerShape(12.dp))
            .background(lerp(Warna.Permukaan, color, 0.2f))
            .clickable(role = Role.Button, onClick = onClick),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Box(Modifier.width(5.dp).fillMaxHeight().background(color))
        Text(
            mood.title,
            style = gaya(14.sp, FontWeight.SemiBold, Warna.Kuat),
            maxLines = 2,
            overflow = TextOverflow.Ellipsis,
            modifier = Modifier.padding(horizontal = 12.dp),
        )
    }
}

/** Halaman satu suasana atau jenis musik. */
@Composable
fun MoodScreen(vm: AppVm, mood: Mood, actions: Actions) {
    LaunchedEffect(mood) { vm.ensureMood(mood) }
    val color = Color(mood.color)
    Column(Modifier.fillMaxSize()) {
        Row(
            Modifier
                .fillMaxWidth()
                .padding(start = 12.dp, end = 12.dp, top = 8.dp, bottom = 4.dp)
                .clip(RoundedCornerShape(18.dp))
                .background(lerp(Warna.Permukaan, color, 0.24f))
                .padding(start = 4.dp, end = 16.dp, top = 10.dp, bottom = 10.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            IconButton(onClick = { vm.back() }) {
                Icon(Ikon.Kembali, contentDescription = "Kembali", tint = Warna.Kuat)
            }
            Box(Modifier.size(5.dp, 30.dp).clip(RoundedCornerShape(50)).background(color))
            Spacer(Modifier.width(14.dp))
            Text(mood.title, style = gaya(24.sp, FontWeight.Bold, Warna.Kuat), maxLines = 2, overflow = TextOverflow.Ellipsis)
        }
        when (val load = vm.moods[mood]) {
            null, Load.Loading -> Busy("Memuat ${mood.title}")
            is Load.Failed -> Failure("Halaman ${mood.title} tidak bisa dimuat.", load, onRetry = { vm.loadMood(mood) })
            is Load.Ready -> LazyColumn(Modifier.fillMaxSize(), contentPadding = PaddingValues(bottom = 16.dp)) {
                if (load.value.isEmpty()) {
                    item(key = "kosong") {
                        Box(Modifier.padding(top = 12.dp)) { SectionNote("YouTube belum punya playlist untuk pilihan ini.") }
                    }
                }
                load.value.forEachIndexed { index, shelf -> shelf(shelf, actions, "rak$index") }
            }
        }
    }
}
