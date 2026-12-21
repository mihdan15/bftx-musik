package site.bftx.musik.ui

import android.annotation.SuppressLint
import android.net.Uri
import android.webkit.CookieManager
import android.webkit.WebStorage
import android.webkit.WebView
import android.webkit.WebViewClient
import androidx.compose.foundation.background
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
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.unit.dp
import androidx.compose.ui.viewinterop.AndroidView

/** Halaman masuk Google, sama dengan tombol Masuk di music.youtube.com. */
private const val SIGN_IN_URL =
    "https://accounts.google.com/ServiceLogin?ltmpl=music&service=youtube&uilel=3&passive=true&continue=https%3A%2F%2Fwww.youtube.com%2Fsignin%3Faction_handle_signin%3Dtrue%26app%3Ddesktop%26hl%3Did%26next%3Dhttps%253A%252F%252Fmusic.youtube.com%252F&hl=id"

/** Alamat HTTPS di youtube.com atau subdomainnya. */
fun isYoutube(url: String?): Boolean {
    val uri = runCatching { Uri.parse(url) }.getOrNull() ?: return false
    val host = uri.host ?: return false
    return uri.scheme == "https" && (host == "youtube.com" || host.endsWith(".youtube.com"))
}

/** Pasangan nama dan nilai dari isi header Cookie, misalnya `a=1; b=2`. */
fun parseCookies(header: String?): List<Pair<String, String>> = header.orEmpty().split(';').mapNotNull { part ->
    val at = part.indexOf('=')
    if (at <= 0) null else part.substring(0, at).trim() to part.substring(at + 1).trim()
}.filter { it.first.isNotEmpty() }

/** Menghapus semua kuki dan data situs di WebView, termasuk sesi Google. */
fun forgetWebSession() {
    CookieManager.getInstance().removeAllCookies(null)
    CookieManager.getInstance().flush()
    WebStorage.getInstance().deleteAllData()
}

/**
 * Halaman masuk Google di WebView. Begitu alurnya sampai di youtube.com dan kuki SAPISID ada, kuki
 * untuk music.youtube.com diserahkan ke [onCookies], lalu semua kuki WebView dihapus. BFTX Musik
 * tidak pernah melihat kata sandi: yang mengetik dan memeriksanya halaman Google sendiri.
 */
@SuppressLint("SetJavaScriptEnabled")
@Composable
fun LoginScreen(onCookies: (List<Pair<String, String>>) -> Unit, onClose: () -> Unit) {
    Column(Modifier.fillMaxSize().background(Warna.Latar).systemBarsPadding().imePadding()) {
        Row(Modifier.fillMaxWidth().padding(end = 16.dp), verticalAlignment = Alignment.CenterVertically) {
            IconButton(onClick = onClose) {
                Icon(Ikon.Tutup, contentDescription = "Tutup halaman masuk", tint = Color.White)
            }
            Text("Masuk dengan Google", style = Gaya.Utama)
        }
        Text(
            "Halaman di bawah ini halaman Google sendiri. Setelah selesai masuk, halaman ini tertutup sendiri.",
            style = Gaya.Kecil,
            modifier = Modifier.padding(start = 16.dp, end = 16.dp, bottom = 8.dp),
        )
        AndroidView(
            factory = { context ->
                WebView(context).apply {
                    settings.javaScriptEnabled = true
                    settings.domStorageEnabled = true
                    val cookies = CookieManager.getInstance()
                    cookies.setAcceptCookie(true)
                    cookies.setAcceptThirdPartyCookies(this, true)
                    var done = false
                    webViewClient = object : WebViewClient() {
                        override fun onPageFinished(view: WebView, url: String?) {
                            if (done || !isYoutube(url)) return
                            val pairs = parseCookies(cookies.getCookie("https://music.youtube.com"))
                            val signed = pairs.any { (name, value) -> (name == "SAPISID" || name == "__Secure-3PAPISID") && value.isNotEmpty() }
                            if (signed) {
                                done = true
                                onCookies(pairs)
                            }
                        }
                    }
                    // Mulai dari keadaan bersih, tanpa sesi lama.
                    cookies.removeAllCookies { loadUrl(SIGN_IN_URL) }
                }
            },
            onRelease = { view ->
                view.stopLoading()
                view.destroy()
                forgetWebSession()
            },
            modifier = Modifier.fillMaxSize(),
        )
    }
}
