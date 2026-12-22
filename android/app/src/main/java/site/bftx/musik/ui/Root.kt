package site.bftx.musik.ui

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import site.bftx.musik.play.PlayNotes
import site.bftx.musik.play.PlayState

@Composable
fun AppRoot(vm: AppVm) {
    val play by vm.hub.state.collectAsStateWithLifecycle()
    val error by PlayNotes.error.collectAsStateWithLifecycle()
    val library by vm.store.library.collectAsStateWithLifecycle()
    val actions = Actions(
        playing = play.song?.id,
        isLiked = { library.isLiked(it) },
        play = { songs, index -> vm.play(songs, index) },
        like = { vm.toggleLike(it) },
        open = { vm.openLink(it) },
        playLink = { vm.playLink(it) },
        playNext = { vm.playNext(it) },
        enqueue = { vm.enqueue(it) },
        radio = { vm.startRadio(it) },
        remove = { vm.removeFromQueue(it) },
        openNamed = { kind, named -> vm.openNamed(kind, named) },
        copyLink = { vm.copyLink(it) },
    )
    BackHandler(enabled = vm.stack.size > 1 || vm.tab != Tab.BERANDA) { vm.back() }

    Box(Modifier.fillMaxSize().background(Warna.Latar)) {
        when (val screen = vm.screen) {
            Screen.Playing -> NowPlaying(vm, play, error, actions)
            Screen.Login -> LoginScreen(onCookies = { vm.signedIn(it) }, onClose = { vm.back() })
            else -> Column(Modifier.fillMaxSize().imePadding()) {
                Box(Modifier.weight(1f).fillMaxWidth().statusBarsPadding()) {
                    when (screen) {
                        is Screen.Root -> when (screen.tab) {
                            Tab.BERANDA -> HomeScreen(vm, actions)
                            Tab.CARI -> SearchScreen(vm, actions)
                            Tab.KOLEKSI -> LibraryScreen(vm, actions, library)
                            Tab.PENGATURAN -> SettingsScreen(vm)
                        }
                        is Screen.OfPage -> PageScreen(vm, screen, actions, library)
                    }
                }
                if (play.song != null) MiniPlayer(play, error, vm)
                BottomBar(vm.tab) { vm.selectTab(it) }
            }
        }
        // Keterangan singkat: di atas pemutar kecil, atau di bawah bilah atas halaman Sedang diputar.
        vm.notice?.let { text ->
            val place = if (vm.screen == Screen.Playing) {
                Modifier.align(Alignment.TopCenter).statusBarsPadding().padding(top = 60.dp)
            } else {
                Modifier.align(Alignment.BottomCenter).navigationBarsPadding().padding(bottom = if (play.song != null) 140.dp else 78.dp)
            }
            NoticePill(text, place)
        }
    }
}

@Composable
private fun NoticePill(text: String, modifier: Modifier) {
    val shape = RoundedCornerShape(50)
    Text(
        text,
        style = gaya(13.5.sp, FontWeight.SemiBold),
        modifier = modifier
            .padding(horizontal = 24.dp)
            .clip(shape)
            .background(Warna.PermukaanTinggi)
            .border(1.dp, Warna.Garis, shape)
            .padding(horizontal = 18.dp, vertical = 10.dp)
            .semantics { liveRegion = LiveRegionMode.Polite },
    )
}

/** Pemutar kecil di atas menu bawah. Ketuk untuk membuka halaman Sedang diputar. */
@Composable
private fun MiniPlayer(play: PlayState, error: String?, vm: AppVm) {
    val song = play.song ?: return
    Column(Modifier.fillMaxWidth().background(Warna.Panel).clickable { vm.openPlaying() }) {
        val fraction = if (play.durationMs > 0) (play.positionMs.toFloat() / play.durationMs).coerceIn(0f, 1f) else 0f
        Box(Modifier.fillMaxWidth().height(2.dp).background(Warna.Garis)) {
            Box(Modifier.fillMaxWidth(fraction).fillMaxHeight().background(Warna.Pink))
        }
        Row(Modifier.padding(start = 12.dp, end = 4.dp, top = 8.dp, bottom = 8.dp), verticalAlignment = Alignment.CenterVertically) {
            Cover(song.thumb, 44.dp, corner = 8.dp)
            Spacer(Modifier.width(12.dp))
            Column(Modifier.weight(1f)) {
                Text(song.title, style = Gaya.Utama, maxLines = 1, overflow = TextOverflow.Ellipsis)
                Text(
                    error ?: song.artistLine,
                    style = Gaya.Kecil.copy(color = if (error != null) Warna.Peringatan else Warna.Redup),
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }
            if (play.loading) {
                Box(Modifier.size(48.dp), contentAlignment = Alignment.Center) {
                    CircularProgressIndicator(color = Warna.Pink, strokeWidth = 2.dp, modifier = Modifier.size(22.dp))
                }
            } else {
                IconButton(onClick = { vm.hub.togglePause() }) {
                    Icon(
                        if (play.playing) Ikon.Jeda else Ikon.Putar,
                        contentDescription = if (play.playing) "Jeda" else "Putar",
                        tint = Color.White,
                    )
                }
            }
            IconButton(onClick = { vm.hub.next() }, enabled = play.hasNext) {
                Icon(Ikon.Berikutnya, contentDescription = "Lagu berikutnya", tint = if (play.hasNext) Color.White else Warna.Samar)
            }
        }
    }
}

@Composable
private fun BottomBar(tab: Tab, onSelect: (Tab) -> Unit) {
    val items = listOf(
        Triple(Tab.BERANDA, "Beranda", Ikon.Beranda),
        Triple(Tab.CARI, "Cari", Ikon.Cari),
        Triple(Tab.KOLEKSI, "Koleksi", Ikon.Koleksi),
        Triple(Tab.PENGATURAN, "Pengaturan", Ikon.Pengaturan),
    )
    Row(Modifier.fillMaxWidth().background(Warna.Latar).navigationBarsPadding().height(62.dp)) {
        for ((item, label, icon) in items) {
            val active = item == tab
            Column(
                Modifier
                    .weight(1f)
                    .fillMaxHeight()
                    .selectable(selected = active, role = Role.Tab, onClick = { onSelect(item) }),
                horizontalAlignment = Alignment.CenterHorizontally,
                verticalArrangement = Arrangement.Center,
            ) {
                Icon(icon, contentDescription = null, tint = if (active) Warna.Pink else Warna.Samar, modifier = Modifier.size(24.dp))
                Spacer(Modifier.height(3.dp))
                Text(label, style = gaya(11.sp, FontWeight.SemiBold, if (active) Warna.Aksen else Warna.Samar))
            }
        }
    }
}
