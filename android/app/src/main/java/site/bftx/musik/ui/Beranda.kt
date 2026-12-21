package site.bftx.musik.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.pager.HorizontalPager
import androidx.compose.foundation.pager.rememberPagerState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import coil.compose.AsyncImage
import kotlinx.coroutines.delay
import site.bftx.musik.data.Card
import site.bftx.musik.data.Kind
import site.bftx.musik.data.Shelf
import site.bftx.musik.data.Song

/** Kartu di spanduk beranda dan lagu-lagu raknya, untuk antrean kalau kartunya lagu. */
private class Feature(val card: Card, val songs: List<Song>)

/** Kartu pertama dari lima rak pertama yang bukan rak video. */
private fun featured(shelves: List<Shelf>): List<Feature> = shelves
    .filter { shelf -> shelf.cards.none { it is Card.OfSong && Images.isVideoPicture(it.song.thumb) } }
    .take(5)
    .map { shelf -> Feature(shelf.cards.first(), shelf.cards.mapNotNull { (it as? Card.OfSong)?.song }) }

@Composable
fun HomeScreen(vm: AppVm, actions: Actions) {
    when (val home = vm.home) {
        Load.Loading -> Busy("Memuat beranda")
        is Load.Failed -> Failure("Beranda tidak bisa dimuat.", home, onRetry = { vm.loadHome() })
        is Load.Ready -> {
            if (home.value.isEmpty()) {
                Note("YouTube tidak mengirim isi beranda.", action = "Coba lagi", onAction = { vm.loadHome() })
                return
            }
            val features = remember(home.value) { featured(home.value) }
            LazyColumn(Modifier.fillMaxSize(), contentPadding = PaddingValues(bottom = 16.dp)) {
                item(key = "kepala") { AppTitle() }
                if (features.isNotEmpty()) item(key = "spanduk") { Banner(features, actions) }
                home.value.forEachIndexed { index, shelf -> shelf(shelf, actions, "rak$index") }
            }
        }
    }
}

@Composable
private fun AppTitle() {
    Row(Modifier.padding(start = 16.dp, top = 14.dp, bottom = 10.dp), verticalAlignment = Alignment.CenterVertically) {
        Box(
            Modifier.size(30.dp).clip(RoundedCornerShape(9.dp)).background(Warna.Pink),
            contentAlignment = Alignment.Center,
        ) {
            Icon(Ikon.Putar, contentDescription = null, tint = Color.White, modifier = Modifier.size(20.dp))
        }
        Spacer(Modifier.width(10.dp))
        Text(
            buildAnnotatedString {
                append("BFTX ")
                withStyle(SpanStyle(color = Warna.Aksen)) { append("Musik") }
            },
            style = gaya(22.sp, FontWeight.Bold),
        )
    }
}

/** Spanduk besar yang berganti sendiri tiap 8 detik. */
@Composable
private fun Banner(features: List<Feature>, actions: Actions) {
    val pager = rememberPagerState(pageCount = { features.size })
    LaunchedEffect(pager, features.size) {
        while (true) {
            delay(8_000)
            if (!pager.isScrollInProgress && features.size > 1) {
                pager.animateScrollToPage((pager.currentPage + 1) % features.size)
            }
        }
    }
    HorizontalPager(
        state = pager,
        contentPadding = PaddingValues(horizontal = 16.dp),
        pageSpacing = 10.dp,
        modifier = Modifier.fillMaxWidth().height(236.dp),
    ) { page ->
        val feature = features[page]
        val card = feature.card
        val title: String
        val subtitle: String
        val thumb: String?
        val open: () -> Unit
        val play: () -> Unit
        when (card) {
            is Card.OfLink -> {
                title = card.link.title
                subtitle = card.link.subtitle
                thumb = card.link.thumb
                open = { actions.open(card.link) }
                play = { actions.playLink(card.link) }
            }
            is Card.OfSong -> {
                title = card.song.title
                subtitle = card.song.artistLine
                thumb = card.song.thumb
                val start = { actions.play(feature.songs, feature.songs.indexOf(card.song).coerceAtLeast(0)) }
                open = start
                play = start
            }
        }
        Box(Modifier.fillMaxSize().clip(RoundedCornerShape(22.dp)).background(Warna.Permukaan).clickable(onClick = open)) {
            if (thumb != null) {
                AsyncImage(
                    model = Images.sized(thumb, 720),
                    contentDescription = null,
                    contentScale = ContentScale.Crop,
                    modifier = Modifier.fillMaxSize(),
                )
            }
            Box(
                Modifier.fillMaxSize().background(
                    Brush.verticalGradient(
                        0f to Color.Transparent,
                        0.4f to Warna.Latar.copy(alpha = 0.2f),
                        1f to Warna.Latar.copy(alpha = 0.94f),
                    ),
                ),
            )
            Column(Modifier.align(Alignment.BottomStart).padding(18.dp)) {
                Text(
                    title,
                    style = gaya(24.sp, FontWeight.Bold),
                    maxLines = 2,
                    overflow = TextOverflow.Ellipsis,
                )
                if (subtitle.isNotEmpty()) {
                    Text(subtitle, style = Gaya.Biasa.copy(color = Warna.Teks.copy(alpha = 0.8f)), maxLines = 1, overflow = TextOverflow.Ellipsis)
                }
                Spacer(Modifier.height(12.dp))
                Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                    Pill("Putar", icon = Ikon.Putar, description = "Putar $title", onClick = play)
                    if (card is Card.OfLink) {
                        val label = when (card.link.kind) {
                            Kind.ALBUM -> "Lihat album"
                            Kind.PLAYLIST -> "Lihat playlist"
                            Kind.ARTIST -> "Lihat penyanyi"
                        }
                        Pill(label, look = PillLook.Outline, description = "Lihat $title", onClick = open)
                    }
                }
            }
        }
    }
    Row(
        Modifier.fillMaxWidth().padding(top = 10.dp),
        horizontalArrangement = Arrangement.Center,
    ) {
        repeat(features.size) { index ->
            val active = index == pager.currentPage
            Box(
                Modifier
                    .padding(horizontal = 3.dp)
                    .size(width = if (active) 18.dp else 6.dp, height = 6.dp)
                    .clip(RoundedCornerShape(50))
                    .background(if (active) Warna.Pink else Warna.Samar),
            )
        }
    }
}
