package site.bftx.musik

import android.content.ComponentName
import android.content.Intent
import android.media.AudioTrack
import android.media.MediaCodecInfo.CodecProfileLevel
import android.media.MediaFormat
import android.os.Looper
import android.os.SystemClock
import androidx.media3.exoplayer.ExoPlayer
import androidx.media3.session.MediaSessionService
import java.io.ByteArrayOutputStream
import java.io.InputStream
import java.net.InetAddress
import java.net.ServerSocket
import java.net.Socket
import java.io.File
import java.nio.ByteBuffer
import java.security.Security
import java.util.concurrent.ConcurrentHashMap
import java.util.concurrent.TimeUnit
import java.util.concurrent.atomic.AtomicLong
import javax.crypto.Cipher
import javax.crypto.spec.GCMParameterSpec
import javax.crypto.spec.SecretKeySpec
import kotlin.concurrent.thread
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.cancel
import kotlinx.coroutines.launch
import org.json.JSONArray
import org.json.JSONObject
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.Robolectric
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.Shadows.shadowOf
import org.robolectric.android.controller.ServiceController
import org.robolectric.annotation.Config
import org.robolectric.annotation.Implementation
import org.robolectric.annotation.Implements
import org.robolectric.shadows.MediaCodecInfoBuilder
import org.robolectric.shadows.ShadowAudioTrack
import org.robolectric.shadows.ShadowMediaCodec
import org.robolectric.shadows.ShadowMediaCodecList
import site.bftx.musik.data.Kept
import site.bftx.musik.data.OFFLINE_LIMIT
import site.bftx.musik.data.Song
import site.bftx.musik.data.Stream
import site.bftx.musik.play.Hub
import site.bftx.musik.play.PlayNotes
import site.bftx.musik.play.PlayState
import site.bftx.musik.play.PlaybackService
import site.bftx.musik.play.QueueCommands
import site.bftx.musik.play.Sleep
import site.bftx.musik.play.SleepTimer
import site.bftx.musik.play.Streams

/**
 * Memutar lagu karangan lewat layanan pemutar yang sebenarnya, tanpa HP dan tanpa suara. Daftar HLS
 * dan berkas MP4-nya dikirim server kecil di komputer ini. Dekodernya tiruan yang selalu menjawab
 * nada datar, jadi yang diuji adalah jalannya: mengunduh, membuka bungkus audionya, mengisi
 * keluaran suara, pindah lagu, dan perintah dari tampilan.
 */
@RunWith(RobolectricTestRunner::class)
// Jam Media3 ada di paket ini. Tanpa ini letak lagunya mengikuti jam komputer, bukan jam tesnya.
@Config(sdk = [35], instrumentedPackages = ["androidx.media3.common.util"], shadows = [Speaker::class])
class PutarTest {
    private lateinit var server: Server
    private lateinit var service: ServiceController<PlaybackService>
    private lateinit var hub: Hub
    private val scope = CoroutineScope(Dispatchers.Main)

    @Before
    fun open() {
        server = Server()
        ShadowMediaCodecList.addCodec(
            MediaCodecInfoBuilder.newBuilder().setName(DECODER).setCapabilities(
                MediaCodecInfoBuilder.CodecCapabilitiesBuilder.newBuilder()
                    .setMediaFormat(MediaFormat().apply { setString(MediaFormat.KEY_MIME, "audio/mp4a-latm") })
                    .setProfileLevels(arrayOf(CodecProfileLevel().apply { profile = CodecProfileLevel.AACObjectLC }))
                    .build(),
            ).build(),
        )
        // Satu bingkai AAC menjadi 1024 sampel dua kanal, dengan nilai tetap.
        val decoded = ByteArray(1024 * 4) { if (it % 2 == 0) 0 else 4 }
        ShadowMediaCodec.addDecoder(DECODER, ShadowMediaCodec.CodecConfig(16_384, 16_384) { _, output -> output.put(decoded) })
        Speaker.heard.set(0)
        Security.addProvider(FakeKeystore)
        FakeKeystore.secrets.clear()

        service = Robolectric.buildService(PlaybackService::class.java).create()
        val app = RuntimeEnvironment.getApplication()
        val intent = Intent(MediaSessionService.SERVICE_INTERFACE)
        shadowOf(app).setComponentNameAndServiceForBindService(
            ComponentName(app, PlaybackService::class.java),
            service.get().onBind(intent),
        )
        hub = Hub(app, scope)
        hub.connect()
    }

    @After
    fun close() {
        hub.release()
        run(200)
        service.destroy()
        scope.cancel()
        server.close()
        engine = { method, args -> Native.call(method, args) }
        Security.removeProvider(FakeKeystore.name)
    }

    @Test
    fun lagu_diputar_sampai_habis_lalu_lanjut_ke_lagu_tanpa_hls() {
        val songs = listOf(song("a", 12), song("b", 8), song("c", 8))
        serve(songs[0], hls = true)
        // Lagu kedua tidak punya daftar HLS, jadi diputar dari berkas MP4 utuhnya.
        serve(songs[1], hls = false)
        serve(songs[2], hls = true)
        hub.play(songs, 0)

        until("lagu pertama berjalan") { hub.state.value.playing && hub.positionMs() > 1_000 }
        assertEquals("a", state.song?.id)
        assertEquals(listOf("a", "b", "c"), state.queue.map { it.id })
        assertTrue(state.hasNext)
        assertTrue("suaranya sampai ke keluaran", Speaker.heard.get() >= RATE)
        assertEquals(listOf("/a/daftar.m3u8", "/a/0.ts"), server.asked.toList().take(2))

        until("lagu kedua berjalan") { state.song?.id == "b" && state.playing && hub.positionMs() > 1_000 }
        assertTrue(server.asked.contains("/b/berkas.m4a"))
        assertNull(PlayNotes.error.value)

        until("lagu ketiga berjalan") { state.song?.id == "c" && state.playing && hub.positionMs() > 1_000 }
        until("antreannya habis") { !state.playing }
        assertNull(PlayNotes.error.value)
        // Semua potongan terdengar. Pergantian lagu boleh memakan satu bingkai, 23 milidetik.
        assertEquals(songs.sumOf { frames(it) * 1024L }.toDouble(), Speaker.heard.get().toDouble(), songs.size * 1024.0)
    }

    @Test
    fun letak_lagu_hanya_dihitung_selama_ada_yang_menampilkannya() {
        val song = song("a", 60)
        serve(song, hls = true)
        hub.play(listOf(song), 0)
        until("lagunya berjalan") { state.playing && hub.positionMs() > 2_000 }

        val before = hub.moment.value
        run(3_000)
        assertEquals("tidak ada yang menampilkannya", before, hub.moment.value)
        assertTrue(hub.positionMs() - before.positionMs > 2_500)

        val seen = ArrayList<Long>()
        val shown = scope.launch { hub.moment.collect { seen += it.positionMs } }
        run(3_000)
        assertTrue("${seen.size} kali dalam 3 detik", seen.size in 5..8)
        assertEquals(seen.sorted(), seen)
        assertTrue(hub.moment.value.positionMs - before.positionMs > 4_000)
        assertEquals(60_000.0, hub.moment.value.durationMs.toDouble(), 100.0)
        shown.cancel()

        // Dijeda lalu digeser: letaknya tetap menyusul tanpa hitungan dua kali sedetik.
        hub.togglePause()
        until("dijeda") { !state.playing }
        hub.seekTo(30_000)
        until("digeser") { hub.moment.value.positionMs == 30_000L }
        assertEquals(0.5f, hub.moment.value.fraction, 0.01f)
    }

    @Test
    fun lagu_panjang_diunduh_sekaligus_agak_banyak_lalu_berhenti_lama() {
        val song = song("a", 240)
        serve(song, hls = true)
        hub.play(listOf(song), 0)
        until("lagunya berjalan") { state.playing && hub.positionMs() > 2_000 }

        // Berapa kali sepuluh detik ada unduhan, selama dua menit.
        var busy = 0
        repeat(12) {
            val before = server.asked.size
            run(10_000)
            if (server.asked.size > before) busy++
        }
        assertTrue("$busy dari 12", busy in 1..3)
        assertTrue(state.playing)
        assertTrue(hub.positionMs() > 115_000)
        assertNull(PlayNotes.error.value)
    }

    @Test
    fun awal_lagu_berikutnya_sudah_ada_sebelum_lagunya_diputar() {
        val songs = listOf(song("a", 240), song("b", 240), song("c", 240))
        songs.forEach { serve(it, hls = true) }
        hub.play(songs, 0)
        until("lagunya berjalan") { state.playing && hub.positionMs() > 1_000 }
        until("awal lagu berikutnya diunduh") { "/b/1.ts" in server.asked }
        run(5_000)
        assertEquals("masih lagu pertama", "a", state.song?.id)
        val before = server.asked.toList()
        assertTrue("lagu yang dipilih didahulukan: $before", before.indexOf("/b/daftar.m3u8") > before.indexOf("/a/1.ts"))
        assertTrue("hanya awalnya: $before", "/b/4.ts" !in before && before.none { it.startsWith("/c/") })

        // Pindah lagu tidak menunggu unduhan: potongan pertamanya tidak diminta lagi.
        hub.next()
        until("pindah lagu", ms = 500) { state.song?.id == "b" && state.playing }
        assertEquals(1, server.asked.count { it == "/b/0.ts" })
        assertNull(PlayNotes.error.value)
    }

    @Test
    fun lagu_tanpa_hls_tidak_menunggu_percobaan_yang_percuma() {
        val song = song("a", 12)
        serve(song, hls = false)
        val start = SystemClock.elapsedRealtime()
        hub.play(listOf(song), 0)
        until("lagunya berjalan") { state.playing }
        val waited = SystemClock.elapsedRealtime() - start
        assertTrue("menunggu $waited milidetik", waited < 1_500)
        assertNull(PlayNotes.error.value)
    }

    @Test
    fun antrean_dan_timer_tidur_diatur_dari_tampilan() {
        // Lebih panjang dari timernya, supaya musiknya berhenti karena timer.
        val songs = listOf(song("a", 90), song("b", 90), song("c", 90), song("d", 90))
        songs.forEach { serve(it, hls = true) }
        hub.play(songs.take(2), 0)
        until("lagunya berjalan") { state.playing && hub.positionMs() > 500 }

        hub.enqueue(songs[2])
        hub.playNext(songs[3])
        until("dua lagu ditambahkan") { state.queue.map { it.id } == listOf("a", "d", "b", "c") }
        hub.removeAt(1)
        until("satu lagu dihapus") { state.queue.map { it.id } == listOf("a", "b", "c") }
        hub.next()
        until("pindah lagu") { state.song?.id == "b" && state.playing }

        hub.toggleShuffle()
        until("diacak, lagu ini di depan") { state.shuffle && state.index == 0 && state.queue.first().id == "b" }
        hub.toggleShuffle()
        until("urutan aslinya kembali") { !state.shuffle && state.queue.map { it.id } == listOf("a", "b", "c") }
        hub.clearUpcoming()
        until("lagu berikutnya dihapus") { state.queue.map { it.id } == listOf("a", "b") && !state.hasNext }

        hub.setSleep(1)
        until("timernya terpasang") { SleepTimer.state.value is Sleep.At }
        assertTrue(state.playing)
        until("musiknya berhenti", ms = 70_000) { !state.playing }
        assertNull(SleepTimer.state.value)

        hub.togglePause()
        until("dilanjutkan") { state.playing }
        hub.setSleep(QueueCommands.END_OF_SONG)
        until("timernya terpasang") { SleepTimer.state.value == Sleep.EndOfSong }
        hub.seekTo(88_000)
        until("berhenti di akhir lagu") { !state.playing && SleepTimer.state.value == null }
    }

    @Test
    fun lagu_di_antrean_dipindah_tanpa_mengganggu_yang_diputar() {
        val songs = listOf(song("a", 30), song("b", 30), song("c", 30), song("d", 30))
        songs.forEach { serve(it, hls = true) }
        hub.play(songs, 1)
        until("lagunya berjalan") { state.playing && hub.positionMs() > 500 }
        val order = { state.queue.map { it.id }.joinToString("") }
        val before = hub.positionMs()

        // Lagu terakhir dinaikkan ke sesudah lagu yang diputar, dan lagu pertama diturunkan ke akhir.
        hub.move(3, 2)
        until("lagu terakhir naik", ms = 2_000) { order() == "abdc" }
        hub.move(0, 3)
        until("lagu pertama turun", ms = 2_000) { order() == "bdca" && state.index == 0 }
        // Lagu yang sedang diputar sendiri.
        hub.move(0, 2)
        until("lagu yang diputar turun", ms = 2_000) { order() == "dcba" && state.index == 2 }
        // Di luar antrean: tidak ada yang berubah.
        hub.move(0, 9)
        hub.move(9, 0)
        run(200)
        assertEquals("dcba", order())
        assertEquals("b", state.song?.id)
        assertTrue("lagunya terputus di ${hub.positionMs()}", state.playing && hub.positionMs() >= before + 200)
        assertEquals(listOf("d", "c", "b", "a"), MusikApp.instance.store.loadSession()!!.queue.map { it.id })

        hub.next()
        until("lagu yang dipindah diputar berikutnya") { state.song?.id == "a" && state.playing }

        // Selama acak menyala, yang berubah hanya urutan acaknya.
        hub.toggleShuffle()
        until("diacak") { state.shuffle && state.index == 0 }
        val shuffled = state.queue.map { it.id }
        hub.move(3, 1)
        until("urutan acaknya berubah", ms = 2_000) {
            state.queue.map { it.id } == listOf(shuffled[0], shuffled[3], shuffled[1], shuffled[2])
        }
        hub.toggleShuffle()
        until("urutan aslinya kembali") { !state.shuffle && order() == "dcba" }
        assertNull(PlayNotes.error.value)
    }

    @Test
    fun alamat_yang_ditolak_diminta_ulang_lalu_dilaporkan() {
        val song = song("a", 12)
        put(song, "${server.address}/tidak-ada/daftar.m3u8")
        hub.play(listOf(song), 0)
        // Server menjawab 403. Alamatnya dilupakan dan diminta lagi ke mesin, yang di sini tidak
        // punya jaringan.
        until("alamatnya dilupakan") { Streams.known("a") == null }
        until("dilaporkan") { PlayNotes.error.value != null }
        assertTrue(server.asked.all { it == "/tidak-ada/daftar.m3u8" })
        assertTrue(!state.playing)
    }

    @Test
    fun lagu_offline_diputar_tanpa_jaringan() {
        // Lagu pertama tersimpan sebagai potongan HLS, lagu kedua sebagai berkas MP4.
        val songs = listOf(song("a", 12), song("b", 8))
        saves(songs[0], hls = true, loudness = 600)
        saves(songs[1], hls = false, loudness = null)
        val offline = MusikApp.instance.offline
        songs.forEach { assertTrue(offline.ask(it)) }
        until("lagu pertama diambil") { offline.list.value.of("a") == Kept.SAVING }
        assertEquals(Kept.WAITING, offline.list.value.of("b"))
        until("keduanya tersimpan") { songs.all { offline.has(it.id) } }
        assertEquals(1, offline.lyrics("a")!!.lines.size)

        hub.play(songs, 0)
        until("lagu pertama berjalan") { state.playing && hub.positionMs() > 1_000 }
        assertEquals("lagu yang nyaring dipelankan", 0.5f, player.volume, 0.01f)
        hub.seekTo(9_000)
        until("digeser") { state.playing && hub.positionMs() > 9_500 }
        until("lagu kedua berjalan") { state.song?.id == "b" && state.playing && hub.positionMs() > 1_000 }
        until("antreannya habis") { !state.playing }
        assertNull(PlayNotes.error.value)
        assertTrue("tidak ada yang diminta: ${server.asked}", server.asked.isEmpty())

        // Dibuka lagi dari berkas-berkasnya.
        val again = site.bftx.musik.data.Offline(File(MusikApp.instance.noBackupFilesDir, "offline")) { null }
        assertEquals(listOf("b", "a"), again.list.value.songs.map { it.id })
        assertEquals(6.0, again.open("a")!!.use { it.loudness }!!, 0.0)
        val names = File(MusikApp.instance.noBackupFilesDir, "offline").list()!!.toList()
        assertTrue("$names", names.none { it.endsWith(".tmp") })
    }

    @Test
    fun lagu_offline_yang_dihapus_dilanjutkan_dari_internet() {
        val song = song("a", 240)
        saves(song, hls = true, loudness = null)
        serve(song, hls = true)
        val offline = MusikApp.instance.offline
        offline.ask(song)
        until("tersimpan") { offline.has("a") }
        hub.play(listOf(song), 0)
        until("lagunya berjalan") { state.playing && hub.positionMs() > 1_000 }
        assertTrue(server.asked.isEmpty())
        offline.remove("a")
        run(500)
        assertEquals(Kept.NO, offline.list.value.of("a"))
        until("simpanannya di pemutar habis", ms = 150_000) { hub.positionMs() > 125_000 }
        assertTrue("${server.asked}", "/a/daftar.m3u8" in server.asked)
        assertTrue(state.playing)
        assertNull(PlayNotes.error.value)
        assertEquals("berkasnya dihapus", listOf("daftar.json", "kunci.bin"), File(MusikApp.instance.noBackupFilesDir, "offline").list()!!.sorted())
    }

    @Test
    fun lagu_offline_yang_gagal_dicoba_lagi_atau_diberitahukan() {
        val offline = MusikApp.instance.offline
        val notes = ArrayList<String>()
        val listening = scope.launch { offline.notes.collect { notes += it } }
        val tried = ArrayList<String>()
        val stopped = ArrayList<String>()
        var trouble = "network"
        val gate = java.util.concurrent.Semaphore(0)
        engine = { method, args ->
            val id = JSONObject(args).optString("id")
            when (method) {
                "offline_save" -> {
                    synchronized(tried) { tried += id }
                    if (trouble == "menunggu") gate.acquire()
                    """{"error": {"kind": "$trouble", "message": ""}}"""
                }
                "offline_stop" -> {
                    stopped += id
                    gate.release()
                    """{"ok": null}"""
                }
                else -> """{"ok": null}"""
            }
        }
        // Tanpa internet, lagunya dicoba lagi tiap 10 detik.
        offline.ask(song("a", 8))
        until("dicoba", ms = 1_000) { tried.size == 1 && offline.list.value.saving == null }
        for (count in 2..4) {
            run(8_000)
            assertEquals(count - 1, tried.size)
            until("dicoba lagi", ms = 4_000) { tried.size == count && offline.list.value.saving == null }
        }
        // Yang putus di tengah jalan menunggu makin lama, dan lagu lain yang diminta mencobanya lagi.
        trouble = "cut"
        until("putus di tengah", ms = 12_000) { tried.size == 5 && offline.list.value.saving == null }
        run(28_000)
        assertEquals(5, tried.size)
        until("dicoba lagi", ms = 4_000) { tried.size == 6 && offline.list.value.saving == null }
        run(40_000)
        assertEquals(6, tried.size)
        offline.ask(song("b", 8))
        until("langsung dicoba", ms = 1_000) { tried.size == 7 && offline.list.value.saving == null }
        assertEquals(List(7) { "a" }, tried)
        assertTrue(notes.isEmpty())

        // Dibatalkan selagi diambil: gilirannya pindah ke lagu berikutnya.
        trouble = "menunggu"
        offline.ask(song("c", 8))
        until("diambil", ms = 1_000) { offline.list.value.of("a") == Kept.SAVING }
        offline.remove("a")
        assertEquals(listOf("a"), stopped)
        until("lagu berikutnya", ms = 1_000) { offline.list.value.of("b") == Kept.SAVING }
        trouble = "unplayable"
        gate.release()
        until("diberitahukan", ms = 4_000) { notes.isNotEmpty() }
        assertEquals("Lagu b tidak bisa disimpan offline.", notes.first())
        until("semuanya gagal", ms = 4_000) { offline.list.value.songs.isEmpty() }

        // Penyimpanannya penuh.
        trouble = "disk"
        repeat(3) { offline.ask(song("d$it", 8)) }
        until("berhenti semua", ms = 2_000) { offline.list.value.songs.isEmpty() }
        assertEquals("Lagu tidak bisa disimpan di HP ini.", notes.last())
        repeat(OFFLINE_LIMIT) { assertTrue(offline.ask(song("e$it", 8))) }
        assertTrue("sudah penuh", !offline.ask(song("f", 8)))
        assertTrue("yang sudah ada bukan kelebihan", offline.ask(song("e3", 8)))
        listening.cancel()
    }

    /** Mesin tiruan yang menyimpan [song] ke berkas terkunci, seperti perintah `offline_save` yang sebenarnya. */
    private fun saves(song: Song, hls: Boolean, loudness: Int?) {
        val frames = frames(song)
        val parts = if (!hls) emptyList() else (0 until frames step PART).map { Audio.adts(it, minOf(PART, frames - it)) }
        val lengths = parts.indices.map { minOf(PART, frames - it * PART) * 1024L * 1_000_000 / RATE }
        val before = engine
        engine = { method, args ->
            val o = JSONObject(args)
            when {
                method == "lyrics" -> """{"ok": {"kind": "plain", "lines": [{"ms": null, "text": "baris karangan"}], "source": "lrclib"}}"""
                method == "offline_save" && o.getString("id") == song.id -> {
                    Thread.sleep(30)
                    val key = o.getString("key").chunked(2).map { it.toInt(16).toByte() }.toByteArray()
                    lock(File(o.getString("path")), key, loudness, lengths.zip(parts.map { it.size }), parts.fold(ByteArray(0)) { all, part -> all + part }.ifEmpty { Audio.mp4(frames) })
                    JSONObject().put("ok", JSONObject().put("lengthMs", song.duration!! * 1000L)).toString()
                }
                method == "offline_progress" -> """{"ok": 0.5}"""
                else -> before(method, args)
            }
        }
    }

    private fun ByteArray.ifEmpty(other: () -> ByteArray) = if (isEmpty()) other() else this

    /** Menulis lagu terkunci dengan susunan di crates/core/src/offline.rs. */
    private fun lock(file: File, key: ByteArray, loudness: Int?, segments: List<Pair<Long, Int>>, audio: ByteArray) {
        val list = JSONObject()
            .put("length", segments.sumOf { it.first })
            .put("loudness", loudness ?: JSONObject.NULL)
            .put("segments", JSONArray(segments.map { JSONArray().put(it.first).put(it.second) }))
            .toString().toByteArray()
        val plain = ByteBuffer.allocate(4 + list.size + audio.size).putInt(list.size).put(list).put(audio).array()
        val header = ByteBuffer.allocate(20).put("BMO1".toByteArray()).putLong(plain.size.toLong()).putLong(42).array()
        file.outputStream().use { out ->
            out.write(header)
            for ((index, from) in (plain.indices step 65_536).withIndex()) {
                val cipher = Cipher.getInstance("AES/GCM/NoPadding")
                val nonce = ByteBuffer.allocate(12).putLong(42).putInt(index).array()
                cipher.init(Cipher.ENCRYPT_MODE, SecretKeySpec(key, "AES"), GCMParameterSpec(128, nonce))
                cipher.updateAAD(header)
                out.write(cipher.doFinal(plain, from, minOf(65_536, plain.size - from)))
            }
        }
    }

    private val state: PlayState get() = hub.state.value

    private val player: ExoPlayer by lazy {
        PlaybackService::class.java.getDeclaredField("player").apply { isAccessible = true }.get(service.get()) as ExoPlayer
    }

    private fun song(id: String, seconds: Int) =
        Song(id = id, title = "Lagu $id", artists = emptyList(), album = null, duration = seconds, thumb = null, explicit = false)

    /** Banyaknya bingkai AAC di audio [song]. */
    private fun frames(song: Song): Int = (song.duration!! * RATE + 1023) / 1024

    /** Mengisi server dengan audio [song], dan alamatnya di tempat pemutar mencarinya. */
    private fun serve(song: Song, hls: Boolean) {
        val frames = frames(song)
        val file = Audio.mp4(frames)
        server.files["/${song.id}/berkas.m4a"] = file
        if (hls) {
            val list = StringBuilder("#EXTM3U\n#EXT-X-VERSION:3\n#EXT-X-TARGETDURATION:5\n#EXT-X-PLAYLIST-TYPE:VOD\n")
            for ((index, first) in (0 until frames step PART).withIndex()) {
                val count = minOf(PART, frames - first)
                server.files["/${song.id}/$index.ts"] = Audio.adts(first, count)
                list.append("#EXTINF:${"%.5f".format(java.util.Locale.ROOT, count * 1024.0 / RATE)},\n$index.ts\n")
            }
            server.files["/${song.id}/daftar.m3u8"] = list.append("#EXT-X-ENDLIST\n").toString().toByteArray()
        }
        put(song, if (hls) "${server.address}/${song.id}/daftar.m3u8" else null, file.size.toLong())
    }

    @Suppress("UNCHECKED_CAST")
    private fun put(song: Song, hls: String?, length: Long? = null) {
        val stream = Stream(song.id, hls, "${server.address}/${song.id}/berkas.m4a", length, "", null, song.duration)
        val entry = Class.forName("site.bftx.musik.play.Streams\$Entry").declaredConstructors.single()
        entry.isAccessible = true
        val cache = Streams::class.java.getDeclaredField("cache").apply { isAccessible = true }.get(Streams)
        (cache as ConcurrentHashMap<String, Any>)[song.id] = entry.newInstance(stream, SystemClock.elapsedRealtime())
    }

    /** Menjalankan [ms] milidetik waktu aplikasi. Jamnya menunggu utas pemutar di tiap langkah. */
    private fun run(ms: Int) = repeat(ms / STEP_MS) {
        shadowOf(Looper.getMainLooper()).idleFor(STEP_MS.toLong(), TimeUnit.MILLISECONDS)
        shadowOf(player.playbackLooper).idle()
        Thread.sleep(1)
    }

    /** Menjalankan aplikasi sampai [done], paling lama [ms] milidetik waktu aplikasi. */
    private fun until(what: String, ms: Int = 30_000, done: () -> Boolean) {
        repeat(ms / STEP_MS) {
            if (done()) return
            run(STEP_MS)
        }
        throw AssertionError(
            "belum juga $what: $state, letak ${hub.positionMs()}, galat ${PlayNotes.error.value}, diminta ${server.asked}, " +
                "pemutar ${player.playbackState} di ${player.currentPosition} dari ${player.duration}, terisi ${player.bufferedPosition}, " +
                "terdengar ${Speaker.heard.get()} sampel",
        )
    }

    private companion object {
        const val DECODER = "c2.android.aac.decoder"
        const val RATE = 44_100

        /** Bingkai AAC dalam satu potongan HLS, kira-kira lima detik. */
        const val PART = 215
        const val STEP_MS = 10
    }
}

/**
 * Keluaran suara tiruan yang berjalan secepat jam tes. Bawaan Robolectric menelan seluruh lagu
 * sekaligus, sehingga lagunya habis dalam sekejap.
 */
@Implements(AudioTrack::class)
class Speaker : ShadowAudioTrack() {
    private var written = 0L

    /** Sampel yang sudah terdengar sampai [since], waktu terakhir keluarannya mulai berjalan. */
    private var played = 0L
    private var since: Long? = null

    private fun position(): Long {
        val start = since ?: return played
        val now = SystemClock.elapsedRealtime()
        val reached = played + (now - start) * RATE / 1000
        if (reached < written) return reached
        // Kehabisan isi: menunggu di sini sampai ada tulisan berikutnya.
        played = written
        since = now
        return written
    }

    private fun halt() {
        played = position()
        since = null
    }

    @Implementation
    @Synchronized
    override fun getPlaybackHeadPosition(): Int = position().toInt()

    @Implementation
    @Synchronized
    override fun play() {
        super.play()
        if (since == null) since = SystemClock.elapsedRealtime()
    }

    @Implementation
    @Synchronized
    protected fun native_pause() = halt()

    @Implementation
    @Synchronized
    override fun flush() {
        written = 0
        played = 0
        since = null
    }

    @Implementation
    @Synchronized
    override fun native_write_native_bytes(data: ByteBuffer, position: Int, size: Int, format: Int, blocking: Boolean): Int {
        val room = BUFFERED - (written - position())
        val samples = minOf(room, size.toLong() / BYTES).coerceAtLeast(0)
        written += samples
        heard.addAndGet(samples)
        return (samples * BYTES).toInt()
    }

    companion object {
        /** Sampel yang sampai di keluaran suara, dari semua lagu. */
        val heard = AtomicLong()
        private const val RATE = 44_100L
        private const val BYTES = 4L

        /** Isi penyangganya, setengah detik. */
        private const val BUFFERED = RATE / 2
    }
}

/** Audio karangan. Isi bingkainya tidak berarti, hanya bungkusnya yang benar. */
private object Audio {
    private const val PAYLOAD = 24
    private const val RATE = 44_100

    /** Satu potongan HLS: cap waktu di label ID3, lalu [count] bingkai AAC mulai dari bingkai [first]. */
    fun adts(first: Int, count: Int): ByteArray = bytes {
        val stamp = first * 1024L * 90_000 / RATE
        val owner = "com.apple.streaming.transportStreamTimestamp".toByteArray() + 0
        val body = owner.size + 8
        write("ID3".toByteArray() + byteArrayOf(4, 0, 0, 0, 0, 0, (body + 10).toByte()))
        write("PRIV".toByteArray() + byteArrayOf(0, 0, 0, body.toByte(), 0, 0) + owner)
        int(0)
        int(stamp.toInt())
        val size = PAYLOAD + 7
        repeat(count) {
            // AAC-LC, 44,1 kHz, dua kanal, tanpa CRC.
            write(0xFF)
            write(0xF1)
            write(0x50)
            write(0x80 or (size shr 11))
            write((size shr 3) and 0xFF)
            write(((size and 7) shl 5) or 0x1F)
            write(0xFC)
            write(ByteArray(PAYLOAD))
        }
    }

    /** Berkas MP4 berisi [frames] bingkai AAC. */
    fun mp4(frames: Int): ByteArray {
        val samples = frames * 1024
        val config = byteArrayOf(0x12, 0x10)
        val esds = box("esds") {
            int(0)
            write(byteArrayOf(0x03, 0x19, 0, 0, 0, 0x04, 0x11, 0x40, 0x15, 0, 0, 0))
            int(128_000)
            int(128_000)
            write(byteArrayOf(0x05, config.size.toByte()) + config + byteArrayOf(0x06, 0x01, 0x02))
        }
        val head = box("ftyp") {
            write("M4A ".toByteArray())
            int(0)
            write("M4A mp42isom".toByteArray())
        }
        fun moov(offset: Int) = box("moov") {
            write(box("mvhd") { ints(0, 0, 0, RATE, samples, 0x10000, 0x1000000, 0, 0, 0x10000, 0, 0, 0, 0x10000, 0, 0, 0, 0x40000000, 0, 0, 0, 0, 0, 0, 2) })
            write(
                box("trak") {
                    write(box("tkhd") { ints(3, 0, 0, 1, 0, samples, 0, 0, 0, 0x1000000, 0x10000, 0, 0, 0, 0x10000, 0, 0, 0, 0x40000000, 0, 0) })
                    write(
                        box("mdia") {
                            write(box("mdhd") { ints(0, 0, 0, RATE, samples, 0x55C40000) })
                            write(box("hdlr") { ints(0, 0); write("soun".toByteArray()); ints(0, 0, 0); write(0) })
                            write(
                                box("minf") {
                                    write(box("smhd") { ints(0, 0) })
                                    write(box("dinf") { write(box("dref") { ints(0, 1); write(box("url ") { int(1) }) }) })
                                    write(
                                        box("stbl") {
                                            write(
                                                box("stsd") {
                                                    ints(0, 1)
                                                    write(box("mp4a") { ints(0, 1, 0, 0, 0x20010, 0, RATE shl 16); write(esds) })
                                                },
                                            )
                                            write(box("stts") { ints(0, 1, frames, 1024) })
                                            write(box("stsc") { ints(0, 1, 1, frames, 1) })
                                            write(box("stsz") { ints(0, PAYLOAD, frames) })
                                            write(box("stco") { ints(0, 1, offset) })
                                        },
                                    )
                                },
                            )
                        },
                    )
                },
            )
        }
        val offset = head.size + moov(0).size + 8
        return head + moov(offset) + box("mdat") { write(ByteArray(PAYLOAD * frames)) }
    }

    private class Out : ByteArrayOutputStream() {
        fun int(value: Int) = write(byteArrayOf((value shr 24).toByte(), (value shr 16).toByte(), (value shr 8).toByte(), value.toByte()))

        fun ints(vararg values: Int) = values.forEach(::int)
    }

    private fun bytes(fill: Out.() -> Unit): ByteArray = Out().apply(fill).toByteArray()

    private fun box(kind: String, fill: Out.() -> Unit): ByteArray {
        val body = bytes(fill)
        return bytes {
            int(body.size + 8)
            write(kind.toByteArray())
            write(body)
        }
    }
}

/** Server HTTP kecil di komputer ini. Berkas yang tidak ada dijawab 403, seperti server audio YouTube. */
private class Server {
    val files = ConcurrentHashMap<String, ByteArray>()
    val asked: MutableCollection<String> = java.util.concurrent.ConcurrentLinkedQueue()
    private val socket = ServerSocket(0, 50, InetAddress.getByName("127.0.0.1"))
    val address = "http://127.0.0.1:${socket.localPort}"

    init {
        thread(isDaemon = true) {
            while (true) {
                val client = runCatching { socket.accept() }.getOrNull() ?: break
                thread(isDaemon = true) { runCatching { client.use(::answer) } }
            }
        }
    }

    fun close() = socket.close()

    private fun answer(client: Socket) {
        val input = client.getInputStream()
        val path = line(input).split(' ').getOrNull(1) ?: return
        var from = 0
        while (true) {
            val header = line(input)
            if (header.isEmpty()) break
            if (header.startsWith("Range: bytes=", ignoreCase = true)) from = header.substringAfter('=').substringBefore('-').toInt()
        }
        asked += path
        val file = files[path]
        val output = client.getOutputStream()
        if (file == null) {
            output.write("HTTP/1.1 403 Forbidden\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".toByteArray())
            return
        }
        val status = if (from > 0) "206 Partial Content\r\nContent-Range: bytes $from-${file.size - 1}/${file.size}" else "200 OK"
        output.write("HTTP/1.1 $status\r\nContent-Length: ${file.size - from}\r\nConnection: close\r\n\r\n".toByteArray())
        output.write(file, from, file.size - from)
    }

    private fun line(input: InputStream): String {
        val text = StringBuilder()
        while (true) {
            val next = input.read()
            if (next < 0 || next == '\n'.code) return text.toString().trimEnd('\r')
            text.append(next.toChar())
        }
    }
}
