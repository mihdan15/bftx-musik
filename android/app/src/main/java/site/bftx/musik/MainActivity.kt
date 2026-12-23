package site.bftx.musik

import android.graphics.Color
import android.graphics.drawable.ColorDrawable
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.SystemBarStyle
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.activity.viewModels
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.graphics.toArgb
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import site.bftx.musik.data.COVER_THEME
import site.bftx.musik.data.Repo
import site.bftx.musik.ui.AppRoot
import site.bftx.musik.ui.AppVm
import site.bftx.musik.ui.TemaMusik
import site.bftx.musik.ui.berpindah

class MainActivity : ComponentActivity() {
    private val vm: AppVm by viewModels()

    override fun onCreate(savedInstanceState: Bundle?) {
        // Bilah sistemnya tembus pandang. Warna ikonnya diatur AppRoot menurut tema dan halamannya.
        enableEdgeToEdge(
            statusBarStyle = SystemBarStyle.dark(Color.TRANSPARENT),
            navigationBarStyle = SystemBarStyle.dark(Color.TRANSPARENT),
        )
        super.onCreate(savedInstanceState)
        setContent {
            val settings by vm.store.settings.collectAsStateWithLifecycle()
            val cover = vm.coverColor.takeIf { settings.theme == COVER_THEME }
            val palet = remember(settings.theme, settings.accent, cover) {
                Repo.palet(settings.theme, settings.accent, cover)
            }
            LaunchedEffect(palet.bg) { window.setBackgroundDrawable(ColorDrawable(palet.bg.toArgb())) }
            TemaMusik(berpindah(palet)) { AppRoot(vm) }
        }
    }

    override fun onStart() {
        super.onStart()
        vm.checkUpdateIfDue()
    }

    override fun onStop() {
        super.onStop()
        vm.hidden()
    }
}
