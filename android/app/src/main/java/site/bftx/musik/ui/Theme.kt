package site.bftx.musik.ui

import androidx.compose.animation.core.animate
import androidx.compose.animation.core.tween
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ProvideTextStyle
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.ReadOnlyComposable
import androidx.compose.runtime.compositionLocalOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.Font
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.TextUnit
import androidx.compose.ui.unit.sp
import site.bftx.musik.R
import site.bftx.musik.data.Palet

/** Warna tema yang sedang dipakai. */
val LocalPalet = compositionLocalOf<Palet> { error("TemaMusik belum dipasang") }

/** Warna BFTX Musik menurut tema yang dipilih, sama dengan versi desktop. */
object Warna {
    val Latar: Color @Composable @ReadOnlyComposable get() = LocalPalet.current.bg
    val Panel: Color @Composable @ReadOnlyComposable get() = LocalPalet.current.panel
    val Permukaan: Color @Composable @ReadOnlyComposable get() = LocalPalet.current.surface
    val PermukaanTinggi: Color @Composable @ReadOnlyComposable get() = LocalPalet.current.surfaceHigh
    val Garis: Color @Composable @ReadOnlyComposable get() = LocalPalet.current.line

    /** Judul dan ikon yang paling jelas. */
    val Kuat: Color @Composable @ReadOnlyComposable get() = LocalPalet.current.strong
    val Teks: Color @Composable @ReadOnlyComposable get() = LocalPalet.current.text
    val Redup: Color @Composable @ReadOnlyComposable get() = LocalPalet.current.muted
    val Samar: Color @Composable @ReadOnlyComposable get() = LocalPalet.current.faint
    val Aksen: Color @Composable @ReadOnlyComposable get() = LocalPalet.current.accent

    /** Tulisan dan ikon di atas [Aksen]. */
    val DiAksen: Color @Composable @ReadOnlyComposable get() = LocalPalet.current.onAccent

    /** Aksen yang terbaca sebagai tulisan. */
    val AksenTeks: Color @Composable @ReadOnlyComposable get() = LocalPalet.current.accentText
    val Peringatan: Color @Composable @ReadOnlyComposable get() = LocalPalet.current.warn

    /** Tombol yang menghapus sesuatu untuk seterusnya. */
    val Bahaya: Color @Composable @ReadOnlyComposable get() = LocalPalet.current.danger

    /** Peredup gambar supaya tulisan terang di atasnya terbaca. */
    val Bayang: Color @Composable @ReadOnlyComposable get() = LocalPalet.current.shade
}

val Jakarta = FontFamily(
    Font(R.font.plus_jakarta_sans_regular, FontWeight.Normal),
    Font(R.font.plus_jakarta_sans_semibold, FontWeight.SemiBold),
    Font(R.font.plus_jakarta_sans_bold, FontWeight.Bold),
)

/** Huruf untuk angka waktu, supaya lebarnya tidak berubah-ubah. */
val Mono = FontFamily(Font(R.font.geist_mono_regular, FontWeight.Normal))

@Composable
@ReadOnlyComposable
fun gaya(size: TextUnit, weight: FontWeight = FontWeight.Normal, color: Color = Warna.Teks): TextStyle =
    TextStyle(fontFamily = Jakarta, fontSize = size, fontWeight = weight, color = color)

object Gaya {
    val Judul: TextStyle @Composable @ReadOnlyComposable get() = gaya(30.sp, FontWeight.Bold, Warna.Kuat)
    val JudulBagian: TextStyle @Composable @ReadOnlyComposable get() = gaya(20.sp, FontWeight.Bold, Warna.Kuat)
    val Utama: TextStyle @Composable @ReadOnlyComposable get() = gaya(15.sp, FontWeight.SemiBold)
    val Biasa: TextStyle @Composable @ReadOnlyComposable get() = gaya(14.sp, color = Warna.Redup)
    val Kecil: TextStyle @Composable @ReadOnlyComposable get() = gaya(12.5.sp, color = Warna.Redup)
    val Waktu: TextStyle
        @Composable @ReadOnlyComposable
        get() = TextStyle(fontFamily = Mono, fontSize = 12.sp, color = Warna.Redup)
}

/** Memasang warna [palet] untuk [content]. */
@Composable
fun TemaMusik(palet: Palet, content: @Composable () -> Unit) {
    val colors = remember(palet) {
        (if (palet.dark) darkColorScheme() else lightColorScheme()).copy(
            primary = palet.accent,
            onPrimary = palet.onAccent,
            secondary = palet.accentText,
            onSecondary = palet.bg,
            background = palet.bg,
            onBackground = palet.text,
            surface = palet.panel,
            onSurface = palet.text,
            surfaceVariant = palet.surface,
            onSurfaceVariant = palet.muted,
            surfaceContainer = palet.panel,
            surfaceContainerHigh = palet.surface,
            surfaceContainerHighest = palet.surfaceHigh,
            outline = palet.faint,
            outlineVariant = palet.line,
            error = palet.warn,
        )
    }
    CompositionLocalProvider(LocalPalet provides palet) {
        MaterialTheme(colorScheme = colors) {
            ProvideTextStyle(gaya(14.sp), content)
        }
    }
}

/** Isi di atas foto atau sampul: tulisannya selalu terang, juga di tema terang. */
@Composable
fun DiAtasGambar(content: @Composable () -> Unit) {
    val over = LocalPalet.current.picture
    if (over == null) content() else TemaMusik(over, content)
}

/** Warna yang berpindah perlahan setiap kali [palet] berganti. */
@Composable
fun berpindah(palet: Palet): Palet {
    var shown by remember { mutableStateOf(palet) }
    LaunchedEffect(palet) {
        val from = shown
        if (from != palet) animate(0f, 1f, animationSpec = tween(Gerak.TEMA)) { t, _ -> shown = from.toward(palet, t) }
    }
    return shown
}
