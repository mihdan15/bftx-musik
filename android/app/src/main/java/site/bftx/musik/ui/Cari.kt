package site.bftx.musik.ui

import androidx.compose.animation.Crossfade
import androidx.compose.animation.core.tween
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.OutlinedTextFieldDefaults
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import site.bftx.musik.data.Link

const val EMPTY_SEARCH = "Ketik judul lagu, album, atau nama penyanyi di kolom cari, lalu ketuk tombol cari di papan ketik."

/** Lagu yang tampil di hasil cari sebelum diminta tampil semua. */
private const val SONGS_SHOWN = 5

/** Saran yang tampil di bawah kolom cari. */
private const val SUGGESTIONS_SHOWN = 8

/**
 * Saran di bawah kolom cari: pencarian terakhir saat kolomnya kosong, atau pencarian terakhir yang
 * cocok lalu saran YouTube Music untuk teks yang diketik. Isinya teks dan benar-tidaknya dari
 * riwayat cari.
 */
fun suggestionList(typed: String, searches: List<String>, suggestions: Pair<String, List<String>>?): List<Pair<String, Boolean>> {
    val list = mutableListOf<Pair<String, Boolean>>()
    val add = { text: String, past: Boolean ->
        if (list.size < SUGGESTIONS_SHOWN && list.none { it.first.equals(text, ignoreCase = true) }) list.add(text to past)
    }
    if (typed.isEmpty()) {
        searches.forEach { add(it, true) }
        return list
    }
    searches.filter { it.contains(typed, ignoreCase = true) }.take(3).forEach { add(it, true) }
    if (suggestions != null && suggestions.first.equals(typed, ignoreCase = true)) suggestions.second.forEach { add(it, false) }
    return list
}

@Composable
fun SearchScreen(vm: AppVm, actions: Actions) {
    val focus = LocalFocusManager.current
    val library by vm.store.library.collectAsStateWithLifecycle()
    var focused by remember { mutableStateOf(false) }
    Column(Modifier.fillMaxSize()) {
        Row(Modifier.padding(start = 16.dp, end = 4.dp, top = 8.dp, bottom = 4.dp), verticalAlignment = Alignment.CenterVertically) {
            OutlinedTextField(
                value = vm.query,
                onValueChange = { vm.typed(it) },
                placeholder = {
                    Text(
                        "Cari lagu, album, atau penyanyi",
                        style = Gaya.Biasa.copy(color = Warna.Samar),
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                    )
                },
                singleLine = true,
                leadingIcon = { Icon(Ikon.Cari, contentDescription = null, tint = Warna.Redup) },
                trailingIcon = {
                    if (vm.query.isNotEmpty()) {
                        IconButton(onClick = { vm.typed("") }) {
                            Icon(Ikon.Tutup, contentDescription = "Kosongkan kolom cari", tint = Warna.Redup)
                        }
                    }
                },
                keyboardOptions = KeyboardOptions(imeAction = ImeAction.Search),
                keyboardActions = KeyboardActions(onSearch = {
                    vm.runSearch(vm.query)
                    focus.clearFocus()
                }),
                textStyle = Gaya.Utama.copy(color = Warna.Teks),
                shape = RoundedCornerShape(50),
                colors = OutlinedTextFieldDefaults.colors(
                    focusedBorderColor = Warna.AksenTeks,
                    unfocusedBorderColor = Warna.Garis,
                    cursorColor = Warna.Aksen,
                    focusedContainerColor = Warna.Permukaan,
                    unfocusedContainerColor = Warna.Permukaan,
                ),
                modifier = Modifier.weight(1f).onFocusChanged { focused = it.isFocused },
            )
            SettingsButton(vm)
        }
        val typed = vm.query.trim()
        val options = suggestionList(typed, library.searches, vm.suggestions)
        val search = vm.search
        // Daftar saran dan hasil cari saling memudar saat berganti.
        val showing = when {
            focused && options.isNotEmpty() -> 0
            search == null -> 1
            else -> 2
        }
        Crossfade(targetState = showing, animationSpec = tween(Gerak.WARNA), label = "isi cari") { shown ->
            when {
                shown == 0 -> Suggestions(
                    options,
                    canClear = typed.isEmpty(),
                    onPick = {
                        vm.runSearch(it)
                        focus.clearFocus()
                    },
                    onClear = { vm.clearSearches() },
                )
                shown == 2 && search != null -> Results(search, actions, onRetry = { vm.runSearch(search.query) })
                else -> Note(EMPTY_SEARCH)
            }
        }
    }
}

@Composable
private fun Suggestions(options: List<Pair<String, Boolean>>, canClear: Boolean, onPick: (String) -> Unit, onClear: () -> Unit) {
    LazyColumn(Modifier.fillMaxSize(), contentPadding = PaddingValues(vertical = 6.dp)) {
        items(options, key = { it.first }) { (text, past) ->
            Row(
                Modifier
                    .fillMaxWidth()
                    .clickable(onClickLabel = "Cari $text", role = Role.Button) { onPick(text) }
                    .padding(horizontal = 20.dp, vertical = 13.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Icon(if (past) Ikon.Riwayat else Ikon.Cari, contentDescription = null, tint = Warna.Samar, modifier = Modifier.size(20.dp))
                Spacer(Modifier.width(16.dp))
                Text(text, style = gaya(15.sp, color = Warna.Teks), maxLines = 1, overflow = TextOverflow.Ellipsis)
            }
        }
        if (canClear) {
            item(key = "hapus-riwayat") {
                Text(
                    "Hapus riwayat cari",
                    style = gaya(13.5.sp, FontWeight.SemiBold, Warna.AksenTeks),
                    modifier = Modifier
                        .clickable(role = Role.Button, onClick = onClear)
                        .padding(horizontal = 20.dp, vertical = 14.dp),
                )
            }
        }
    }
}

@Composable
private fun Results(search: SearchUi, actions: Actions, onRetry: () -> Unit) {
    val parts = listOf(search.songs, search.albums, search.artists, search.playlists)
    val failures = parts.filterIsInstance<Load.Failed>()
    if (failures.size == parts.size) {
        Failure("Pencarian gagal.", failures.first(), onRetry)
        return
    }
    val empty = parts.all { it is Load.Ready && (it.value as List<*>).isEmpty() }
    if (empty) {
        Note("Tidak ada hasil untuk \"${search.query}\".")
        return
    }
    var allSongs by remember(search.id) { mutableStateOf(false) }
    LazyColumn(Modifier.fillMaxSize(), contentPadding = PaddingValues(bottom = 16.dp)) {
        item(key = "lagu-judul") { SectionTitle("Lagu") }
        when (val songs = search.songs) {
            Load.Loading -> item(key = "lagu-muat") { SectionNote("Memuat", busy = true) }
            is Load.Failed -> item(key = "lagu-gagal") { SectionNote(if (songs.offline) OFFLINE else "Lagu tidak bisa dimuat.") }
            is Load.Ready -> {
                if (songs.value.isEmpty()) {
                    item(key = "lagu-kosong") { SectionNote("Tidak ada lagu yang cocok.") }
                } else {
                    songList(songs.value, actions, "cari", shown = if (allSongs) songs.value.size else SONGS_SHOWN)
                    if (!allSongs && songs.value.size > SONGS_SHOWN) {
                        item(key = "lagu-semua") {
                            Box(Modifier.padding(start = 16.dp, top = 8.dp)) {
                                Pill("Tampilkan semua lagu", look = PillLook.Quiet, onClick = { allSongs = true })
                            }
                        }
                    }
                }
            }
        }
        linkSection("Album", search.albums, actions, "album")
        linkSection("Penyanyi", search.artists, actions, "penyanyi")
        linkSection("Playlist", search.playlists, actions, "playlist")
    }
}

private fun LazyListScope.linkSection(title: String, load: Load<List<Link>>, actions: Actions, key: String) {
    when (load) {
        Load.Loading -> {
            item(key = "$key-judul") { SectionTitle(title) }
            item(key = "$key-muat") { SectionNote("Memuat", busy = true) }
        }
        is Load.Failed -> {
            item(key = "$key-judul") { SectionTitle(title) }
            item(key = "$key-gagal") { SectionNote(if (load.offline) OFFLINE else "$title tidak bisa dimuat.") }
        }
        is Load.Ready -> if (load.value.isNotEmpty()) {
            item(key = "$key-judul") { SectionTitle(title) }
            item(key = "$key-isi") {
                LazyRow(contentPadding = PaddingValues(horizontal = 10.dp)) {
                    items(load.value, key = { "${it.kind.key}:${it.id}" }) { LinkCard(it, actions) }
                }
            }
        }
    }
}
