package site.bftx.musik.ui

import androidx.activity.compose.BackHandler
import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.animate
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.slideInHorizontally
import androidx.compose.animation.slideInVertically
import androidx.compose.animation.slideOutHorizontally
import androidx.compose.animation.slideOutVertically
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.Orientation
import androidx.compose.foundation.gestures.draggable
import androidx.compose.foundation.gestures.rememberDraggableState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.systemBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.relocation.BringIntoViewRequester
import androidx.compose.foundation.relocation.bringIntoViewRequester
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.Switch
import androidx.compose.material3.SwitchDefaults
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.SideEffect
import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.paneTitle
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import kotlinx.coroutines.delay
import site.bftx.musik.data.COVER_THEME
import site.bftx.musik.data.HomeMusic
import site.bftx.musik.data.Looks
import site.bftx.musik.data.LyricsSize
import site.bftx.musik.data.Repo
import site.bftx.musik.data.Settings

private const val REPOSITORY = "https://github.com/mihdan15/bftx-musik"

const val SIGN_IN_ABOUT =
    "Masuk dengan akun Google untuk membuka playlist, album, penyanyi yang diikuti, dan riwayat YouTube Music Anda di Koleksi. Halaman masuknya halaman Google sendiri, jadi BFTX Musik tidak melihat kata sandi Anda."
const val SIGN_IN_RISK =
    "Yang disimpan hanya kuki sesi untuk youtube.com, terenkripsi dengan kunci di HP ini. YouTube tidak mengizinkan aplikasi tidak resmi memakai akun, jadi Google bisa saja membatasi akun yang dipakai di sini."

/** Nama tombol Keluar untuk pembaca layar. */
private const val SIGN_OUT = "Keluar dari akun Google"

// Judul tiap pengaturan. Dipakai di barisnya dan di hasil pencarian.
private const val AUTOPLAY = "Putar lagu serupa setelah antrean habis"
private const val NORMALIZE = "Samakan kekerasan suara"
private const val EQUALIZER = "Equalizer"
private const val PRESET = "Setelan siap pakai"
private const val TRANSLATE = "Terjemahkan lirik"
private const val TRANSLATE_TO = "Bahasa terjemahan"
private const val LATIN = "Bacaan Latin"
private const val LYRICS_SIZE = "Ukuran tulisan lirik"
private const val THEME = "Tema"
private const val ACCENT = "Warna aksen"
private const val BACKDROP = "Latar dari sampul lagu"
private const val HOME_MUSIC = "Musik di beranda"
private const val GOOGLE = "Akun Google"
private const val PLAY_HISTORY = "Riwayat putar"
private const val SEARCH_HISTORY = "Riwayat pencarian"
private const val CHECK_UPDATES = "Beri tahu kalau ada versi baru"
private const val VERSION = "Versi"
private const val SOURCE = "Kode sumber dan lisensi"

/** Satu bagian Pengaturan. */
enum class Section(val title: String) {
    PLAYBACK("Pemutaran"),
    EQUALIZER("Equalizer"),
    LYRICS("Lirik"),
    THEME("Tema"),
    HOME("Beranda"),
    ACCOUNT("Akun Google"),
    DATA("Data"),
    ABOUT("Tentang"),
    ;

    val icon: ImageVector
        get() = when (this) {
            PLAYBACK -> Ikon.Putar
            EQUALIZER -> Ikon.Penyama
            LYRICS -> Ikon.Lirik
            THEME -> Ikon.Palet
            HOME -> Ikon.Beranda
            ACCOUNT -> Ikon.Penyanyi
            DATA -> Ikon.Folder
            ABOUT -> Ikon.Info
        }
}

/** Bagian-bagian di daftar Pengaturan, menurut kelompoknya. */
val SETTING_GROUPS = listOf(
    "Mendengarkan" to listOf(Section.PLAYBACK, Section.EQUALIZER, Section.LYRICS),
    "Tampilan" to listOf(Section.THEME, Section.HOME),
    "Akun" to listOf(Section.ACCOUNT),
    "Aplikasi" to listOf(Section.DATA, Section.ABOUT),
)

/**
 * Pengaturan yang bisa dicari. [title] judul barisnya, dan [more] kata lain yang mungkin diketik
 * orang untuk mencarinya.
 */
data class SettingEntry(val section: Section, val title: String, val more: String)

val SETTING_ENTRIES = listOf(
    SettingEntry(Section.PLAYBACK, AUTOPLAY, "autoplay radio otomatis lanjut"),
    SettingEntry(Section.PLAYBACK, NORMALIZE, "normalisasi volume nyaring loudness"),
    SettingEntry(Section.EQUALIZER, EQUALIZER, "eq nada suara"),
    SettingEntry(Section.EQUALIZER, PRESET, "preset bas bass treble vokal rock pop akustik"),
    SettingEntry(Section.LYRICS, TRANSLATE, "terjemahan translate google"),
    SettingEntry(Section.LYRICS, TRANSLATE_TO, "tujuan indonesia inggris translate"),
    SettingEntry(Section.LYRICS, LATIN, "romaji romanisasi jepang korea arab"),
    SettingEntry(Section.LYRICS, LYRICS_SIZE, "huruf teks besar kecil font"),
    SettingEntry(Section.THEME, ACCENT, "pink merah oranye kuning hijau biru ungu"),
    SettingEntry(Section.THEME, THEME, "warna gelap terang dark light mode"),
    SettingEntry(Section.THEME, BACKDROP, "blur kabur gambar"),
    SettingEntry(Section.HOME, HOME_MUSIC, "fyp internasional luar negeri barat kpop lokal indonesia"),
    SettingEntry(Section.ACCOUNT, GOOGLE, "masuk login keluar youtube"),
    SettingEntry(Section.DATA, PLAY_HISTORY, "hapus"),
    SettingEntry(Section.DATA, SEARCH_HISTORY, "hapus cari"),
    SettingEntry(Section.ABOUT, VERSION, "update pembaruan unduh yang baru perubahan fitur"),
    SettingEntry(Section.ABOUT, CHECK_UPDATES, "update pembaruan pemberitahuan"),
    SettingEntry(Section.ABOUT, SOURCE, "github gpl situs"),
)

/** Pengaturan yang cocok dengan [query]: semua katanya ada di judul, kata lain, atau nama bagiannya. */
fun findSettings(query: String): List<SettingEntry> {
    val words = query.lowercase().split(Regex("\\s+")).filter { it.isNotEmpty() }
    if (words.isEmpty()) return emptyList()
    return SETTING_ENTRIES.filter { entry ->
        val all = "${entry.title} ${entry.more} ${entry.section.title}".lowercase()
        words.all { it in all }
    }
}

/** Isi kolom cari, dan judul baris yang dipilih dari hasilnya. Tepi baris itu menyala sebentar. */
@Stable
private class Finder {
    var query by mutableStateOf("")
    var marked by mutableStateOf<String?>(null)
}

private val CORNER = 16.dp

/** Lama tepi baris hasil pencarian menyala, dalam milidetik. */
private const val MARK_SHOWN = 1_800

/** Lebar layar mulai dari sini memakai dialog di tengah, dengan daftar bagian di kirinya. */
val WIDE = 640.dp

/**
 * Pengaturan di atas halaman yang sedang dibuka: lembar yang naik dari bawah di HP, dan dialog di
 * tengah di layar lebar. Tertutup dengan tombol kembali, tombol silang, atau ketukan di luarnya.
 * Tiap pengaturan langsung berlaku. [covered] berarti ada dialog di atasnya, jadi pembaca layar melewatinya.
 */
@Composable
fun SettingsLayer(vm: AppVm, covered: Boolean) {
    val now = vm.screen as? Screen.Settings
    val open = now != null
    // Bagian yang terakhir terbuka diingat, supaya lembarnya tidak berganti isi selagi menutup.
    var last by remember { mutableStateOf(Screen.Settings(null)) }
    SideEffect { if (now != null) last = now }
    val section = (now ?: last).section
    val finder = remember { Finder() }
    LaunchedEffect(open) {
        if (open) return@LaunchedEffect
        delay(Gerak.LEMBAR.toLong())
        finder.query = ""
        finder.marked = null
    }
    BoxWithConstraints(Modifier.fillMaxSize().then(if (covered) Modifier.clearAndSetSemantics {} else Modifier)) {
        val wide = maxWidth >= WIDE
        // Di dialog lebar daftarnya selalu terlihat, jadi tombol kembali langsung menutupnya.
        BackHandler(enabled = open && wide) { vm.closeSettings() }
        BackHandler(enabled = open && finder.query.isNotEmpty() && (wide || section == null)) { finder.query = "" }
        AnimatedVisibility(open, enter = fadeIn(tween(Gerak.HALAMAN)), exit = fadeOut(tween(Gerak.LEMBAR))) {
            Scrim { vm.closeSettings() }
        }
        AnimatedVisibility(
            open,
            modifier = Modifier.align(if (wide) Alignment.Center else Alignment.BottomCenter),
            enter = fadeIn(tween(Gerak.HILANG)) + slideInVertically(tween(Gerak.LEMBAR)) { if (wide) it / 12 else it },
            exit = fadeOut(tween(if (wide) Gerak.HILANG else Gerak.LEMBAR)) +
                slideOutVertically(tween(Gerak.LEMBAR)) { if (wide) it / 12 else it },
        ) {
            if (wide) Dialog(vm, section ?: Section.PLAYBACK, finder) else Sheet(vm, open, section, finder)
        }
    }
}

/** Lembar untuk layar HP: daftar bagian, lalu isi bagian yang dipilih menggantikannya. */
@Composable
private fun Sheet(vm: AppVm, open: Boolean, section: Section?, finder: Finder) {
    // Lembar bisa ditutup dengan menarik kepalanya ke bawah.
    var pulled by remember { mutableFloatStateOf(0f) }
    LaunchedEffect(open) { if (open) pulled = 0f }
    val list = rememberScrollState()
    Column(
        Modifier
            .fillMaxSize()
            .statusBarsPadding()
            .padding(top = 10.dp)
            .graphicsLayer { translationY = pulled }
            .clip(RoundedCornerShape(topStart = 24.dp, topEnd = 24.dp))
            .background(Warna.Panel)
            .holdTaps()
            .semantics { paneTitle = "Pengaturan" },
    ) {
        Column(
            Modifier.fillMaxWidth().draggable(
                state = rememberDraggableState { pulled = (pulled + it).coerceAtLeast(0f) },
                orientation = Orientation.Vertical,
                onDragStopped = { speed ->
                    if (speed > 1_400f || (pulled > 320f && speed > -200f)) {
                        vm.closeSettings()
                    } else {
                        animate(pulled, 0f, animationSpec = tween(Gerak.HILANG)) { value, _ -> pulled = value }
                    }
                },
            ),
        ) {
            Box(
                Modifier
                    .align(Alignment.CenterHorizontally)
                    .padding(top = 9.dp)
                    .size(36.dp, 4.dp)
                    .clip(RoundedCornerShape(50))
                    .background(Warna.Samar.copy(alpha = 0.6f)),
            )
            Header(section, onUp = { vm.back() }, onClose = { vm.closeSettings() })
        }
        AnimatedContent(
            targetState = section,
            transitionSpec = {
                val side = if (targetState == null) -1 else 1
                (fadeIn(tween(Gerak.HALAMAN)) + slideInHorizontally(tween(Gerak.HALAMAN)) { side * it / 8 }) togetherWith
                    (fadeOut(tween(Gerak.HILANG)) + slideOutHorizontally(tween(Gerak.HILANG)) { -side * it / 8 })
            },
            label = "bagian pengaturan",
            modifier = Modifier.weight(1f).fillMaxWidth(),
        ) { shown ->
            val scroll = if (shown == null) list else rememberScrollState()
            Column(
                Modifier
                    .fillMaxSize()
                    .imePadding()
                    .verticalScroll(scroll)
                    .padding(start = 16.dp, end = 16.dp, top = 4.dp, bottom = 20.dp)
                    .navigationBarsPadding(),
            ) {
                if (shown == null) Sections(vm, finder) else Body(vm, shown, finder, columns = 2)
            }
        }
    }
}

/** Dialog untuk layar lebar: daftar bagian di kiri, isinya di kanan. */
@Composable
private fun Dialog(vm: AppVm, section: Section, finder: Finder) {
    val shape = RoundedCornerShape(22.dp)
    Row(
        Modifier
            .systemBarsPadding()
            .imePadding()
            .padding(horizontal = 24.dp, vertical = 16.dp)
            .size(880.dp, 640.dp)
            .clip(shape)
            .background(Warna.Panel)
            .border(1.dp, Warna.Garis, shape)
            .holdTaps()
            .semantics { paneTitle = "Pengaturan" },
    ) {
        Column(
            Modifier
                .width(264.dp)
                .fillMaxHeight()
                .background(Warna.Latar)
                .verticalScroll(rememberScrollState())
                .padding(14.dp),
        ) { SideList(vm, section, finder) }
        Column(Modifier.weight(1f).fillMaxHeight()) {
            Header(section, onUp = null, onClose = { vm.closeSettings() })
            AnimatedContent(
                targetState = section,
                transitionSpec = {
                    (fadeIn(tween(Gerak.HALAMAN)) + slideInVertically(tween(Gerak.HALAMAN)) { it / 40 }) togetherWith
                        fadeOut(tween(Gerak.HILANG))
                },
                label = "bagian pengaturan",
                modifier = Modifier.weight(1f).fillMaxWidth(),
            ) { shown ->
                Column(
                    Modifier
                        .fillMaxSize()
                        .verticalScroll(rememberScrollState())
                        .padding(start = 20.dp, end = 20.dp, bottom = 20.dp),
                ) { Body(vm, shown, finder, columns = 3) }
            }
        }
    }
}

/** Nama bagian yang terbuka, tombol ke daftarnya kalau [onUp] ada, dan tombol tutup. */
@Composable
private fun Header(section: Section?, onUp: (() -> Unit)?, onClose: () -> Unit) {
    Row(Modifier.fillMaxWidth().height(56.dp).padding(horizontal = 6.dp), verticalAlignment = Alignment.CenterVertically) {
        if (section != null && onUp != null) {
            IconButton(onClick = onUp) {
                Icon(Ikon.Kembali, contentDescription = "Kembali ke daftar pengaturan", tint = Warna.Kuat)
            }
        } else {
            Spacer(Modifier.width(if (onUp == null) 14.dp else 12.dp))
        }
        Text(
            section?.title ?: "Pengaturan",
            style = Gaya.JudulBagian,
            modifier = Modifier.weight(1f).padding(start = 4.dp).semantics { heading() },
        )
        IconButton(onClick = onClose) {
            Icon(Ikon.Tutup, contentDescription = "Tutup pengaturan", tint = Warna.Redup)
        }
    }
}

/** Kolom untuk mencari pengaturan. Enter membuka hasil pertama. */
@Composable
private fun SearchField(finder: Finder, onFirst: () -> Unit) {
    BasicTextField(
        value = finder.query,
        onValueChange = { finder.query = it },
        singleLine = true,
        textStyle = gaya(15.sp),
        cursorBrush = SolidColor(Warna.AksenTeks),
        keyboardOptions = KeyboardOptions(imeAction = ImeAction.Search),
        keyboardActions = KeyboardActions(onSearch = { onFirst() }),
        modifier = Modifier.fillMaxWidth().semantics { contentDescription = "Cari pengaturan" },
        decorationBox = { field ->
            Row(
                Modifier.height(46.dp).clip(RoundedCornerShape(14.dp)).background(Warna.Permukaan).padding(start = 14.dp, end = 4.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Icon(Ikon.Cari, contentDescription = null, tint = Warna.Redup, modifier = Modifier.size(20.dp))
                Spacer(Modifier.width(10.dp))
                Box(Modifier.weight(1f)) {
                    if (finder.query.isEmpty()) Text("Cari pengaturan", style = gaya(15.sp, color = Warna.Samar))
                    field()
                }
                if (finder.query.isNotEmpty()) {
                    IconButton(onClick = { finder.query = "" }) {
                        Icon(Ikon.Tutup, contentDescription = "Kosongkan pencarian", tint = Warna.Redup, modifier = Modifier.size(20.dp))
                    }
                }
            }
        },
    )
}

/** Kolom cari dan hasilnya. [content] tampil selama belum ada yang dicari. */
@Composable
private fun Searchable(vm: AppVm, finder: Finder, content: @Composable () -> Unit) {
    val focus = LocalFocusManager.current
    val found = findSettings(finder.query)
    val pick = { entry: SettingEntry ->
        focus.clearFocus()
        finder.marked = entry.title
        vm.openSection(entry.section)
    }
    SearchField(finder) { found.firstOrNull()?.let(pick) }
    if (finder.query.isBlank()) {
        content()
        return
    }
    Spacer(Modifier.height(10.dp))
    if (found.isEmpty()) {
        Text(
            "Tidak ada pengaturan yang cocok dengan \"${finder.query.trim()}\".",
            style = Gaya.Biasa,
            modifier = Modifier.padding(horizontal = 6.dp, vertical = 8.dp),
        )
    }
    for (entry in found) {
        Column(
            Modifier
                .fillMaxWidth()
                .clip(RoundedCornerShape(12.dp))
                .clickable(role = Role.Button) { pick(entry) }
                .padding(horizontal = 10.dp, vertical = 9.dp),
        ) {
            Text(entry.title, style = gaya(14.5.sp, FontWeight.SemiBold))
            Text(entry.section.title, style = Gaya.Kecil)
        }
    }
}

/** Daftar bagian di lembar HP. Tiap baris menyebut setelannya sekarang. */
@Composable
private fun Sections(vm: AppVm, finder: Finder) {
    Searchable(vm, finder) {
        val settings by vm.store.settings.collectAsStateWithLifecycle()
        for ((group, sections) in SETTING_GROUPS) {
            Text(
                group,
                style = gaya(13.sp, FontWeight.SemiBold, Warna.Redup),
                modifier = Modifier.padding(start = 6.dp, top = 18.dp, bottom = 8.dp).semantics { heading() },
            )
            Column(Modifier.clip(RoundedCornerShape(CORNER)).background(Warna.Permukaan)) {
                sections.forEachIndexed { index, section ->
                    if (index > 0) Box(Modifier.fillMaxWidth().padding(start = 54.dp).height(1.dp).background(Warna.Garis))
                    Row(
                        Modifier
                            .fillMaxWidth()
                            .clickable(role = Role.Button) { vm.openSection(section) }
                            .padding(horizontal = 16.dp, vertical = 13.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        Icon(section.icon, contentDescription = null, tint = Warna.AksenTeks, modifier = Modifier.size(22.dp))
                        Spacer(Modifier.width(16.dp))
                        Column(Modifier.weight(1f)) {
                            Text(section.title, style = Gaya.Utama)
                            Text(summary(vm, section, settings), style = Gaya.Kecil, maxLines = 1, overflow = TextOverflow.Ellipsis)
                        }
                        Icon(Ikon.Kanan, contentDescription = null, tint = Warna.Samar, modifier = Modifier.size(20.dp))
                    }
                }
            }
        }
    }
}

/** Daftar bagian di sisi kiri dialog lebar. */
@Composable
private fun SideList(vm: AppVm, active: Section, finder: Finder) {
    Searchable(vm, finder) {
        for ((group, sections) in SETTING_GROUPS) {
            Text(
                group,
                style = gaya(12.sp, FontWeight.SemiBold, Warna.Samar),
                modifier = Modifier.padding(start = 10.dp, top = 14.dp, bottom = 4.dp),
            )
            for (section in sections) {
                val on = section == active
                Row(
                    Modifier
                        .fillMaxWidth()
                        .clip(RoundedCornerShape(11.dp))
                        .background(if (on) Warna.Aksen.copy(alpha = 0.2f) else Color.Transparent)
                        .selectable(selected = on, role = Role.Tab) {
                            finder.marked = null
                            vm.openSection(section)
                        }
                        .padding(horizontal = 12.dp, vertical = 11.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    val ink = if (on) Warna.Kuat else Warna.Redup
                    Icon(section.icon, contentDescription = null, tint = ink, modifier = Modifier.size(19.dp))
                    Spacer(Modifier.width(12.dp))
                    Text(section.title, style = gaya(14.sp, if (on) FontWeight.SemiBold else FontWeight.Normal, ink))
                }
            }
        }
    }
}

/** Setelan sebuah bagian sekarang, dalam beberapa kata. */
@Composable
private fun summary(vm: AppVm, section: Section, settings: Settings): String = when (section) {
    Section.PLAYBACK ->
        if (settings.autoplay) "Lagu serupa diputar setelah antrean habis" else "Musik berhenti setelah antrean habis"
    Section.EQUALIZER -> equalizerName(settings)
    Section.LYRICS ->
        if (settings.translate) "Diterjemahkan ke bahasa ${Repo.catalog.language(settings.translateTo)}" else "Tanpa terjemahan"
    Section.THEME -> {
        val looks = looks(vm, settings)
        val accent = looks.accents.firstOrNull { it.id != null && it.id == settings.accent }
        val theme = (looks.themes.firstOrNull { it.id == settings.theme } ?: looks.themes.first()).name
        if (accent == null) theme else "$theme, aksen ${accent.name.lowercase()}"
    }
    Section.HOME -> when {
        vm.account is AccountUi.SignedIn -> "Mengikuti akun Google"
        else -> "Musik ${settings.homeMusic.label.lowercase()}"
    }
    Section.ACCOUNT -> when (val account = vm.account) {
        is AccountUi.SignedIn -> account.account.name
        AccountUi.Checking -> "Memeriksa sesi Google"
        AccountUi.Expired -> "Perlu masuk lagi"
        else -> "Belum masuk"
    }
    Section.DATA -> {
        val library by vm.store.library.collectAsStateWithLifecycle()
        if (library.history.isEmpty()) "Riwayat putar kosong" else "${library.history.size} lagu di riwayat putar"
    }
    Section.ABOUT -> when (val update = vm.update) {
        is UpdateUi.Newer -> "Versi ${update.version} sudah bisa diunduh"
        else -> "$VERSION ${Repo.catalog.version}"
    }
}

private fun equalizerName(settings: Settings): String = when {
    !settings.equalizer -> "Mati"
    else -> Repo.catalog.presets.firstOrNull { sameGains(it.gains, settings.gains) }?.name ?: "Setelan sendiri"
}

/** Benar kalau kedua setelan equalizer sama. Pita yang tidak disebut nol. */
fun sameGains(a: List<Float>, b: List<Float>): Boolean =
    (0 until maxOf(a.size, b.size)).all { (a.getOrNull(it) ?: 0f) == (b.getOrNull(it) ?: 0f) }

@Composable
private fun looks(vm: AppVm, settings: Settings): Looks {
    val cover = vm.coverColor
    return remember(settings.theme, settings.accent, cover) { Repo.looks(settings.theme, settings.accent, cover) }
}

/** Isi sebuah bagian. [columns] banyaknya kartu tema dalam satu baris. */
@Composable
private fun Body(vm: AppVm, section: Section, finder: Finder, columns: Int) {
    val settings by vm.store.settings.collectAsStateWithLifecycle()
    Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
        when (section) {
            Section.PLAYBACK -> Playback(vm, settings, finder)
            Section.EQUALIZER -> EqualizerSection(vm, settings, finder)
            Section.LYRICS -> LyricsSection(vm, settings, finder)
            Section.THEME -> ThemeSection(vm, settings, finder, columns)
            Section.HOME -> HomeSection(vm, settings, finder)
            Section.ACCOUNT -> Column(Modifier.mark(GOOGLE, finder)) { AccountSection(vm) }
            Section.DATA -> DataSection(vm, finder)
            Section.ABOUT -> AboutSection(vm, settings, finder)
        }
    }
}

/** Baris [title] yang baru dipilih dari pencarian: digulung sampai terlihat, dan tepinya menyala sebentar. */
@Composable
private fun Modifier.mark(title: String, finder: Finder): Modifier {
    if (finder.marked != title) return this
    val view = remember { BringIntoViewRequester() }
    val glow = remember { Animatable(1f) }
    LaunchedEffect(Unit) {
        // Isi bagiannya masuk dulu.
        delay(Gerak.HALAMAN.toLong())
        view.bringIntoView()
        glow.animateTo(0f, tween(MARK_SHOWN, easing = LinearEasing))
        finder.marked = null
    }
    val color = Warna.AksenTeks
    return this
        .bringIntoViewRequester(view)
        .drawWithContent {
            drawContent()
            val alpha = (glow.value * 2f).coerceAtMost(1f)
            drawRoundRect(color.copy(alpha = alpha), cornerRadius = CornerRadius(CORNER.toPx()), style = Stroke(2.dp.toPx()))
        }
}

/** Sebuah kartu pengaturan: judul dan keterangannya di kiri, [control] di kanan. */
@Composable
private fun Setting(title: String, detail: String?, modifier: Modifier = Modifier, control: @Composable () -> Unit = {}) {
    Row(
        modifier.fillMaxWidth().heightIn(min = 60.dp).padding(horizontal = 16.dp, vertical = 13.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Column(Modifier.weight(1f)) {
            Text(title, style = Gaya.Utama)
            if (detail != null) {
                Spacer(Modifier.height(2.dp))
                Text(detail, style = Gaya.Kecil)
            }
        }
        Spacer(Modifier.width(12.dp))
        control()
    }
}

@Composable
private fun Modifier.card(): Modifier = clip(RoundedCornerShape(CORNER)).background(Warna.Permukaan)

@Composable
private fun SwitchRow(title: String, detail: String, checked: Boolean, finder: Finder, onChange: (Boolean) -> Unit) {
    Setting(
        title,
        detail,
        Modifier.mark(title, finder).card().toggleable(value = checked, role = Role.Switch, onValueChange = onChange),
    ) {
        Switch(
            checked = checked,
            onCheckedChange = null,
            colors = SwitchDefaults.colors(
                checkedThumbColor = Warna.DiAksen,
                checkedTrackColor = Warna.Aksen,
                checkedBorderColor = Warna.Aksen,
                uncheckedThumbColor = Warna.Samar,
                uncheckedTrackColor = Warna.Panel,
                uncheckedBorderColor = Warna.Samar,
            ),
        )
    }
}

@Composable
private fun Heading(text: String, finder: Finder) {
    Text(
        text,
        style = gaya(15.sp, FontWeight.SemiBold, Warna.Kuat),
        modifier = Modifier.padding(top = 8.dp).mark(text, finder).padding(horizontal = 4.dp, vertical = 2.dp).semantics { heading() },
    )
}

@Composable
private fun Playback(vm: AppVm, settings: Settings, finder: Finder) {
    SwitchRow(
        AUTOPLAY,
        "Lagu serupa diambil dari radio YouTube Music untuk lagu terakhir di antrean. Tidak berlaku selama antrean diulang.",
        settings.autoplay,
        finder,
    ) { on -> vm.store.update { it.copy(autoplay = on) } }
    SwitchRow(
        NORMALIZE,
        "Lagu yang lebih nyaring dari acuan YouTube dipelankan, jadi pindah lagu tidak tiba-tiba lebih keras.",
        settings.normalize,
        finder,
    ) { on -> vm.store.update { it.copy(normalize = on) } }
}

@Composable
private fun EqualizerSection(vm: AppVm, settings: Settings, finder: Finder) {
    val catalog = Repo.catalog
    SwitchRow(EQUALIZER, "Mengeraskan atau memelankan nada rendah, tengah, dan tinggi.", settings.equalizer, finder) { on ->
        vm.store.update { it.copy(equalizer = on) }
    }
    Heading(PRESET, finder)
    FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        for (preset in catalog.presets) {
            val on = settings.equalizer && sameGains(preset.gains, settings.gains)
            Chip(preset.name, if (on) ChipState.ON else ChipState.OFF, single = true) {
                vm.store.update { it.copy(equalizer = true, gains = preset.gains) }
            }
        }
    }
    Spacer(Modifier.height(2.dp))
    Faders(catalog.bands, settings.gains, catalog.maxGain, settings.equalizer, Modifier.card()) { band, gain ->
        vm.store.update { now ->
            now.copy(gains = List(catalog.bands.size) { if (it == band) gain else now.gains.getOrElse(it) { 0f } })
        }
    }
    Text("Ketuk dua kali sebuah pita untuk mengembalikannya ke nol.", style = Gaya.Kecil, modifier = Modifier.padding(horizontal = 4.dp))
}

@Composable
private fun LyricsSection(vm: AppVm, settings: Settings, finder: Finder) {
    SwitchRow(
        TRANSLATE,
        "Terjemahan tampil di bawah tiap baris. Barisnya dikirim ke Google Terjemahan, tanpa judul lagu dan akun.",
        settings.translate,
        finder,
    ) { on -> vm.store.update { it.copy(translate = on) } }

    val catalog = Repo.catalog
    val language = catalog.language(settings.translateTo)
    var choosing by remember { mutableStateOf(false) }
    Setting(
        TRANSLATE_TO,
        null,
        Modifier.mark(TRANSLATE_TO, finder).card().clickable(role = Role.DropdownList) { choosing = true },
    ) {
        Box {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Text(language, style = gaya(14.sp, FontWeight.SemiBold, Warna.AksenTeks))
                Spacer(Modifier.width(4.dp))
                Icon(Ikon.Turun, contentDescription = null, tint = Warna.AksenTeks, modifier = Modifier.size(20.dp))
            }
            DropdownMenu(
                expanded = choosing,
                onDismissRequest = { choosing = false },
                shape = RoundedCornerShape(14.dp),
                containerColor = Warna.PermukaanTinggi,
                modifier = Modifier.heightIn(max = 360.dp),
            ) {
                for (item in catalog.languages) {
                    val chosen = item.name == language
                    DropdownMenuItem(
                        text = { Text(item.name, style = gaya(14.sp, if (chosen) FontWeight.SemiBold else FontWeight.Normal)) },
                        trailingIcon = if (chosen) {
                            { Icon(Ikon.Centang, contentDescription = "Terpilih", tint = Warna.AksenTeks, modifier = Modifier.size(18.dp)) }
                        } else {
                            null
                        },
                        onClick = {
                            choosing = false
                            vm.store.update { it.copy(translateTo = item.code) }
                        },
                    )
                }
            }
        }
    }

    SwitchRow(
        LATIN,
        "Lirik berhuruf Jepang, Korea, Arab, dan huruf lain diberi cara bacanya. Barisnya juga dikirim ke Google Terjemahan.",
        settings.latin,
        finder,
    ) { on -> vm.store.update { it.copy(latin = on) } }

    Choices(LYRICS_SIZE, null, LyricsSize.entries, settings.lyricsSize, { it.label }, finder) { size ->
        vm.store.update { it.copy(lyricsSize = size) }
    }
}

/** Kartu pengaturan dengan beberapa pilihan yang bersebelahan. [detail] keterangan di bawah judulnya. */
@Composable
private fun <T> Choices(
    title: String,
    detail: String?,
    options: List<T>,
    chosen: T,
    label: (T) -> String,
    finder: Finder,
    onChoose: (T) -> Unit,
) {
    Column(Modifier.mark(title, finder).card().padding(horizontal = 16.dp, vertical = 14.dp)) {
        Text(title, style = Gaya.Utama)
        if (detail != null) {
            Spacer(Modifier.height(2.dp))
            Text(detail, style = Gaya.Kecil)
        }
        Spacer(Modifier.height(10.dp))
        Row(Modifier.fillMaxWidth().clip(RoundedCornerShape(50)).background(Warna.Panel).padding(3.dp)) {
            for (option in options) {
                val on = option == chosen
                Box(
                    Modifier
                        .weight(1f)
                        .clip(RoundedCornerShape(50))
                        .background(if (on) Warna.Aksen else Color.Transparent)
                        .selectable(selected = on, role = Role.RadioButton) { onChoose(option) }
                        .padding(vertical = 9.dp),
                    contentAlignment = Alignment.Center,
                ) {
                    Text(label(option), style = gaya(14.sp, FontWeight.SemiBold, if (on) Warna.DiAksen else Warna.Redup))
                }
            }
        }
    }
}

@Composable
private fun HomeSection(vm: AppVm, settings: Settings, finder: Finder) {
    Choices(
        HOME_MUSIC,
        "Yang tampil lebih dulu selama belum masuk dengan akun Google. Setelah masuk, isinya mengikuti akun Anda.",
        HomeMusic.entries,
        settings.homeMusic,
        { it.label },
        finder,
    ) { vm.chooseHomeMusic(it) }
}

@Composable
private fun ThemeSection(vm: AppVm, settings: Settings, finder: Finder, columns: Int) {
    // Contoh tema yang mengikuti sampul memerlukan warna sampul lagu yang diputar.
    DisposableEffect(Unit) {
        vm.choosingTheme.value = true
        onDispose { vm.choosingTheme.value = false }
    }
    val looks = looks(vm, settings)
    val play by vm.hub.state.collectAsStateWithLifecycle()
    val accent = looks.accents.firstOrNull { it.id == settings.accent } ?: looks.accents.first()
    Column(Modifier.mark(ACCENT, finder).card().fillMaxWidth().padding(horizontal = 16.dp, vertical = 14.dp)) {
        Text(ACCENT, style = Gaya.Utama)
        Text(accent.name, style = Gaya.Kecil)
        Spacer(Modifier.height(10.dp))
        FlowRow(horizontalArrangement = Arrangement.spacedBy(3.dp), verticalArrangement = Arrangement.spacedBy(4.dp)) {
            for (item in looks.accents) {
                AccentDot(item, selected = item.id == accent.id) { vm.store.update { it.copy(accent = item.id) } }
            }
        }
    }
    val chosen = looks.themes.firstOrNull { it.id == settings.theme } ?: looks.themes.first()
    Column(
        Modifier.padding(top = 6.dp).mark(THEME, finder).padding(2.dp),
        verticalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        for (row in looks.themes.chunked(columns)) {
            Row(horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                for (item in row) {
                    ThemeCard(
                        choice = item,
                        picture = play.song?.thumb?.takeIf { item.id == COVER_THEME },
                        selected = item.id == chosen.id,
                        modifier = Modifier.weight(1f),
                    ) { vm.store.update { it.copy(theme = item.id) } }
                }
                repeat(columns - row.size) { Spacer(Modifier.weight(1f)) }
            }
        }
    }
    SwitchRow(
        BACKDROP,
        "Halaman Sedang diputar memakai sampul lagu yang dikaburkan sebagai latar.",
        settings.blurredBackdrop,
        finder,
    ) { on -> vm.store.update { it.copy(blurredBackdrop = on) } }
}

@Composable
private fun AccountSection(vm: AppVm) {
    when (val account = vm.account) {
        is AccountUi.SignedIn -> {
            Row(Modifier.padding(top = 4.dp), verticalAlignment = Alignment.CenterVertically) {
                Avatar(account.account, 52.dp)
                Spacer(Modifier.width(14.dp))
                Column(Modifier.weight(1f)) {
                    Text("Masuk sebagai ${account.account.name}", style = Gaya.Utama, maxLines = 1, overflow = TextOverflow.Ellipsis)
                    account.account.handle?.let { Text(it, style = Gaya.Kecil, maxLines = 1) }
                }
            }
            Spacer(Modifier.height(12.dp))
            Text(
                "Playlist, album, penyanyi yang diikuti, dan riwayat YouTube Music akun ini tampil di Koleksi. Keluar menghapus sesinya dari HP ini.",
                style = Gaya.Biasa,
            )
            Spacer(Modifier.height(12.dp))
            Pill("Keluar", look = PillLook.Outline, description = SIGN_OUT) { vm.signOut() }
        }
        AccountUi.Checking -> Row(Modifier.padding(vertical = 8.dp), verticalAlignment = Alignment.CenterVertically) {
            CircularProgressIndicator(color = Warna.Aksen, strokeWidth = 2.dp, modifier = Modifier.size(18.dp))
            Spacer(Modifier.width(10.dp))
            Text("Memeriksa sesi Google", style = Gaya.Biasa)
        }
        else -> {
            when (account) {
                AccountUi.Expired -> Lead(SESSION_EXPIRED)
                is AccountUi.Failed -> Lead("Masuk belum berhasil. ${account.message}")
                else -> {}
            }
            Text(SIGN_IN_ABOUT, style = Gaya.Biasa)
            Spacer(Modifier.height(8.dp))
            Text(SIGN_IN_RISK, style = Gaya.Biasa)
            Spacer(Modifier.height(14.dp))
            Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                Pill("Masuk dengan Google") { vm.startSignIn() }
                // Sesi yang tidak dikenali masih tersimpan, jadi bisa dihapus juga.
                if (account == AccountUi.Expired) {
                    Pill("Keluar", look = PillLook.Outline, description = SIGN_OUT) { vm.signOut() }
                }
            }
        }
    }
}

@Composable
private fun Lead(text: String) {
    Text(text, style = Gaya.Biasa.copy(color = Warna.Peringatan))
    Spacer(Modifier.height(8.dp))
}

@Composable
private fun DataSection(vm: AppVm, finder: Finder) {
    val library by vm.store.library.collectAsStateWithLifecycle()
    Text(
        "Koleksi dan pengaturan tersimpan di HP ini, di folder milik aplikasi.",
        style = Gaya.Biasa,
        modifier = Modifier.padding(horizontal = 4.dp, vertical = 2.dp),
    )
    val songs = library.history.size
    Setting(
        PLAY_HISTORY,
        if (songs > 0) "$songs lagu terakhir, tampil di Koleksi." else "Belum ada lagu di riwayat putar.",
        Modifier.mark(PLAY_HISTORY, finder).card(),
    ) { if (songs > 0) Pill("Hapus", look = PillLook.Outline, description = "Hapus riwayat putar") { vm.store.clearHistory() } }
    val words = library.searches.size
    Setting(
        SEARCH_HISTORY,
        if (words > 0) "$words kata kunci terakhir, tampil di bawah kolom cari." else "Belum ada kata kunci yang diingat.",
        Modifier.mark(SEARCH_HISTORY, finder).card(),
    ) { if (words > 0) Pill("Hapus", look = PillLook.Outline, description = "Hapus riwayat pencarian") { vm.clearSearches() } }
}

@Composable
private fun AboutSection(vm: AppVm, settings: Settings, finder: Finder) {
    val context = LocalContext.current
    val catalog = Repo.catalog
    Row(Modifier.padding(start = 2.dp, top = 4.dp, bottom = 6.dp), verticalAlignment = Alignment.CenterVertically) {
        Logo(52.dp)
        Spacer(Modifier.width(14.dp))
        Column {
            Text("BFTX Musik", style = Gaya.JudulBagian)
            Text("Pemutar YouTube Music untuk Windows dan Android.", style = Gaya.Kecil)
        }
    }

    val update = vm.update
    val detail = when (update) {
        UpdateUi.Unknown -> null
        UpdateUi.Checking -> "Mencari versi baru di GitHub."
        UpdateUi.Latest -> "Ini versi terbaru."
        UpdateUi.Failed -> "Versi baru tidak bisa dicek. Periksa sambungan internet."
        is UpdateUi.Newer -> "Versi ${update.version} sudah bisa diunduh."
    }
    Column(Modifier.mark(VERSION, finder).card().fillMaxWidth().padding(horizontal = 16.dp, vertical = 14.dp)) {
        Text("$VERSION ${catalog.version}", style = Gaya.Utama)
        if (detail != null) Text(detail, style = Gaya.Kecil)
        Spacer(Modifier.height(10.dp))
        FlowRow(horizontalArrangement = Arrangement.spacedBy(10.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            when (update) {
                is UpdateUi.Newer -> Pill("Buka halaman unduhan", icon = Ikon.Unduh) { openUrl(context, catalog.website) }
                else -> {
                    val label = if (update == UpdateUi.Latest || update == UpdateUi.Failed) "Cek lagi" else "Cek versi baru"
                    Pill(label, look = PillLook.Outline, description = "Cek versi baru") { vm.checkUpdate() }
                }
            }
            if (remember { Repo.news(null).isNotEmpty() }) {
                Pill("Yang baru", look = PillLook.Outline, description = "Lihat yang baru di versi ini") { vm.showNews() }
            }
        }
    }
    SwitchRow(CHECK_UPDATES, "Sekali sehari aplikasi melihat nomor versi terbaru di GitHub.", settings.checkUpdates, finder) { on ->
        vm.store.update { it.copy(checkUpdates = on) }
    }

    Heading(SOURCE, finder)
    Text(
        "Kode sumbernya terbuka dengan lisensi GNU GPL versi 3 atau yang lebih baru. Liriknya dari LRCLIB dan YouTube Music, terjemahannya dari Google Terjemahan.",
        style = Gaya.Biasa,
        modifier = Modifier.padding(horizontal = 4.dp),
    )
    Row(Modifier.padding(top = 4.dp), horizontalArrangement = Arrangement.spacedBy(10.dp)) {
        Pill("Buka GitHub", look = PillLook.Outline, description = "Buka halaman BFTX Musik di GitHub") { openUrl(context, REPOSITORY) }
        Pill("Buka situs", look = PillLook.Outline, description = "Buka situs BFTX Musik") { openUrl(context, catalog.website) }
    }
}
