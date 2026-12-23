package site.bftx.musik.ui

import android.annotation.SuppressLint
import android.content.Context
import android.graphics.Bitmap
import android.net.Uri
import android.net.http.SslError
import android.os.Handler
import android.os.Looper
import android.view.View
import android.webkit.CookieManager
import android.webkit.RenderProcessGoneDetail
import android.webkit.SslErrorHandler
import android.webkit.WebResourceError
import android.webkit.WebResourceRequest
import android.webkit.WebResourceResponse
import android.webkit.WebStorage
import android.webkit.WebView
import android.webkit.WebViewClient
import androidx.activity.compose.BackHandler
import androidx.activity.compose.LocalActivity
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.systemBarsPadding
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import androidx.compose.ui.viewinterop.AndroidView
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LifecycleEventEffect
import kotlinx.coroutines.delay

// Alur masuknya sama dengan versi Windows, di crates/app/src/login.rs: setelah masuk, Google membuka
// youtube.com untuk memasang kukinya, lalu mengantar ke music.youtube.com. Di ujung itu kukinya dibaca
// dan halaman masuknya ditutup tanpa membuka YouTube Music, karena halaman YouTube Music yang terbuka
// langsung mengganti sebagian kuki sesinya. Kuki yang dibaca di tengah alurnya, atau sesaat setelah
// halaman itu terbuka, bisa tidak dikenali YouTube.

/** Halaman masuk Google. Alamatnya sama dengan tombol Masuk di music.youtube.com. */
private const val SIGN_IN_URL =
    "https://accounts.google.com/ServiceLogin?ltmpl=music&service=youtube&uilel=3&passive=true&continue=https%3A%2F%2Fwww.youtube.com%2Fsignin%3Faction_handle_signin%3Dtrue%26app%3Ddesktop%26hl%3Did%26next%3Dhttps%253A%252F%252Fmusic.youtube.com%252F&hl=id"

/** Ujung alur masuk. Kuki yang diambil adalah kuki yang dikirim ke sini. */
private const val MUSIC_URL = "https://music.youtube.com/"

/**
 * Kalau kuki sesinya belum lengkap di ujung alurnya, YouTube Music dibuka dan kukinya diperiksa lagi
 * sesering dan sebanyak ini.
 */
private const val LOOK_EVERY_MS = 500L
private const val LOOKS = 12

/** Beranda YouTube diteruskan ke YouTube Music setelah selama ini, supaya halamannya selesai memperbarui kukinya. */
private const val HOME_WAIT_MS = 3_000L

/** Jeda sebelum halaman yang gagal dimuat dicoba lagi. Sesudah itu tiap jeda yang terakhir. */
private val RETRY_WAITS_MS = longArrayOf(1_000, 2_000, 4_000, 8_000, 15_000)

/** WebView yang dihentikan Android dibuat ulang paling banyak sekian kali. */
private const val REPAIRS = 4

/** Halaman di alur masuk, menurut perannya. */
enum class Stop {
    /** Halaman masuk Google. */
    GOOGLE,

    /** Ujung alurnya. */
    MUSIC,

    /** Beranda YouTube. Google kadang berhenti di sini. */
    YOUTUBE_HOME,

    /**
     * Halaman lain: halaman antara yang meneruskan sendiri, pilihan kanal, atau pertanyaan lain dari
     * Google yang dijawab pengguna.
     */
    OTHER,
    ;

    companion object {
        fun of(url: String?): Stop {
            if (url == null || !url.startsWith("https://")) return OTHER
            val rest = url.removePrefix("https://")
            val host = rest.takeWhile { it !in "/?#" }
            val path = rest.drop(host.length).takeWhile { it !in "?#" }
            return when (host) {
                "accounts.google.com" -> GOOGLE
                "music.youtube.com" -> MUSIC
                "www.youtube.com", "m.youtube.com", "youtube.com" -> if (path == "" || path == "/") YOUTUBE_HOME else OTHER
                else -> OTHER
            }
        }
    }
}

/** Pasangan nama dan nilai dari isi header Cookie, misalnya `a=1; b=2`. */
fun parseCookies(header: String?): List<Pair<String, String>> = header.orEmpty().split(';').mapNotNull { part ->
    val at = part.indexOf('=')
    if (at <= 0) null else part.substring(0, at).trim() to part.substring(at + 1).trim()
}.filter { it.first.isNotEmpty() }

private fun List<Pair<String, String>>.has(name: String): Boolean = any { it.first == name && it.second.isNotEmpty() }

/** Benar kalau [cookies] memuat kuki untuk menandatangani permintaan, artinya penggunanya sudah masuk. */
fun isSignedIn(cookies: List<Pair<String, String>>): Boolean = cookies.has("SAPISID") || cookies.has("__Secure-3PAPISID")

/** Benar kalau alur masuknya sudah selesai sampai youtube.com. Sesi sebelum itu tidak dikenali YouTube Music. */
fun isComplete(cookies: List<Pair<String, String>>): Boolean = isSignedIn(cookies) && cookies.has("LOGIN_INFO")

/** Menghapus semua kuki dan data situs di WebView, termasuk sesi Google. */
fun forgetWebSession() {
    // Gagal kalau HP ini tidak punya WebView. Dalam keadaan itu tidak ada yang perlu dihapus.
    runCatching {
        CookieManager.getInstance().removeAllCookies(null)
        CookieManager.getInstance().flush()
        WebStorage.getInstance().deleteAllData()
    }
}

/** Kabar dari [SignInClient], semuanya di utas tampilan. */
interface SignInListener {
    /** Halaman yang tampil berganti menjadi [url]. */
    fun moved(url: String, canGoBack: Boolean)

    /** Sebuah halaman selesai dimuat. */
    fun loaded()

    /** Sebuah halaman gagal dimuat karena sambungan atau servernya. */
    fun lost()

    /** Proses yang menampilkan halamannya dihentikan Android. WebView-nya tidak bisa dipakai lagi. */
    fun gone()

    /** Masuknya selesai. */
    fun signedIn(cookies: List<Pair<String, String>>)
}

/** Mengikuti alur masuk Google di sebuah WebView. */
class SignInClient(private val listener: SignInListener) : WebViewClient() {
    /** YouTube Music boleh dibuka, karena kukinya belum lengkap saat Google mengantar ke sana. */
    private var open = false

    /** Pemeriksaan kuki sejak YouTube Music dibuka. */
    private var looks = 0

    /** Alamat yang sedang dimuat. */
    private var loading: String? = null

    /** Alamat yang gagal dimuat. Setelah gagal, halaman itu dikabarkan selesai juga. */
    private var failed: String? = null
    private var done = false

    /** Menjalankan yang dijadwalkan untuk halaman yang sekarang. */
    private val timer = Handler(Looper.getMainLooper())

    /** Membuka [url]. */
    fun load(view: WebView, url: String) {
        loading = url
        view.loadUrl(url)
    }

    override fun shouldOverrideUrlLoading(view: WebView, request: WebResourceRequest): Boolean {
        if (!request.isForMainFrame) return false
        if (done) return true
        val url = request.url.toString()
        // Tautan ke aplikasi lain, misalnya tombol untuk membuka Gmail. WebView tidak mengenalinya dan
        // akan mengganti halaman masuknya dengan halaman galat.
        if (!url.startsWith("https://") && !url.startsWith("http://")) return true
        loading = url
        return when (Stop.of(url)) {
            Stop.GOOGLE -> {
                open = false
                false
            }
            Stop.MUSIC -> !open && arrived()
            Stop.YOUTUBE_HOME, Stop.OTHER -> false
        }
    }

    override fun onPageStarted(view: WebView, url: String?, favicon: Bitmap?) {
        cancel()
        loading = url
        looks = 0
    }

    override fun doUpdateVisitedHistory(view: WebView, url: String?, isReload: Boolean) {
        if (!done && url != null && url.startsWith("https://")) listener.moved(url, view.canGoBack())
    }

    override fun onPageFinished(view: WebView, url: String?) {
        if (done || url?.substringBefore('#') == failed) return
        failed = null
        listener.loaded()
        when (Stop.of(url)) {
            Stop.MUSIC -> look()
            Stop.YOUTUBE_HOME -> if (isSignedIn(sessionCookies())) {
                later(HOME_WAIT_MS) { if (!arrived()) load(view, MUSIC_URL) }
            }
            Stop.GOOGLE, Stop.OTHER -> {}
        }
    }

    override fun onReceivedError(view: WebView, request: WebResourceRequest, error: WebResourceError) {
        if (request.isForMainFrame) fail(request.url.toString())
    }

    override fun onReceivedHttpError(view: WebView, request: WebResourceRequest, response: WebResourceResponse) {
        if (request.isForMainFrame && response.statusCode >= 500) fail(request.url.toString())
    }

    override fun onReceivedSslError(view: WebView, handler: SslErrorHandler, error: SslError) {
        handler.cancel()
        // Sertifikatnya berlaku untuk seluruh situs. Yang tidak sesitus hanya gambar atau skrip di halamannya.
        val page = loading ?: return
        if (Uri.parse(error.url).host == Uri.parse(page).host) fail(page)
    }

    override fun onRenderProcessGone(view: WebView, detail: RenderProcessGoneDetail): Boolean {
        cancel()
        if (!done) listener.gone()
        // Tanpa jawaban ini Android menutup seluruh aplikasinya.
        return true
    }

    /** Memuat lagi halaman yang tadi gagal. */
    fun retry(view: WebView) {
        val url = failed ?: return
        failed = null
        load(view, url)
    }

    /** Membatalkan yang masih dijadwalkan. */
    fun cancel() = timer.removeCallbacksAndMessages(null)

    private fun later(wait: Long, work: () -> Unit) {
        cancel()
        timer.postDelayed(work, wait)
    }

    private fun fail(url: String) {
        if (done) return
        cancel()
        failed = url.substringBefore('#')
        listener.lost()
    }

    private fun sessionCookies(): List<Pair<String, String>> =
        parseCookies(CookieManager.getInstance().getCookie(MUSIC_URL))

    /**
     * Google mengantar ke YouTube Music. Benar kalau kukinya sudah lengkap, jadi masuknya selesai dan
     * halamannya tidak dibuka. Kalau belum, YouTube Music dibuka supaya melengkapinya, atau supaya
     * pengguna yang belum masuk bisa masuk dari sana.
     */
    private fun arrived(): Boolean {
        val cookies = sessionCookies()
        if (isComplete(cookies)) {
            finish(cookies)
            return true
        }
        open = true
        return false
    }

    /** Memeriksa kuki sesinya selagi YouTube Music terbuka. */
    private fun look() {
        val cookies = sessionCookies()
        looks++
        when {
            isComplete(cookies) || (looks >= LOOKS && isSignedIn(cookies)) -> finish(cookies)
            // Selain itu penggunanya belum masuk, dan halamannya tetap terbuka.
            looks < LOOKS -> later(LOOK_EVERY_MS, ::look)
        }
    }

    private fun finish(cookies: List<Pair<String, String>>) {
        done = true
        listener.signedIn(cookies)
    }
}

/** Sebab halaman masuknya sedang tidak bisa dipakai. */
private sealed interface Trouble {
    /** Halamannya gagal dimuat dan sebentar lagi dicoba lagi. */
    class Lost : Trouble

    /** Halamannya sedang dimuat lagi atas permintaan pengguna. */
    data object Retrying : Trouble

    /** Prosesnya dihentikan Android berkali-kali. */
    data object Stopped : Trouble

    /** HP ini tidak punya WebView, atau WebView-nya dimatikan. */
    data object Missing : Trouble
}

/**
 * Halaman masuk Google di WebView. Setelah selesai, kuki untuk music.youtube.com diserahkan ke
 * [AppVm.signedIn] dan semua kuki WebView dihapus. BFTX Musik tidak pernah melihat kata sandi: yang
 * mengetik dan memeriksanya halaman Google sendiri.
 */
@Composable
fun LoginScreen(vm: AppVm) {
    val activity = LocalActivity.current
    // Berganti tiap WebView-nya dibuat ulang.
    var made by remember { mutableIntStateOf(0) }
    var web by remember { mutableStateOf<WebView?>(null) }
    var hasPrevious by remember { mutableStateOf(false) }
    var trouble by remember { mutableStateOf<Trouble?>(null) }
    // Halaman yang gagal dimuat dan WebView yang dihentikan sejak terakhir berhasil.
    var losses by remember { mutableIntStateOf(0) }
    var stops by remember { mutableIntStateOf(0) }
    val client = remember(made) {
        SignInClient(object : SignInListener {
            override fun moved(url: String, canGoBack: Boolean) {
                vm.signInMoved(url)
                hasPrevious = canGoBack
            }

            override fun loaded() {
                trouble = null
                losses = 0
            }

            override fun lost() {
                trouble = Trouble.Lost()
            }

            override fun gone() {
                val again = stops++ < REPAIRS
                trouble = if (again) null else Trouble.Stopped
                if (again) made++
            }

            override fun signedIn(cookies: List<Pair<String, String>>) = vm.signedIn(cookies)
        })
    }

    BackHandler(enabled = hasPrevious) { web?.goBack() }
    LaunchedEffect(trouble) {
        if (trouble !is Trouble.Lost) return@LaunchedEffect
        delay(RETRY_WAITS_MS[losses.coerceAtMost(RETRY_WAITS_MS.lastIndex)])
        losses++
        web?.let(client::retry)
    }
    // Android boleh mengakhiri aplikasinya selagi pengguna membuka aplikasi lain, misalnya untuk mengambil
    // kodenya. Kuki yang sudah tersimpan membuat masuknya bisa dilanjutkan.
    LifecycleEventEffect(Lifecycle.Event.ON_STOP) { if (web != null) CookieManager.getInstance().flush() }

    Column(Modifier.fillMaxSize().background(Warna.Latar).systemBarsPadding().imePadding()) {
        Row(Modifier.fillMaxWidth().padding(end = 16.dp), verticalAlignment = Alignment.CenterVertically) {
            IconButton(onClick = { vm.back() }) {
                Icon(Ikon.Tutup, contentDescription = "Tutup halaman masuk", tint = Warna.Kuat)
            }
            Text("Masuk dengan Google", style = Gaya.Utama)
        }
        Text(
            "Halaman di bawah ini halaman Google sendiri. Setelah selesai masuk, halaman ini tertutup sendiri.",
            style = Gaya.Kecil,
            modifier = Modifier.padding(start = 16.dp, end = 16.dp, bottom = 8.dp),
        )
        Box(Modifier.fillMaxSize()) {
            key(made) {
                AndroidView(
                    factory = { context ->
                        val page = signInPage(context, client, vm.signInPage.orEmpty())
                        web = page
                        if (page == null) trouble = Trouble.Missing
                        page ?: View(context)
                    },
                    onRelease = { view ->
                        if (view is WebView) {
                            client.cancel()
                            view.stopLoading()
                            view.destroy()
                        }
                        vm.signInReleased(leaving = activity?.isFinishing == true)
                    },
                    modifier = Modifier.fillMaxSize(),
                )
            }
            trouble?.let { now ->
                // Menutupi halaman galat bawaan WebView.
                Box(Modifier.fillMaxSize().background(Warna.Latar).holdTaps()) {
                    TroubleNote(now) {
                        if (now is Trouble.Lost) {
                            trouble = Trouble.Retrying
                            web?.let(client::retry)
                        } else {
                            trouble = null
                            stops = 0
                            made++
                        }
                    }
                }
            }
        }
    }
}

@Composable
private fun TroubleNote(trouble: Trouble, onRetry: () -> Unit) {
    val text = when (trouble) {
        Trouble.Retrying -> return Busy("Memuat halaman masuk")
        is Trouble.Lost -> "Halaman masuk tidak bisa dimuat. Periksa sambungan internet, lalu coba lagi."
        Trouble.Stopped ->
            "Android berkali-kali menghentikan halaman masuk, mungkin karena memori HP hampir penuh. Tutup aplikasi lain, lalu coba lagi."
        Trouble.Missing ->
            "Halaman masuk ditampilkan oleh Android System WebView, dan aplikasi itu tidak ada atau dimatikan di HP ini. Pasang atau aktifkan lewat Play Store, lalu coba lagi."
    }
    Note(text, action = "Coba lagi", onAction = onRetry)
}

/**
 * WebView yang membuka halaman masuk. [from] alamat terakhir dari masuk yang belum selesai, atau
 * kosong untuk mulai dari awal. Null kalau HP ini tidak punya WebView.
 */
@SuppressLint("SetJavaScriptEnabled")
private fun signInPage(context: Context, client: SignInClient, from: String): WebView? = runCatching {
    WebView(context).apply {
        settings.javaScriptEnabled = true
        settings.domStorageEnabled = true
        webViewClient = client
        val cookies = CookieManager.getInstance()
        cookies.setAcceptCookie(true)
        cookies.setAcceptThirdPartyCookies(this, true)
        // Yang baru dimulai dari keadaan bersih, tanpa sesi lama.
        if (from.isEmpty()) cookies.removeAllCookies { client.load(this, SIGN_IN_URL) } else client.load(this, from)
    }
}.getOrNull()
