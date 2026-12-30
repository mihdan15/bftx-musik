package site.bftx.musik.ui

import android.app.Application
import android.content.ClipData
import android.content.ClipboardManager
import android.os.SystemClock
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.SavedStateHandle
import androidx.lifecycle.viewModelScope
import java.io.File
import kotlin.coroutines.cancellation.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.collectLatest
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import site.bftx.musik.EngineError
import site.bftx.musik.MusikApp
import site.bftx.musik.data.Account
import site.bftx.musik.data.AccountLibrary
import site.bftx.musik.data.COVER_THEME
import site.bftx.musik.data.Checkups
import site.bftx.musik.data.Explore
import site.bftx.musik.data.HomeMusic
import site.bftx.musik.data.Kind
import site.bftx.musik.data.Link
import site.bftx.musik.data.Lyrics
import site.bftx.musik.data.Mood
import site.bftx.musik.data.Named
import site.bftx.musik.data.News
import site.bftx.musik.data.OFFLINE_LIMIT
import site.bftx.musik.data.Page
import site.bftx.musik.data.Repo
import site.bftx.musik.data.SavedAccount
import site.bftx.musik.data.Shelf
import site.bftx.musik.data.Song
import site.bftx.musik.data.Store
import site.bftx.musik.data.Translation
import site.bftx.musik.data.addedText
import site.bftx.musik.data.radioQueue
import site.bftx.musik.data.songLink
import site.bftx.musik.play.Hub
import site.bftx.musik.play.Net
import site.bftx.musik.play.QueueCommands
import site.bftx.musik.play.Streams

/** Keadaan sesuatu yang diambil dari jaringan. */
sealed interface Load<out T> {
    data object Loading : Load<Nothing>

    data class Ready<T>(val value: T) : Load<T>

    /** [offline] benar kalau gagalnya karena tidak bisa terhubung. */
    data class Failed(val offline: Boolean, val message: String) : Load<Nothing>
}

private fun failed(error: Throwable): Load.Failed =
    Load.Failed(offline = (error as? EngineError)?.offline == true, message = error.message ?: "")

/** Galat Google Terjemahan, dengan keterangan yang bisa ditampilkan di atas lirik. */
private fun untranslated(error: Throwable): Load.Failed {
    val offline = (error as? EngineError)?.offline == true
    val text = when {
        offline -> "Tidak bisa terhubung ke Google Terjemahan. Periksa sambungan internet, lalu coba lagi."
        (error as? EngineError)?.kind == "refused" ->
            "Google Terjemahan sedang menolak permintaan. Coba lagi beberapa menit lagi."
        else -> "Google Terjemahan tidak memberi jawaban yang bisa dibaca."
    }
    return Load.Failed(offline, text)
}

/** Versi baru yang bisa diunduh, atau keadaan pemeriksaannya. */
sealed interface UpdateUi {
    data object Unknown : UpdateUi

    data object Checking : UpdateUi

    data object Latest : UpdateUi

    data object Failed : UpdateUi

    data class Newer(val version: String) : UpdateUi
}

enum class Tab { BERANDA, JELAJAHI, CARI, KOLEKSI }

sealed interface Screen {
    data class Root(val tab: Tab) : Screen

    data class OfPage(val kind: Kind, val id: String, val title: String) : Screen

    data class OfMood(val mood: Mood) : Screen

    /** Playlist buatan sendiri. */
    data class OfOwn(val id: Long) : Screen

    /** Pengaturan di atas halaman yang sedang dibuka. [section] kosong untuk daftar bagiannya. */
    data class Settings(val section: Section?) : Screen

    data object Playing : Screen

    data object Login : Screen
}

/** Yang ditanyakan dialog playlist. */
sealed interface Ask {
    /** Playlist mana yang menerima [songs]. */
    data class Choose(val songs: List<Song>) : Ask

    /** Nama playlist baru yang berisi [songs]. */
    data class Create(val songs: List<Song>) : Ask

    /** Nama baru untuk sebuah playlist. */
    data class Rename(val id: Long) : Ask

    /** Yakin menghapus sebuah playlist. */
    data class Delete(val id: Long) : Ask
}

sealed interface AccountUi {
    data object SignedOut : AccountUi

    /** Kuki dari halaman masuk sedang diperiksa. */
    data object Checking : AccountUi

    data class SignedIn(val account: Account, val library: Load<AccountLibrary>) : AccountUi

    /**
     * YouTube tidak mengenali sesi yang tersimpan lagi. Sesinya masih disimpan, dan ditanyakan lagi
     * sesekali.
     */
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

class AppVm(app: Application, private val kept: SavedStateHandle) : AndroidViewModel(app) {
    private val musik = app as MusikApp
    val store: Store = musik.store
    val offline = musik.offline
    private val vault = musik.vault
    val hub = Hub(app, viewModelScope)

    /**
     * Alamat terakhir di halaman masuk Google, kosong kalau baru dibuka. Null kalau tidak sedang masuk.
     * Alamat ini tetap ada kalau Android mengakhiri aplikasinya di tengah jalan, misalnya selagi
     * pengguna membuka Gmail untuk mengambil kodenya.
     */
    var signInPage: String?
        get() = kept[SIGN_IN_PAGE]
        private set(value) {
            kept[SIGN_IN_PAGE] = value
        }

    private var screens by mutableStateOf<List<Screen>>(
        listOfNotNull(Screen.Root(Tab.BERANDA), Screen.Login.takeIf { signInPage != null }),
    )
    var stack: List<Screen>
        get() = screens
        private set(value) {
            // Lewat jalan mana pun halaman masuknya ditutup, masuknya berakhir.
            if (Screen.Login !in value) signInPage = null
            screens = value
        }
    val screen: Screen get() = stack.last()
    val tab: Tab get() = stack.filterIsInstance<Screen.Root>().lastOrNull()?.tab ?: Tab.BERANDA

    /** Bertambah setiap kali tab yang halamannya sedang tampil diketuk lagi. */
    var tapped by mutableIntStateOf(0)
        private set

    var home by mutableStateOf<Load<List<Shelf>>>(Load.Loading)
        private set
    private var homeJob: Job? = null
    var query by mutableStateOf("")
    var search by mutableStateOf<SearchUi?>(null)
        private set
    val pages = mutableStateMapOf<String, Load<Page>>()
    val lyrics = mutableStateMapOf<String, Load<Lyrics?>>()

    /** Yang terkait dengan lagu-lagu terakhir, menurut ID lagunya. */
    val related = mutableStateMapOf<String, Load<List<Shelf>>>()

    /** Geseran lirik per lagu, dalam sepersepuluh detik. Positif berarti lebih cepat. */
    val lyricShift = mutableStateMapOf<String, Int>()

    /** Terjemahan lirik per ID lagu dan bahasa tujuan, dan bacaan Latinnya per ID lagu. */
    val translations = mutableStateMapOf<Pair<String, String>, Load<Translation>>()
    val latin = mutableStateMapOf<String, Load<List<String?>>>()

    /** Halaman Jelajahi. Kosong sebelum pertama kali dibuka. */
    var explore by mutableStateOf<Load<Explore>?>(null)
        private set
    val moods = mutableStateMapOf<Mood, Load<List<Shelf>>>()

    var update by mutableStateOf<UpdateUi>(UpdateUi.Unknown)
        private set

    /** Warna utama sampul lagu yang diputar, untuk tema yang mengikutinya. */
    var coverColor by mutableStateOf<Long?>(null)
        private set
    private val coverColors = CoverColors(app)

    /** Halaman pilihan tema sedang terbuka, jadi warna sampulnya perlu diketahui. */
    val choosingTheme = MutableStateFlow(false)

    var account by mutableStateOf<AccountUi>(AccountUi.SignedOut)
        private set

    /** Yang baru di versi-versi yang baru dipasang, selama dialognya terbuka. */
    var news by mutableStateOf<List<News>?>(null)
        private set

    /** Dialog playlist yang sedang terbuka. */
    var asking by mutableStateOf<Ask?>(null)
        private set

    /** Keterangan singkat, misalnya setelah lagu masuk antrean. Hilang sendiri. */
    var notice by mutableStateOf<String?>(null)
        private set
    private var noticeJob: Job? = null

    /** Saran pencarian YouTube Music: teks yang dimintai saran dan sarannya. */
    var suggestions by mutableStateOf<Pair<String, List<String>>?>(null)
        private set
    private var suggestJob: Job? = null

    /** Bertambah tiap radio diminta atau lagu lain dipilih, supaya radio yang datang terlambat dilewati. */
    private var radioToken = 0

    /** Bertambah tiap sesi akun berganti, supaya jawaban untuk sesi lama dilewati. */
    private var generation = 0
    private var checkups = Checkups()

    /** Akunnya ditanyakan lagi nanti. */
    private var askAgain: Job? = null

    /** Kuki sesi yang diperbarui YouTube dan belum disimpan. */
    private var renewed: List<Pair<String, String>>? = null
    private var renewedJob: Job? = null

    /** Ada selama WebView mungkin masih menyimpan kuki halaman masuk. */
    private val webMark = File(app.noBackupFilesDir, "halaman-masuk")
    private var searchId = 0

    init {
        hub.connect()
        // Sambungan mesin, lalu sambungan pemutar. Kalau gagal, lagu pertama menyambung sendiri.
        viewModelScope.launch {
            if (outcome { Repo.warmUp() }.getOrDefault(false)) withContext(Dispatchers.IO) { Net.warmUp() }
        }
        viewModelScope.launch {
            restoreAccount()
            loadHome()
        }
        // Lagu offline yang belum sempat tersimpan dilanjutkan sesudah lagu pertama mendapat jaringannya.
        offline.start(OFFLINE_AFTER_MS)
        viewModelScope.launch { offline.notes.collect(::notify) }
        viewModelScope.launch {
            combine(store.settings, choosingTheme, hub.state) { settings, choosing, play ->
                play.song?.thumb.takeIf { choosing || settings.theme == COVER_THEME }
            }.distinctUntilChanged().collectLatest { thumb ->
                if (thumb != null) coverColors.of(thumb)?.let { coverColor = it }
            }
        }
        viewModelScope.launch { tellNews() }
        // Versi baru yang sudah pernah ditemukan langsung diberitahukan lagi.
        val settings = store.settings.value
        val found = settings.updateFound
        if (settings.checkUpdates && found != null) {
            viewModelScope.launch {
                val newer = withContext(Dispatchers.IO) { runCatching { Repo.isNewer(found) }.getOrDefault(false) }
                if (newer && update == UpdateUi.Unknown) update = UpdateUi.Newer(found)
            }
        }
        // Masuk yang terputus karena aplikasinya berakhir, dan tidak dilanjutkan. Ditunda, supaya WebView
        // tidak memperlambat pembukaan aplikasinya.
        if (signInPage == null && webMark.exists()) {
            viewModelScope.launch {
                delay(LEFTOVER_WAIT_MS)
                if (signInPage == null) endWebSession()
            }
        }
    }

    override fun onCleared() {
        hub.release()
    }

    /** Hasil [block], termasuk kalau gagal. */
    private suspend fun <T> outcome(block: suspend () -> T): Result<T> = try {
        Result.success(block())
    } catch (error: CancellationException) {
        throw error
    } catch (error: Exception) {
        Result.failure(error)
    }

    private suspend fun <T> attempt(block: suspend () -> T): Load<T> = outcome(block).fold({ Load.Ready(it) }, ::failed)

    // Perpindahan halaman.

    fun selectTab(tab: Tab) {
        if (stack == listOf(Screen.Root(tab))) tapped++
        stack = listOf(Screen.Root(tab))
        if (tab == Tab.JELAJAHI && (explore == null || explore is Load.Failed)) loadExplore()
    }

    fun openLink(link: Link) {
        push(Screen.OfPage(link.kind, link.id, link.title))
        ensurePage(link.kind, link.id)
    }

    fun openPlaying() {
        if (screen != Screen.Playing) push(Screen.Playing)
    }

    fun openMood(mood: Mood) {
        push(Screen.OfMood(mood))
        ensureMood(mood)
    }

    fun openSettings() {
        if (screen !is Screen.Settings) push(Screen.Settings(null))
    }

    /** Membuka sebuah bagian Pengaturan. Dari bagian lain, bagian itu menggantikannya. */
    fun openSection(section: Section) {
        val below = stack.dropLastWhile { it is Screen.Settings && it.section != null }
        stack = if (below.lastOrNull() is Screen.Settings) {
            below + Screen.Settings(section)
        } else {
            below + Screen.Settings(null) + Screen.Settings(section)
        }
    }

    /** Menutup Pengaturan, dari bagian mana pun. */
    fun closeSettings() {
        stack = stack.dropLastWhile { it is Screen.Settings }.ifEmpty { listOf(Screen.Root(Tab.BERANDA)) }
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
        // Jawaban untuk permintaan sebelumnya tidak dipakai lagi.
        homeJob?.cancel()
        homeJob = viewModelScope.launch {
            home = attempt { Repo.home(store.settings.value.homeMusic) }
            keepAccount()
            prepareLastSong()
        }
    }

    /** Mengganti musik yang didahulukan di beranda. */
    fun chooseHomeMusic(music: HomeMusic) {
        if (music == store.settings.value.homeMusic) return
        store.update { it.copy(homeMusic = music) }
        loadHome()
    }

    /**
     * Mencari alamat lagu sesi terakhir, supaya tombol putar lebih cepat berbunyi. Dikerjakan setelah
     * berandanya datang, jadi tidak berebut jaringan. Lagunya sendiri belum diunduh.
     */
    private fun prepareLastSong() {
        val now = hub.state.value
        val song = now.song ?: return
        if (!now.playing && !now.loading && !offline.has(song.id)) viewModelScope.launch(Dispatchers.IO) { Streams.prepare(song.id) }
    }

    fun loadExplore() {
        explore = Load.Loading
        val asked = generation
        viewModelScope.launch {
            val found = attempt { Repo.explore() }
            if (asked == generation) explore = found
            keepAccount()
        }
    }

    /** Memuat halaman sebuah suasana kalau belum ada atau tadi gagal. */
    fun ensureMood(mood: Mood) {
        val now = moods[mood]
        if (now == null || now is Load.Failed) loadMood(mood)
    }

    fun loadMood(mood: Mood) {
        if (moods.size >= MOODS_KEPT) {
            val open = stack.filterIsInstance<Screen.OfMood>().map { it.mood }
            moods.keys.filter { it !in open }.forEach { moods.remove(it) }
        }
        moods[mood] = Load.Loading
        val asked = generation
        viewModelScope.launch {
            val found = attempt { Repo.mood(mood) }
            if (asked == generation) moods[mood] = found
            keepAccount()
        }
    }

    /** Isi kolom cari berubah. Saran untuk teks itu diminta setelah pengetikan berhenti sebentar. */
    fun typed(text: String) {
        query = text
        val trimmed = text.trim()
        suggestJob?.cancel()
        if (trimmed.isEmpty() || suggestions?.first == trimmed) return
        suggestJob = viewModelScope.launch {
            delay(SUGGEST_WAIT_MS)
            // Saran yang gagal dimuat tidak perlu diberitahukan: kolom cari tetap bisa dipakai.
            val found = try {
                Repo.suggest(trimmed)
            } catch (error: CancellationException) {
                throw error
            } catch (error: Exception) {
                emptyList()
            }
            if (query.trim() == trimmed) suggestions = trimmed to found
        }
    }

    fun clearSearches() = store.clearSearches()

    fun runSearch(text: String) {
        val trimmed = text.trim()
        if (trimmed.isEmpty()) return
        query = trimmed
        store.searched(trimmed)
        val id = ++searchId
        search = SearchUi(id, trimmed)
        viewModelScope.launch {
            val songs = attempt { Repo.searchSongs(trimmed) }
            updateSearch(id) { it.copy(songs = songs) }
            keepAccount()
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
            keepAccount()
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
        radioToken++
        val ready = pages[pageKey(link.kind, link.id)] as? Load.Ready
        val start: (Page) -> Unit = { page -> if (shuffle) hub.playShuffled(page.songs) else hub.play(page.songs, 0) }
        if (ready != null) start(ready.value) else loadPage(link.kind, link.id, start)
    }

    // Antrean, radio, dan timer tidur.

    fun play(songs: List<Song>, index: Int) {
        radioToken++
        hub.play(songs, index)
    }

    fun jumpTo(position: Int) {
        radioToken++
        hub.jumpTo(position)
    }

    fun playNext(song: Song) {
        val now = hub.state.value
        hub.playNext(song)
        when {
            now.queue.isEmpty() -> {}
            now.song?.id == song.id -> notify("Lagu ini sedang diputar.")
            else -> notify("Lagu ini diputar sesudah lagu yang sekarang.")
        }
    }

    fun enqueue(song: Song) {
        val now = hub.state.value
        val queued = now.queue.any { it.id == song.id }
        hub.enqueue(song)
        when {
            queued -> notify("Lagu ini sudah ada di antrean.")
            now.queue.isNotEmpty() -> notify("Lagu ditambahkan di akhir antrean.")
        }
    }

    fun moveInQueue(from: Int, to: Int) = hub.move(from, to)

    fun removeFromQueue(position: Int) = hub.removeAt(position)

    fun clearUpcoming() = hub.clearUpcoming()

    /** Memutar lagu [song], lalu lagu-lagu serupa dari radio YouTube Music. */
    fun startRadio(song: Song) {
        val token = ++radioToken
        notify("Memuat radio lagu ini.")
        viewModelScope.launch {
            val found = attempt { Repo.radio(song.id) }
            if (token != radioToken) return@launch
            if (found is Load.Ready) {
                notice = null
                hub.play(radioQueue(song, found.value), 0)
            } else {
                notify("Radio lagu ini tidak bisa dimuat. Coba lagi sebentar lagi.")
            }
        }
    }

    /** Membuka halaman penyanyi atau album yang disebut di sebuah lagu. */
    fun openNamed(kind: Kind, named: Named) {
        val id = named.id ?: return
        openLink(Link(kind, id, named.name, "", null))
    }

    fun copyLink(song: Song) {
        val clipboard = getApplication<Application>().getSystemService(ClipboardManager::class.java) ?: return
        clipboard.setPrimaryClip(ClipData.newPlainText("Tautan lagu", songLink(song.id)))
        // Android 13 ke atas biasanya menampilkan sendiri apa yang disalin, tetapi tidak semua HP
        // melakukannya (emulator MuMu tidak), jadi keterangannya tetap ditampilkan.
        notify("Tautan lagu disalin.")
    }

    /** Timer tidur: [minutes] lebih dari nol, [QueueCommands.END_OF_SONG], atau nol untuk mematikannya. */
    fun setSleep(minutes: Int) {
        hub.setSleep(minutes)
        notify(
            when {
                minutes == QueueCommands.END_OF_SONG -> "Musik berhenti di akhir lagu ini."
                minutes <= 0 -> "Timer tidur dimatikan."
                minutes % 60 == 0 -> "Musik berhenti dalam ${minutes / 60} jam."
                else -> "Musik berhenti dalam $minutes menit."
            },
        )
    }

    fun notify(text: String) {
        notice = text
        noticeJob?.cancel()
        noticeJob = viewModelScope.launch {
            delay(maxOf(NOTICE_SHOWN_MS, text.length * NOTICE_LETTER_MS))
            notice = null
        }
    }

    // Lirik.

    fun needLyrics(song: Song, lengthMs: Long) {
        if (lyrics.containsKey(song.id)) return
        if (lyrics.size >= 40) lyrics.clear()
        lyrics[song.id] = Load.Loading
        val length = lengthMs.takeIf { it > 0 } ?: song.duration?.let { it * 1000L }
        viewModelScope.launch {
            lyrics[song.id] = attempt { withContext(Dispatchers.IO) { offline.lyrics(song.id) } ?: Repo.lyrics(song, length) }
        }
    }

    fun retryLyrics(song: Song) {
        lyrics.remove(song.id)
    }

    fun needRelated(song: Song) {
        if (related.containsKey(song.id)) return
        if (related.size >= RELATED_KEPT) related.clear()
        related[song.id] = Load.Loading
        val asked = generation
        viewModelScope.launch {
            val found = attempt { Repo.related(song.id) }
            if (asked == generation) related[song.id] = found
            keepAccount()
        }
    }

    fun retryRelated(song: Song) {
        related.remove(song.id)
    }

    /** Terjemahan lirik [song] ke bahasa yang dipilih, kalau sudah pernah diminta. */
    fun translation(song: Song, to: String): Load<Translation>? = translations[song.id to to]

    fun needTranslation(song: Song, words: Lyrics, to: String) {
        val key = song.id to to
        if (translations.containsKey(key)) return
        if (translations.size >= 40) translations.clear()
        translations[key] = Load.Loading
        viewModelScope.launch {
            translations[key] = translated { Repo.translate(words.lines.map { it.text }, to) }
        }
    }

    fun needLatin(song: Song, words: Lyrics) {
        if (latin.containsKey(song.id)) return
        if (latin.size >= 40) latin.clear()
        latin[song.id] = Load.Loading
        viewModelScope.launch { latin[song.id] = translated { Repo.latin(words.lines.map { it.text }) } }
    }

    private suspend fun <T> translated(block: suspend () -> T): Load<T> = try {
        Load.Ready(block())
    } catch (error: CancellationException) {
        throw error
    } catch (error: Exception) {
        untranslated(error)
    }

    /** Terjemahan dan bacaan yang tadi gagal diminta lagi saat liriknya tampil. */
    fun retryTranslation() {
        translations.keys.filter { translations[it] is Load.Failed }.forEach { translations.remove(it) }
        latin.keys.filter { latin[it] is Load.Failed }.forEach { latin.remove(it) }
    }

    fun shiftLyrics(song: Song, change: Int) {
        val next = if (change == 0) 0 else (lyricShift[song.id] ?: 0) + change
        lyricShift[song.id] = next
    }

    // Versi baru.

    /**
     * Mencatat versi ini sebagai versi yang terakhir dibuka. Sesudah aplikasinya diperbarui, yang baru
     * ditampilkan sekali. Pemasangan baru tidak diceritakan apa-apa.
     */
    private suspend fun tellNews() {
        val seen = store.settings.value.seenVersion
        val untold = withContext(Dispatchers.IO) { runCatching { Repo.untold(seen, store.isNew) }.getOrNull() } ?: return
        store.update { it.copy(seenVersion = Repo.catalog.version) }
        news = untold.ifEmpty { null }
    }

    /** Menampilkan yang baru di versi ini. */
    fun showNews() {
        news = runCatching { Repo.news(null).take(1) }.getOrNull()?.ifEmpty { null }
    }

    fun closeNews() {
        news = null
    }

    /** Mencari versi baru di GitHub kalau terakhir dicari lebih dari sehari yang lalu. */
    fun checkUpdateIfDue() {
        val settings = store.settings.value
        val since = System.currentTimeMillis() / 1000 - settings.updateChecked
        if (settings.checkUpdates && since !in 0 until UPDATE_EVERY_SECONDS) checkUpdate()
    }

    fun checkUpdate() {
        if (update == UpdateUi.Checking) return
        // Versi baru yang sudah diketahui tetap ditampilkan selagi dicek.
        val known = update as? UpdateUi.Newer
        if (known == null) update = UpdateUi.Checking
        viewModelScope.launch {
            when (val found = attempt { Repo.latest() }) {
                is Load.Ready -> {
                    update = if (found.value.newer) UpdateUi.Newer(found.value.version) else UpdateUi.Latest
                    val now = System.currentTimeMillis() / 1000
                    store.update { it.copy(updateChecked = now, updateFound = found.value.version) }
                }
                else -> if (known == null) update = UpdateUi.Failed
            }
        }
    }

    // Koleksi dan pengaturan.

    fun toggleLike(song: Song) {
        store.toggleLike(song)
    }

    fun toggleSave(link: Link) {
        store.toggleSave(link)
    }

    /** Menyimpan [song] untuk didengar tanpa internet. */
    fun keepOffline(song: Song) {
        if (!offline.ask(song)) notify("Sudah $OFFLINE_LIMIT lagu offline. Hapus salah satu dulu.")
    }

    // Playlist buatan sendiri.

    fun openOwn(id: Long) = push(Screen.OfOwn(id))

    fun ask(ask: Ask) {
        // Belum ada playlist yang bisa dipilih, jadi langsung dibuat.
        asking = if (ask is Ask.Choose && store.playlists.value.list.isEmpty()) Ask.Create(ask.songs) else ask
    }

    fun closeAsk() {
        asking = null
    }

    /** Membuat playlist berisi [songs]. Playlist yang masih kosong langsung dibuka. */
    fun createPlaylist(name: String, songs: List<Song>) {
        asking = null
        val (next, id) = store.playlists.value.created(name, songs, System.currentTimeMillis()) ?: return
        val made = store.updatePlaylists { next }.get(id) ?: return
        if (made.songs.isEmpty()) openOwn(id) else notify(addedText(made.name, made.songs.size, made.songs.size))
    }

    fun renamePlaylist(id: Long, name: String) {
        asking = null
        store.updatePlaylists { it.renamed(id, name) }
    }

    fun deletePlaylist(id: Long) {
        asking = null
        val gone = store.playlists.value.get(id) ?: return
        stack = stack.filter { it != Screen.OfOwn(id) }.ifEmpty { listOf(Screen.Root(Tab.KOLEKSI)) }
        store.updatePlaylists { it.without(id) }
        notify("Playlist ${gone.name} dihapus.")
    }

    fun addToPlaylist(id: Long, songs: List<Song>) {
        asking = null
        val before = store.playlists.value.get(id) ?: return
        val after = store.updatePlaylists { it.added(id, songs) }.get(id) ?: return
        notify(addedText(after.name, after.songs.size - before.songs.size, songs.size))
    }

    fun removeFromPlaylist(id: Long, song: Song) {
        store.updatePlaylists { it.removed(id, song.id) }
    }

    /** Memindahkan lagu [songId] supaya menjadi lagu ke-[to] di playlistnya. */
    fun moveInPlaylist(id: Long, songId: String, to: Int) {
        store.updatePlaylists { it.moved(id, songId, to) }
    }

    // Akun Google.

    private suspend fun restoreAccount() {
        val saved = vault.load() ?: return
        if (saved.rejected) {
            account = AccountUi.Expired
        } else {
            // Kalau musiknya tetap berjalan setelah aplikasinya ditutup, mesin bisa memegang kuki yang
            // lebih baru daripada yang tersimpan.
            val newer = runCatching { Repo.sessionNews().cookies }.getOrNull()
            if (runCatching { Repo.setSession(newer ?: saved.cookies) }.isFailure) return
            account = AccountUi.SignedIn(saved.account, Load.Loading)
            newer?.let(::renew)
        }
        askAccount()
    }

    /** Memastikan sesinya masih dikenali YouTube, lalu memuat pustaka akunnya. */
    fun loadAccount() {
        val now = account as? AccountUi.SignedIn ?: return
        account = now.copy(library = Load.Loading)
        askAccount()
    }

    /**
     * Menanyakan akunnya ke YouTube: akun yang sedang dipakai dengan isi pustakanya, atau akun
     * tersimpan yang terakhir ditolak.
     */
    private fun askAccount() {
        val using = account is AccountUi.SignedIn
        if (!using && account != AccountUi.Expired) return
        askAgain?.cancel()
        checkups.asked()
        val asked = generation
        viewModelScope.launch {
            if (using) {
                val found = outcome { Repo.account() }
                val library = if (found.isSuccess) attempt { Repo.library() } else Load.Loading
                if (asked == generation) accountAnswered(found, library)
            } else {
                val found = vault.load()?.let { outcome { Repo.recognize(it.cookies) }.getOrNull() }
                if (asked != generation) return@launch
                if (found != null) useAccount(found) else askLater()
            }
        }
    }

    /** Jawaban YouTube tentang akun yang sedang dipakai, dan isi pustakanya. */
    private fun accountAnswered(answer: Result<Account>, library: Load<AccountLibrary>) {
        val now = account as? AccountUi.SignedIn ?: return
        answer.onSuccess { found ->
            // Pustaka yang sudah tampil tidak diganti jawaban yang gagal.
            val shown = if (library is Load.Failed && now.library is Load.Ready) now.library else library
            account = AccountUi.SignedIn(found, shown)
            if (found != now.account) viewModelScope.launch { vault.update { it.copy(account = found) } }
            if (checkups.recognized(SystemClock.elapsedRealtime())) reload()
            keepAccount()
        }.onFailure { error ->
            if ((error as? EngineError)?.signedOut == true) {
                sessionEnded()
            } else {
                if (now.library !is Load.Ready) account = now.copy(library = failed(error))
                askLater()
            }
        }
    }

    /** Akunnya tidak dikenali, atau YouTube tidak bisa dihubungi. Ditanyakan lagi nanti. */
    private fun askLater() {
        val wait = checkups.failed()
        askAgain?.cancel()
        askAgain = viewModelScope.launch {
            delay(wait)
            askAccount()
        }
    }

    /**
     * Menjaga sesi akun setelah sebuah permintaan: menyimpan kuki yang diperbarui YouTube, dan
     * menanyakan akunnya kalau ada jawaban yang meragukan.
     */
    private fun keepAccount() {
        if (account !is AccountUi.SignedIn) return
        val news = runCatching { Repo.sessionNews() }.getOrNull() ?: return
        news.cookies?.let(::renew)
        if (news.doubted && checkups.doubt(SystemClock.elapsedRealtime())) askAccount()
    }

    /** Kuki sesinya diperbarui YouTube. Disimpan paling sering sekali dalam [RENEW_EVERY_MS]. */
    private fun renew(cookies: List<Pair<String, String>>) {
        renewed = cookies
        if (renewedJob?.isActive == true) return
        renewedJob = viewModelScope.launch {
            delay(RENEW_EVERY_MS)
            saveRenewed()
        }
    }

    private fun saveRenewed() {
        val cookies = renewed ?: return
        renewed = null
        val asked = generation
        viewModelScope.launch {
            val saved = vault.update { it.copy(cookies = cookies) }
            // Yang gagal disimpan lagi bersama yang berikutnya.
            if (!saved && asked == generation && renewed == null) renewed = cookies
        }
    }

    /** Aplikasinya tidak tampil lagi, dan Android boleh mengakhirinya kapan saja. */
    fun hidden() {
        keepAccount()
        saveRenewed()
    }

    /** Mengganti sesi akun di mesin. Yang masih berjalan untuk sesi sebelumnya dilewati. */
    private fun changeSession(cookies: List<Pair<String, String>>?) {
        generation++
        askAgain?.cancel()
        renewedJob?.cancel()
        renewed = null
        checkups = Checkups()
        runCatching { Repo.setSession(cookies) }
    }

    /** Membuka halaman masuk Google. */
    fun startSignIn() {
        if (signInPage != null) return
        runCatching { webMark.createNewFile() }
        signInPage = ""
        push(Screen.Login)
    }

    /** Halaman masuknya sampai di [url]. */
    fun signInMoved(url: String) {
        if (signInPage != null) signInPage = url
    }

    /**
     * WebView halaman masuk sudah dilepas. Kuki Google-nya dihapus kalau masuknya berakhir atau pengguna
     * menutup aplikasinya ([leaving]). Selain itu Android yang menutup layarnya, dan masuknya dilanjutkan
     * begitu pengguna kembali.
     */
    fun signInReleased(leaving: Boolean) {
        if (signInPage == null || leaving) endWebSession()
    }

    private fun endWebSession() {
        forgetWebSession()
        webMark.delete()
    }

    /** Kuki dari halaman masuk Google. */
    fun signedIn(cookies: List<Pair<String, String>>) {
        if (signInPage == null) return
        stack = stack.filter { it != Screen.Login }.ifEmpty { listOf(Screen.Root(Tab.KOLEKSI)) }
        changeSession(null)
        account = AccountUi.Checking
        val asked = generation
        viewModelScope.launch {
            // Disimpan sebelum ditanyakan, supaya tidak hilang kalau aplikasinya berakhir selagi menunggu
            // jawabannya.
            val saved = SavedAccount(cookies, UNNAMED)
            val stored = vault.save(saved)
            val found = outcome { Repo.recognize(cookies) }
            if (asked != generation) return@launch
            found.onSuccess {
                useAccount(it)
                notify(
                    if (stored) {
                        "Masuk sebagai ${it.account.name}."
                    } else {
                        "Masuk sebagai ${it.account.name}, tetapi akunnya tidak bisa disimpan di HP ini. Anda perlu masuk lagi setelah aplikasi ditutup."
                    },
                )
            }.onFailure { error ->
                if ((error as? EngineError)?.signedOut == true) {
                    vault.clear()
                    account = AccountUi.Failed("Google menerima masuknya, tetapi YouTube Music tidak mengenali sesinya.")
                } else {
                    // Masuknya sudah selesai. Namanya menyusul begitu YouTube bisa dihubungi.
                    useAccount(saved)
                    notify("Masuk berhasil, tetapi YouTube Music belum bisa dihubungi.")
                }
            }
        }
    }

    /** Memakai sesi yang baru didapat atau yang dikenali lagi, dan menyimpannya. */
    private fun useAccount(saved: SavedAccount) {
        changeSession(saved.cookies)
        account = AccountUi.SignedIn(saved.account, Load.Loading)
        viewModelScope.launch { vault.save(saved.copy(rejected = false)) }
        reload()
        askAccount()
    }

    fun signOut() {
        changeSession(null)
        account = AccountUi.SignedOut
        viewModelScope.launch { vault.clear() }
        reload()
    }

    /**
     * YouTube tidak mengenali sesi akunnya lagi: sesinya dilepas, dan pengguna diminta masuk lagi.
     * Sesinya tetap disimpan, karena penolakannya bisa sementara. Kalau nanti dikenali lagi, akunnya
     * dipakai lagi.
     */
    private fun sessionEnded() {
        saveRenewed()
        changeSession(null)
        account = AccountUi.Expired
        viewModelScope.launch { vault.update { it.copy(rejected = true) } }
        reload()
        askLater()
        notify("Sesi akun Google berakhir. Masuk lagi di Pengaturan.")
    }

    /** Beranda dan halaman dimuat ulang, karena isinya bergantung pada akun. */
    private fun reload() {
        pages.clear()
        moods.clear()
        related.clear()
        explore = null
        loadHome()
        if (tab == Tab.JELAJAHI) loadExplore()
        when (val now = stack.lastOrNull { it !is Screen.Settings }) {
            is Screen.OfPage -> loadPage(now.kind, now.id)
            is Screen.OfMood -> loadMood(now.mood)
            else -> {}
        }
    }

    companion object {
        /** Saran pencarian diminta setelah pengetikan berhenti selama ini. */
        private const val SUGGEST_WAIT_MS = 180L

        /** Lama keterangan singkat tampil, dan lama untuk tiap hurufnya kalau panjang. */
        private const val NOTICE_SHOWN_MS = 2600L
        private const val NOTICE_LETTER_MS = 60L

        /** Lagu offline yang belum sempat tersimpan dilanjutkan sesudah aplikasinya terbuka selama ini. */
        private const val OFFLINE_AFTER_MS = 10_000L

        /** Halaman suasana yang disimpan. */
        private const val MOODS_KEPT = 12

        /** Lagu yang isi halaman Terkait-nya disimpan. */
        private const val RELATED_KEPT = 24

        /** Nama akun sebelum YouTube Music memberi tahu namanya. */
        private val UNNAMED = Account("Akun Google", null, null)

        /** Tempat alamat halaman masuk di keadaan yang disimpan Android. */
        private const val SIGN_IN_PAGE = "halaman masuk"

        /** Kuki sesi yang diperbarui YouTube disimpan paling sering sekali dalam selang ini. */
        private const val RENEW_EVERY_MS = 60_000L

        /** Sisa halaman masuk dari pembukaan sebelumnya dihapus setelah selama ini. */
        private const val LEFTOVER_WAIT_MS = 5_000L

        /** Versi baru dicari sesering ini. */
        private const val UPDATE_EVERY_SECONDS = 24 * 60 * 60L
    }
}
