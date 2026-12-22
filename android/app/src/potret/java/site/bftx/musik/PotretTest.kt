package site.bftx.musik

import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.Paint
import android.graphics.Rect
import android.graphics.drawable.AdaptiveIconDrawable
import android.graphics.drawable.ColorDrawable
import android.os.Looper
import android.view.ViewGroup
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
import site.bftx.musik.data.Settings
import site.bftx.musik.play.Hub
import site.bftx.musik.play.PlayState
import site.bftx.musik.ui.AccountUi
import site.bftx.musik.ui.AppVm
import site.bftx.musik.ui.Ikon
import site.bftx.musik.ui.Load
import site.bftx.musik.ui.SearchUi
import site.bftx.musik.ui.Section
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

    private class Scene(val name: String, val screen: String = PHONE, val scale: Float = 0.5f, val draw: PotretTest.() -> Unit)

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
            controller = Robolectric.buildActivity(MainActivity::class.java).setup()
            vm = ViewModelProvider(controller.get())[AppVm::class.java]
            settings { Settings() }
            settle()
            put("home", Load.Ready(Contoh.shelves))
            scene.draw(this)
            save(scene.name, scene.scale)
            controller.pause().stop().destroy()
        }
    }

    /** Menjalankan [ms] milidetik waktu aplikasi, dan memberi utas latar waktu untuk selesai. */
    private fun settle(ms: Int = 700) {
        val looper = shadowOf(Looper.getMainLooper())
        repeat(ms / 16) { frame ->
            looper.idleFor(16, TimeUnit.MILLISECONDS)
            if (frame % 8 == 0) Thread.sleep(6)
        }
    }

    /** Mengisi keadaan yang hanya boleh diubah AppVm sendiri. */
    private fun put(name: String, value: Any?) {
        val setter = AppVm::class.java.declaredMethods.first {
            it.name == "set" + name.replaceFirstChar(Char::uppercase) && it.parameterCount == 1
        }
        setter.isAccessible = true
        setter.invoke(vm, value)
    }

    @Suppress("UNCHECKED_CAST")
    private fun play(state: PlayState) {
        val field = Hub::class.java.getDeclaredField("_state")
        field.isAccessible = true
        (field.get(vm.hub) as MutableStateFlow<PlayState>).value = state
    }

    private fun playing(index: Int = 4, positionMs: Long = 43_000) = PlayState(
        song = Contoh.songs[index],
        index = index,
        queue = Contoh.songs,
        items = Contoh.songs.indices.toList(),
        playing = true,
        positionMs = positionMs,
        durationMs = Contoh.songs[index].duration!! * 1000L,
        hasNext = true,
    )

    private fun settings(change: (Settings) -> Settings) = vm.store.update(change)

    private fun shot(name: String) {
        settle()
        val view = controller.get().window.decorView
        val bitmap = Bitmap.createBitmap(view.width, view.height, Bitmap.Config.ARGB_8888)
        view.draw(Canvas(bitmap))
        shots += name to bitmap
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
        for (section in listOf(Section.THEME, Section.ACCOUNT, Section.DATA, Section.ABOUT)) {
            vm.openSection(section)
            shot(section.title)
        }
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
        put(
            "account",
            AccountUi.SignedIn(
                Account("Akun Contoh", "@contoh", null),
                Load.Ready(AccountLibrary(Contoh.playlists, Contoh.albums, Contoh.artists, Contoh.songs)),
            ),
        )
        shot("koleksi")
        put("update", UpdateUi.Newer("0.9.0"))
        vm.selectTab(Tab.BERANDA)
        shot("versi baru")
        put("home", Load.Failed(true, ""))
        shot("beranda gagal")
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

    private fun nodes(): List<SemanticsNode> {
        val content = controller.get().findViewById<ViewGroup>(android.R.id.content)
        val root = (content.getChildAt(0) as ViewGroup).getChildAt(0) as RootForTest
        return root.semanticsOwner.getAllSemanticsNodes(mergingEnabled = true)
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
