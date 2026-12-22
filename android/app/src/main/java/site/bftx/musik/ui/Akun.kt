package site.bftx.musik.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import coil.compose.AsyncImage
import site.bftx.musik.data.Account

/** Foto akun yang bulat. Selama fotonya belum ada, yang tampil huruf pertama namanya. */
@Composable
fun Avatar(account: Account, side: Dp, modifier: Modifier = Modifier) {
    val pixels = pixels(side)
    // Hurufnya mengikuti besar lingkarannya, bukan ukuran tulisan di pengaturan HP.
    val letter = with(LocalDensity.current) { (side * 0.42f).toSp() }
    Box(modifier.size(side).clip(CircleShape).background(Warna.PermukaanTinggi), contentAlignment = Alignment.Center) {
        Text(
            account.name.trim().take(1).uppercase(),
            style = gaya(letter, FontWeight.Bold, Warna.Kuat),
            modifier = Modifier.clearAndSetSemantics {},
        )
        if (account.photo != null) {
            AsyncImage(
                model = Images.sized(account.photo, pixels),
                contentDescription = null,
                contentScale = ContentScale.Crop,
                modifier = Modifier.fillMaxSize(),
            )
        }
    }
}

/**
 * Tombol di kanan atas halaman utama. Setelah masuk dengan akun Google, isinya foto akun itu, dan
 * mengetuknya membuka menu akunnya. Sebelumnya, isinya gerigi yang membuka Pengaturan.
 */
@Composable
fun AccountButton(vm: AppVm) {
    val state = vm.account
    if (state !is AccountUi.SignedIn) {
        IconButton(onClick = { vm.openSettings() }) {
            if (state == AccountUi.Checking) {
                CircularProgressIndicator(
                    color = Warna.Aksen,
                    strokeWidth = 2.dp,
                    modifier = Modifier.size(22.dp).semantics { contentDescription = "Pengaturan, sedang masuk ke akun Google" },
                )
            } else {
                Icon(Ikon.Pengaturan, contentDescription = "Pengaturan", tint = Warna.Redup)
            }
        }
        return
    }
    val account = state.account
    var open by remember { mutableStateOf(false) }
    Box {
        IconButton(onClick = { open = true }, modifier = Modifier.semantics { contentDescription = "Akun ${account.name}" }) {
            Avatar(account, 32.dp)
        }
        Menu(open, onDismiss = { open = false }) {
            Row(
                Modifier.widthIn(max = 280.dp).padding(start = 14.dp, end = 20.dp, top = 4.dp, bottom = 8.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Avatar(account, 40.dp)
                Spacer(Modifier.width(12.dp))
                Column {
                    Text(account.name, style = Gaya.Utama, maxLines = 1, overflow = TextOverflow.Ellipsis)
                    account.handle?.let { Text(it, style = Gaya.Kecil, maxLines = 1, overflow = TextOverflow.Ellipsis) }
                }
            }
            MenuLine()
            MenuItem("Pengaturan", Ikon.Pengaturan) {
                open = false
                vm.openSettings()
            }
            MenuItem("Keluar", Ikon.Keluar) {
                open = false
                vm.signOut()
            }
        }
    }
}
