package site.bftx.musik.data

import androidx.compose.runtime.Immutable
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.lerp
import org.json.JSONArray
import org.json.JSONObject

/** Tema yang mengikuti warna sampul lagu yang diputar. */
const val COVER_THEME = "sampul"

/** Semua warna satu tema. Hitungannya di mesin, di crates/core/src/palette.rs. */
@Immutable
data class Palet(
    /** Latarnya gelap dan tulisannya terang. */
    val dark: Boolean,
    /** Tombol utama, lagu yang sedang diputar, batang posisi, dan tanda hati. */
    val accent: Color,
    /** Tulisan dan ikon di atas [accent]. */
    val onAccent: Color,
    /** Aksen yang terbaca sebagai tulisan. */
    val accentText: Color,
    val bg: Color,
    val panel: Color,
    val surface: Color,
    val surfaceHigh: Color,
    val line: Color,
    /** Tulisan dan ikon paling jelas. */
    val strong: Color,
    val text: Color,
    val muted: Color,
    val faint: Color,
    val warn: Color,
    /** Tombol yang menghapus sesuatu untuk seterusnya. */
    val danger: Color,
    /** Warna gelap untuk meredupkan gambar, juga di tema terang. */
    val shade: Color,
    /** Warna untuk isi di atas gambar. Kosong kalau sama dengan tema ini. */
    val picture: Palet? = null,
) {
    /** Campuran tema ini dan [to], untuk berpindah perlahan. [t] 0 memberi tema ini, 1 memberi [to]. */
    fun toward(to: Palet, t: Float): Palet {
        if (t <= 0f || this == to) return this
        if (t >= 1f) return to
        return Palet(
            dark = if (t < 0.5f) dark else to.dark,
            accent = lerp(accent, to.accent, t),
            onAccent = lerp(onAccent, to.onAccent, t),
            accentText = lerp(accentText, to.accentText, t),
            bg = lerp(bg, to.bg, t),
            panel = lerp(panel, to.panel, t),
            surface = lerp(surface, to.surface, t),
            surfaceHigh = lerp(surfaceHigh, to.surfaceHigh, t),
            line = lerp(line, to.line, t),
            strong = lerp(strong, to.strong, t),
            text = lerp(text, to.text, t),
            muted = lerp(muted, to.muted, t),
            faint = lerp(faint, to.faint, t),
            warn = lerp(warn, to.warn, t),
            danger = lerp(danger, to.danger, t),
            shade = lerp(shade, to.shade, t),
            picture = if (picture == null && to.picture == null) null else (picture ?: this).toward(to.picture ?: to, t),
        )
    }
}

data class ThemeChoice(val id: String, val name: String, val palet: Palet)

/** Pilihan aksen. [id] kosong untuk aksen bawaan tema. */
data class AccentChoice(val id: String?, val name: String, val color: Color)

data class Looks(val themes: List<ThemeChoice>, val accents: List<AccentChoice>)

/** Membaca warna dari mesin. Tiap warna satu bilangan `0xAARRGGBB`. */
object PaletJson {
    fun palet(o: JSONObject): Palet {
        val color = { name: String -> Color(o.getLong(name)) }
        return Palet(
            dark = o.getBoolean("dark"),
            accent = color("accent"),
            onAccent = color("onAccent"),
            accentText = color("accentText"),
            bg = color("bg"),
            panel = color("panel"),
            surface = color("surface"),
            surfaceHigh = color("surfaceHigh"),
            line = color("line"),
            strong = color("strong"),
            text = color("text"),
            muted = color("muted"),
            faint = color("faint"),
            warn = color("warn"),
            danger = color("danger"),
            shade = color("shade"),
            picture = o.optJSONObject("picture")?.let(::palet),
        )
    }

    fun looks(o: JSONObject): Looks {
        val each = { list: JSONArray -> (0 until list.length()).map { list.getJSONObject(it) } }
        return Looks(
            themes = each(o.getJSONArray("themes")).map {
                ThemeChoice(it.getString("id"), it.getString("name"), palet(it.getJSONObject("palette")))
            },
            accents = each(o.getJSONArray("accents")).map {
                AccentChoice(Json.str(it, "id"), it.getString("name"), Color(it.getLong("color")))
            },
        )
    }
}
