package site.bftx.musik

import android.net.Uri
import android.net.http.SslCertificate
import android.net.http.SslError
import android.os.Looper
import android.security.keystore.KeyGenParameterSpec
import android.webkit.CookieManager
import android.webkit.RenderProcessGoneDetail
import android.webkit.SslErrorHandler
import android.webkit.WebResourceRequest
import android.webkit.WebResourceResponse
import android.webkit.WebView
import androidx.lifecycle.SavedStateHandle
import androidx.media3.session.MediaSessionService
import java.io.File
import java.io.InputStream
import java.io.OutputStream
import java.security.Key
import java.security.KeyStoreSpi
import java.security.Provider
import java.security.SecureRandom
import java.security.Security
import java.security.UnrecoverableKeyException
import java.security.cert.Certificate
import java.security.spec.AlgorithmParameterSpec
import java.util.Collections
import java.util.Date
import java.util.Enumeration
import java.util.concurrent.TimeUnit
import javax.crypto.KeyGeneratorSpi
import javax.crypto.SecretKey
import javax.crypto.spec.SecretKeySpec
import kotlinx.coroutines.CoroutineStart
import kotlinx.coroutines.async
import kotlinx.coroutines.runBlocking
import org.json.JSONArray
import org.json.JSONObject
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.Shadows.shadowOf
import org.robolectric.annotation.Config
import org.robolectric.shadow.api.Shadow
import site.bftx.musik.data.Account
import site.bftx.musik.data.Json
import site.bftx.musik.data.SavedAccount
import site.bftx.musik.data.Vault
import site.bftx.musik.ui.AccountUi
import site.bftx.musik.ui.AppVm
import site.bftx.musik.ui.Load
import site.bftx.musik.ui.Screen
import site.bftx.musik.ui.SignInClient
import site.bftx.musik.ui.SignInListener

private const val GOOGLE = "https://accounts.google.com/v3/signin/challenge/pwd?TL=rekaan"
private const val SET_SID = "https://accounts.youtube.com/accounts/SetSID?ssdc=1"
private const val SIGN_IN = "https://www.youtube.com/signin?action_handle_signin=true"
private const val HOME = "https://www.youtube.com/?app=desktop"
private const val MUSIC = "https://music.youtube.com/"

private const val KEY = "SAPISID=kunci/abc"
private const val COMPLETE = "LOGIN_INFO=rekaan"

private val SESSION = listOf("SAPISID" to "kunci/abc", "LOGIN_INFO" to "rekaan")
private val ACCOUNT = Account("Nama Rekaan", "@rekaan", null)

/** Permintaan WebView untuk membuka [address]. */
internal fun request(address: String, main: Boolean = true) = object : WebResourceRequest {
    override fun getUrl(): Uri = Uri.parse(address)

    override fun isForMainFrame() = main

    override fun isRedirect() = true

    override fun hasGesture() = false

    override fun getMethod() = "GET"

    override fun getRequestHeaders(): Map<String, String> = emptyMap()
}

/** WebView yang prosesnya dihentikan Android. */
@Suppress("DEPRECATION")
internal fun gone() = object : RenderProcessGoneDetail() {
    override fun didCrash() = false

    override fun rendererPriorityAtExit() = 0
}

/**
 * Masuk dengan akun Google dan menjaga sesinya, tanpa HP, tanpa jaringan, dan tanpa akun. Jawaban
 * mesin, kuki, dan akunnya karangan.
 */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [35])
class MasukTest {
    private val app get() = RuntimeEnvironment.getApplication() as MusikApp
    private val file get() = File(app.filesDir, "akun.bin")

    /** Perintah yang sampai di mesin tiruan, dan jawabannya menurut nama perintahnya. */
    private val asked = Collections.synchronizedList(ArrayList<String>())
    private val answers = HashMap<String, (JSONObject) -> Any>()

    /** Kuki sesi yang dipakai mesin tiruan. */
    @Volatile
    private var session: List<Pair<String, String>>? = null

    @Before
    fun open() {
        Security.addProvider(FakeKeystore)
        FakeKeystore.secrets.clear()
        FakeKeystore.busy = 0
        shadowOf(app).declareActionUnbindable(MediaSessionService.SERVICE_INTERFACE)
        answers["set_session"] = { args ->
            session = args.optJSONArray("cookies")?.let(Json::cookies)
            JSONObject.NULL
        }
        answers["session_news"] = { news() }
        answers["warm_up"] = { JSONObject.NULL }
        answers["home"] = { JSONArray() }
        answers["account"] = { Json.accountJson(ACCOUNT) }
        answers["library"] = { JSONObject() }
        answers["recognize"] = { args -> JSONObject().put("cookies", args.getJSONArray("cookies")).put("account", Json.accountJson(ACCOUNT)) }
        engine = { method, args ->
            asked += method
            try {
                JSONObject().put("ok", answers.getValue(method)(JSONObject(args))).toString()
            } catch (error: EngineError) {
                JSONObject().put("error", JSONObject().put("kind", error.kind).put("message", error.message)).toString()
            }
        }
    }

    @After
    fun close() {
        engine = { method, args -> Native.call(method, args) }
        Security.removeProvider(FakeKeystore.name)
    }

    // Alur di halaman masuk.

    /** Halaman masuk tiruan dan yang dikabarkannya. */
    private inner class Page : SignInListener {
        val web = WebView(app)
        val client = SignInClient(this)
        val news = ArrayList<String>()
        var cookies: List<Pair<String, String>>? = null

        init {
            CookieManager.getInstance().removeAllCookies(null)
            settle()
        }

        override fun moved(url: String, canGoBack: Boolean) {
            news += "di $url"
        }

        override fun loaded() {
            news += "termuat"
        }

        override fun lost() {
            news += "gagal"
        }

        override fun gone() {
            news += "berhenti"
        }

        override fun signedIn(cookies: List<Pair<String, String>>) {
            check(this.cookies == null) { "selesai dua kali" }
            this.cookies = cookies
        }

        fun cookie(vararg values: String) = values.forEach { CookieManager.getInstance().setCookie(MUSIC, "$it; path=/") }

        /** Benar kalau pindah ke [url] ditahan. */
        fun stops(url: String, main: Boolean = true) = client.shouldOverrideUrlLoading(web, request(url, main))

        fun finished(url: String) {
            client.onPageStarted(web, url, null)
            client.onPageFinished(web, url)
        }

        @Suppress("DEPRECATION")
        fun certificateFails(url: String) {
            val handler = Shadow.newInstanceOf(SslErrorHandler::class.java)
            val certificate = SslCertificate("CN=rekaan", "CN=rekaan", Date(), Date())
            client.onReceivedSslError(web, handler, SslError(SslError.SSL_UNTRUSTED, certificate, url))
            assertTrue("halamannya tidak dibuka", shadowOf(handler).wasCancelCalled())
        }
    }

    private fun settle(ms: Long = 0) = shadowOf(Looper.getMainLooper()).idleFor(ms, TimeUnit.MILLISECONDS)

    @Test
    fun masuk_selesai_tanpa_membuka_youtube_music() {
        val page = Page()
        assertFalse(page.stops(GOOGLE))
        page.finished(GOOGLE)
        assertFalse(page.stops(SET_SID))
        page.cookie(KEY)
        // Halaman antara ini kadang tampil dulu. Kukinya belum lengkap.
        page.finished(SET_SID)
        assertFalse(page.stops(SIGN_IN))
        settle(10_000)
        assertNull("berhenti di tengah jalan", page.cookies)
        page.cookie(COMPLETE)
        assertTrue("YouTube Music tidak dibuka", page.stops(MUSIC))
        assertEquals(SESSION.toSet(), page.cookies?.toSet())
        assertTrue("setelah selesai tidak ke mana-mana lagi", page.stops(GOOGLE))
        page.finished(MUSIC)
    }

    @Test
    fun kuki_yang_belum_lengkap_ditunggu_di_youtube_music() {
        val page = Page()
        page.cookie(KEY)
        assertFalse("YouTube Music dibuka supaya melengkapinya", page.stops(MUSIC))
        page.finished(MUSIC)
        settle(1_200)
        assertNull(page.cookies)
        page.cookie(COMPLETE)
        settle(600)
        assertEquals(SESSION.toSet(), page.cookies?.toSet())

        // Yang tidak pernah lengkap dicoba dengan yang ada.
        val other = Page()
        other.cookie(KEY)
        assertFalse(other.stops(MUSIC))
        other.finished(MUSIC)
        settle(5_000)
        assertNull(other.cookies)
        settle(1_000)
        assertEquals(listOf("SAPISID" to "kunci/abc"), other.cookies)
    }

    @Test
    fun yang_belum_masuk_bisa_masuk_dari_youtube_music() {
        val page = Page()
        assertFalse(page.stops(MUSIC))
        page.finished(MUSIC)
        settle(30_000)
        assertNull(page.cookies)
        assertFalse(page.stops(GOOGLE))
        page.finished(GOOGLE)
        page.cookie(KEY, COMPLETE)
        assertTrue(page.stops(MUSIC))
        assertNotNull(page.cookies)
    }

    @Test
    fun beranda_youtube_diteruskan() {
        val page = Page()
        page.finished(HOME)
        settle(10_000)
        assertNull("belum masuk, jadi tidak diteruskan", shadowOf(page.web).lastLoadedUrl)
        page.cookie(KEY)
        page.finished(HOME)
        settle(2_900)
        assertNull(shadowOf(page.web).lastLoadedUrl)
        settle(200)
        assertEquals(MUSIC, shadowOf(page.web).lastLoadedUrl)

        val complete = Page()
        complete.cookie(KEY, COMPLETE)
        complete.finished(HOME)
        settle(3_100)
        assertNotNull(complete.cookies)
        assertNull("YouTube Music tidak perlu dibuka", shadowOf(complete.web).lastLoadedUrl)
    }

    @Test
    fun halaman_yang_gagal_dimuat_dicoba_lagi() {
        val page = Page()
        page.finished(GOOGLE)
        assertEquals(listOf("termuat"), page.news)
        page.news.clear()

        val broken = WebResourceResponse("text/html", "utf-8", 503, "Service Unavailable", emptyMap(), null)
        val missing = WebResourceResponse("text/html", "utf-8", 404, "Not Found", emptyMap(), null)
        page.client.onReceivedHttpError(page.web, request(SIGN_IN, main = false), broken)
        page.client.onReceivedHttpError(page.web, request(SIGN_IN), missing)
        assertEquals(emptyList<String>(), page.news)
        page.client.onReceivedHttpError(page.web, request(SIGN_IN), broken)
        // WebView mengabarkan halaman galatnya selesai dimuat.
        page.finished(SIGN_IN)
        page.finished(SIGN_IN)
        assertEquals(listOf("gagal"), page.news)

        page.client.retry(page.web)
        assertEquals(SIGN_IN, shadowOf(page.web).lastLoadedUrl)
        page.finished(SIGN_IN)
        assertEquals(listOf("gagal", "termuat"), page.news)
        page.news.clear()

        // Sertifikat yang salah, misalnya di Wi-Fi yang meminta login dulu.
        assertFalse(page.stops(SET_SID))
        page.certificateFails("https://www.gstatic.com/logo.png")
        assertEquals("hanya gambar di halamannya", emptyList<String>(), page.news)
        page.certificateFails(SET_SID)
        page.finished(SET_SID)
        assertEquals(listOf("gagal"), page.news)
        page.client.retry(page.web)
        assertEquals(SET_SID, shadowOf(page.web).lastLoadedUrl)
    }

    @Test
    fun tautan_ke_aplikasi_lain_dilewati_dan_proses_yang_berhenti_dikabarkan() {
        val page = Page()
        assertTrue(page.stops("intent://mail#Intent;scheme=https;package=com.google.android.gm;end"))
        assertFalse(page.stops("intent://mail#Intent;end", main = false))
        page.client.doUpdateVisitedHistory(page.web, GOOGLE, false)
        page.client.doUpdateVisitedHistory(page.web, "about:blank", false)
        assertTrue("aplikasinya tidak ikut ditutup", page.client.onRenderProcessGone(page.web, gone()))
        assertEquals(listOf("di $GOOGLE", "berhenti"), page.news)
    }

    // Sesi yang tersimpan.

    @Test
    fun sesi_yang_tidak_terbaca_tidak_dihapus() = runBlocking {
        val vault = Vault(file)
        assertNull(vault.load())
        assertTrue("belum ada yang perlu dikunci", FakeKeystore.secrets.isEmpty())
        val saved = SavedAccount(SESSION, ACCOUNT)
        assertTrue(vault.save(saved))
        assertEquals(saved, vault.load())
        assertFalse("berkasnya terenkripsi", "kunci/abc" in file.readText(Charsets.ISO_8859_1))

        FakeKeystore.busy = 2
        assertEquals("Keystore yang gagal sebentar dicoba lagi", saved, vault.load())
        FakeKeystore.busy = 99
        assertNull(vault.load())
        FakeKeystore.busy = 0
        assertEquals("berkasnya masih ada", saved, vault.load())

        val keys = HashMap(FakeKeystore.secrets)
        FakeKeystore.secrets.clear()
        assertNull(vault.load())
        assertTrue("membaca tidak membuat kunci baru", FakeKeystore.secrets.isEmpty())
        FakeKeystore.secrets.putAll(keys)
        assertEquals(saved, vault.load())
    }

    @Test
    fun keluar_menang_atas_simpanan_yang_belum_selesai() = runBlocking {
        val vault = Vault(file)
        vault.save(SavedAccount(SESSION, ACCOUNT))
        val works = listOf<suspend () -> Any>(
            { vault.update { it.copy(rejected = true) } },
            { vault.save(SavedAccount(SESSION, ACCOUNT)) },
            { vault.clear() },
            { vault.update { it.copy(cookies = emptyList()) } },
        ).map { async(start = CoroutineStart.UNDISPATCHED) { it() } }
        works.forEach { it.await() }
        assertNull(vault.load())
        assertFalse(file.exists())
    }

    // Akun di aplikasinya.

    private fun news(doubted: Boolean = false, cookies: List<Pair<String, String>>? = null): JSONObject =
        JSONObject().put("doubted", doubted).put("cookies", cookies?.let(Json::cookiesJson) ?: JSONObject.NULL)

    private fun stored(): SavedAccount? = runBlocking { Vault(file).load() }

    private fun store(saved: SavedAccount) = runBlocking { assertTrue(Vault(file).save(saved)) }

    private fun started(kept: SavedStateHandle = SavedStateHandle()) = AppVm(app, kept)

    /** Menjalankan utas tampilan sampai [ready]. */
    private fun until(what: String, ready: () -> Boolean) {
        val limit = System.nanoTime() + TimeUnit.SECONDS.toNanos(10)
        while (!ready()) {
            check(System.nanoTime() < limit) { "belum juga: $what, perintah: $asked" }
            settle()
            Thread.sleep(2)
        }
    }

    /** Menunggu semua yang sedang berjalan selesai. */
    private fun rest() = repeat(20) {
        settle()
        Thread.sleep(5)
    }

    private fun signedIn(vm: AppVm) = (vm.account as? AccountUi.SignedIn)?.takeIf { it.library is Load.Ready }

    private fun refuse(kind: String): (JSONObject) -> Any = { throw EngineError(kind, "rekaan") }

    @Test
    fun akun_disimpan_dan_dipakai_setelah_masuk() {
        val vm = started()
        vm.startSignIn()
        assertEquals(Screen.Login, vm.screen)
        val newest = SESSION + ("SIDCC" to "baru")
        answers["recognize"] = { JSONObject().put("cookies", Json.cookiesJson(newest)).put("account", Json.accountJson(ACCOUNT)) }
        vm.signedIn(SESSION)
        assertFalse("halaman masuknya tertutup", Screen.Login in vm.stack)
        assertEquals(AccountUi.Checking, vm.account)
        until("akunnya dipakai") { signedIn(vm) != null }
        assertEquals(ACCOUNT, signedIn(vm)?.account)
        assertEquals("Masuk sebagai Nama Rekaan.", vm.notice)
        assertEquals("kuki terbarunya yang dipakai", newest, session)
        rest()
        assertEquals(SavedAccount(newest, ACCOUNT), stored())

        val again = started()
        until("akunnya masih ada setelah dibuka lagi") { signedIn(again) != null }
        vm.signOut()
        rest()
        assertNull(session)
        assertNull(stored())
    }

    @Test
    fun sesi_baru_yang_tidak_dikenali_diberitahukan() {
        answers["recognize"] = refuse("signed_out")
        val vm = started()
        vm.startSignIn()
        vm.signedIn(SESSION)
        until("sebabnya tampil") { vm.account is AccountUi.Failed }
        rest()
        assertNull(stored())
    }

    @Test
    fun masuk_tanpa_sambungan_tetap_tersimpan() {
        answers["recognize"] = refuse("network")
        answers["account"] = refuse("network")
        val vm = started()
        vm.startSignIn()
        vm.signedIn(SESSION)
        until("sesinya dipakai") { vm.account is AccountUi.SignedIn }
        rest()
        assertEquals("Akun Google", stored()?.account?.name)
        answers["account"] = { Json.accountJson(ACCOUNT) }
        settle(31_000)
        until("namanya menyusul") { signedIn(vm)?.account == ACCOUNT }
        rest()
        assertEquals(SavedAccount(SESSION, ACCOUNT), stored())
    }

    @Test
    fun sesi_yang_ditolak_disimpan_dan_dicoba_lagi() {
        store(SavedAccount(SESSION, ACCOUNT))
        answers["account"] = refuse("signed_out")
        answers["recognize"] = refuse("signed_out")
        val vm = started()
        until("diminta masuk lagi") { vm.account == AccountUi.Expired }
        rest()
        assertNull("mesin tidak memakainya lagi", session)
        assertEquals("tidak dihapus", SavedAccount(SESSION, ACCOUNT, rejected = true), stored())

        settle(31_000)
        until("ditanyakan lagi") { "recognize" in asked }
        rest()
        assertEquals(AccountUi.Expired, vm.account)
        answers["recognize"] = { args -> JSONObject().put("cookies", args.getJSONArray("cookies")).put("account", Json.accountJson(ACCOUNT)) }
        answers["account"] = { Json.accountJson(ACCOUNT) }
        settle(5 * 60_000)
        until("dipakai lagi") { signedIn(vm) != null }
        rest()
        assertEquals(SavedAccount(SESSION, ACCOUNT), stored())
        assertEquals(SESSION, session)
    }

    @Test
    fun satu_jawaban_tanpa_akun_tidak_mengeluarkan_pengguna() {
        store(SavedAccount(SESSION, ACCOUNT))
        val vm = started()
        until("akunnya dipakai") { signedIn(vm) != null }
        rest()
        asked.clear()
        var doubts = 1
        answers["session_news"] = { news(doubted = doubts-- > 0) }
        vm.loadHome()
        until("akunnya ditanyakan") { "account" in asked }
        until("berandanya dimuat ulang") { asked.count { it == "home" } == 2 }
        rest()
        assertNotNull(signedIn(vm))
        assertEquals(1, asked.count { it == "account" })

        // Sambungan yang putus juga tidak.
        answers["account"] = refuse("network")
        answers["library"] = refuse("network")
        vm.loadAccount()
        until("pustakanya gagal dimuat") { (vm.account as? AccountUi.SignedIn)?.library is Load.Failed }
        rest()
        assertEquals(SavedAccount(SESSION, ACCOUNT), stored())
    }

    @Test
    fun kuki_yang_diperbarui_disimpan() {
        store(SavedAccount(SESSION, ACCOUNT))
        val vm = started()
        until("akunnya dipakai") { signedIn(vm) != null }
        rest()
        fun renewed(value: String) = SESSION + ("SIDCC" to value)
        var next: List<Pair<String, String>>? = renewed("satu")
        answers["session_news"] = { news(cookies = next).also { next = null } }
        vm.loadHome()
        until("berandanya termuat") { next == null }
        rest()
        assertEquals("disimpan sesekali saja", SESSION, stored()?.cookies)
        settle(61_000)
        rest()
        assertEquals(renewed("satu"), stored()?.cookies)

        // Aplikasi yang tidak tampil lagi bisa diakhiri kapan saja.
        next = renewed("dua")
        FakeKeystore.busy = 99
        vm.hidden()
        until("simpanannya gagal") { FakeKeystore.busy <= 96 }
        rest()
        FakeKeystore.busy = 0
        assertEquals(renewed("satu"), stored()?.cookies)
        vm.hidden()
        rest()
        assertEquals("yang gagal disimpan lagi", renewed("dua"), stored()?.cookies)
        next = renewed("tiga")
        vm.loadHome()
        until("berandanya termuat lagi") { next == null }
        vm.signOut()
        settle(61_000)
        rest()
        assertNull("tidak tersimpan lagi setelah keluar", stored())
    }

    @Test
    fun masuk_yang_terputus_dilanjutkan_atau_dibersihkan() {
        val kept = SavedStateHandle()
        val vm = started(kept)
        vm.startSignIn()
        vm.signInMoved(GOOGLE)
        CookieManager.getInstance().setCookie(MUSIC, "$KEY; path=/")

        // Android mengakhiri aplikasinya, lalu pengguna kembali.
        val back = started(kept)
        assertEquals(Screen.Login, back.screen)
        assertEquals(GOOGLE, back.signInPage)
        back.signInReleased(leaving = false)
        assertNotNull("kukinya masih dibutuhkan", CookieManager.getInstance().getCookie(MUSIC))

        // Pengguna membuka aplikasinya dari awal.
        val fresh = started()
        assertEquals(listOf(Screen.Root(site.bftx.musik.ui.Tab.BERANDA)), fresh.stack)
        settle(6_000)
        assertNull("sisa masuknya dihapus", CookieManager.getInstance().getCookie(MUSIC))
        assertFalse(File(app.noBackupFilesDir, "halaman-masuk").exists())
    }

    @Test
    fun menutup_halaman_masuk_menghapus_kuki_google() {
        val vm = started()
        vm.startSignIn()
        vm.signInMoved(GOOGLE)
        CookieManager.getInstance().setCookie(MUSIC, "$KEY; path=/")
        assertTrue(vm.back())
        vm.signInMoved(GOOGLE)
        assertNull("halaman yang sedang ditutup tidak dicatat lagi", vm.signInPage)
        vm.signInReleased(leaving = false)
        settle()
        assertNull(CookieManager.getInstance().getCookie(MUSIC))
        assertEquals(AccountUi.SignedOut, vm.account)
        vm.signedIn(SESSION)
        assertEquals("yang datang terlambat dilewati", AccountUi.SignedOut, vm.account)

        vm.startSignIn()
        CookieManager.getInstance().setCookie(MUSIC, "$KEY; path=/")
        vm.signInReleased(leaving = true)
        settle()
        assertNull("aplikasinya ditutup di tengah jalan", CookieManager.getInstance().getCookie(MUSIC))
    }
}

/** Android Keystore tiruan. Kuncinya hanya ada di memori uji ini. */
@Suppress("DEPRECATION")
internal object FakeKeystore : Provider("AndroidKeyStore", 1.0, "tiruan") {
    val secrets = HashMap<String, SecretKey>()

    /** Sekian permintaan berikutnya gagal, seperti Keystore yang sedang sibuk. */
    @Volatile
    var busy = 0

    init {
        put("KeyStore.AndroidKeyStore", FakeKeys::class.java.name)
        put("KeyGenerator.AES", FakeKeyMaker::class.java.name)
    }
}

class FakeKeyMaker : KeyGeneratorSpi() {
    private lateinit var alias: String

    override fun engineInit(random: SecureRandom?) = error("tanpa alias")

    override fun engineInit(size: Int, random: SecureRandom?) = error("tanpa alias")

    override fun engineInit(spec: AlgorithmParameterSpec, random: SecureRandom?) {
        alias = (spec as KeyGenParameterSpec).keystoreAlias
    }

    override fun engineGenerateKey(): SecretKey =
        SecretKeySpec(ByteArray(32).also { SecureRandom().nextBytes(it) }, "AES").also { FakeKeystore.secrets[alias] = it }
}

class FakeKeys : KeyStoreSpi() {
    override fun engineGetKey(alias: String, password: CharArray?): Key? {
        if (FakeKeystore.busy > 0) {
            FakeKeystore.busy--
            throw UnrecoverableKeyException("Keystore sedang sibuk")
        }
        return FakeKeystore.secrets[alias]
    }

    override fun engineLoad(stream: InputStream?, password: CharArray?) {}

    override fun engineGetCertificateChain(alias: String?): Array<Certificate>? = null

    override fun engineGetCertificate(alias: String?): Certificate? = null

    override fun engineGetCreationDate(alias: String?): Date? = null

    override fun engineSetKeyEntry(alias: String?, key: Key?, password: CharArray?, chain: Array<out Certificate>?) = error("tidak dipakai")

    override fun engineSetKeyEntry(alias: String?, key: ByteArray?, chain: Array<out Certificate>?) = error("tidak dipakai")

    override fun engineSetCertificateEntry(alias: String?, cert: Certificate?) = error("tidak dipakai")

    override fun engineDeleteEntry(alias: String?) = error("tidak dipakai")

    override fun engineAliases(): Enumeration<String> = Collections.enumeration(FakeKeystore.secrets.keys)

    override fun engineContainsAlias(alias: String?) = alias in FakeKeystore.secrets

    override fun engineSize() = FakeKeystore.secrets.size

    override fun engineIsKeyEntry(alias: String?) = engineContainsAlias(alias)

    override fun engineIsCertificateEntry(alias: String?) = false

    override fun engineGetCertificateAlias(cert: Certificate?): String? = null

    override fun engineStore(stream: OutputStream?, password: CharArray?) {}
}
