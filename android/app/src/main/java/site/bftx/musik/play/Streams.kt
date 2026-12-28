package site.bftx.musik.play

import android.net.Uri
import android.os.Bundle
import android.os.SystemClock
import android.util.LruCache
import androidx.media3.common.C
import androidx.media3.common.MediaItem
import androidx.media3.common.MediaMetadata
import androidx.media3.common.MimeTypes
import androidx.media3.common.util.UnstableApi
import androidx.media3.datasource.DataSpec
import androidx.media3.datasource.ResolvingDataSource
import java.io.IOException
import java.net.Inet4Address
import java.net.InetAddress
import java.net.UnknownHostException
import java.util.concurrent.ConcurrentHashMap
import java.util.concurrent.TimeUnit
import kotlinx.coroutines.flow.MutableStateFlow
import okhttp3.Dns
import okhttp3.Interceptor
import okhttp3.OkHttpClient
import okhttp3.Protocol
import okhttp3.Request
import okhttp3.Response
import okhttp3.ResponseBody.Companion.toResponseBody
import org.json.JSONObject
import site.bftx.musik.EngineError
import site.bftx.musik.MusikApp
import site.bftx.musik.data.Json
import site.bftx.musik.data.OFFLINE_COVER
import site.bftx.musik.data.Repo
import site.bftx.musik.data.Song
import site.bftx.musik.data.Stream
import site.bftx.musik.ui.Images

/** Klien HTTP untuk audio dan gambar. */
object Net {
    /**
     * Alamat audio dari YouTube terikat ke alamat IP yang memintanya. Mesin Rust meminta lewat
     * IPv4 saja, jadi audionya juga diunduh lewat IPv4 saja.
     */
    private val ipv4 = object : Dns {
        override fun lookup(hostname: String): List<InetAddress> =
            Dns.SYSTEM.lookup(hostname).filter { it is Inet4Address }.ifEmpty {
                throw UnknownHostException("$hostname tidak punya alamat IPv4")
            }
    }

    val media: OkHttpClient by lazy {
        OkHttpClient.Builder()
            .dns(ipv4)
            .connectTimeout(10, TimeUnit.SECONDS)
            .readTimeout(20, TimeUnit.SECONDS)
            .build()
    }

    /**
     * Untuk gambar, IPv4 dicoba lebih dulu. OkHttp mencoba alamat server satu per satu, jadi di jaringan
     * yang jalur IPv6-nya mati tiap sampul tertahan sampai batas waktunya habis.
     */
    private val ipv4First = object : Dns {
        override fun lookup(hostname: String): List<InetAddress> = Dns.SYSTEM.lookup(hostname).sortedBy { it !is Inet4Address }
    }

    val images: OkHttpClient by lazy {
        OkHttpClient.Builder().dns(ipv4First).connectTimeout(10, TimeUnit.SECONDS).addInterceptor(::keptPicture).build()
    }

    /**
     * Sampul lagu offline dibaca dari simpanannya kalau cukup besar. Yang lebih besar diambil dari
     * internet dulu, dan simpanannya dipakai kalau itu gagal.
     */
    private fun keptPicture(chain: Interceptor.Chain): Response {
        val request = chain.request()
        val url = request.url.toString()
        val kept = {
            MusikApp.instance.offline.cover(url)?.let { bytes ->
                Response.Builder().request(request).protocol(Protocol.HTTP_1_1).code(200).message("OK").body(bytes.toResponseBody()).build()
            }
        }
        if ((Images.sideOf(url) ?: 0) <= OFFLINE_COVER) kept()?.let { return it }
        val answer = try {
            chain.proceed(request)
        } catch (error: IOException) {
            return kept() ?: throw error
        }
        return if (answer.isSuccessful) answer else kept()?.also { answer.close() } ?: answer
    }

    /** Gambar di [url], atau null kalau tidak bisa diambil. Menunggu jaringan. */
    fun picture(url: String): ByteArray? = runCatching {
        images.newCall(Request.Builder().url(url).build()).execute().use { if (it.isSuccessful) it.body?.bytes() else null }
    }.getOrNull()

    /** Membuka sambungan pemutar ke server daftar lagu YouTube dengan permintaan tanpa isi. Menunggu jaringan. */
    fun warmUp() {
        runCatching { media.newCall(Request.Builder().url("https://manifest.googlevideo.com/generate_204").build()).execute().close() }
    }
}

/** Alamat lagu tidak bisa didapat dari YouTube. Pesannya diawali jenis galat mesin. */
class ResolveException(val error: EngineError) : IOException("${error.kind}: ${error.message}", error)

/** Jawaban YouTube untuk lagu ini tidak membawa daftar HLS. */
class NoHlsException : IOException("lagu ini tidak punya daftar HLS")

/**
 * Alamat audio yang sudah diminta, per ID lagu. Alamat YouTube berlaku sekitar 6 jam, jadi yang
 * lebih tua dari 5 jam diminta lagi.
 */
object Streams {
    private const val VALID_MS = 5L * 60 * 60 * 1000

    private class Entry(val stream: Stream, val at: Long)

    private val cache = ConcurrentHashMap<String, Entry>()

    /** Dua permintaan untuk lagu yang sama bergiliran, dan yang kedua memakai alamat yang sudah didapat. */
    private val turns = Array(16) { Any() }

    /** Kenyaringan lagu offline, yang dibaca dari berkasnya. */
    private val kept = ConcurrentHashMap<String, Double>()

    /** Dipanggil dari utas pemuat dengan ID lagu yang kenyaringannya baru diketahui. */
    @Volatile
    var onResolved: ((String) -> Unit)? = null

    /** Alamat lagu [id]. Menunggu jaringan kalau belum ada. */
    fun get(id: String): Stream = synchronized(turns[id.hashCode().mod(turns.size)]) {
        cache[id]?.let { if (SystemClock.elapsedRealtime() - it.at < VALID_MS) return it.stream }
        val stream = try {
            Repo.streamBlocking(id)
        } catch (error: EngineError) {
            throw ResolveException(error)
        }
        cache[id] = Entry(stream, SystemClock.elapsedRealtime())
        onResolved?.invoke(id)
        stream
    }

    /** Lagu offline [id] mulai dibaca dari berkasnya. */
    fun opened(id: String, loudness: Double?) {
        if (loudness != null) kept[id] = loudness
        onResolved?.invoke(id)
    }

    /** Selisih kenyaringan lagu [id] terhadap acuan YouTube dalam dB, kalau sudah diketahui. */
    fun loudness(id: String): Double? = kept[id] ?: known(id)?.loudness

    /** Mencari alamat lagu [id] sebelum lagunya diputar. Yang gagal dicari lagi saat diputar. */
    fun prepare(id: String) {
        runCatching { get(id) }
    }

    fun known(id: String): Stream? = cache[id]?.stream

    fun forget(id: String) {
        cache.remove(id)
    }
}

/**
 * Lagu di antrean memakai alamat `bftx://hls/<id>` (daftar audio HLS) atau `bftx://file/<id>`
 * (berkas utuh). Alamat sebenarnya baru diminta saat lagunya dimuat.
 */
@UnstableApi
class SongResolver : ResolvingDataSource.Resolver {
    override fun resolveDataSpec(dataSpec: DataSpec): DataSpec {
        val uri = dataSpec.uri
        if (uri.scheme != Items.SCHEME) return dataSpec
        val id = uri.lastPathSegment ?: throw IOException("lagu tanpa ID")
        val stream = Streams.get(id)
        if (uri.host == Items.HLS) return dataSpec.withUri(Uri.parse(stream.hls ?: throw NoHlsException()))
        val spec = dataSpec.withUri(Uri.parse(stream.url))
        // Server audio memperlambat unduhan tanpa header Range, jadi panjangnya selalu diisi.
        val total = stream.length
        return if (spec.length == C.LENGTH_UNSET.toLong() && total != null && total > spec.position) {
            spec.subrange(0, total - spec.position)
        } else {
            spec
        }
    }
}

/** Lagu sebagai butir antrean Media3, dan sebaliknya. */
object Items {
    const val SCHEME = "bftx"
    const val HLS = "hls"
    const val FILE = "file"

    /** Satu potongan HLS lagu offline, lihat [OfflineSource]. */
    const val PART = "potongan"
    private const val EXTRA_SONG = "lagu"

    fun of(song: Song, hls: Boolean = true): MediaItem = MediaItem.Builder()
        .setMediaId(song.id)
        .setUri(Uri.Builder().scheme(SCHEME).authority(if (hls) HLS else FILE).appendPath(song.id).build())
        .setMimeType(if (hls) MimeTypes.APPLICATION_M3U8 else null)
        .setMediaMetadata(metadata(song))
        .build()

    private fun metadata(song: Song): MediaMetadata = MediaMetadata.Builder()
        .setTitle(song.title)
        .setArtist(song.artistLine)
        .setAlbumTitle(song.album?.name)
        .setArtworkUri(song.thumb?.let { Uri.parse(Images.sized(it, 512)) })
        .setIsPlayable(true)
        .setIsBrowsable(false)
        .setExtras(Bundle().apply { putString(EXTRA_SONG, Json.songJson(song).toString()) })
        .build()

    /** Data lagu yang sudah dibaca, supaya antrean panjang tidak diurai lagi di tiap perubahan pemutar. */
    private val read = LruCache<String, Song>(500)

    fun song(item: MediaItem?): Song? {
        val text = item?.mediaMetadata?.extras?.getString(EXTRA_SONG) ?: return null
        read[text]?.let { return it }
        return runCatching { Json.song(JSONObject(text)) }.getOrNull()?.also { read.put(text, it) }
    }

    fun isHls(item: MediaItem): Boolean = item.localConfiguration?.uri?.host == HLS
}

/** Keterangan dari layanan pemutar untuk tampilan, di proses yang sama. */
object PlayNotes {
    /** Kalimat untuk lagu yang gagal diputar, atau null. */
    val error = MutableStateFlow<String?>(null)
}
