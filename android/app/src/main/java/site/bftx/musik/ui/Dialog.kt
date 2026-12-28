package site.bftx.musik.ui

import androidx.activity.compose.BackHandler
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.slideInVertically
import androidx.compose.animation.slideOutVertically
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.systemBarsPadding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.SideEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.paneTitle
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp

/**
 * Dialog tentang [about] di atas halaman yang sedang dibuka. Null berarti tertutup. [onClose] dipanggil kalau
 * tombol kembali atau peredup di belakangnya ditekan.
 */
@Composable
fun <T : Any> DialogLayer(about: T?, onClose: () -> Unit, card: @Composable (T) -> Unit) {
    // Isi terakhirnya diingat, supaya dialognya tidak kosong selagi memudar keluar.
    var last by remember { mutableStateOf<T?>(null) }
    SideEffect { if (about != null) last = about }
    BackHandler(enabled = about != null, onBack = onClose)
    Box(Modifier.fillMaxSize()) {
        AnimatedVisibility(about != null, enter = fadeIn(tween(Gerak.HALAMAN)), exit = fadeOut(tween(Gerak.HILANG))) {
            Scrim(onClose)
        }
        AnimatedVisibility(
            about != null,
            modifier = Modifier.align(Alignment.Center),
            enter = fadeIn(tween(Gerak.HILANG)) + slideInVertically(tween(Gerak.HALAMAN)) { it / 12 },
            exit = fadeOut(tween(Gerak.HILANG)) + slideOutVertically(tween(Gerak.HILANG)) { it / 12 },
        ) {
            (about ?: last)?.let { card(it) }
        }
    }
}

/** Kartu sebuah dialog: [title], tombol silang, lalu isinya. */
@Composable
fun DialogCard(title: String, onClose: () -> Unit, content: @Composable ColumnScope.() -> Unit) {
    val shape = RoundedCornerShape(24.dp)
    Column(
        Modifier
            .systemBarsPadding()
            .imePadding()
            .padding(20.dp)
            .widthIn(max = 400.dp)
            .fillMaxWidth()
            .clip(shape)
            .background(Warna.Panel)
            .border(1.dp, Warna.Garis, shape)
            .holdTaps()
            .semantics { paneTitle = title }
            .padding(top = 6.dp, bottom = 20.dp),
    ) {
        Row(Modifier.padding(start = 20.dp, end = 6.dp), verticalAlignment = Alignment.CenterVertically) {
            Text(title, style = Gaya.JudulBagian, modifier = Modifier.weight(1f).semantics { heading() })
            IconButton(onClick = onClose) {
                Icon(Ikon.Tutup, contentDescription = "Tutup dialog", tint = Warna.Redup)
            }
        }
        content()
    }
}
