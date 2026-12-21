package site.bftx.musik.ui

import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ProvideTextStyle
import androidx.compose.material3.darkColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.Font
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.TextUnit
import androidx.compose.ui.unit.sp
import site.bftx.musik.R

/** Warna BFTX Musik, sama dengan versi desktop: gelap dengan satu aksen pink. */
object Warna {
    val Latar = Color(0xFF060817)
    val Panel = Color(0xFF0D1027)
    val Permukaan = Color(0xFF171B3B)
    val PermukaanTinggi = Color(0xFF222752)
    val Garis = Color(0xFF1C2146)
    val Teks = Color(0xFFF4F6FF)
    val Redup = Color(0xFFA3AACF)
    val Samar = Color(0xFF676F98)
    val Pink = Color(0xFFEC4899)
    val Aksen = Color(0xFFF9A8D4)
    val Peringatan = Color(0xFFFFA8B8)
}

val Jakarta = FontFamily(
    Font(R.font.plus_jakarta_sans_regular, FontWeight.Normal),
    Font(R.font.plus_jakarta_sans_semibold, FontWeight.SemiBold),
    Font(R.font.plus_jakarta_sans_bold, FontWeight.Bold),
)

/** Huruf untuk angka waktu, supaya lebarnya tidak berubah-ubah. */
val Mono = FontFamily(Font(R.font.geist_mono_regular, FontWeight.Normal))

fun gaya(size: TextUnit, weight: FontWeight = FontWeight.Normal, color: Color = Warna.Teks): TextStyle =
    TextStyle(fontFamily = Jakarta, fontSize = size, fontWeight = weight, color = color)

object Gaya {
    val Judul = gaya(30.sp, FontWeight.Bold)
    val JudulBagian = gaya(20.sp, FontWeight.Bold)
    val Utama = gaya(15.sp, FontWeight.SemiBold)
    val Biasa = gaya(14.sp, color = Warna.Redup)
    val Kecil = gaya(12.5.sp, color = Warna.Redup)
    val Waktu = TextStyle(fontFamily = Mono, fontSize = 12.sp, color = Warna.Redup)
}

@Composable
fun TemaMusik(content: @Composable () -> Unit) {
    val colors = darkColorScheme(
        primary = Warna.Pink,
        onPrimary = Color.White,
        secondary = Warna.Aksen,
        onSecondary = Warna.Latar,
        background = Warna.Latar,
        onBackground = Warna.Teks,
        surface = Warna.Panel,
        onSurface = Warna.Teks,
        surfaceVariant = Warna.Permukaan,
        onSurfaceVariant = Warna.Redup,
        surfaceContainer = Warna.Panel,
        surfaceContainerHigh = Warna.Permukaan,
        surfaceContainerHighest = Warna.PermukaanTinggi,
        outline = Warna.Samar,
        outlineVariant = Warna.Garis,
        error = Warna.Peringatan,
    )
    MaterialTheme(colorScheme = colors) {
        ProvideTextStyle(gaya(14.sp), content)
    }
}
