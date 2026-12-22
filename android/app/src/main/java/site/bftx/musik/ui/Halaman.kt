package site.bftx.musik.ui

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import site.bftx.musik.data.Kind
import site.bftx.musik.data.LocalLibrary
import site.bftx.musik.data.Page

/** Baris paling atas sebuah halaman: tombol kembali, judul kecil, dan [buttons] di kanannya. */
@Composable
fun PageBar(title: String, onBack: () -> Unit, buttons: @Composable RowScope.() -> Unit = {}) {
    Row(Modifier.fillMaxWidth().padding(end = 4.dp), verticalAlignment = Alignment.CenterVertically) {
        IconButton(onClick = onBack) {
            Icon(Ikon.Kembali, contentDescription = "Kembali", tint = Warna.Kuat)
        }
        Text(
            title,
            style = Gaya.Utama,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
            modifier = Modifier.weight(1f).padding(end = 12.dp),
        )
        buttons()
    }
}

/** Kepala sebuah halaman: gambar, judul, keterangan, dan tombol-tombolnya. */
@Composable
fun PageHead(title: String, subtitle: String, picture: @Composable () -> Unit, buttons: @Composable RowScope.() -> Unit) {
    Column(
        Modifier.fillMaxWidth().padding(horizontal = 20.dp, vertical = 8.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        picture()
        Spacer(Modifier.height(16.dp))
        Text(
            title,
            style = gaya(26.sp, FontWeight.Bold),
            textAlign = TextAlign.Center,
            maxLines = 3,
            overflow = TextOverflow.Ellipsis,
        )
        if (subtitle.isNotEmpty()) {
            Spacer(Modifier.height(4.dp))
            Text(subtitle, style = Gaya.Biasa, textAlign = TextAlign.Center, maxLines = 3)
        }
        Spacer(Modifier.height(16.dp))
        Row(horizontalArrangement = Arrangement.spacedBy(10.dp), content = buttons)
    }
}

/** Halaman album, playlist, atau penyanyi. */
@Composable
fun PageScreen(vm: AppVm, screen: Screen.OfPage, actions: Actions, library: LocalLibrary) {
    LaunchedEffect(screen.kind, screen.id) { vm.ensurePage(screen.kind, screen.id) }
    val load = vm.pages[vm.pageKey(screen.kind, screen.id)]
    Column(Modifier.fillMaxSize()) {
        PageBar(screen.title, onBack = { vm.back() }) {
            val songs = (load as? Load.Ready)?.value?.songs.orEmpty()
            if (screen.kind != Kind.ARTIST && songs.isNotEmpty()) {
                IconButton(onClick = { actions.addToPlaylist(songs) }) {
                    Icon(Ikon.KePlaylist, contentDescription = "Tambah semua lagu ke playlist", tint = Warna.Kuat)
                }
            }
        }
        when (load) {
            null, Load.Loading -> Busy(
                when (screen.kind) {
                    Kind.ALBUM -> "Memuat album"
                    Kind.PLAYLIST -> "Memuat playlist"
                    Kind.ARTIST -> "Memuat halaman penyanyi"
                },
            )
            is Load.Failed -> Failure("Halaman ini tidak bisa dimuat.", load, onRetry = { vm.loadPage(screen.kind, screen.id) })
            is Load.Ready -> PageContent(load.value, vm, actions, library)
        }
    }
}

@Composable
private fun PageContent(page: Page, vm: AppVm, actions: Actions, library: LocalLibrary) {
    val saved = library.isSaved(page.kind, page.id)
    LazyColumn(Modifier.fillMaxSize(), contentPadding = PaddingValues(bottom = 16.dp)) {
        item(key = "kepala") {
            val picture = @Composable { Cover(page.thumb, 208.dp, round = page.kind == Kind.ARTIST, corner = 16.dp) }
            PageHead(page.title, page.subtitle, picture) {
                if (page.songs.isNotEmpty()) {
                    Pill("Putar", icon = Ikon.Putar, description = "Putar ${page.title}") { vm.play(page.songs, 0) }
                    Pill("Acak", icon = Ikon.Acak, look = PillLook.Outline, description = "Putar acak ${page.title}") {
                        vm.hub.playShuffled(page.songs)
                    }
                }
                Pill(
                    if (saved) "Tersimpan" else "Simpan",
                    icon = if (saved) Ikon.Tersimpan else Ikon.Simpan,
                    look = PillLook.Outline,
                    description = if (saved) "Keluarkan ${page.title} dari Koleksi" else "Simpan ${page.title} ke Koleksi",
                ) { vm.toggleSave(page.link()) }
            }
        }
        if (page.songs.isEmpty()) {
            item(key = "tanpa-lagu") { SectionNote("Halaman ini tidak punya lagu yang bisa diputar.") }
        } else {
            if (page.kind == Kind.ARTIST) item(key = "lagu-teratas") { SectionTitle("Lagu teratas") }
            songList(page.songs, actions, "halaman", numbered = page.kind == Kind.ALBUM)
        }
        page.shelves.forEachIndexed { index, shelf -> shelf(shelf, actions, "rak$index") }
    }
}
