package site.bftx.musik.ui

import android.app.Application
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.viewModelScope
import kotlin.coroutines.cancellation.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import site.bftx.musik.EngineError
import site.bftx.musik.MusikApp
import site.bftx.musik.data.Account
import site.bftx.musik.data.AccountLibrary
import site.bftx.musik.data.Kind
import site.bftx.musik.data.Link
import site.bftx.musik.data.Lyrics
import site.bftx.musik.data.Page
import site.bftx.musik.data.Repo
import site.bftx.musik.data.SavedAccount
import site.bftx.musik.data.Shelf
import site.bftx.musik.data.Song
import site.bftx.musik.data.Store
import site.bftx.musik.play.Hub

/** Keadaan sesuatu yang diambil dari jaringan. */
sealed interface Load<out T> {
    data object Loading : Load<Nothing>

    data class Ready<T>(val value: T) : Load<T>

    /** [offline] benar kalau gagalnya karena tidak bisa terhubung. */
    data class Failed(val offline: Boolean, val message: String) : Load<Nothing>
}

private fun failed(error: Throwable): Load.Failed =
    Load.Failed(offline = (error as? EngineError)?.offline == true, message = error.message ?: "")

enum class Tab { BERANDA, CARI, KOLEKSI, PENGATURAN }

sealed interface Screen {
    data class Root(val tab: Tab) : Screen

    data class OfPage(val kind: Kind, val id: String, val title: String) : Screen

    data object Playing : Screen

    data object Login : Screen
}

sealed interface AccountUi {
    data object SignedOut : AccountUi

    /** Kuki dari halaman masuk sedang diperiksa. */
    data object Checking : AccountUi

    data class SignedIn(val account: Account, val library: Load<AccountLibrary>) : AccountUi

    /** YouTube tidak mengenali sesi yang tersimpan lagi. */
    data object Expired : AccountUi

    data class Failed(val message: String) : AccountUi
}

data class SearchUi(
    val id: Int,
    val query: String,
    val songs: Load<List<Song>> = Load.Loading,
    val albums: Load<List<Link>> = Load.Loading,
    val artists: Load<List<Link>> = Load.Loading,
    val playlists: Load<List<Link>> = Load.Loading,
)

class AppVm(app: Application) : AndroidViewModel(app) {
    private val musik = app as MusikApp
    val store: Store = musik.store
    private val vault = musik.vault
    val hub = Hub(app, viewModelScope)

    var stack by mutableStateOf<List<Screen>>(listOf(Screen.Root(Tab.BERANDA)))
        private set
    val screen: Screen get() = stack.last()
    val tab: Tab get() = stack.filterIsInstance<Screen.Root>().lastOrNull()?.tab ?: Tab.BERANDA

    var home by mutableStateOf<Load<List<Shelf>>>(Load.Loading)
        private set
    var query by mutableStateOf("")
    var search by mutableStateOf<SearchUi?>(null)
        private set
    val pages = mutableStateMapOf<String, Load<Page>>()
    val lyrics = mutableStateMapOf<String, Load<Lyrics?>>()

    /** Geseran lirik per lagu, dalam sepersepuluh detik. Positif berarti lebih cepat. */
    val lyricShift = mutableStateMapOf<String, Int>()

    var account by mutableStateOf<AccountUi>(AccountUi.SignedOut)
        private set

    /** Bertambah tiap sesi akun berganti, supaya jawaban untuk sesi lama dilewati. */
    private var generation = 0
    private var searchId = 0

    init {
        hub.connect()
        viewModelScope.launch {
            restoreAccount()
            loadHome()
        }
    }

    override fun onCleared() {
        hub.release()
    }

    private suspend fun <T> attempt(block: suspend () -> T): Load<T> = try {
        Load.Ready(block())
    } catch (error: CancellationException) {
        throw error
    } catch (error: Exception) {
        failed(error)
    }

    // Perpindahan halaman.

    fun selectTab(tab: Tab) {
        stack = listOf(Screen.Root(tab))
    }

    fun openLink(link: Link) {
        push(Screen.OfPage(link.kind, link.id, link.title))
        ensurePage(link.kind, link.id)
    }

    fun openPlaying() {
        if (screen != Screen.Playing) push(Screen.Playing)
    }

    /** Tombol kembali. Salah kalau sudah di beranda dan aplikasi boleh ditutup. */
    fun back(): Boolean {
        if (stack.size > 1) {
            stack = stack.dropLast(1)
            return true
        }
        if (tab != Tab.BERANDA) {
            stack = listOf(Screen.Root(Tab.BERANDA))
            return true
        }
        return false
    }

    private fun push(next: Screen) {
        stack = (stack + next).takeLast(40)
    }

    // Beranda, cari, dan halaman.

    fun loadHome() {
        home = Load.Loading
        viewModelScope.launch {
            home = attempt { Repo.home() }
            checkRejected()
        }
    }

    fun runSearch(text: String) {
        val trimmed = text.trim()
        if (trimmed.isEmpty()) return
        val id = ++searchId
        search = SearchUi(id, trimmed)
        viewModelScope.launch {
            val songs = attempt { Repo.searchSongs(trimmed) }
            updateSearch(id) { it.copy(songs = songs) }
            checkRejected()
        }
        for (kind in listOf("albums", "artists", "playlists")) {
            viewModelScope.launch {
                val links = attempt { Repo.searchLinks(trimmed, kind) }
                updateSearch(id) {
                    when (kind) {
                        "albums" -> it.copy(albums = links)
                        "artists" -> it.copy(artists = links)
                        else -> it.copy(playlists = links)
                    }
                }
            }
        }
    }

    private fun updateSearch(id: Int, change: (SearchUi) -> SearchUi) {
        val now = search ?: return
        if (now.id == id) search = change(now)
    }

    fun pageKey(kind: Kind, id: String): String = "${kind.key}:$id"

    /** Memuat halaman kalau belum ada atau tadi gagal. */
    fun ensurePage(kind: Kind, id: String) {
        when (val now = pages[pageKey(kind, id)]) {
            is Load.Ready -> store.opened(now.value.link())
            Load.Loading -> {}
            else -> loadPage(kind, id)
        }
    }

    fun loadPage(kind: Kind, id: String, then: ((Page) -> Unit)? = null) {
        val key = pageKey(kind, id)
        trimPages()
        pages[key] = Load.Loading
        val asked = generation
        viewModelScope.launch {
            val result = attempt { Repo.open(kind, id) }
            if (asked != generation) return@launch
            pages[key] = result
            if (result is Load.Ready) {
                val showing = screen as? Screen.OfPage
                if (showing?.kind == kind && showing.id == id) store.opened(result.value.link())
                then?.invoke(result.value)
            }
            checkRejected()
        }
    }

    /** Halaman yang tersimpan dibatasi. Yang dibuang hanya yang tidak bisa dicapai tombol kembali. */
    private fun trimPages() {
        if (pages.size < 30) return
        val reachable = stack.filterIsInstance<Screen.OfPage>().map { pageKey(it.kind, it.id) }.toSet()
        pages.keys.filter { it !in reachable }.forEach { pages.remove(it) }
    }

    /** Memutar lagu-lagu sebuah halaman dari lagu pertama. Halamannya dimuat dulu kalau belum. */
    fun playLink(link: Link, shuffle: Boolean = false) {
        val ready = pages[pageKey(link.kind, link.id)] as? Load.Ready
        val start: (Page) -> Unit = { page -> if (shuffle) hub.playShuffled(page.songs) else hub.play(page.songs, 0) }
        if (ready != null) start(ready.value) else loadPage(link.kind, link.id, start)
    }

    // Lirik.

    fun needLyrics(song: Song, lengthMs: Long) {
        if (lyrics.containsKey(song.id)) return
        if (lyrics.size >= 40) lyrics.clear()
        lyrics[song.id] = Load.Loading
        val length = lengthMs.takeIf { it > 0 } ?: song.duration?.let { it * 1000L }
        viewModelScope.launch { lyrics[song.id] = attempt { Repo.lyrics(song, length) } }
    }

    fun retryLyrics(song: Song) {
        lyrics.remove(song.id)
    }

    fun shiftLyrics(song: Song, change: Int) {
        val next = if (change == 0) 0 else (lyricShift[song.id] ?: 0) + change
        lyricShift[song.id] = next
    }

    // Koleksi dan pengaturan.

    fun toggleLike(song: Song) {
        store.toggleLike(song)
    }

    fun toggleSave(link: Link) {
        store.toggleSave(link)
    }

    // Akun Google.

    private suspend fun restoreAccount() {
        val saved = withContext(Dispatchers.IO) { vault.load() } ?: return
        try {
            Repo.setSession(saved.cookies)
        } catch (error: EngineError) {
            withContext(Dispatchers.IO) { vault.clear() }
            account = AccountUi.Expired
            return
        }
        account = AccountUi.SignedIn(saved.account, Load.Loading)
        loadAccount()
    }

    /** Memastikan sesi masih dikenali YouTube, lalu memuat pustaka akun. */
    fun loadAccount() {
        val now = account as? AccountUi.SignedIn ?: return
        account = now.copy(library = Load.Loading)
        val asked = generation
        viewModelScope.launch {
            try {
                val found = Repo.account()
                val library = attempt { Repo.library() }
                if (asked != generation) return@launch
                account = AccountUi.SignedIn(found, library)
                if (found != now.account) {
                    withContext(Dispatchers.IO) { vault.load()?.let { vault.save(SavedAccount(it.cookies, found)) } }
                }
            } catch (error: CancellationException) {
                throw error
            } catch (error: Exception) {
                if (asked != generation) return@launch
                if ((error as? EngineError)?.kind == "signed_out") {
                    sessionEnded()
                } else {
                    (account as? AccountUi.SignedIn)?.let { account = it.copy(library = failed(error)) }
                }
            }
        }
    }

    fun startSignIn() {
        if (screen != Screen.Login) push(Screen.Login)
    }

    /** Kuki dari halaman masuk Google. Sesinya diperiksa ke YouTube sebelum disimpan. */
    fun signedIn(cookies: List<Pair<String, String>>) {
        stack = stack.filter { it != Screen.Login }.ifEmpty { listOf(Screen.Root(Tab.PENGATURAN)) }
        if (account == AccountUi.Checking) return
        account = AccountUi.Checking
        viewModelScope.launch {
            try {
                Repo.setSession(cookies)
                val found = Repo.account()
                withContext(Dispatchers.IO) { vault.save(SavedAccount(cookies, found)) }
                generation++
                account = AccountUi.SignedIn(found, Load.Loading)
                accountChanged()
                loadAccount()
            } catch (error: CancellationException) {
                throw error
            } catch (error: Exception) {
                runCatching { Repo.setSession(null) }
                account = AccountUi.Failed(
                    if ((error as? EngineError)?.kind == "signed_out") {
                        "Google menerima masuknya, tetapi YouTube Music tidak mengenali sesinya."
                    } else {
                        error.message ?: ""
                    },
                )
            }
        }
    }

    fun signOut() {
        generation++
        account = AccountUi.SignedOut
        viewModelScope.launch {
            runCatching { Repo.setSession(null) }
            withContext(Dispatchers.IO) { vault.clear() }
            accountChanged()
        }
    }

    private fun sessionEnded() {
        generation++
        account = AccountUi.Expired
        viewModelScope.launch {
            runCatching { Repo.setSession(null) }
            withContext(Dispatchers.IO) { vault.clear() }
            accountChanged()
        }
    }

    /** Sesi berganti: beranda dan halaman dimuat ulang, karena isinya bergantung pada akun. */
    private fun accountChanged() {
        pages.clear()
        loadHome()
        (screen as? Screen.OfPage)?.let { loadPage(it.kind, it.id) }
    }

    private suspend fun checkRejected() {
        if (account is AccountUi.SignedIn && runCatching { Repo.sessionRejected() }.getOrDefault(false)) sessionEnded()
    }
}
