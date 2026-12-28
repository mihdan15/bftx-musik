package site.bftx.musik.ui

import android.app.Activity
import androidx.activity.compose.BackHandler
import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.Crossfade
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.tween
import androidx.compose.animation.expandVertically
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.shrinkVertically
import androidx.compose.animation.slideInVertically
import androidx.compose.animation.slideOutVertically
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.Canvas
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
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.SideEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveableStateHolder
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.core.view.WindowCompat
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import site.bftx.musik.play.PlayNotes
import site.bftx.musik.play.PlayState

@Composable
fun AppRoot(vm: AppVm) {
    val play by vm.hub.state.collectAsStateWithLifecycle()
    val error by PlayNotes.error.collectAsStateWithLifecycle()
    val library by vm.store.library.collectAsStateWithLifecycle()
    val settings by vm.store.settings.collectAsStateWithLifecycle()
    val offline by vm.offline.list.collectAsStateWithLifecycle()
    // Tetap sama selama lagu dan koleksinya tidak berganti, supaya halaman tidak ikut disusun ulang.
    val playing = play.song?.id
    val actions = remember(vm, playing, library, offline) {
        Actions(
            playing = playing,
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
            addToPlaylist = { vm.ask(Ask.Choose(it)) },
            kept = offline::of,
            keep = { vm.keepOffline(it) },
            drop = { vm.offline.remove(it.id) },
            part = vm.offline.part,
        )
    }
    BackHandler(enabled = vm.stack.size > 1 || vm.tab != Tab.BERANDA) { vm.back() }

    // Halaman utama yang terakhir terbuka: tetap digambar selama halaman Sedang diputar atau
    // halaman masuk menutupinya, juga saat keduanya bergeser masuk atau keluar.
    val main = vm.stack.lastOrNull { it is Screen.Root || it.isPage } ?: Screen.Root(Tab.BERANDA)
    val layer = when (vm.stack.lastOrNull { it !is Screen.Settings }) {
        Screen.Playing -> Layer.PLAYING
        Screen.Login -> Layer.LOGIN
        else -> Layer.MAIN
    }
    val settingsOpen = vm.screen is Screen.Settings
    val asking = vm.asking != null || vm.news != null

    // Letak gulungan tiap halaman diingat sampai halamannya keluar dari tumpukan.
    val kept = rememberSaveableStateHolder()
    val opened = remember { mutableSetOf<Screen>() }
    LaunchedEffect(vm.stack) {
        val gone = opened.filter { it !in vm.stack }
        gone.forEach { kept.removeState(it.toString()) }
        opened.removeAll(gone.toSet())
        opened.addAll(vm.stack.filter { it.isPage })
    }

    // Di atas sampul yang kabur dan di atas peredup ikon bilah sistemnya selalu terang.
    // Di HP lembar Pengaturan sampai ke tepi bawah, jadi ikon bilah navigasinya mengikuti tema.
    val light = !LocalPalet.current.dark
    val overCover = layer == Layer.PLAYING && overCover(settings, play)
    val sheet = settingsOpen && LocalConfiguration.current.screenWidthDp.dp < WIDE
    SystemBarIcons(
        darkStatus = light && !overCover && !settingsOpen && !asking,
        darkNavigation = light && !asking && (if (settingsOpen) sheet else !overCover),
    )

    Box(Modifier.fillMaxSize().background(Warna.Latar)) {
        AnimatedContent(
            targetState = layer,
            // Selama Pengaturan atau sebuah dialog terbuka, pembaca layar hanya membaca itu.
            modifier = if (settingsOpen || asking) Modifier.clearAndSetSemantics {} else Modifier,
            transitionSpec = {
                // Sedang diputar naik dari bawah dan turun lagi saat ditutup.
                when {
                    targetState == Layer.PLAYING ->
                        (slideInVertically(tween(Gerak.HALAMAN)) { it / 8 } + fadeIn(tween(Gerak.HALAMAN))) togetherWith
                            fadeOut(tween(Gerak.HILANG))
                    initialState == Layer.PLAYING ->
                        fadeIn(tween(Gerak.HALAMAN)) togetherWith
                            (slideOutVertically(tween(Gerak.HILANG)) { it / 8 } + fadeOut(tween(Gerak.HILANG)))
                    else -> fadeIn(tween(Gerak.HALAMAN)) togetherWith fadeOut(tween(Gerak.HILANG))
                }
            },
            label = "lapisan",
        ) { shown ->
            when (shown) {
                Layer.PLAYING -> NowPlaying(vm, play, error, actions)
                Layer.LOGIN -> LoginScreen(vm)
                Layer.MAIN -> Column(Modifier.fillMaxSize().imePadding()) {
                    Box(Modifier.weight(1f).fillMaxWidth().statusBarsPadding()) {
                        // Tab dan halaman yang berganti memudar masuk sambil naik sedikit.
                        AnimatedContent(
                            targetState = main,
                            transitionSpec = {
                                (fadeIn(tween(Gerak.HALAMAN)) + slideInVertically(tween(Gerak.HALAMAN)) { it / 40 }) togetherWith
                                    fadeOut(tween(Gerak.HILANG))
                            },
                            label = "halaman",
                        ) { screen ->
                            kept.SaveableStateProvider(screen.toString()) {
                                when (screen) {
                                    is Screen.Root -> when (screen.tab) {
                                        Tab.BERANDA -> HomeScreen(vm, actions)
                                        Tab.JELAJAHI -> ExploreScreen(vm, actions)
                                        Tab.CARI -> SearchScreen(vm, actions)
                                        Tab.KOLEKSI -> LibraryScreen(vm, actions, library, offline)
                                    }
                                    is Screen.OfPage -> PageScreen(vm, screen, actions, library)
                                    is Screen.OfMood -> MoodScreen(vm, screen.mood, actions)
                                    is Screen.OfOwn -> OwnScreen(vm, screen.id, actions)
                                    else -> {}
                                }
                            }
                        }
                    }
                    AnimatedVisibility(
                        visible = play.song != null,
                        enter = expandVertically(tween(Gerak.HALAMAN)) + fadeIn(tween(Gerak.HALAMAN)),
                        exit = shrinkVertically(tween(Gerak.HILANG)) + fadeOut(tween(Gerak.HILANG)),
                    ) {
                        SmallPlayer(play, error, vm, Modifier.background(Warna.Panel).clickable { vm.openPlaying() })
                    }
                    BottomBar(vm.tab) { vm.selectTab(it) }
                }
            }
        }
        SettingsLayer(vm, covered = asking)
        PlaylistLayer(vm)
        NewsLayer(vm)

        // Keterangan singkat: di atas pemutar kecil, atau di bawah bilah atas halaman Sedang diputar.
        // Teks terakhirnya diingat supaya keterangan bisa memudar keluar.
        var lastNotice by remember { mutableStateOf("") }
        val notice = vm.notice
        SideEffect { if (notice != null) lastNotice = notice }
        val place = if (vm.screen == Screen.Playing) {
            Modifier.align(Alignment.TopCenter).statusBarsPadding().padding(top = 60.dp)
        } else {
            Modifier.align(Alignment.BottomCenter).navigationBarsPadding().padding(bottom = if (play.song != null) 140.dp else 78.dp)
        }
        AnimatedVisibility(
            visible = notice != null,
            modifier = place,
            enter = fadeIn(tween(Gerak.WARNA)) + slideInVertically(tween(Gerak.HALAMAN)) { it / 2 },
            exit = fadeOut(tween(Gerak.HILANG)) + slideOutVertically(tween(Gerak.HILANG)) { it / 2 },
        ) {
            NoticePill(notice ?: lastNotice, Modifier)
        }
    }
}

/** Halaman yang dibuka dari salah satu tab dan tetap menampilkan menu bawah. */
private val Screen.isPage: Boolean get() = this is Screen.OfPage || this is Screen.OfMood || this is Screen.OfOwn

/** Lapisan layar: halaman utama dengan menu bawah, Sedang diputar, atau halaman masuk. */
private enum class Layer { MAIN, PLAYING, LOGIN }

/** Warna ikon bilah status dan bilah navigasi HP. */
@Composable
private fun SystemBarIcons(darkStatus: Boolean, darkNavigation: Boolean) {
    val view = LocalView.current
    LaunchedEffect(view, darkStatus, darkNavigation) {
        val window = (view.context as? Activity)?.window ?: return@LaunchedEffect
        WindowCompat.getInsetsController(window, view).apply {
            isAppearanceLightStatusBars = darkStatus
            isAppearanceLightNavigationBars = darkNavigation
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

/** Pemutar kecil: di atas menu bawah, dan di bawah lirik yang dibesarkan. [previous] menambah tombol lagu sebelumnya. */
@Composable
internal fun SmallPlayer(play: PlayState, error: String?, vm: AppVm, modifier: Modifier = Modifier, previous: Boolean = false) {
    val song = play.song ?: return
    Column(Modifier.fillMaxWidth().then(modifier)) {
        // Letak lagu dibaca saat menggambar, jadi yang digambar ulang hanya garis ini.
        val moment = vm.hub.moment.collectAsStateWithLifecycle()
        val (rail, done) = Warna.Garis to Warna.Aksen
        Canvas(Modifier.fillMaxWidth().height(2.dp)) {
            drawRect(rail)
            drawRect(done, size = size.copy(width = size.width * moment.value.fraction))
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
            if (previous) {
                IconButton(onClick = { vm.hub.previous() }) {
                    Icon(Ikon.Sebelumnya, contentDescription = "Lagu sebelumnya", tint = Warna.Kuat)
                }
            }
            if (play.loading) {
                Box(Modifier.size(48.dp), contentAlignment = Alignment.Center) {
                    CircularProgressIndicator(color = Warna.Aksen, strokeWidth = 2.dp, modifier = Modifier.size(22.dp))
                }
            } else {
                IconButton(onClick = { vm.hub.togglePause() }) {
                    Crossfade(targetState = play.playing, animationSpec = tween(Gerak.WARNA), label = "putar") { playing ->
                        Icon(
                            if (playing) Ikon.Jeda else Ikon.Putar,
                            contentDescription = if (playing) "Jeda" else "Putar",
                            tint = Warna.Kuat,
                        )
                    }
                }
            }
            IconButton(onClick = { vm.hub.next() }, enabled = play.hasNext) {
                Icon(Ikon.Berikutnya, contentDescription = "Lagu berikutnya", tint = if (play.hasNext) Warna.Kuat else Warna.Samar)
            }
        }
    }
}

@Composable
private fun BottomBar(tab: Tab, onSelect: (Tab) -> Unit) {
    val items = listOf(
        Triple(Tab.BERANDA, "Beranda", Ikon.Beranda),
        Triple(Tab.JELAJAHI, "Jelajahi", Ikon.Jelajahi),
        Triple(Tab.CARI, "Cari", Ikon.Cari),
        Triple(Tab.KOLEKSI, "Koleksi", Ikon.Koleksi),
    )
    Row(Modifier.fillMaxWidth().background(Warna.Latar).navigationBarsPadding().height(62.dp)) {
        for ((item, label, icon) in items) {
            val active = item == tab
            val tint by animateColorAsState(if (active) Warna.Aksen else Warna.Samar, tween(Gerak.WARNA), label = "ikon tab")
            val ink by animateColorAsState(if (active) Warna.AksenTeks else Warna.Samar, tween(Gerak.WARNA), label = "teks tab")
            Column(
                Modifier
                    .weight(1f)
                    .fillMaxHeight()
                    .selectable(selected = active, role = Role.Tab, onClick = { onSelect(item) }),
                horizontalAlignment = Alignment.CenterHorizontally,
                verticalArrangement = Arrangement.Center,
            ) {
                Icon(icon, contentDescription = null, tint = tint, modifier = Modifier.size(24.dp))
                Spacer(Modifier.height(3.dp))
                Text(label, style = gaya(11.sp, FontWeight.SemiBold, ink))
            }
        }
    }
}
