package site.bftx.musik.play

import android.app.PendingIntent
import android.content.Intent
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import android.os.SystemClock
import androidx.media3.common.AudioAttributes
import androidx.media3.common.C
import androidx.media3.common.MediaItem
import androidx.media3.common.PlaybackException
import androidx.media3.common.Player
import androidx.media3.common.Timeline
import androidx.media3.common.util.UnstableApi
import androidx.media3.datasource.DataSourceBitmapLoader
import androidx.media3.datasource.HttpDataSource
import androidx.media3.datasource.ResolvingDataSource
import androidx.media3.datasource.okhttp.OkHttpDataSource
import androidx.media3.exoplayer.DefaultLoadControl
import androidx.media3.exoplayer.ExoPlayer
import androidx.media3.exoplayer.source.ShuffleOrder
import androidx.media3.session.DefaultMediaNotificationProvider
import androidx.media3.session.MediaSession
import androidx.media3.session.MediaSessionService
import androidx.media3.session.SessionCommand
import androidx.media3.session.SessionResult
import com.google.common.util.concurrent.Futures
import com.google.common.util.concurrent.ListenableFuture
import kotlin.math.pow
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.drop
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch
import org.json.JSONObject
import site.bftx.musik.MainActivity
import site.bftx.musik.MusikApp
import site.bftx.musik.R
import site.bftx.musik.data.Json
import site.bftx.musik.data.LastSession
import site.bftx.musik.data.Repo
import site.bftx.musik.data.Song
import site.bftx.musik.data.moved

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
    private val offline get() = MusikApp.instance.offline

    private val equalizer = Penyama(Repo.catalog.bands.toFloatArray())

    /** Pengali suara lagu yang sedang diputar supaya sama kerasnya dengan lagu lain. */
    private var damping = 1f

    /** Penguatan terbesar equalizer yang sedang terdengar. */
    private var peak = 1f

    /** Lagu terakhir yang lagu serupanya sudah diminta. */
    private var radioFor: String? = null

    /** Lagu yang sudah dimuat ulang sekali karena alamatnya ditolak server. */
    private var reloaded: String? = null

    /** Pemeriksaan timer tidur menit. */
    private val sleepCheck = Runnable { sleepTick() }

    /** Alamat lagu yang sedang diputar sedang diganti: urutan acaknya dipertahankan. */
    private var replacing = false

    /** Memperbarui posisi di sesi terakhir tiap beberapa detik, selama lagu berjalan saja. */
    private var saving: Job? = null

    override fun onCreate() {
        super.onCreate()
        val upstream = OkHttpDataSource.Factory(Net.media).setUserAgent(MusikApp.instance.userAgent)
        val data = OfflineSource.Factory(ResolvingDataSource.Factory(upstream, SongResolver()), offline)
        player = ExoPlayer.Builder(this, SoundOnly(this, equalizer), SongSources(data))
            .setLoadControl(DefaultLoadControl.Builder().setBufferDurationsMs(LOAD_BELOW_MS, LOAD_UNTIL_MS, START_MS, RESUME_MS).build())
            .setAudioAttributes(
                AudioAttributes.Builder().setUsage(C.USAGE_MEDIA).setContentType(C.AUDIO_CONTENT_TYPE_MUSIC).build(),
                true,
            )
            .setHandleAudioBecomingNoisy(true)
            .setWakeMode(C.WAKE_MODE_NETWORK)
            .build()
        player.addListener(listener)
        restoreSession()
        equalizer.set(store.settings.value.appliedGains(Repo.catalog.bands.size))
        peak = equalizer.peak
        Streams.onResolved = { id -> main.post { applyLoudness(id) } }

        val open = PendingIntent.getActivity(
            this,
            0,
            Intent(this, MainActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_SINGLE_TOP),
            PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
        )
        // Sampul di notifikasi lewat jalan yang sama dengan sampul lain, jadi sampul lagu offline tampil juga
        // tanpa internet.
        val covers = DataSourceBitmapLoader.Builder(this)
            .setDataSourceFactory(OkHttpDataSource.Factory(Net.images))
            .setMaximumOutputDimension(COVER_SIDE)
            .build()
        session = MediaSession.Builder(this, player).setCallback(Callback()).setSessionActivity(open).setBitmapLoader(covers).build()
        setMediaNotificationProvider(
            DefaultMediaNotificationProvider.Builder(this).build().apply { setSmallIcon(R.drawable.ic_notif) },
        )
        scope.launch { store.settings.map { it.normalize }.distinctUntilChanged().collect { applyLoudness(player.currentMediaItem?.mediaId) } }
        scope.launch {
            store.settings.map { it.appliedGains(Repo.catalog.bands.size).toList() }.distinctUntilChanged().drop(1).collect {
                applyGains(it.toFloatArray())
            }
        }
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
        saveSession()
        main.removeCallbacksAndMessages(null)
        SleepTimer.current.value = null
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

        /**
         * Perintah antrean dan timer tidur hanya untuk tampilan aplikasi ini sendiri. Pengendali lain
         * mendapat perintah bawaan Media3 sesuai dipercaya atau tidaknya. Hasil super.onConnect tidak
         * dipakai: di Media3 1.11 itu hanya penanda, tanpa perintah pemutar.
         */
        override fun onConnect(session: MediaSession, controller: MediaSession.ControllerInfo): MediaSession.ConnectionResult {
            val accepted = MediaSession.ConnectionResult.AcceptedResultBuilder(session, controller)
            if (controller.packageName == packageName) {
                val commands = MediaSession.ConnectionResult.DEFAULT_SESSION_COMMANDS.buildUpon()
                QueueCommands.all.forEach { commands.add(SessionCommand(it, Bundle.EMPTY)) }
                accepted
                    .setAvailableSessionCommands(commands.build())
                    .setAvailablePlayerCommands(MediaSession.ConnectionResult.DEFAULT_PLAYER_COMMANDS)
            }
            return accepted.build()
        }

        override fun onCustomCommand(
            session: MediaSession,
            controller: MediaSession.ControllerInfo,
            customCommand: SessionCommand,
            args: Bundle,
        ): ListenableFuture<SessionResult> {
            val song = args.getString(QueueCommands.SONG)?.let { runCatching { Json.song(JSONObject(it)) }.getOrNull() }
            val done = when (customCommand.customAction) {
                QueueCommands.PLAY_NEXT -> song != null && playNext(song)
                QueueCommands.ENQUEUE -> song != null && enqueue(song)
                QueueCommands.MOVE ->
                    move(args.getInt(QueueCommands.ITEM, -1), args.getString(QueueCommands.ID), args.getInt(QueueCommands.TO, -1))
                QueueCommands.REMOVE -> remove(args.getInt(QueueCommands.ITEM, -1), args.getString(QueueCommands.ID))
                QueueCommands.CLEAR_UPCOMING -> clearUpcoming()
                QueueCommands.SLEEP -> setSleep(args.getInt(QueueCommands.MINUTES, 0))
                else -> false
            }
            return Futures.immediateFuture(
                SessionResult(if (done) SessionResult.RESULT_SUCCESS else SessionResult.RESULT_INFO_SKIPPED),
            )
        }

        /** Tombol putar dari luar aplikasi saat antrean kosong: sesi terakhir dilanjutkan. */
        override fun onPlaybackResumption(
            mediaSession: MediaSession,
            controller: MediaSession.ControllerInfo,
            isForPlayback: Boolean,
        ): ListenableFuture<MediaSession.MediaItemsWithStartPosition> {
            val last = store.loadSession()
                ?: return Futures.immediateFailedFuture(UnsupportedOperationException("belum ada sesi"))
            return Futures.immediateFuture(
                MediaSession.MediaItemsWithStartPosition(last.queue.map { Items.of(it) }, last.index, last.positionMs),
            )
        }
    }

    private val listener = object : Player.Listener {
        override fun onMediaItemTransition(mediaItem: MediaItem?, reason: Int) {
            // Lagu yang baru dipilih mendapat jaringannya lebih dulu. Kalau alamatnya sudah ada, lagunya
            // sudah disiapkan, dan simpanannya hilang kalau persiapannya dihentikan.
            val chosen = reason == Player.MEDIA_ITEM_TRANSITION_REASON_PLAYLIST_CHANGED
            val known = mediaItem?.mediaId?.let { Streams.known(it) != null || offline.has(it) } == true
            if (!player.isPlaying && (chosen || !known)) player.preloadConfiguration = ExoPlayer.PreloadConfiguration.DEFAULT
            // Antrean baru selagi acak menyala: lagu yang dipilih diputar lebih dulu.
            if (reason == Player.MEDIA_ITEM_TRANSITION_REASON_PLAYLIST_CHANGED && !replacing) putCurrentFirst()
            reloaded = null
            PlayNotes.error.value = null
            applyLoudness(mediaItem?.mediaId)
            maybeAutoplay()
            saveSession()
        }

        override fun onIsPlayingChanged(isPlaying: Boolean) {
            saving?.cancel()
            if (isPlaying) {
                PlayNotes.error.value = null
                player.preloadConfiguration = NEXT_SONG
                Items.song(player.currentMediaItem)?.let(store::played)
                saving = scope.launch {
                    while (isActive) {
                        delay(SESSION_EVERY_MS)
                        saveSession()
                    }
                }
            } else {
                saveSession()
            }
        }

        override fun onPlayWhenReadyChanged(playWhenReady: Boolean, reason: Int) {
            if (playWhenReady) maybeAutoplay()
            // Timer akhir lagu selesai begitu pemutar berhenti di akhir lagu.
            if (reason == Player.PLAY_WHEN_READY_CHANGE_REASON_END_OF_MEDIA_ITEM && SleepTimer.current.value == Sleep.EndOfSong) {
                player.pauseAtEndOfMediaItems = false
                SleepTimer.current.value = null
            }
        }

        override fun onTimelineChanged(timeline: Timeline, reason: Int) {
            if (reason == Player.TIMELINE_CHANGE_REASON_PLAYLIST_CHANGED) saveSession()
        }

        override fun onShuffleModeEnabledChanged(shuffleModeEnabled: Boolean) = putCurrentFirst()

        override fun onRepeatModeChanged(repeatMode: Int) = maybeAutoplay()

        override fun onPlayerError(error: PlaybackException) = handleError(error)
    }

    /** Lagu yang lebih nyaring dari acuan YouTube dipelankan sebesar selisihnya. */
    private fun applyLoudness(id: String?) {
        if (id == null || id != player.currentMediaItem?.mediaId) return
        val db = Streams.loudness(id) ?: return
        damping = if (store.settings.value.normalize && db > 0) 10.0.pow(-db / 20).toFloat() else 1f
        applyVolume()
    }

    /**
     * Equalizer sudah memelankan suara sebesar puncaknya supaya tidak pecah. Peredaman lagu yang
     * nyaring hanya menambah kekurangannya, jadi lagunya tidak dipelankan dua kali.
     */
    private fun applyVolume() {
        player.volume = (damping * peak).coerceAtMost(1f)
    }

    /** Suara yang sudah diolah masih menunggu di penyangga, jadi volumenya menyusul sesaat kemudian. */
    private fun applyGains(gains: FloatArray) {
        equalizer.set(gains)
        val next = equalizer.peak
        main.postDelayed({
            peak = next
            applyVolume()
        }, BUFFERED_MS)
    }

    /** Begitu lagu terakhir di antrean mulai, lagu serupa dari radio YouTube Music ditambahkan. */
    private fun maybeAutoplay() {
        // Antrean sesi terakhir yang belum diputar tidak perlu ditambah.
        if (!player.playWhenReady) return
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

    /** Antrean dan posisi terakhir kembali tanpa diputar. Tombol putar melanjutkannya. */
    private fun restoreSession() {
        if (player.mediaItemCount > 0) return
        val last = store.loadSession() ?: return
        player.setMediaItems(last.queue.map { Items.of(it) }, last.index, last.positionMs)
    }

    /** Menyimpan antrean dalam urutan putar dan posisi lagu, untuk dilanjutkan lain kali. */
    private fun saveSession() {
        if (player.mediaItemCount == 0) return
        val order = playOrder()
        val songs = order.mapNotNull { Items.song(player.getMediaItemAt(it)) }
        if (songs.size != order.size) return
        LastSession.of(songs, order.indexOf(player.currentMediaItemIndex), player.currentPosition)?.let(store::saveSession)
    }

    /** Antrean masih kosong: lagu itu langsung diputar. */
    private fun startWith(song: Song): Boolean {
        player.setMediaItems(listOf(Items.of(song)))
        player.prepare()
        player.play()
        return true
    }

    /** Lagu [song] diputar sesudah lagu yang sekarang. Lagu yang sudah ada di antrean dipindah ke sana. */
    private fun playNext(song: Song): Boolean {
        if (player.mediaItemCount == 0) return startWith(song)
        if (player.currentMediaItem?.mediaId == song.id) return false
        val existing = (0 until player.mediaItemCount).firstOrNull { player.getMediaItemAt(it).mediaId == song.id }
        val item = existing?.let { player.getMediaItemAt(it) } ?: Items.of(song)
        if (existing != null) player.removeMediaItem(existing)
        val current = player.currentMediaItemIndex
        val order = playOrder()
        val at = current + 1
        player.addMediaItem(at, item)
        // Saat acak menyala, butir baru diletakkan Media3 di urutan acak. Urutannya diatur lagi.
        if (player.shuffleModeEnabled) setOrder(PlayOrder.afterInsert(order, at, current))
        return true
    }

    /** Lagu [song] ditambahkan di akhir antrean, kecuali kalau sudah ada. */
    private fun enqueue(song: Song): Boolean {
        if (player.mediaItemCount == 0) return startWith(song)
        if ((0 until player.mediaItemCount).any { player.getMediaItemAt(it).mediaId == song.id }) return false
        val order = playOrder()
        val at = player.mediaItemCount
        player.addMediaItem(Items.of(song))
        if (player.shuffleModeEnabled) setOrder(order + at)
        return true
    }

    /**
     * Memindahkan butir nomor [item], kalau isinya lagu [id], ke urutan putar ke-[to]. Lagu yang sedang
     * diputar tidak terganggu. Saat acak menyala, yang berubah hanya urutan acaknya.
     */
    private fun move(item: Int, id: String?, to: Int): Boolean {
        if (item !in 0 until player.mediaItemCount || player.getMediaItemAt(item).mediaId != id) return false
        val order = playOrder()
        val from = order.indexOf(item)
        if (from < 0 || from == to || to !in order.indices) return false
        if (player.shuffleModeEnabled) setOrder(order.moved(from, to)) else player.moveMediaItem(item, to)
        // Lagu yang sedang diputar bisa jadi sekarang yang terakhir.
        maybeAutoplay()
        return true
    }

    /** Menghapus butir nomor [item] kalau isinya lagu [id]. Lagu yang sedang diputar tidak bisa dihapus. */
    private fun remove(item: Int, id: String?): Boolean {
        if (item !in 0 until player.mediaItemCount || item == player.currentMediaItemIndex) return false
        if (player.getMediaItemAt(item).mediaId != id) return false
        player.removeMediaItem(item)
        return true
    }

    /** Menghapus semua lagu sesudah lagu yang sedang diputar menurut urutan putar. */
    private fun clearUpcoming(): Boolean {
        val upcoming = PlayOrder.upcoming(playOrder(), player.currentMediaItemIndex)
        if (upcoming.isEmpty()) return false
        // Putar otomatis tidak langsung mengisinya lagi untuk lagu ini.
        radioFor = player.currentMediaItem?.mediaId
        for (item in upcoming.sortedDescending()) player.removeMediaItem(item)
        return true
    }

    /**
     * Saat acak menyala, lagu yang sedang diputar ditaruh paling depan dan sisanya diacak, sama
     * seperti di Windows. Urutan acak bawaan Media3 menaruhnya di tengah, sehingga lagu sebelumnya
     * menjadi lagu-lagu acak yang belum pernah diputar.
     */
    private fun putCurrentFirst() {
        if (!player.shuffleModeEnabled || player.mediaItemCount < 2) return
        val current = player.currentMediaItemIndex
        setOrder(listOf(current) + (0 until player.mediaItemCount).filter { it != current }.shuffled())
    }

    private fun setOrder(order: List<Int>) {
        player.setShuffleOrder(ShuffleOrder.DefaultShuffleOrder(order.toIntArray(), System.nanoTime()))
    }

    /** Memasang timer tidur. [minutes] lebih dari nol, [QueueCommands.END_OF_SONG], atau nol untuk mematikannya. */
    private fun setSleep(minutes: Int): Boolean {
        main.removeCallbacks(sleepCheck)
        player.pauseAtEndOfMediaItems = false
        SleepTimer.current.value = when {
            minutes > 0 -> {
                main.postDelayed(sleepCheck, minutes * 60_000L)
                Sleep.At(SystemClock.elapsedRealtime() + minutes * 60_000L)
            }
            minutes == QueueCommands.END_OF_SONG -> {
                player.pauseAtEndOfMediaItems = true
                Sleep.EndOfSong
            }
            else -> null
        }
        return true
    }

    /** Menjeda musik kalau waktunya sudah habis, atau memeriksa lagi saat waktunya tiba. */
    private fun sleepTick() {
        val at = (SleepTimer.current.value as? Sleep.At)?.atMs ?: return
        val left = at - SystemClock.elapsedRealtime()
        if (left > 0) {
            main.postDelayed(sleepCheck, left)
            return
        }
        player.pause()
        SleepTimer.current.value = null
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

    companion object {
        /**
         * Lagu diunduh lagi begitu simpanannya tinggal [LOAD_BELOW_MS], lalu sekaligus sampai
         * [LOAD_UNTIL_MS]. Bawaan Media3 mengunduh sepotong tiap lima detik, sehingga radio HP
         * tidak pernah sempat istirahat.
         */
        private const val LOAD_BELOW_MS = 45_000
        private const val LOAD_UNTIL_MS = 105_000

        /**
         * Begitu lagunya berbunyi dan simpanannya cukup, sepuluh detik pertama lagu berikutnya diunduh,
         * supaya tombol berikutnya tidak menunggu jaringan.
         */
        private val NEXT_SONG = ExoPlayer.PreloadConfiguration(10_000_000L)

        /** Lagu mulai terdengar setelah tersimpan sebanyak ini, atau sebanyak [RESUME_MS] sesudah tersendat. */
        private const val START_MS = DefaultLoadControl.DEFAULT_BUFFER_FOR_PLAYBACK_MS
        private const val RESUME_MS = DefaultLoadControl.DEFAULT_BUFFER_FOR_PLAYBACK_AFTER_REBUFFER_MS

        /** Sisi sampul di notifikasi, dalam piksel. */
        private const val COVER_SIDE = 512

        /** Selama lagu berjalan, posisinya di sesi terakhir diperbarui sesering ini. */
        private const val SESSION_EVERY_MS = 20_000L

        /** Kira-kira lamanya suara menunggu di penyangga sebelum terdengar. */
        private const val BUFFERED_MS = 300L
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
            // Alamat yang kedaluwarsa atau ditolak diminta ulang sekali. Lagu offline yang dihapus selagi
            // diputar dilanjutkan dari internet.
            (status == 403 || status == 410 || causes.any { it is RemovedException }) && reloaded != id -> {
                reloaded = id
                if (status != null) Streams.forget(id)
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
        val order = playOrder()
        replacing = true
        player.replaceMediaItem(index, item)
        // Butir yang diganti diletakkan Media3 di urutan acak. Urutan sebelumnya dipasang lagi.
        if (player.shuffleModeEnabled) setOrder(order)
        replacing = false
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
