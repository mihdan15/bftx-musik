package site.bftx.musik.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import site.bftx.musik.data.Change
import site.bftx.musik.data.News

/** Yang baru, yang tampil sekali sesudah aplikasinya diperbarui atau dibuka dari bagian Tentang. */
@Composable
fun NewsLayer(vm: AppVm) {
    DialogLayer(vm.news, onClose = { vm.closeNews() }) { told ->
        DialogCard("Yang baru di versi ${told.first().version}", onClose = { vm.closeNews() }) { NewsList(told) { vm.closeNews() } }
    }
}

/** Yang digulung hanya daftarnya, supaya tombolnya selalu terlihat. */
@Composable
private fun ColumnScope.NewsList(told: List<News>, onClose: () -> Unit) {
    Column(
        Modifier
            .weight(1f, fill = false)
            .padding(top = 8.dp)
            .heightIn(max = 460.dp)
            .verticalScroll(rememberScrollState())
            .padding(horizontal = 20.dp),
        verticalArrangement = Arrangement.spacedBy(16.dp),
    ) {
        told.forEachIndexed { index, news ->
            if (index > 0) Text("Versi ${news.version}", style = Gaya.Utama, modifier = Modifier.semantics { heading() })
            news.changes.forEach { ChangeRow(it) }
        }
    }
    Row(Modifier.fillMaxWidth().padding(start = 20.dp, end = 20.dp, top = 20.dp), horizontalArrangement = Arrangement.End) {
        Pill("Tutup", onClick = onClose)
    }
}

/** Satu perubahan: ikonnya, namanya, dan di mana menemukannya. */
@Composable
private fun ChangeRow(change: Change) {
    Row {
        Box(
            Modifier.size(40.dp).clip(RoundedCornerShape(12.dp)).background(Warna.Aksen.copy(alpha = 0.2f)),
            contentAlignment = Alignment.Center,
        ) {
            val icon = when (change.mark) {
                "offline" -> Ikon.Offline
                "lyrics" -> Ikon.Lirik
                "queue" -> Ikon.Antrean
                "related" -> Ikon.Radio
                else -> Ikon.Nada
            }
            Icon(icon, contentDescription = null, tint = Warna.AksenTeks, modifier = Modifier.size(22.dp))
        }
        Spacer(Modifier.width(14.dp))
        Column {
            Text(change.title, style = Gaya.Utama)
            Text(change.text, style = Gaya.Biasa)
        }
    }
}
