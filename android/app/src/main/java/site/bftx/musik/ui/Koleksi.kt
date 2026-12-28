package site.bftx.musik.ui

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import site.bftx.musik.data.AccountLibrary
import site.bftx.musik.data.Kind
import site.bftx.musik.data.LocalLibrary
import site.bftx.musik.data.OFFLINE_LIMIT
import site.bftx.musik.data.OfflineList
import site.bftx.musik.data.Song

const val EMPTY_LIBRARY =
    "Koleksi masih kosong. Tekan tanda hati di baris lagu, Simpan di halaman album atau penyanyi, atau buat playlist sendiri."
const val EMPTY_LIBRARY_ACCOUNT =
    "Playlist dan riwayat YouTube Music Anda bisa tampil di sini setelah masuk dengan akun Google di Pengaturan."
const val SESSION_EXPIRED =
    "YouTube tidak mengenali sesi Google yang tersimpan lagi. Masuk lagi untuk membuka pustaka YouTube Music."

/** Lagu disukai dan riwayat yang tampil sebelum diminta tampil semua. */
private const val LIBRARY_SONGS = 8

/**
 * Lagu offline yang tampil sebelum diminta tampil semua. Bagiannya paling atas, jadi tidak boleh mendorong
 * playlist terlalu jauh ke bawah.
 */
private const val OFFLINE_SONGS = 4

@Composable
fun LibraryScreen(vm: AppVm, actions: Actions, library: LocalLibrary, offline: OfflineList) {
    val account = vm.account
    val own by vm.store.playlists.collectAsStateWithLifecycle()
    if (library.isEmpty && own.list.isEmpty() && offline.songs.isEmpty() && account == AccountUi.SignedOut) {
        Column(Modifier.fillMaxSize()) {
            RootTitle(vm, "Koleksi")
            Empty(onNew = { vm.ask(Ask.Create(emptyList())) }, onAccount = { vm.openSection(Section.ACCOUNT) })
        }
        return
    }
    var allOffline by rememberSaveable { mutableStateOf(false) }
    var allLiked by rememberSaveable { mutableStateOf(false) }
    var allHistory by rememberSaveable { mutableStateOf(false) }
    var allYoutube by rememberSaveable { mutableStateOf(false) }
    val list = rememberLazyListState()
    TopOnTap(vm, list)
    LazyColumn(Modifier.fillMaxSize(), list, contentPadding = PaddingValues(bottom = 16.dp)) {
        item(key = "kepala") {
            RootTitle(vm, "Koleksi")
            Header(
                library,
                own.list.size,
                offline.songs.size,
                onPlayLiked = { vm.play(library.liked, 0) },
                onNew = { vm.ask(Ask.Create(emptyList())) },
            )
        }
        if (offline.songs.isNotEmpty()) {
            item(key = "offline-judul") {
                Row(verticalAlignment = Alignment.Bottom) {
                    SectionTitle("Offline")
                    Text("${offline.songs.size} dari $OFFLINE_LIMIT", style = Gaya.Kecil, modifier = Modifier.padding(bottom = 10.dp))
                }
            }
            songList(offline.songs, actions, "offline", shown = if (allOffline) offline.songs.size else OFFLINE_SONGS)
            if (!allOffline && offline.songs.size > OFFLINE_SONGS) {
                item(key = "offline-semua") { ShowAll("Tampilkan semua lagu offline") { allOffline = true } }
            }
        }
        ownShelf(vm, own.list)

        if (account is AccountUi.SignedIn) {
            youtube(account.library, actions, allYoutube, onShowAll = { allYoutube = true }, onRetry = { vm.loadAccount() })
        }

        if (library.liked.isNotEmpty()) {
            item(key = "suka-judul") { SectionTitle("Lagu disukai") }
            songList(library.liked, actions, "suka", shown = if (allLiked) library.liked.size else LIBRARY_SONGS)
            if (!allLiked && library.liked.size > LIBRARY_SONGS) {
                item(key = "suka-semua") { ShowAll("Tampilkan semua lagu disukai") { allLiked = true } }
            }
        }
        linkShelf("Album dan playlist", library.saved.filter { it.kind != Kind.ARTIST }, actions, "simpan")
        linkShelf("Penyanyi", library.saved.filter { it.kind == Kind.ARTIST }, actions, "penyanyi")
        if (library.history.isNotEmpty()) {
            item(key = "riwayat-judul") { SectionTitle("Baru diputar") }
            songList(library.history, actions, "riwayat", shown = if (allHistory) library.history.size else LIBRARY_SONGS)
            item(key = "riwayat-tombol") {
                Row(Modifier.padding(start = 16.dp, top = 8.dp), horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                    if (!allHistory && library.history.size > LIBRARY_SONGS) {
                        Pill("Tampilkan semua riwayat", look = PillLook.Quiet) { allHistory = true }
                    }
                    Pill("Hapus riwayat", look = PillLook.Quiet, description = "Hapus riwayat putar") { vm.store.clearHistory() }
                }
            }
        }

        if (account !is AccountUi.SignedIn) {
            item(key = "ajakan") { AccountPrompt(account, onSignIn = { vm.startSignIn() }) }
        }
    }
}

/** Isi halaman Koleksi sebelum ada apa pun di dalamnya. */
@Composable
private fun Empty(onNew: () -> Unit, onAccount: () -> Unit) {
    Column(
        Modifier.fillMaxSize().padding(32.dp),
        verticalArrangement = Arrangement.Center,
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        Text("$EMPTY_LIBRARY\n\n$EMPTY_LIBRARY_ACCOUNT", style = Gaya.Biasa, textAlign = TextAlign.Center)
        Spacer(Modifier.height(16.dp))
        Pill(NEW_PLAYLIST, icon = Ikon.Tambah, onClick = onNew)
        Spacer(Modifier.height(10.dp))
        Pill("Buka pengaturan akun", look = PillLook.Quiet, onClick = onAccount)
    }
}

@Composable
private fun Header(library: LocalLibrary, own: Int, offline: Int, onPlayLiked: () -> Unit, onNew: () -> Unit) {
    val artists = library.saved.count { it.kind == Kind.ARTIST }
    val counts = listOf(
        library.liked.size to "lagu disukai",
        offline to "lagu offline",
        own to "playlist sendiri",
        library.saved.size - artists to "album dan playlist",
        artists to "penyanyi",
    ).filter { it.first > 0 }.joinToString(", ") { "${it.first} ${it.second}" }
    Column(Modifier.padding(horizontal = 16.dp)) {
        if (counts.isNotEmpty()) Text(counts, style = Gaya.Biasa)
        Spacer(Modifier.height(12.dp))
        FlowRow(horizontalArrangement = Arrangement.spacedBy(10.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            if (library.liked.isNotEmpty()) Pill("Putar lagu disukai", icon = Ikon.Putar, onClick = onPlayLiked)
            Pill(NEW_PLAYLIST, icon = Ikon.Tambah, look = PillLook.Quiet, onClick = onNew)
        }
    }
}

@Composable
private fun ShowAll(label: String, onClick: () -> Unit) {
    Box(Modifier.padding(start = 16.dp, top = 8.dp)) { Pill(label, look = PillLook.Quiet, onClick = onClick) }
}

/** Pustaka YouTube Music akun yang dipakai. */
private fun LazyListScope.youtube(
    load: Load<AccountLibrary>,
    actions: Actions,
    showAll: Boolean,
    onShowAll: () -> Unit,
    onRetry: () -> Unit,
) {
    when (load) {
        Load.Loading -> {
            item(key = "yt-judul") { SectionTitle("YouTube Music") }
            item(key = "yt-muat") { SectionNote("Memuat pustaka YouTube Music", busy = true) }
        }
        is Load.Failed -> {
            item(key = "yt-judul") { SectionTitle("YouTube Music") }
            item(key = "yt-gagal") {
                Column {
                    SectionNote(if (load.offline) OFFLINE else "Pustaka YouTube Music tidak bisa dimuat.")
                    Box(Modifier.padding(start = 16.dp, top = 8.dp)) {
                        Pill("Coba lagi", look = PillLook.Quiet, description = "Muat ulang pustaka YouTube Music", onClick = onRetry)
                    }
                }
            }
        }
        is Load.Ready -> {
            val found = load.value
            if (found.isEmpty) {
                item(key = "yt-judul") { SectionTitle("YouTube Music") }
                item(key = "yt-kosong") { SectionNote("Pustaka YouTube Music akun ini masih kosong.") }
                return
            }
            linkShelf("Playlist YouTube Music", found.playlists, actions, "yt-playlist")
            linkShelf("Album YouTube Music", found.albums, actions, "yt-album")
            linkShelf("Penyanyi yang diikuti", found.artists, actions, "yt-penyanyi")
            if (found.history.isNotEmpty()) {
                item(key = "yt-riwayat-judul") { SectionTitle("Riwayat YouTube Music") }
                historyList(found.history, actions, if (showAll) found.history.size else LIBRARY_SONGS)
                if (!showAll && found.history.size > LIBRARY_SONGS) {
                    item(key = "yt-riwayat-semua") { ShowAll("Tampilkan semua riwayat YouTube Music", onShowAll) }
                }
            }
        }
    }
}

private fun LazyListScope.historyList(songs: List<Song>, actions: Actions, shown: Int) =
    songList(songs, actions, "yt-riwayat", shown = shown)

/** Ajakan masuk dengan akun Google, menurut keadaan akunnya. */
@Composable
private fun AccountPrompt(account: AccountUi, onSignIn: () -> Unit) {
    Column {
        SectionTitle("YouTube Music")
        when (account) {
            AccountUi.Checking -> SectionNote("Memeriksa sesi Google", busy = true)
            else -> {
                val text = when (account) {
                    AccountUi.Expired -> SESSION_EXPIRED
                    is AccountUi.Failed -> "Masuk belum berhasil. ${account.message}"
                    else -> "Masuk dengan akun Google untuk membawa playlist, album, dan riwayat YouTube Music Anda ke sini."
                }
                Text(text, style = Gaya.Biasa, modifier = Modifier.padding(horizontal = 16.dp))
                Box(Modifier.padding(start = 16.dp, top = 12.dp)) {
                    Pill(if (account == AccountUi.SignedOut) "Masuk dengan Google" else "Masuk lagi", onClick = onSignIn)
                }
            }
        }
    }
}
