package site.bftx.musik.ui

import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.Spring
import androidx.compose.animation.core.spring
import androidx.compose.animation.core.tween
import androidx.compose.foundation.layout.size
import androidx.compose.material3.Icon
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LocalLifecycleOwner
import androidx.lifecycle.repeatOnLifecycle
import kotlinx.coroutines.CoroutineScope

/**
 * Lama animasi kecil di aplikasi. Semuanya pendek supaya terasa halus tanpa membuat pengguna
 * menunggu. Kalau animasi dimatikan di Opsi pengembang atau Aksesibilitas, Compose langsung
 * menyelesaikannya.
 */
object Gerak {
    /** Halaman atau isi tab yang berganti. */
    const val HALAMAN = 220

    /** Isi yang hilang, sedikit lebih cepat dari yang muncul. */
    const val HILANG = 150

    /** Warna atau sorotan yang berpindah. */
    const val WARNA = 180

    /** Lembar Pengaturan yang naik dari bawah. */
    const val LEMBAR = 280

    /** Warna seluruh aplikasi yang berganti tema. */
    const val TEMA = 350
}

/**
 * Menjalankan [block] selama aplikasinya tampil di layar. Dihentikan saat layar mati atau aplikasi
 * lain dibuka, dan dimulai lagi dari awal saat tampil lagi.
 */
@Composable
fun WhileShown(vararg keys: Any?, block: suspend CoroutineScope.() -> Unit) {
    val owner = LocalLifecycleOwner.current
    LaunchedEffect(owner, *keys) { owner.repeatOnLifecycle(Lifecycle.State.STARTED, block) }
}

/** Tanda hati yang membesar sesaat setiap kali disukai atau batal disukai. */
@Composable
fun HeartIcon(liked: Boolean, description: String, tint: Color, size: Dp = 24.dp) {
    val scale = remember { Animatable(1f) }
    var last by remember { mutableStateOf(liked) }
    LaunchedEffect(liked) {
        if (liked != last) {
            last = liked
            scale.animateTo(1.3f, tween(110))
            scale.animateTo(1f, spring(dampingRatio = Spring.DampingRatioMediumBouncy, stiffness = Spring.StiffnessMedium))
        }
    }
    Icon(
        if (liked) Ikon.Hati else Ikon.HatiKosong,
        contentDescription = description,
        tint = tint,
        modifier = Modifier
            .size(size)
            .graphicsLayer {
                scaleX = scale.value
                scaleY = scale.value
            },
    )
}
