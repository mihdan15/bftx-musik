package site.bftx.musik

import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.HardwareRenderer
import android.graphics.Paint
import android.graphics.PixelFormat
import android.graphics.Rect
import android.graphics.RenderNode
import android.graphics.drawable.AdaptiveIconDrawable
import android.graphics.drawable.ColorDrawable
import android.media.ImageReader
import android.os.Bundle
import android.os.Looper
import android.os.SystemClock
import android.view.MotionEvent
import android.view.View
import android.view.ViewGroup
import android.view.WindowManager
import android.webkit.CookieManager
import android.webkit.WebResourceResponse
import android.webkit.WebView
import androidx.activity.compose.setContent
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.text.BasicText
import androidx.compose.material3.Icon
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.node.RootForTest
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.semantics.SemanticsNode
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.semantics.SemanticsPropertyKey
import androidx.compose.ui.semantics.getAllSemanticsNodes
import androidx.compose.ui.semantics.getOrNull
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.core.graphics.drawable.toBitmap
import androidx.lifecycle.ViewModelProvider
import androidx.media3.session.MediaSessionService
import coil.Coil
import coil.ImageLoader
import java.io.File
import java.time.Duration
import java.util.concurrent.TimeUnit
import kotlin.math.roundToInt
import kotlinx.coroutines.flow.MutableStateFlow
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.Robolectric
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.Shadows.shadowOf
import org.robolectric.android.controller.ActivityController
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode
import org.robolectric.shadows.ShadowChoreographer
import site.bftx.musik.data.Account
import site.bftx.musik.data.AccountLibrary
import site.bftx.musik.data.Card
import site.bftx.musik.data.Change
import site.bftx.musik.data.HomeMusic
import site.bftx.musik.data.News
import site.bftx.musik.data.Offline
import site.bftx.musik.data.OfflineList
import site.bftx.musik.data.OwnPlaylists
import site.bftx.musik.data.Settings
import site.bftx.musik.data.Song
import site.bftx.musik.data.moved
import site.bftx.musik.play.Hub
import site.bftx.musik.play.Moment
import site.bftx.musik.play.PlayState
import site.bftx.musik.ui.AccountUi
import site.bftx.musik.ui.AppVm
import site.bftx.musik.ui.Ask
import site.bftx.musik.ui.Ikon
import site.bftx.musik.ui.Load
import site.bftx.musik.ui.Screen
import site.bftx.musik.ui.SearchUi
import site.bftx.musik.ui.Section
import site.bftx.musik.ui.SignInClient
import site.bftx.musik.ui.Tab
import site.bftx.musik.ui.UpdateUi
import androidx.compose.ui.graphics.Color as ComposeColor

/**
 * Menggambar halaman aplikasi ke PNG tanpa emulator, untuk dilihat mata. Aplikasinya sungguhan
 * dengan mesin yang sama, isinya karangan dari [Contoh], dan tidak ada jaringan. Dijalankan dengan
 * `-Ppotret=<folder tujuan>`. `-PpotretHanya=3,5` menggambar adegan yang namanya berawalan itu saja.
 */
@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [35])
class PotretTest {
    private lateinit var controller: ActivityController<MainActivity>
    private lateinit var vm: AppVm
    private val shots = ArrayList<Pair<String, Bitmap>>()

    private class Scene(
        val name: String,
        val screen: String = PHONE,
        val scale: Float = 0.5f,
        val font: Float = 1f,
        val draw: PotretTest.() -> Unit,
    )

    private val scenes = listOf(
        Scene("1-beranda") { beranda() },
        Scene("2-cari") { cari() },
        Scene("3-diputar") { diputar() },
        Scene("4-diputar-lain") { diputarLain() },
        Scene("5-pengaturan") { pengaturan() },
        Scene("6-pengaturan-lain") { pengaturanLain() },
        Scene("7-pengaturan-cari") { pengaturanCari() },
        Scene("8-lebar", "w1000dp-h720dp-xhdpi", 0.4f) { lebar() },
        Scene("9-mendatar", "w860dp-h400dp-xhdpi", 0.45f) { mendatar() },
        Scene("10-koleksi") { koleksi() },
        Scene("11-ikon", scale = 1f) { ikon() },
        Scene("12-playlist") { playlist() },
        Scene("13-playlist-geser", scale = 0.4f) { playlistGeser() },
        Scene("14-playlist-dialog") { playlistDialog() },
        Scene("15-akun") { akun() },
        Scene("16-playlist-sempit", "w320dp-h640dp-xhdpi", 0.6f) { playlistSempit() },
        Scene("17-masuk") { masuk() },
        Scene("18-lirik-besar") { lirikBesar() },
        Scene("19-lirik-berjalan", scale = 0.36f) { lirikBerjalan() },
        Scene("20-lirik-mendatar", "w860dp-h400dp-xhdpi", 0.45f) { lirikMendatar() },
        Scene("21-halaman-digeser") { halamanDigeser() },
        Scene("22-diputar-sempit", "w320dp-h568dp-xhdpi", 0.6f) { diputarSempit() },
        Scene("23-tema-bergaya", scale = 0.36f) { temaBergaya() },
        Scene("24-diputar-huruf-besar", "w320dp-h640dp-xhdpi", 0.6f, font = 1.5f) { diputarSempit() },
        Scene("25-antrean-geser", scale = 0.45f) { antreanGeser() },
        Scene("26-antrean-acak", scale = 0.45f) { antreanAcak() },
        Scene("27-offline") { offline() },
        Scene("28-offline-sempit", "w360dp-h720dp-xhdpi", 0.6f) { offlineSempit() },
        Scene("29-yang-baru") { yangBaru() },
        Scene("30-yang-baru-sempit", "w320dp-h568dp-xhdpi", 0.6f, font = 1.3f) { yangBaru() },
        Scene("31-situs", scale = 1f) { situs() },
        Scene("32-terkait") { terkait() },
        Scene("33-terkait-sempit", "w320dp-h568dp-xhdpi", 0.6f, font = 1.3f) { terkait() },
        Scene("34-terkait-mendatar", "w860dp-h400dp-xhdpi", 0.45f) { terkait() },
    )

    /** Satu uji untuk semua adegan, karena jam gambar Compose hanya hidup selama satu uji. */
    @Test
    fun potret() {
        ShadowChoreographer.setPaused(true)
        ShadowChoreographer.setFrameDelay(Duration.ofMillis(16))
        val app = RuntimeEnvironment.getApplication()
        // Layanan pemutarnya tidak dijalankan di sini. Keadaan pemutar diisi langsung oleh tiap adegan.
        shadowOf(app).declareActionUnbindable(MediaSessionService.SERVICE_INTERFACE)
        Coil.setImageLoader(ImageLoader.Builder(app).components { add(SampulKarangan(app)) }.build())
        val wanted = System.getProperty("potretHanya")?.split(",")
        for (scene in scenes) {
            if (wanted != null && wanted.none { scene.name.startsWith("$it-") }) continue
            RuntimeEnvironment.setQualifiers(scene.screen)
            RuntimeEnvironment.setFontScale(scene.font)
            controller = Robolectric.buildActivity(MainActivity::class.java).setup()
            vm = ViewModelProvider(controller.get())[AppVm::class.java]
            settings { Settings() }
            vm.store.updatePlaylists { OwnPlaylists() }
            settle()
            put("home", Load.Ready(Contoh.shelves))
            scene.draw(this)
            save(scene.name, scene.scale)
            controller.pause().stop().destroy()
        }
    }

    /** Kanvas satu piksel, supaya bingkai yang tidak dilihat cepat digambar. */
    private val scrap = Canvas(Bitmap.createBitmap(1, 1, Bitmap.Config.ARGB_8888))

    /**
     * Menjalankan [ms] milidetik waktu aplikasi, dan memberi utas latar waktu untuk selesai. Compose
     * menata ulang isinya sewaktu digambar, jadi tiap bingkainya digambar.
     */
    private fun settle(ms: Int = 700) {
        val looper = shadowOf(Looper.getMainLooper())
        repeat(ms / 16) { frame ->
            looper.idleFor(16, TimeUnit.MILLISECONDS)
            windows().forEach { it.draw(scrap) }
            if (frame % 8 == 0) Thread.sleep(6)
        }
    }

    /** Menjalankan aplikasinya sampai [ready]. */
    private fun until(what: String, ready: () -> Boolean) {
        val limit = System.nanoTime() + TimeUnit.SECONDS.toNanos(20)
        while (!ready()) {
            check(System.nanoTime() < limit) { "belum juga: $what" }
            settle(48)
        }
    }

    /**
     * Mengisi keadaan yang hanya boleh diubah AppVm sendiri. Yang sedang dimuat ditunggu sampai
     * gagal, supaya contohnya tidak tertimpa pesan gagal itu.
     */
    private fun put(name: String, value: Any?) {
        val suffix = name.replaceFirstChar(Char::uppercase)
        val getter = AppVm::class.java.getMethod("get$suffix")
        until("$name selesai dimuat") { getter.invoke(vm) != Load.Loading }
        val setter = AppVm::class.java.declaredMethods.first { it.name == "set$suffix" && it.parameterCount == 1 }
        setter.isAccessible = true
        setter.invoke(vm, value)
    }

    private fun play(state: PlayState) {
        flow<Moment>("_moment").value = Moment(43_000, (state.song?.duration ?: 0) * 1000L)
        flow<PlayState>("_state").value = state
    }

    @Suppress("UNCHECKED_CAST")
    private fun <T> flow(name: String): MutableStateFlow<T> {
        val field = Hub::class.java.getDeclaredField(name)
        field.isAccessible = true
        return field.get(vm.hub) as MutableStateFlow<T>
    }

    private fun playing(index: Int = 4) = PlayState(
        song = Contoh.songs[index],
        index = index,
        queue = Contoh.songs,
        items = Contoh.songs.indices.toList(),
        playing = true,
        hasNext = true,
    )

    private fun settings(change: (Settings) -> Settings) = vm.store.update(change)

    /** Memajukan lagunya [ms] milidetik, bingkai demi bingkai. */
    private fun sing(ms: Int) = repeat(ms / 16) {
        val moment = flow<Moment>("_moment")
        moment.value = moment.value.copy(positionMs = moment.value.positionMs + 16)
        settle(16)
    }

    /** Memindahkan lagunya ke detik [second], lalu menunggu liriknya sampai di sana. */
    private fun seek(second: Double) {
        val moment = flow<Moment>("_moment")
        moment.value = moment.value.copy(positionMs = (second * 1000).toLong())
        settle(1_500)
    }

    private fun shot(name: String, wait: Boolean = true) {
        if (wait) settle()
        val page = controller.get().window.decorView
        shots += name to rendered(page.width, page.height) { canvas ->
            for (view in windows()) {
                val place = view.layoutParams as WindowManager.LayoutParams
                canvas.save()
                if (view !== page) canvas.translate(place.x.toFloat(), place.y.toFloat())
                view.draw(canvas)
                canvas.restore()
            }
        }
    }

    /**
     * Menggambar lewat jalur yang sama dengan layar HP. Kanvas biasa memotong lapisan tembus pandang yang
     * digeser, dan tidak bisa mengaburkan sampul di latar.
     */
    private fun rendered(width: Int, height: Int, draw: (Canvas) -> Unit): Bitmap {
        val node = RenderNode("potret").apply { setPosition(0, 0, width, height) }
        draw(node.beginRecording())
        node.endRecording()
        val reader = ImageReader.newInstance(width, height, PixelFormat.RGBA_8888, 1)
        val renderer = HardwareRenderer()
        try {
            renderer.setSurface(reader.surface)
            renderer.setContentRoot(node)
            renderer.createRenderRequest().setWaitForPresent(true).syncAndDraw()
            val image = checkNotNull(reader.acquireNextImage()) { "tidak ada gambarnya" }
            val plane = image.planes[0]
            val wide = Bitmap.createBitmap(plane.rowStride / plane.pixelStride, height, Bitmap.Config.ARGB_8888)
            wide.copyPixelsFromBuffer(plane.buffer)
            image.close()
            return if (wide.width == width) wide else Bitmap.createBitmap(wide, 0, 0, width, height)
        } finally {
            renderer.destroy()
            reader.close()
        }
    }

    /** Semua jendela aplikasi dari yang paling bawah: halamannya, lalu menu yang sedang terbuka. */
    @Suppress("UNCHECKED_CAST", "PrivateApi")
    private fun windows(): List<View> {
        val global = Class.forName("android.view.WindowManagerGlobal")
        val views = global.getDeclaredField("mViews").apply { isAccessible = true }
        return (views.get(global.getMethod("getInstance").invoke(null)) as List<View>).toList()
    }

    /** Menyusun semua potret yang terkumpul bersebelahan dalam satu gambar. */
    private fun save(file: String, scale: Float) {
        val gap = 16
        val head = 30
        val sizes = shots.map { (_, shot) -> (shot.width * scale).roundToInt() to (shot.height * scale).roundToInt() }
        val sheet = Bitmap.createBitmap(
            sizes.sumOf { it.first + gap } + gap,
            sizes.maxOf { it.second } + head + gap,
            Bitmap.Config.ARGB_8888,
        )
        val canvas = Canvas(sheet)
        canvas.drawColor(Color.rgb(120, 120, 120))
        val ink = Paint(Paint.ANTI_ALIAS_FLAG).apply {
            color = Color.WHITE
            textSize = 18f
        }
        val smooth = Paint(Paint.FILTER_BITMAP_FLAG)
        var left = gap
        shots.forEachIndexed { index, (name, shot) ->
            val (width, height) = sizes[index]
            canvas.drawText(name, left.toFloat(), 21f, ink)
            canvas.drawBitmap(shot, null, Rect(left, head, left + width, head + height), smooth)
            left += width + gap
        }
        val folder = File(System.getProperty("potret")!!)
        folder.mkdirs()
        File(folder, "$file.png").outputStream().use { sheet.compress(Bitmap.CompressFormat.PNG, 100, it) }
        shots.clear()
    }

    private fun beranda() {
        play(playing())
        shot("beranda")
        vm.selectTab(Tab.JELAJAHI)
        put("explore", Load.Ready(Contoh.explore))
        shot("jelajahi")
        val mood = Contoh.moods[3]
        vm.moods[mood] = Load.Ready(Contoh.shelves)
        vm.openMood(mood)
        shot("suasana")
        settings { it.copy(theme = "terang") }
        vm.selectTab(Tab.BERANDA)
        shot("beranda terang")
        settings { it.copy(theme = "malam") }
        put("home", Load.Ready(Contoh.mixed + Contoh.shelves))
        shot("beranda internasional")
    }

    /** Tiga halaman untuk README dan situs (`web/gambar/hp-*.jpg`). */
    private fun situs() {
        // Sampul albumnya sama dengan sampul lagunya, seperti di YouTube Music.
        val album = Contoh.albums.first()
        val covered = Card.OfLink(album.copy(thumb = Contoh.songs.first { it.album?.name == album.title && it.id == "contoh2" }.thumb))
        val shelves = Contoh.shelves.map { shelf -> shelf.copy(cards = shelf.cards.map { if (it == Card.OfLink(album)) covered else it }) }
        put("home", Load.Ready(shelves))
        play(playing())
        shot("beranda")
        openPlaying()
        shot("lagu")
        press("Lirik")
        shot("lirik")
    }

    private fun cari() {
        vm.selectTab(Tab.CARI)
        shot("cari kosong")
        vm.query = "senja"
        put(
            "search",
            SearchUi(
                1, "senja", Load.Ready(Contoh.songs), Load.Ready(Contoh.albums),
                Load.Ready(Contoh.artists), Load.Ready(Contoh.playlists),
            ),
        )
        shot("hasil cari")
        for (page in listOf(Contoh.albumPage, Contoh.artistPage)) {
            vm.pages[vm.pageKey(page.kind, page.id)] = Load.Ready(page)
            vm.openLink(page.link())
            shot("halaman ${page.kind.key}")
        }
    }

    private val song = Contoh.songs[4]

    /** Halaman Sedang diputar dengan lirik, terjemahan, dan bacaan karangan. */
    private fun openPlaying() {
        play(playing())
        vm.lyrics[song.id] = Load.Ready(Contoh.lyrics)
        vm.translations[song.id to "id"] = Load.Ready(Contoh.translation)
        vm.latin[song.id] = Load.Ready(Contoh.latin)
        vm.openPlaying()
        settle()
    }

    private fun diputar() {
        openPlaying()
        shot("sampul")
        press("Lirik")
        shot("lirik")
        settings { it.copy(translate = true, latin = true) }
        shot("lirik, latin, terjemahan")
        press("Antrean")
        shot("antrean")
    }

    private fun diputarLain() {
        settings { it.copy(theme = "terang", blurredBackdrop = false, translate = true, latin = true) }
        openPlaying()
        shot("tema terang")
        press("Lirik")
        shot("lirik tema terang")
        vm.translations[song.id to "id"] = Load.Failed(true, "Tidak bisa terhubung ke Google Terjemahan. Periksa sambungan internet, lalu coba lagi.")
        shot("terjemahan gagal")
        settings { it.copy(theme = "malam", blurredBackdrop = true, translate = false, latin = false) }
        vm.lyrics[song.id] = Load.Ready(Contoh.plain)
        shot("lirik tanpa waktu")
    }

    private fun lirikBesar() {
        openPlaying()
        press("Lirik")
        press("Besarkan lirik")
        val view = controller.get().window.decorView
        check(awake(view)) { "layarnya bisa mati sendiri" }
        shot("lirik besar")
        settings { it.copy(translate = true, latin = true, theme = "terang", blurredBackdrop = false) }
        shot("dengan terjemahan, tema terang")
        play(playing().copy(playing = false))
        settle()
        check(!awake(view)) { "layarnya tetap menyala walaupun dijeda" }
        settings { it.copy(translate = false, latin = false, theme = "malam", blurredBackdrop = true) }
        vm.lyrics[song.id] = Load.Ready(Contoh.plain)
        shot("lirik besar tanpa waktu")
        vm.lyrics[song.id] = Load.Ready(null)
        shot("lagu tanpa lirik")
        pressBack()
        check(vm.screen == Screen.Playing) { "tombol kembali menutup halamannya: ${vm.screen}" }
        find("Antrean", SemanticsActions.OnClick)
        vm.lyrics[song.id] = Load.Ready(Contoh.lyrics)
        settle()
        press("Besarkan lirik")
        press("Kecilkan lirik")
        find("Antrean", SemanticsActions.OnClick)
    }

    /** Halaman yang sedang dipilih di Sedang diputar. */
    private fun chosen(): String = nodes().first {
        it.config.getOrNull(SemanticsProperties.Role) == Role.Tab &&
            it.config.getOrNull(SemanticsProperties.Selected) == true &&
            names(it).any { name -> name in listOf("Lagu", "Lirik", "Antrean", "Terkait") }
    }.let { names(it).first() }

    /** Daftar yang terkait dengan lagunya, digulung sampai habis, lalu tanpa internet. */
    private fun terkait() {
        openPlaying()
        vm.related[song.id] = Load.Ready(Contoh.related)
        press("Terkait")
        val page = controller.get().window.decorView
        // Di layar mendatar daftarnya hanya di separuh kirinya.
        val along = page.width * if (page.width > page.height) 0.2f else 0.4f
        fun up(times: Int) = repeat(times) {
            val finger = Finger(along, page.height * 0.36f)
            finger.send(MotionEvent.ACTION_DOWN)
            finger.by(-page.height * 0.3f)
            finger.send(MotionEvent.ACTION_UP)
            settle(500)
        }
        // Judul bagian pertama ada di samping tombol tutup, dan diganti judul bagian yang tergulung ke sana.
        val shown = { title: String -> nodes().any { title in names(it) } }
        check(shown("Kamu mungkin juga suka")) { "judul bagian pertama tidak ada" }
        shot("terkait")
        up(2)
        shot("digulung")
        up(10)
        check(!shown("Kamu mungkin juga suka")) { "judul bagian pertama masih di atas" }
        shot("paling bawah")
        settings { it.copy(theme = "terang", blurredBackdrop = false) }
        shot("tema terang")
        vm.related[song.id] = Load.Failed(true, "")
        shot("tanpa internet")
    }

    /** Sampul, lirik, antrean, dan yang terkait digeser dengan sentuhan sungguhan. */
    private fun halamanDigeser() {
        openPlaying()
        val page = controller.get().window.decorView
        fun swipe(from: Float, distance: Float, steps: Int = 12, held: () -> Unit = {}) {
            val finger = Finger(page.width * from, page.height * 0.45f)
            finger.send(MotionEvent.ACTION_DOWN)
            finger.across(page.width * distance, steps)
            held()
            finger.send(MotionEvent.ACTION_UP)
            settle()
        }
        check(chosen() == "Lagu") { "mulai dari ${chosen()}" }
        swipe(0.8f, -0.45f) { shot("ditahan di tengah", wait = false) }
        check(chosen() == "Lirik") { "digeser sekali: ${chosen()}" }
        shot("dilepas")
        // Geser sedikit saja kembali ke tempatnya, dan geser ke atas menggulung liriknya.
        swipe(0.6f, -0.12f)
        check(chosen() == "Lirik") { "digeser sedikit: ${chosen()}" }
        val finger = Finger(page.width * 0.5f, page.height * 0.55f)
        finger.send(MotionEvent.ACTION_DOWN)
        finger.by(-page.height * 0.2f)
        finger.send(MotionEvent.ACTION_UP)
        check(chosen() == "Lirik") { "digulung: ${chosen()}" }
        // Sapuan cepat.
        swipe(0.7f, -0.3f, steps = 3)
        check(chosen() == "Antrean") { "disapu cepat: ${chosen()}" }
        shot("antrean")
        vm.related[song.id] = Load.Ready(Contoh.related)
        swipe(0.7f, -0.3f, steps = 3)
        check(chosen() == "Terkait") { "disapu ke halaman terakhir: ${chosen()}" }
        // Di halaman terakhir tidak ada lagi yang bisa digeser.
        swipe(0.7f, -0.3f, steps = 3)
        check(chosen() == "Terkait") { "lewat halaman terakhir: ${chosen()}" }
        swipe(0.3f, 0.5f)
        swipe(0.3f, 0.5f)
        check(chosen() == "Lirik") { "digeser balik: ${chosen()}" }
        // Halamannya tetap sama sesudah layarnya diputar dan sesudah latarnya berganti.
        settings { it.copy(blurredBackdrop = false) }
        settle()
        check(chosen() == "Lirik") { "sesudah latarnya berganti: ${chosen()}" }
        press("Besarkan lirik")
        press("Kecilkan lirik")
        check(chosen() == "Lirik") { "sesudah lirik dikecilkan: ${chosen()}" }
        press("Lagu")
        settle()
        check(chosen() == "Lagu") { "diketuk: ${chosen()}" }
        press("Antrean")
        settle()
        check(chosen() == "Antrean") { "diketuk dua halaman jauhnya: ${chosen()}" }
        pressBack()
        check(vm.screen != Screen.Playing) { "tombol kembali tidak menutup halamannya" }
        vm.openPlaying()
        settle()
        shot("dibuka lagi")
    }

    private fun diputarSempit() {
        openPlaying()
        shot("sampul")
        press("Lirik")
        settings { it.copy(translate = true, latin = true) }
        shot("lirik")
        press("Antrean")
        shot("antrean")
        play(PlayState())
        shot("belum ada lagu")
    }

    /** Beranda dan Sedang diputar dalam tema bergaya Spotify, Apple Music, dan YT Music. */
    private fun temaBergaya() {
        for (theme in listOf("spotify", "apple-music", "apple-music-gelap", "yt-music")) {
            settings { it.copy(theme = theme, blurredBackdrop = false) }
            vm.selectTab(Tab.BERANDA)
            play(playing())
            shot(theme)
            openPlaying()
            shot("$theme, diputar")
            vm.back()
        }
    }

    /** Layar HP tidak boleh mati sendiri. */
    private fun awake(view: View): Boolean =
        view.keepScreenOn || (view is ViewGroup && (0 until view.childCount).any { awake(view.getChildAt(it)) })

    /** Pergantian baris, dan huruf yang menyala mengikuti nyanyiannya. */
    private fun lirikBerjalan() {
        openPlaying()
        press("Lirik")
        press("Besarkan lirik")
        seek(48.6)
        for (step in 0 until 9) {
            sing(if (step == 0) 960 else 160)
            shot("${flow<Moment>("_moment").value.positionMs} ms", wait = false)
        }
        sing(1_200)
        shot("${flow<Moment>("_moment").value.positionMs} ms", wait = false)
        // Jeda panjang ditandai tiga titik.
        seek(35.0)
        shot("jeda")
        // Baris yang diketuk memindahkan lagunya. Pemutarnya tidak ada di sini, jadi lagunya tetap di tempat.
        press("Payung biru di dekat pintu")
        shot("baris diketuk", wait = false)
        // Digulung dengan jari: semua barisnya tajam, lalu mengikuti lagu lagi.
        val height = controller.get().window.decorView.height
        val finger = Finger(300f, height * 0.6f)
        finger.send(MotionEvent.ACTION_DOWN)
        finger.by(-height * 0.25f)
        finger.send(MotionEvent.ACTION_UP)
        shot("digulung")
        settle(4_500)
        shot("mengikuti lagi")
    }

    private fun lirikMendatar() {
        openPlaying()
        press("Lirik")
        shot("tab lirik")
        press("Besarkan lirik")
        shot("lirik besar")
        settings { it.copy(translate = true) }
        shot("dengan terjemahan")
    }

    private fun pengaturan() {
        play(playing())
        vm.openSettings()
        shot("daftar bagian")
        for (section in listOf(Section.PLAYBACK, Section.EQUALIZER, Section.LYRICS)) {
            if (section == Section.EQUALIZER) {
                settings { it.copy(equalizer = true, gains = listOf(6f, 5f, 3f, 1f, 0f, -1f, -2.5f, 1f, 3f, 4f)) }
            }
            vm.openSection(section)
            shot(section.title)
        }
    }

    private fun pengaturanLain() {
        play(playing())
        for (section in listOf(Section.THEME, Section.HOME, Section.ACCOUNT, Section.DATA, Section.ABOUT)) {
            vm.openSection(section)
            shot(section.title)
        }
        vm.openSection(Section.HOME)
        settle()
        press("Lokal")
        check(vm.store.settings.value.homeMusic == HomeMusic.LOCAL) { "pilihannya tidak tersimpan" }
        until("berandanya dimuat ulang") { vm.home is Load.Failed }
    }

    private fun pengaturanCari() {
        play(playing())
        vm.openSettings()
        settle()
        type("Cari pengaturan", "lirik")
        shot("hasil pencarian")
        press("Bacaan Latin")
        settle(300)
        shot("baris yang dipilih")
        vm.back()
        settle()
        type("Cari pengaturan", "zzz")
        shot("tidak ada")
        settings { it.copy(theme = "sampul", accent = "hijau") }
        vm.openSection(Section.THEME)
        settle()
        shot("tema sampul")
    }

    private fun lebar() {
        play(playing())
        vm.openSection(Section.THEME)
        shot("dialog tema")
        settings { it.copy(theme = "krem", equalizer = true, gains = listOf(6f, 5f, 3f, 1f, 0f, -1f, -2.5f, 1f, 3f, 4f)) }
        vm.openSection(Section.EQUALIZER)
        shot("dialog equalizer")
    }

    private fun mendatar() {
        play(playing())
        vm.lyrics[Contoh.songs[4].id] = Load.Ready(Contoh.lyrics)
        vm.openSection(Section.LYRICS)
        shot("dialog di HP mendatar")
        vm.closeSettings()
        vm.openPlaying()
        shot("diputar mendatar")
    }

    private fun koleksi() {
        vm.selectTab(Tab.KOLEKSI)
        shot("koleksi kosong")
        Contoh.songs.take(6).reversed().forEach { vm.store.toggleLike(it) }
        Contoh.albums.take(3).forEach { vm.store.toggleSave(it) }
        Contoh.songs.reversed().forEach { vm.store.played(it) }
        signIn()
        shot("koleksi")
        put("update", UpdateUi.Newer("0.9.0"))
        vm.selectTab(Tab.BERANDA)
        shot("versi baru")
        put("home", Load.Failed(true, ""))
        shot("beranda gagal")
    }

    /** Mengisi daftar lagu offline. Dua yang teratas belum tersimpan, dan [part] bagian yang sudah diambil. */
    private fun keep(part: Float) {
        val songs = Contoh.songs.take(8)
        val list = OfflineList(songs, listOf(songs[1].id, songs[0].id), saving = songs[1].id)
        for ((name, value) in listOf("_list" to list, "_part" to part)) {
            val field = Offline::class.java.getDeclaredField(name).apply { isAccessible = true }
            @Suppress("UNCHECKED_CAST")
            (field.get(vm.offline) as MutableStateFlow<Any?>).value = value
        }
    }

    private fun offline() {
        keep(0.4f)
        play(playing(2))
        vm.selectTab(Tab.KOLEKSI)
        shot("koleksi")
        press("Menu Sebentar")
        shot("menu lagu")
        pressBack()
        openPlaying()
        play(playing(4))
        shot("tersimpan")
        press("Tersimpan offline")
        shot("menu tombolnya")
        pressBack()
        vm.openPlaying()
        play(playing(1))
        shot("sedang disimpan")
        play(playing(9))
        shot("belum disimpan")
        vm.selectTab(Tab.BERANDA)
        put("home", Load.Failed(true, ""))
        shot("beranda gagal")
        press("Lagu offline")
        check(vm.tab == Tab.KOLEKSI) { "tidak sampai ke Koleksi" }
    }

    private fun yangBaru() {
        play(playing())
        val told = listOf(
            News(
                "0.8.0",
                listOf(
                    Change("offline", "Simpan offline", "Tombolnya di samping tanda hati. Lagu yang disimpan ada di Koleksi dan bisa diputar tanpa internet."),
                    Change("queue", "Antrean", "Sesudah acak ditekan, daftarnya langsung menampilkan lagu yang sedang diputar."),
                ),
            ),
        )
        put("news", told)
        shot("yang baru")
        press("Tutup")
        check(vm.news == null) { "masih terbuka" }
        put("news", told + News("0.7.5", listOf(Change("lyrics", "Perubahan lama", "Keterangan karangan untuk versi sebelumnya."))))
        shot("dua versi")
        pressBack()
        check(vm.news == null && vm.tab == Tab.BERANDA) { "tombol kembali menutup dialognya saja" }
        settings { it.copy(theme = "terang") }
        vm.openSection(Section.ABOUT)
        shot("tentang")
        put("news", told)
        shot("dari Tentang")
        val readable = { nodes().any { "Tutup pengaturan" in names(it) } }
        check(!readable()) { "pembaca layar masih membaca halaman di belakang dialognya" }
        pressBack()
        check(vm.news == null && readable()) { "tombol kembali menutup dialognya saja" }
    }

    private fun offlineSempit() {
        settings { it.copy(theme = "terang", blurredBackdrop = false) }
        keep(0.4f)
        play(playing(2))
        vm.selectTab(Tab.KOLEKSI)
        shot("koleksi")
        press("Tampilkan semua lagu offline")
        shot("semua")
        openPlaying()
        play(playing(2))
        shot("diputar")
    }

    /** Playlist sendiri berisi [songs]. Mengembalikan pengenalnya. */
    private fun make(name: String, songs: List<Song>): Long {
        var id = 0L
        vm.store.updatePlaylists { list -> list.created(name, songs, 1_000)!!.also { id = it.second }.first }
        return id
    }

    private fun order(id: Long) = vm.store.playlists.value.get(id)!!.songs.map { it.title }

    private fun playlist() {
        play(playing())
        val empty = make("Kosong", emptyList())
        make("Lari Pagi", Contoh.songs.drop(5).take(3))
        val evening = make("Sore di Teras Rumah", Contoh.songs)
        vm.selectTab(Tab.KOLEKSI)
        shot("koleksi")
        vm.openOwn(evening)
        shot("halaman playlist")
        press("Menu Jalan Pulang")
        shot("menu lagu")
        press("Hapus dari playlist")
        check("Jalan Pulang" !in order(evening)) { "lagunya masih ada" }
        vm.back()
        vm.openOwn(empty)
        shot("belum ada lagu")
    }

    /** Menggeser baris lagu dengan sentuhan sungguhan, lalu memeriksa urutan yang tersimpan. */
    private fun playlistGeser() {
        val many = (1..40).map { Contoh.songs[it % 10].copy(id = "lagu$it", title = "Lagu nomor $it") }
        val id = make("Empat puluh lagu", many)
        val titles = many.map { it.title }
        vm.openOwn(id)
        settle()
        val row = 60 * controller.get().resources.displayMetrics.density

        // Turun dua baris lebih sedikit: lagu 2 sampai di bawah lagu 4.
        touch("Ubah urutan Lagu nomor 2") { finger ->
            finger.by(2.2f * row)
            shot("digeser turun")
        }
        settle()
        val lower = titles.toMutableList().apply { add(3, removeAt(1)) }
        check(order(id) == lower) { "setelah turun: ${order(id).take(6)}" }
        // Naik ke paling atas dalam satu gerakan cepat.
        touch("Ubah urutan Lagu nomor 5") { finger -> finger.by(-9f * row, steps = 2) }
        settle()
        val higher = lower.toMutableList().apply { add(0, removeAt(4)) }
        check(order(id) == higher) { "setelah naik: ${order(id).take(6)}" }
        // Ditahan di tepi bawah: daftarnya menggulung sampai akhir.
        touch("Ubah urutan Lagu nomor 3") { finger ->
            finger.to(controller.get().window.decorView.height - 90f * controller.get().resources.displayMetrics.density)
            settle(1_500)
            shot("menggulung ke bawah")
            settle(4_000)
        }
        settle()
        check(order(id).last() == "Lagu nomor 3") { "setelah ke bawah: ${order(id).takeLast(4)}" }
        shot("di paling bawah")
        // Sentuhan sebentar tidak mengubah apa pun, dan pembaca layar punya pilihan sendiri.
        val before = order(id)
        touch("Ubah urutan Lagu nomor 40") {}
        settle()
        check(order(id) == before) { "sentuhan sebentar mengubah urutan" }
        val handle = nodes().first { "Ubah urutan Lagu nomor 40" in names(it) }
        handle.config[SemanticsActions.CustomActions].first { it.label == "Pindah ke bawah" }.action()
        settle()
        check(order(id).last() == "Lagu nomor 40") { "setelah pilihan pembaca layar: ${order(id).takeLast(4)}" }
        shot("setelah dipindah")
    }

    /**
     * Menggeser lagu di tab Antrean. Layanan pemutarnya tidak dijalankan di sini, jadi perintah yang
     * dikirim dicatat lalu dijawab dengan keadaan baru.
     */
    private fun antreanGeser() {
        val twice = Contoh.songs.take(6) + Contoh.songs[2]
        var now = playing(3).copy(queue = twice, items = twice.indices.toList())
        play(now)
        vm.openPlaying()
        settle()
        press("Antrean")
        settle()
        val row = 60 * controller.get().resources.displayMetrics.density
        val waiting = Hub::class.java.getDeclaredField("waiting").apply { isAccessible = true }.get(vm.hub) as ArrayDeque<*>
        // Jawaban pemutar untuk lagu yang dipindah dari [from] ke [to].
        val answer = { from: Int, to: Int ->
            check(waiting.size == 1) { "${waiting.size} perintah, bukan satu" }
            waiting.clear()
            val index = now.queue.indices.toList().moved(from, to).indexOf(now.index)
            now = now.copy(queue = now.queue.moved(from, to), index = index, song = now.queue.moved(from, to)[index])
            play(now)
            settle()
        }
        waiting.clear()

        // Lagu kelima dinaikkan ke sesudah lagu kedua. Lagu yang diputar tetap ditandai selama itu.
        touch("Ubah urutan ${twice[4].title}") { finger ->
            finger.by(-2.1f * row)
            shot("digeser")
        }
        shot("dilepas", wait = false)
        answer(4, 2)
        shot("urutan baru")

        // Lagu yang sedang diputar dibawa ke paling atas.
        val current = now.song!!.title
        touch("Ubah urutan $current") { finger -> finger.by(-5f * row) }
        answer(4, 0)
        check(now.index == 0) { "lagu yang diputar di urutan ${now.index}" }
        shot("yang diputar di atas")

        // Pembaca layar memindahkannya satu urutan tiap kali.
        val handle = nodes().first { "Ubah urutan $current" in names(it) }
        handle.config[SemanticsActions.CustomActions].single { it.label == "Pindah ke bawah" }.action()
        settle(100)
        answer(0, 1)

        // Perintah yang tidak dijawab: urutannya kembali seperti semula.
        val shown = { nodes().map(::names).filter { names -> names.any { it.startsWith("Ubah urutan") } } }
        val before = shown()
        touch("Ubah urutan $current") { finger -> finger.by(2.1f * row) }
        check(shown() != before) { "barisnya tidak pindah: $before" }
        until("urutannya kembali") { shown() == before }
        waiting.clear()

        // Sentuhan sebentar tidak memindahkan apa pun, dan ketukan di barisnya memutar lagunya.
        touch("Ubah urutan $current") {}
        settle()
        check(waiting.isEmpty()) { "sentuhan sebentar mengirim perintah" }
        shot("sesudah semuanya")
    }

    /**
     * Acak ditekan selagi daftarnya digulung ke bawah. Urutan acaknya bisa sampai dalam dua tahap, dan
     * daftarnya tetap berhenti di lagu yang diputar.
     */
    private fun antreanAcak() {
        val many = (1..30).map { Contoh.songs[it % 10].copy(id = "lagu$it", title = "Lagu nomor $it") }
        val current = many[4]
        val with = { queue: List<Song>, shuffle: Boolean ->
            playing().copy(song = current, index = queue.indexOf(current), queue = queue, items = queue.indices.toList(), shuffle = shuffle)
        }
        // Baris yang disimpan daftarnya tanpa ditampilkan tidak punya letak.
        val top = {
            nodes().filter { node -> node.boundsInRoot.height > 0 && names(node).any { it.startsWith("Ubah urutan") } }
                .minBy { it.boundsInRoot.top }.let { names(it).first().removePrefix("Ubah urutan ") }
        }
        play(with(many, false))
        vm.openPlaying()
        settle()
        press("Antrean")
        settle()
        val page = controller.get().window.decorView
        val finger = Finger(300f, page.height * 0.5f)
        finger.send(MotionEvent.ACTION_DOWN)
        finger.by(-page.height * 0.4f)
        finger.send(MotionEvent.ACTION_UP)
        settle()
        check(top() != many[2].title) { "daftarnya belum digulung: ${top()}" }

        val interim = many.reversed()
        play(with(interim, true))
        settle(48)
        play(with(listOf(current) + interim.filter { it != current }, true))
        settle()
        check(top() == current.title) { "acak menyala, paling atas ${top()}" }
        shot("acak menyala")
        // Sesudah itu daftarnya bebas digulung, juga kalau antreannya bertambah.
        settle(1_000)
        val again = Finger(300f, page.height * 0.5f)
        again.send(MotionEvent.ACTION_DOWN)
        again.by(-page.height * 0.4f)
        again.send(MotionEvent.ACTION_UP)
        settle()
        val before = top()
        play(with(listOf(current) + interim.filter { it != current } + current.copy(id = "tambahan", title = "Lagu tambahan"), true))
        settle()
        check(top() == before) { "daftarnya bergerak sendiri dari $before ke ${top()}" }
        play(with(many, false))
        settle()
        check(top() == many[2].title) { "acak mati, paling atas ${top()}" }
        shot("acak mati")
    }

    private fun playlistDialog() {
        play(playing())
        make("Lari Pagi", Contoh.songs.drop(5).take(3))
        val evening = make("Sore di Teras Rumah", Contoh.songs)
        vm.pages[vm.pageKey(Contoh.albumPage.kind, Contoh.albumPage.id)] = Load.Ready(Contoh.albumPage)
        vm.openLink(Contoh.albumPage.link())
        settle()
        press("Tambah semua lagu ke playlist")
        shot("pilih playlist")
        press("Lari Pagi")
        shot("sudah ditambahkan")
        check(order(vm.store.playlists.value.list.last().id).size == 8) { "lagu album tidak masuk" }
        vm.ask(Ask.Choose(listOf(Contoh.songs[2])))
        settle()
        press("Playlist baru")
        settle()
        type("Nama playlist", "Teman menyetir")
        shot("playlist baru")
        press("Buat")
        settle()
        check(vm.store.playlists.value.list.first().name == "Teman menyetir")
        vm.ask(Ask.Rename(evening))
        shot("ganti nama")
        vm.ask(Ask.Delete(evening))
        shot("hapus")
        press("Hapus")
        settle()
        check(vm.store.playlists.value.get(evening) == null) { "playlistnya masih ada" }
    }

    private fun signIn() = put(
        "account",
        AccountUi.SignedIn(
            Account("Akun Contoh", "@contoh", null),
            Load.Ready(AccountLibrary(Contoh.playlists, Contoh.albums, Contoh.artists, Contoh.songs)),
        ),
    )

    private fun akun() {
        play(playing())
        signIn()
        shot("beranda")
        press("Akun Akun Contoh")
        shot("menu akun")
        press("Pengaturan")
        check(vm.screen is Screen.Settings) { "Pengaturan tidak terbuka" }
        vm.closeSettings()
        val photo = Account("Akun Contoh dengan Nama yang Panjang Sekali", "@contoh", "https://yt3.ggpht.com/foto=s88-c-k")
        put("account", AccountUi.SignedIn(photo, Load.Loading))
        vm.selectTab(Tab.CARI)
        settle()
        press("Akun ${photo.name}")
        shot("foto akun")
        press("Keluar")
        settle()
        check(vm.account == AccountUi.SignedOut) { "belum keluar" }
        put("account", AccountUi.Checking)
        shot("sedang masuk")
        signIn()
        vm.openSection(Section.ACCOUNT)
        shot("bagian akun")
    }

    private fun webView(view: View): WebView? = when (view) {
        is WebView -> view
        is ViewGroup -> (0 until view.childCount).firstNotNullOfOrNull { webView(view.getChildAt(it)) }
        else -> null
    }

    /** Halaman masuk yang sedang tampil. */
    private fun page(): WebView = windows().firstNotNullOf(::webView)

    private fun client(page: WebView) = shadowOf(page).webViewClient as SignInClient

    private fun pressBack() {
        controller.get().onBackPressedDispatcher.onBackPressed()
        settle(300)
    }

    private fun masuk() {
        val music = "https://music.youtube.com/"
        play(playing())
        vm.openSection(Section.ACCOUNT)
        put("account", AccountUi.Failed("Google menerima masuknya, tetapi YouTube Music tidak mengenali sesinya."))
        shot("gagal masuk")
        put("account", AccountUi.Expired)
        shot("sesi berakhir")
        press("Masuk dengan Google")
        settle()
        check(vm.screen == Screen.Login) { "halaman masuk tidak terbuka" }
        var page = page()
        check(shadowOf(page).lastLoadedUrl.startsWith("https://accounts.google.com/ServiceLogin?"))

        // Kembali di tengah alurnya membuka halaman Google sebelumnya.
        val step = "https://accounts.google.com/v3/signin/challenge/pwd"
        shadowOf(page).setCanGoBack(true)
        client(page).doUpdateVisitedHistory(page, step, false)
        settle(100)
        pressBack()
        check(shadowOf(page).goBackInvocations == 1 && vm.screen == Screen.Login) { "halaman masuknya tertutup" }

        val broken = WebResourceResponse("text/html", "utf-8", 503, "Service Unavailable", emptyMap(), null)
        client(page).onReceivedHttpError(page, request(step), broken)
        shot("tidak termuat")
        until("dicoba lagi") { shadowOf(page).lastLoadedUrl == step }
        press("Coba lagi")
        shot("dicoba lagi")
        client(page).onPageStarted(page, step, null)
        client(page).onPageFinished(page, step)

        // Proses halamannya dihentikan Android: dibuat lagi di halaman yang sama.
        client(page).onRenderProcessGone(page, gone())
        settle()
        check(page() !== page) { "masih WebView yang lama" }
        page = page()
        check(shadowOf(page).lastLoadedUrl == step) { "mulai dari awal lagi" }
        repeat(4) {
            client(page()).onRenderProcessGone(page(), gone())
            settle(100)
        }
        shot("dihentikan terus")
        press("Coba lagi")

        // Layarnya ditutup Android selagi pengguna mengambil kodenya di aplikasi lain.
        CookieManager.getInstance().setCookie(music, "SAPISID=rekaan; path=/")
        val state = Bundle()
        controller.pause().stop().saveInstanceState(state).destroy()
        check(CookieManager.getInstance().getCookie(music) != null) { "kukinya terhapus di tengah jalan" }
        controller = Robolectric.buildActivity(MainActivity::class.java).setup(state)
        vm = ViewModelProvider(controller.get())[AppVm::class.java]
        settle()
        check(vm.screen == Screen.Login) { "masuknya tidak dilanjutkan" }
        page = page()
        check(shadowOf(page).lastLoadedUrl == step) { "tidak di halaman terakhir" }
        CookieManager.getInstance().setCookie(music, "LOGIN_INFO=rekaan; path=/")
        check(client(page).shouldOverrideUrlLoading(page, request(music)))
        settle()
        check(vm.screen != Screen.Login) { "halaman masuknya tidak tertutup" }
        check(CookieManager.getInstance().getCookie(music) == null) { "kuki Google tersisa" }
        vm.openSection(Section.ACCOUNT)
        until("akunnya dipakai") { vm.account is AccountUi.SignedIn }
        shot("masuk tanpa sambungan")
        vm.signOut()
    }

    private fun playlistSempit() {
        settings { it.copy(theme = "terang") }
        play(playing())
        Contoh.songs.take(6).forEach { vm.store.toggleLike(it) }
        make("Lari Pagi", Contoh.songs.drop(5).take(3))
        val long = make("Lagu untuk Perjalanan Jauh Naik Kereta Malam ke Rumah Nenek", Contoh.songs)
        vm.selectTab(Tab.KOLEKSI)
        shot("koleksi")
        vm.openOwn(long)
        shot("halaman playlist")
        vm.ask(Ask.Choose(Contoh.songs.takeLast(1)))
        shot("pilih playlist")
        vm.ask(Ask.Delete(long))
        shot("hapus")
    }

    /** Jari yang menyentuh layar, mulai dari ([x], [y]). */
    private inner class Finger(private var x: Float, private var y: Float) {
        private val start = SystemClock.uptimeMillis()

        fun send(action: Int) {
            val event = MotionEvent.obtain(start, SystemClock.uptimeMillis(), action, x, y, 0)
            controller.get().window.decorView.dispatchTouchEvent(event)
            event.recycle()
            settle(32)
        }

        fun by(distance: Float, steps: Int = 12) = repeat(steps) {
            y += distance / steps
            send(MotionEvent.ACTION_MOVE)
        }

        fun across(distance: Float, steps: Int = 12) = repeat(steps) {
            x += distance / steps
            send(MotionEvent.ACTION_MOVE)
        }

        fun to(target: Float) = by(target - y)
    }

    /** Menyentuh bagian bernama [label], menjalankan [move], lalu mengangkat jarinya. */
    private fun touch(label: String, move: (Finger) -> Unit) {
        val all = nodes()
        val node = all.firstOrNull { label in names(it) } ?: error("tidak ada \"$label\" di antara ${all.map(::names)}")
        val center = node.boundsInRoot.center
        val finger = Finger(center.x, center.y)
        finger.send(MotionEvent.ACTION_DOWN)
        move(finger)
        finger.send(MotionEvent.ACTION_UP)
    }

    private fun ikon() {
        val app = controller.get()
        val launcher = app.getDrawable(R.mipmap.ic_launcher) as AdaptiveIconDrawable
        // Lapisan satu warnanya, diwarnai seperti ikon bertema di Android 13 ke atas.
        val themed = AdaptiveIconDrawable(ColorDrawable(0xFFD6E3FF.toInt()), launcher.monochrome!!.mutate().apply { setTint(0xFF1B3A6B.toInt()) })
        val notice = app.getDrawable(R.drawable.ic_notif)!!
        controller.get().setContent {
            FlowRow(Modifier.background(ComposeColor(0xFF10101C)).fillMaxSize().padding(8.dp)) {
                for ((drawable, side) in listOf(launcher to 120, themed to 120, launcher to 48, themed to 48, notice to 72, notice to 24)) {
                    val pixels = (side * app.resources.displayMetrics.density).roundToInt()
                    val picture = drawable.toBitmap(pixels, pixels).asImageBitmap()
                    Image(picture, contentDescription = null, modifier = Modifier.padding(6.dp).size(side.dp))
                }
                for ((index, icon) in Ikon.all.withIndex()) {
                    Column(Modifier.width(76.dp).padding(4.dp), horizontalAlignment = Alignment.CenterHorizontally) {
                        Icon(icon, contentDescription = null, tint = ComposeColor.White, modifier = Modifier.size(56.dp))
                        BasicText("${index + 1} ${icon.name}", maxLines = 1, style = TextStyle(ComposeColor.LightGray, 10.sp))
                    }
                }
            }
        }
        shot("ikon")
    }

    private fun nodes(): List<SemanticsNode> =
        windows().flatMap(::roots).flatMap { it.semanticsOwner.getAllSemanticsNodes(mergingEnabled = true) }

    private fun roots(view: View): List<RootForTest> = when (view) {
        is RootForTest -> listOf(view)
        is ViewGroup -> (0 until view.childCount).flatMap { roots(view.getChildAt(it)) }
        else -> emptyList()
    }

    private fun names(node: SemanticsNode): List<String> =
        node.config.getOrNull(SemanticsProperties.ContentDescription).orEmpty() +
            node.config.getOrNull(SemanticsProperties.Text).orEmpty().map { it.text }

    private fun find(label: String, action: SemanticsPropertyKey<*>): SemanticsNode {
        val able = nodes().filter { action in it.config }
        return able.firstOrNull { label in names(it) } ?: error("tidak ada \"$label\" di antara ${able.map(::names)}")
    }

    private fun press(label: String) {
        find(label, SemanticsActions.OnClick).config[SemanticsActions.OnClick].action!!.invoke()
        settle(300)
    }

    private fun type(label: String, text: String) {
        find(label, SemanticsActions.SetText).config[SemanticsActions.SetText].action!!.invoke(AnnotatedString(text))
        settle(200)
    }

    private companion object {
        const val PHONE = "w400dp-h860dp-xhdpi"
    }
}
