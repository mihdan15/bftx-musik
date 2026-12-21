package site.bftx.musik.ui

import android.content.Intent
import android.net.Uri
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Switch
import androidx.compose.material3.SwitchDefaults
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle

private const val REPOSITORY = "https://github.com/mihdan15/bftx-musik"

const val SIGN_IN_ABOUT =
    "Masuk dengan akun Google untuk membuka playlist, album, penyanyi yang diikuti, dan riwayat YouTube Music Anda di Koleksi. Halaman masuknya halaman Google sendiri, jadi BFTX Musik tidak melihat kata sandi Anda."
const val SIGN_IN_RISK =
    "Yang disimpan hanya kuki sesi untuk youtube.com, terenkripsi dengan kunci di HP ini. YouTube tidak mengizinkan aplikasi tidak resmi memakai akun, jadi Google bisa saja membatasi akun yang dipakai di sini."

@Composable
fun SettingsScreen(vm: AppVm) {
    val settings by vm.store.settings.collectAsStateWithLifecycle()
    val context = LocalContext.current
    val version = remember {
        runCatching { context.packageManager.getPackageInfo(context.packageName, 0).versionName }.getOrNull() ?: ""
    }
    Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(horizontal = 16.dp, vertical = 14.dp)) {
        Text("Pengaturan", style = Gaya.Judul)

        Heading("Akun Google")
        AccountSettings(vm)

        Heading("Pemutaran")
        SwitchRow(
            "Putar lagu serupa setelah antrean habis",
            "Lagu serupa diambil dari radio YouTube Music untuk lagu terakhir di antrean. Tidak berlaku selama antrean diulang.",
            settings.autoplay,
        ) { vm.store.setAutoplay(it) }
        Spacer(Modifier.height(8.dp))
        SwitchRow(
            "Samakan kekerasan suara",
            "Lagu yang lebih nyaring dari acuan YouTube dipelankan, jadi pindah lagu tidak tiba-tiba lebih keras.",
            settings.normalize,
        ) { vm.store.setNormalize(it) }

        Heading("Data")
        Text("Koleksi dan pengaturan tersimpan di HP ini, di folder milik aplikasi.", style = Gaya.Biasa)
        Spacer(Modifier.height(10.dp))
        Pill("Hapus riwayat putar", look = PillLook.Outline) { vm.store.clearHistory() }

        Heading("Tentang")
        Text(
            "BFTX Musik $version. Pemutar YouTube Music untuk Android, bisa dipakai dengan atau tanpa akun Google. Lirik dari LRCLIB dan YouTube Music. Kode sumbernya terbuka dengan lisensi GNU GPL versi 3 atau yang lebih baru.",
            style = Gaya.Biasa,
        )
        Spacer(Modifier.height(10.dp))
        Pill("Buka GitHub", look = PillLook.Outline, description = "Buka halaman BFTX Musik di GitHub") {
            runCatching { context.startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(REPOSITORY))) }
        }
        Spacer(Modifier.height(24.dp))
    }
}

@Composable
private fun Heading(text: String) {
    Text(text, style = Gaya.JudulBagian, modifier = Modifier.padding(top = 26.dp, bottom = 8.dp))
}

@Composable
private fun AccountSettings(vm: AppVm) {
    when (val account = vm.account) {
        is AccountUi.SignedIn -> {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Cover(account.account.photo, 52.dp, round = true)
                Spacer(Modifier.width(14.dp))
                Column(Modifier.weight(1f)) {
                    Text("Masuk sebagai ${account.account.name}", style = Gaya.Utama, maxLines = 1, overflow = TextOverflow.Ellipsis)
                    account.account.handle?.let { Text(it, style = Gaya.Kecil, maxLines = 1) }
                }
            }
            Spacer(Modifier.height(10.dp))
            Text(
                "Playlist, album, penyanyi yang diikuti, dan riwayat YouTube Music akun ini tampil di Koleksi. Keluar menghapus sesinya dari HP ini.",
                style = Gaya.Biasa,
            )
            Spacer(Modifier.height(10.dp))
            Pill("Keluar", look = PillLook.Outline, description = "Keluar dari akun Google") { vm.signOut() }
        }
        AccountUi.Checking -> Row(verticalAlignment = Alignment.CenterVertically) {
            CircularProgressIndicator(color = Warna.Pink, strokeWidth = 2.dp, modifier = Modifier.size(18.dp))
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
            Spacer(Modifier.height(6.dp))
            Text(SIGN_IN_RISK, style = Gaya.Biasa)
            Spacer(Modifier.height(12.dp))
            Pill("Masuk dengan Google") { vm.startSignIn() }
        }
    }
}

@Composable
private fun Lead(text: String) {
    Text(text, style = Gaya.Biasa.copy(color = Warna.Peringatan))
    Spacer(Modifier.height(8.dp))
}

@Composable
private fun SwitchRow(title: String, detail: String, checked: Boolean, onChange: (Boolean) -> Unit) {
    Row(
        Modifier
            .fillMaxWidth()
            .clip(RoundedCornerShape(14.dp))
            .background(Warna.Panel)
            .toggleable(value = checked, role = Role.Switch, onValueChange = onChange)
            .padding(16.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Column(Modifier.weight(1f)) {
            Text(title, style = Gaya.Utama)
            Spacer(Modifier.height(2.dp))
            Text(detail, style = Gaya.Kecil)
        }
        Spacer(Modifier.width(12.dp))
        Switch(
            checked = checked,
            onCheckedChange = null,
            colors = SwitchDefaults.colors(
                checkedThumbColor = Color.White,
                checkedTrackColor = Warna.Pink,
                checkedBorderColor = Warna.Pink,
                uncheckedThumbColor = Warna.Samar,
                uncheckedTrackColor = Warna.Permukaan,
                uncheckedBorderColor = Warna.Samar,
            ),
        )
    }
}
