package site.bftx.musik.play

import android.content.ComponentName
import android.content.Context
import android.os.Bundle
import androidx.core.content.ContextCompat
import androidx.media3.common.C
import androidx.media3.common.Player
import androidx.media3.session.MediaController
import androidx.media3.session.SessionCommand
import androidx.media3.session.SessionToken
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.collectLatest
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.launch
import site.bftx.musik.data.Json
import site.bftx.musik.data.Song

/** Keadaan pemutar yang digambar tampilan. */
data class PlayState(
    val song: Song? = null,
    /** Urutan lagu yang sedang diputar di [queue]. */
    val index: Int = 0,
    /** Antrean dalam urutan putar, juga saat acak menyala. */
    val queue: List<Song> = emptyList(),
    /** Nomor butir pemutar untuk tiap lagu di [queue]. */
    val items: List<Int> = emptyList(),
    val playing: Boolean = false,
    /** Lagu sedang dimuat atau menunggu data. */
    val loading: Boolean = false,
    val shuffle: Boolean = false,
    val repeat: Int = Player.REPEAT_MODE_OFF,
    /** Masih ada lagu berikutnya menurut urutan putar, termasuk saat acak dan ulang. */
    val hasNext: Boolean = false,
)

/** Letak lagu yang sedang diputar. */
data class Moment(val positionMs: Long = 0, val durationMs: Long = 0) {
    /** Bagian lagu yang sudah lewat, 0 sampai 1. */
    val fraction: Float get() = if (durationMs > 0) (positionMs.toFloat() / durationMs).coerceIn(0f, 1f) else 0f
}

/**
 * Sambungan tampilan ke layanan pemutar lewat MediaController. Perintah yang datang sebelum
 * sambungannya siap ditahan lalu dijalankan berurutan.
 */
class Hub(private val context: Context, private val scope: CoroutineScope) {
    private var controller: MediaController? = null
    private var connecting = false
    private val waiting = ArrayDeque<(MediaController) -> Unit>()
    private var ticker: Job? = null

    private val _state = MutableStateFlow(PlayState())
    val state: StateFlow<PlayState> = _state

    private val _moment = MutableStateFlow(Moment())

    /**
     * Letak lagu, diperbarui dua kali sedetik selama lagu berjalan dan ada yang menampilkannya.
     * Terpisah dari [state] supaya halaman tidak disusun ulang tiap setengah detik.
     */
    val moment: StateFlow<Moment> = _moment

    fun connect() {
        if (controller != null || connecting) return
        connecting = true
        val token = SessionToken(context, ComponentName(context, PlaybackService::class.java))
        val future = MediaController.Builder(context, token).buildAsync()
        future.addListener({
            connecting = false
            val built = runCatching { future.get() }.getOrNull() ?: return@addListener
            controller = built
            built.addListener(listener)
            while (waiting.isNotEmpty()) waiting.removeFirst()(built)
            publish()
        }, ContextCompat.getMainExecutor(context))
    }

    fun release() {
        ticker?.cancel()
        ticker = null
        controller?.release()
        controller = null
    }

    private fun withController(action: (MediaController) -> Unit) {
        val ready = controller
        if (ready != null) {
            action(ready)
        } else {
            waiting.addLast(action)
            connect()
        }
    }

    /** Mengganti antrean dengan [songs] dan memutar lagu ke-[index]. */
    fun play(songs: List<Song>, index: Int) {
        if (songs.isEmpty()) return
        PlayNotes.error.value = null
        withController { c ->
            c.setMediaItems(songs.map { Items.of(it) }, index.coerceIn(0, songs.lastIndex), 0L)
            c.prepare()
            c.play()
        }
    }

    /** Memutar [songs] dalam urutan acak, mulai dari lagu acak. */
    fun playShuffled(songs: List<Song>) {
        if (songs.isEmpty()) return
        PlayNotes.error.value = null
        withController { c ->
            c.shuffleModeEnabled = true
            c.setMediaItems(songs.map { Items.of(it) }, songs.indices.random(), 0L)
            c.prepare()
            c.play()
        }
    }

    fun togglePause() = withController { c ->
        if (c.playWhenReady && c.playbackState != Player.STATE_ENDED && c.playerError == null) {
            c.pause()
        } else {
            if (c.playbackState == Player.STATE_ENDED) c.seekToDefaultPosition()
            if (c.playbackState == Player.STATE_IDLE || c.playerError != null) c.prepare()
            c.play()
        }
    }

    fun next() = withController { c ->
        if (!c.hasNextMediaItem()) return@withController
        c.seekToNextMediaItem()
        resume(c)
    }

    /** Mengulang lagu dari awal kalau sudah lewat 3 detik, atau pindah ke lagu sebelumnya. */
    fun previous() = withController { c ->
        c.seekToPrevious()
        resume(c)
    }

    fun seekTo(positionMs: Long) = withController { c -> c.seekTo(positionMs.coerceAtLeast(0)) }

    /** Posisi lagu saat ini juga. Posisi di [moment] hanya diperbarui dua kali sedetik. */
    fun positionMs(): Long = controller?.currentPosition?.coerceAtLeast(0) ?: _moment.value.positionMs

    /** Memutar lagu ke-[position] dalam urutan putar antrean sekarang. */
    fun jumpTo(position: Int) {
        val item = _state.value.items.getOrNull(position) ?: return
        withController { c ->
            if (item !in 0 until c.mediaItemCount) return@withController
            c.seekTo(item, 0)
            resume(c)
        }
    }

    /** Lagu [song] diputar sesudah lagu yang sekarang. Kalau antrean masih kosong, lagu itu langsung diputar. */
    fun playNext(song: Song) {
        if (_state.value.queue.isEmpty()) return play(listOf(song), 0)
        send(QueueCommands.PLAY_NEXT) { putString(QueueCommands.SONG, Json.songJson(song).toString()) }
    }

    /** Lagu [song] ditambahkan di akhir antrean. Kalau antrean masih kosong, lagu itu langsung diputar. */
    fun enqueue(song: Song) {
        if (_state.value.queue.isEmpty()) return play(listOf(song), 0)
        send(QueueCommands.ENQUEUE) { putString(QueueCommands.SONG, Json.songJson(song).toString()) }
    }

    /** Memindahkan lagu ke-[from] supaya menjadi lagu ke-[to] dalam urutan putar. */
    fun move(from: Int, to: Int) = sendFor(from, QueueCommands.MOVE) { putInt(QueueCommands.TO, to) }

    /** Menghapus lagu ke-[position] dalam urutan putar. Lagu yang sedang diputar tidak bisa dihapus. */
    fun removeAt(position: Int) = sendFor(position, QueueCommands.REMOVE) {}

    /** Mengirim perintah untuk lagu ke-[position] dalam urutan putar. */
    private fun sendFor(position: Int, action: String, fill: Bundle.() -> Unit) {
        val now = _state.value
        val item = now.items.getOrNull(position) ?: return
        val song = now.queue.getOrNull(position) ?: return
        send(action) {
            putInt(QueueCommands.ITEM, item)
            putString(QueueCommands.ID, song.id)
            fill()
        }
    }

    /** Menghapus semua lagu sesudah lagu yang sedang diputar. */
    fun clearUpcoming() = send(QueueCommands.CLEAR_UPCOMING) {}

    /** Timer tidur: [minutes] lebih dari nol, [QueueCommands.END_OF_SONG], atau nol untuk mematikannya. */
    fun setSleep(minutes: Int) = send(QueueCommands.SLEEP) { putInt(QueueCommands.MINUTES, minutes) }

    private fun send(action: String, fill: Bundle.() -> Unit) {
        val args = Bundle().apply(fill)
        withController { c -> c.sendCustomCommand(SessionCommand(action, Bundle.EMPTY), args) }
    }

    fun toggleShuffle() = withController { c -> c.shuffleModeEnabled = !c.shuffleModeEnabled }

    /** Mati, ulang semua, ulang satu lagu, lalu mati lagi. */
    fun cycleRepeat() = withController { c ->
        c.repeatMode = when (c.repeatMode) {
            Player.REPEAT_MODE_OFF -> Player.REPEAT_MODE_ALL
            Player.REPEAT_MODE_ALL -> Player.REPEAT_MODE_ONE
            else -> Player.REPEAT_MODE_OFF
        }
    }

    /** Setelah pindah lagu, pemutar yang tadi gagal dimuat ulang dan dijalankan. */
    private fun resume(c: MediaController) {
        PlayNotes.error.value = null
        if (c.playbackState == Player.STATE_IDLE || c.playerError != null) c.prepare()
        c.play()
    }

    private val listener = object : Player.Listener {
        override fun onEvents(player: Player, events: Player.Events) {
            // Potongan lagu yang mulai atau selesai diunduh tidak mengubah apa pun di tampilan.
            if (events.size() == 1 && events.contains(Player.EVENT_IS_LOADING_CHANGED)) return
            publish()
        }
    }

    private fun publish() {
        val c = controller ?: return
        val pairs = playOrder(c).mapNotNull { item -> Items.song(c.getMediaItemAt(item))?.let { item to it } }
        val items = pairs.map { it.first }
        _moment.value = momentOf(c)
        _state.value = PlayState(
            song = Items.song(c.currentMediaItem),
            index = items.indexOf(c.currentMediaItemIndex).coerceAtLeast(0),
            queue = pairs.map { it.second },
            items = items,
            playing = c.isPlaying,
            loading = c.playbackState == Player.STATE_BUFFERING && c.playWhenReady,
            shuffle = c.shuffleModeEnabled,
            repeat = c.repeatMode,
            hasNext = c.hasNextMediaItem(),
        )
        if (c.isPlaying) {
            if (ticker == null) ticker = scope.launch { tick() }
        } else {
            ticker?.cancel()
            ticker = null
        }
    }

    /** Nomor butir antrean dalam urutan putar, mengikuti acak. */
    private fun playOrder(c: Player): List<Int> {
        val timeline = c.currentTimeline
        if (timeline.isEmpty) return emptyList()
        val shuffle = c.shuffleModeEnabled
        val order = ArrayList<Int>(timeline.windowCount)
        var index = timeline.getFirstWindowIndex(shuffle)
        while (index != C.INDEX_UNSET && order.size < timeline.windowCount) {
            order.add(index)
            index = timeline.getNextWindowIndex(index, Player.REPEAT_MODE_OFF, shuffle)
        }
        return order
    }

    /** Memperbarui [moment] selama lagu berjalan. Berhenti selama aplikasinya tidak tampil. */
    private suspend fun tick() {
        _moment.subscriptionCount.map { it > 0 }.distinctUntilChanged().collectLatest { shown ->
            while (shown) {
                _moment.value = momentOf(controller ?: break)
                delay(500)
            }
        }
    }

    private fun momentOf(c: MediaController) = Moment(c.currentPosition.coerceAtLeast(0), duration(c))

    /**
     * Panjang lagu menurut pemutar. Sebelum pemutar tahu, dipakai panjang dari jawaban YouTube,
     * lalu panjang dari data lagu. Panjang di data lagu YouTube Music bisa berbeda dari audionya,
     * jadi hanya dipakai sementara.
     */
    private fun duration(c: MediaController): Long {
        val reported = c.duration.takeIf { it != C.TIME_UNSET && it > 0 } ?: 0L
        if (reported > 0) return reported
        val item = c.currentMediaItem ?: return 0L
        val seconds = Streams.known(item.mediaId)?.duration ?: Items.song(item)?.duration ?: return 0L
        return seconds * 1000L
    }
}
