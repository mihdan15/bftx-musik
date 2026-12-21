package site.bftx.musik.play

import android.app.PendingIntent
import android.content.Intent
import android.os.Handler
import android.os.Looper
import androidx.media3.common.AudioAttributes
import androidx.media3.common.C
import androidx.media3.common.MediaItem
import androidx.media3.common.PlaybackException
import androidx.media3.common.Player
import androidx.media3.common.util.UnstableApi
import androidx.media3.datasource.HttpDataSource
import androidx.media3.datasource.ResolvingDataSource
import androidx.media3.datasource.okhttp.OkHttpDataSource
import androidx.media3.exoplayer.ExoPlayer
import androidx.media3.exoplayer.source.DefaultMediaSourceFactory
import androidx.media3.exoplayer.source.ShuffleOrder
import androidx.media3.session.DefaultMediaNotificationProvider
import androidx.media3.session.MediaSession
import androidx.media3.session.MediaSessionService
import com.google.common.util.concurrent.Futures
import com.google.common.util.concurrent.ListenableFuture
import kotlin.math.pow
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.launch
import site.bftx.musik.MainActivity
import site.bftx.musik.MusikApp
import site.bftx.musik.R
import site.bftx.musik.data.Repo

/**
 * Pemutar yang tetap berjalan saat aplikasi tertutup atau layar mati, dengan notifikasi, kontrol
 * di layar kunci, dan tombol headset. Tampilan mengendalikannya lewat MediaController.
 */
@UnstableApi
class PlaybackService : MediaSessionService() {
    private var session: MediaSession? = null
    private lateinit var player: ExoPlayer
    private val main = Handler(Looper.getMainLooper())
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main.immediate)
    private val store get() = MusikApp.instance.store

    /** Lagu terakhir yang lagu serupanya sudah diminta. */
    private var radioFor: String? = null

    /** Lagu yang sudah dimuat ulang sekali karena alamatnya ditolak server. */
    private var reloaded: String? = null

    override fun onCreate() {
        super.onCreate()
        val upstream = OkHttpDataSource.Factory(Net.media).setUserAgent(MusikApp.instance.userAgent)
        val data = ResolvingDataSource.Factory(upstream, SongResolver())
        player = ExoPlayer.Builder(this)
            .setMediaSourceFactory(DefaultMediaSourceFactory(this).setDataSourceFactory(data))
            .setAudioAttributes(
                AudioAttributes.Builder().setUsage(C.USAGE_MEDIA).setContentType(C.AUDIO_CONTENT_TYPE_MUSIC).build(),
                true,
            )
            .setHandleAudioBecomingNoisy(true)
            .setWakeMode(C.WAKE_MODE_NETWORK)
            .build()
        player.addListener(listener)
        Streams.onResolved = { stream -> main.post { applyLoudness(stream.id) } }

        val open = PendingIntent.getActivity(
            this,
            0,
            Intent(this, MainActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_SINGLE_TOP),
            PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
        )
        session = MediaSession.Builder(this, player).setCallback(Callback()).setSessionActivity(open).build()
        setMediaNotificationProvider(
            DefaultMediaNotificationProvider.Builder(this).build().apply { setSmallIcon(R.drawable.ic_notif) },
        )
        scope.launch { store.settings.collect { applyLoudness(player.currentMediaItem?.mediaId) } }
    }

    override fun onGetSession(controllerInfo: MediaSession.ControllerInfo): MediaSession? = session

    /** Aplikasi digeser dari daftar aplikasi terbaru: pemutar ikut berhenti kalau sedang tidak memutar. */
    override fun onTaskRemoved(rootIntent: Intent?) {
        val current = session?.player
        if (current == null || !current.playWhenReady || current.mediaItemCount == 0 ||
            current.playbackState == Player.STATE_ENDED
        ) {
            stopSelf()
        }
    }

    override fun onDestroy() {
        Streams.onResolved = null
        scope.cancel()
        session?.run {
            player.release()
            release()
        }
        session = null
        super.onDestroy()
    }

    private inner class Callback : MediaSession.Callback {
        /** Butir dari MediaController tiba tanpa alamat. Alamatnya dibuat lagi dari data lagunya. */
        override fun onAddMediaItems(
            mediaSession: MediaSession,
            controller: MediaSession.ControllerInfo,
            mediaItems: MutableList<MediaItem>,
        ): ListenableFuture<MutableList<MediaItem>> =
            Futures.immediateFuture(mediaItems.map { item -> Items.song(item)?.let { Items.of(it) } ?: item }.toMutableList())
    }

    private val listener = object : Player.Listener {
        override fun onMediaItemTransition(mediaItem: MediaItem?, reason: Int) {
            reloaded = null
            PlayNotes.error.value = null
            applyLoudness(mediaItem?.mediaId)
            maybeAutoplay()
        }

        override fun onIsPlayingChanged(isPlaying: Boolean) {
            if (isPlaying) {
                PlayNotes.error.value = null
                Items.song(player.currentMediaItem)?.let(store::played)
            }
        }

        override fun onRepeatModeChanged(repeatMode: Int) = maybeAutoplay()

        override fun onPlayerError(error: PlaybackException) = handleError(error)
    }

    /** Lagu yang lebih nyaring dari acuan YouTube dipelankan sebesar selisihnya. */
    private fun applyLoudness(id: String?) {
        if (id == null || id != player.currentMediaItem?.mediaId) return
        val db = Streams.known(id)?.loudness ?: return
        player.volume = if (store.settings.value.normalize && db > 0) 10.0.pow(-db / 20).toFloat() else 1f
    }

    /** Begitu lagu terakhir di antrean mulai, lagu serupa dari radio YouTube Music ditambahkan. */
    private fun maybeAutoplay() {
        if (!store.settings.value.autoplay || player.repeatMode != Player.REPEAT_MODE_OFF) return
        if (player.mediaItemCount == 0 || player.hasNextMediaItem()) return
        val current = player.currentMediaItem?.mediaId ?: return
        if (radioFor == current) return
        radioFor = current
        scope.launch {
            val songs = runCatching { Repo.radio(current) }.getOrNull() ?: return@launch
            if (player.currentMediaItem?.mediaId != current) return@launch
            val have = (0 until player.mediaItemCount).map { player.getMediaItemAt(it).mediaId }.toHashSet()
            val fresh = songs.filter { it.id !in have }.map { Items.of(it) }
            if (fresh.isEmpty()) return@launch
            val order = playOrder()
            val start = player.mediaItemCount
            player.addMediaItems(fresh)
            // Saat acak menyala, lagu tambahan tetap diputar sesudah lagu yang sekarang.
            if (player.shuffleModeEnabled) {
                val added = (start until start + fresh.size).shuffled()
                player.setShuffleOrder(ShuffleOrder.DefaultShuffleOrder((order + added).toIntArray(), System.nanoTime()))
            }
        }
    }

    /** Urutan putar antrean sekarang, sebagai nomor butir. */
    private fun playOrder(): List<Int> {
        val timeline = player.currentTimeline
        if (timeline.isEmpty) return emptyList()
        val shuffle = player.shuffleModeEnabled
        val order = ArrayList<Int>(timeline.windowCount)
        var index = timeline.getFirstWindowIndex(shuffle)
        while (index != C.INDEX_UNSET && order.size < timeline.windowCount) {
            order.add(index)
            index = timeline.getNextWindowIndex(index, Player.REPEAT_MODE_OFF, shuffle)
        }
        return order
    }

    private fun handleError(error: PlaybackException) {
        val item = player.currentMediaItem ?: return
        val id = item.mediaId
        val causes = generateSequence<Throwable>(error) { it.cause }.toList()
        val status = causes.filterIsInstance<HttpDataSource.InvalidResponseCodeException>().firstOrNull()?.responseCode
        val resolve = causes.filterIsInstance<ResolveException>().firstOrNull()
        when {
            // Lagu tanpa daftar HLS diputar dari berkas utuhnya.
            causes.any { it is NoHlsException } && Items.isHls(item) -> {
                val song = Items.song(item) ?: return report(error, resolve)
                replaceCurrent(Items.of(song, hls = false))
            }
            // Alamat yang kedaluwarsa atau ditolak diminta ulang sekali.
            (status == 403 || status == 410) && reloaded != id -> {
                reloaded = id
                Streams.forget(id)
                val position = player.currentPosition
                player.seekTo(player.currentMediaItemIndex, position)
                player.prepare()
            }
            else -> report(error, resolve)
        }
    }

    private fun replaceCurrent(item: MediaItem) {
        val index = player.currentMediaItemIndex
        val position = player.currentPosition
        player.replaceMediaItem(index, item)
        player.seekTo(index, position)
        player.prepare()
    }

    private fun report(error: PlaybackException, resolve: ResolveException?) {
        PlayNotes.error.value = when {
            resolve?.error?.offline == true ||
                error.errorCode == PlaybackException.ERROR_CODE_IO_NETWORK_CONNECTION_FAILED ||
                error.errorCode == PlaybackException.ERROR_CODE_IO_NETWORK_CONNECTION_TIMEOUT ->
                "Tidak bisa terhubung ke YouTube. Periksa sambungan internet."
            resolve != null -> "Lagu ini tidak bisa diputar."
            else -> "Lagu berhenti sebelum selesai."
        }
    }
}
