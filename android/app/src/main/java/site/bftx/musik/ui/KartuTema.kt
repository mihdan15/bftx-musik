package site.bftx.musik.ui

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.lerp
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import coil.compose.AsyncImage
import site.bftx.musik.data.AccentChoice
import site.bftx.musik.data.Palet
import site.bftx.musik.data.ThemeChoice

/**
 * Satu tema: contoh kecil layarnya dengan warna tema itu, dan namanya. [picture] sampul yang ikut
 * tampil di contoh tema yang mengikuti sampul.
 */
@Composable
fun ThemeCard(choice: ThemeChoice, picture: String?, selected: Boolean, modifier: Modifier = Modifier, onClick: () -> Unit) {
    val shape = RoundedCornerShape(14.dp)
    Column(
        modifier
            .clip(shape)
            .selectable(selected = selected, role = Role.RadioButton, onClick = onClick)
            .semantics { contentDescription = "Tema ${choice.name}" },
    ) {
        Box {
            ThemeSample(
                choice.palet,
                picture,
                Modifier
                    .fillMaxWidth()
                    .clip(shape)
                    .border(if (selected) 2.5.dp else 1.dp, if (selected) Warna.Aksen else Warna.Garis, shape),
            )
            if (selected) {
                Box(
                    Modifier.align(Alignment.TopEnd).padding(8.dp).size(22.dp).clip(CircleShape).background(Warna.Aksen),
                    contentAlignment = Alignment.Center,
                ) { Icon(Ikon.Centang, contentDescription = null, tint = Warna.DiAksen, modifier = Modifier.size(15.dp)) }
            }
        }
        Text(
            choice.name,
            style = gaya(13.5.sp, if (selected) FontWeight.SemiBold else FontWeight.Normal, if (selected) Warna.Kuat else Warna.Teks),
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
            modifier = Modifier.padding(start = 4.dp, end = 4.dp, top = 6.dp, bottom = 4.dp),
        )
    }
}

/** Contoh layar beranda dengan warna [palet]: judul, spanduk, sampul-sampul, dan pemutar kecil. */
@Composable
private fun ThemeSample(palet: Palet, picture: String?, modifier: Modifier) {
    BoxWithConstraints(modifier.aspectRatio(100f / 76f)) {
        val unit = maxWidth / 100
        Canvas(Modifier.fillMaxSize()) {
            val u = size.width / 100f
            val box = { x: Float, y: Float, w: Float, h: Float, round: Float, color: Color ->
                drawRoundRect(color, Offset(x * u, y * u), Size(w * u, h * u), CornerRadius(round * u))
            }
            drawRect(palet.bg)
            box(8f, 8f, 9f, 9f, 2.8f, palet.accent)
            box(21f, 10.4f, 29f, 4.4f, 2.2f, palet.strong)
            // Spanduk.
            box(8f, 22f, 84f, 24f, 5f, lerp(palet.panel, palet.accent, 0.28f))
            box(14f, 28f, 32f, 4.4f, 2.2f, palet.strong)
            box(14f, 35f, 21f, 3f, 1.5f, palet.muted)
            box(PICTURE_X, PICTURE_Y, PICTURE, PICTURE, 3f, lerp(palet.surfaceHigh, palet.accent, 0.6f))
            // Sampul-sampul satu rak.
            for (index in 0..3) box(8f + index * 21.7f, 51f, 19f, 12f, 3f, if (index == 1) palet.surfaceHigh else palet.surface)
            // Pemutar kecil.
            drawRect(palet.panel, Offset(0f, 66.5f * u), Size(size.width, size.height - 66.5f * u))
            drawRect(palet.accent, Offset(0f, 66.5f * u), Size(38f * u, 1.1f * u))
            box(8f, 69.4f, 4.8f, 4.8f, 1.2f, palet.surfaceHigh)
            box(16f, 70.4f, 30f, 2.6f, 1.3f, palet.text)
            drawCircle(palet.accent, 2.4f * u, Offset(89f * u, 71.8f * u))
        }
        if (picture != null) {
            AsyncImage(
                model = Images.sized(picture, 96),
                contentDescription = null,
                contentScale = ContentScale.Crop,
                modifier = Modifier.offset(unit * PICTURE_X, unit * PICTURE_Y).size(unit * PICTURE).clip(RoundedCornerShape(unit * 3)),
            )
        }
    }
}

/** Letak dan sisi sampul di spanduk contoh tema, per seratus lebarnya. */
private const val PICTURE_X = 71f
private const val PICTURE_Y = 26f
private const val PICTURE = 16f

/** Satu pilihan warna aksen: bulatan warnanya. Aksen bawaan tema berlubang di tengah. */
@Composable
fun AccentDot(choice: AccentChoice, selected: Boolean, onClick: () -> Unit) {
    val ring = Warna.Kuat
    Canvas(
        Modifier
            .size(33.dp)
            .clip(CircleShape)
            .selectable(selected = selected, role = Role.RadioButton, onClick = onClick)
            .semantics { contentDescription = "Aksen ${choice.name}" },
    ) {
        val radius = 10.5.dp.toPx()
        if (choice.id == null) {
            val width = 4.5.dp.toPx()
            drawCircle(choice.color, radius - width / 2f, style = Stroke(width))
        } else {
            drawCircle(choice.color, radius)
        }
        if (selected) drawCircle(ring, 15.dp.toPx(), style = Stroke(2.dp.toPx()))
    }
}
