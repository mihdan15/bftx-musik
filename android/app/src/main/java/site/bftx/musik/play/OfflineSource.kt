package site.bftx.musik.play

import android.net.Uri
import androidx.media3.common.C
import androidx.media3.common.util.UnstableApi
import androidx.media3.datasource.BaseDataSource
import androidx.media3.datasource.DataSource
import androidx.media3.datasource.DataSpec
import androidx.media3.datasource.TransferListener
import java.io.IOException
import java.util.Locale
import site.bftx.musik.data.LockedSong
import site.bftx.musik.data.Offline

/** Lagu offline yang sedang diputar sudah dihapus dari simpanannya. */
class RemovedException : IOException("lagunya sudah dihapus dari simpanan")

/**
 * Membaca lagu offline dari simpanannya, dan yang lain lewat [online]. Lagu yang tersimpan sebagai potongan
 * HLS diputar sebagai daftar HLS yang potongannya beralamat `bftx://potongan/<id>/<nomor>.aac`, jadi
 * jalannya sama seperti waktu ada internet.
 */
@UnstableApi
class OfflineSource(private val online: DataSource, private val offline: Offline) : DataSource {
    private val local = LocalSource()
    private var using: DataSource = online

    override fun addTransferListener(transferListener: TransferListener) {
        online.addTransferListener(transferListener)
        local.addTransferListener(transferListener)
    }

    override fun open(dataSpec: DataSpec): Long {
        val uri = dataSpec.uri
        val song = if (uri.scheme == Items.SCHEME) uri.pathSegments.firstOrNull()?.let(offline::open) else null
        if (song == null && uri.host == Items.PART) throw RemovedException()
        using = if (song == null) online else local.also { it.song = song }
        return using.open(dataSpec)
    }

    override fun read(buffer: ByteArray, offset: Int, length: Int): Int = using.read(buffer, offset, length)

    override fun getUri(): Uri? = using.uri

    override fun getResponseHeaders(): Map<String, List<String>> = using.responseHeaders

    override fun close() = using.close()

    class Factory(private val online: DataSource.Factory, private val offline: Offline) : DataSource.Factory {
        override fun createDataSource(): DataSource = OfflineSource(online.createDataSource(), offline)
    }

    /** Satu bacaan dari [song]: daftar potongannya, satu potongannya, atau seluruh berkasnya. */
    private class LocalSource : BaseDataSource(false) {
        var song: LockedSong? = null
        private var opened: Uri? = null

        /** Daftar HLS-nya, kalau itu yang dibaca. */
        private var list: ByteArray? = null

        /** Letak bacaan berikutnya, dan yang belum dibaca. */
        private var at = 0L
        private var left = 0L

        override fun open(dataSpec: DataSpec): Long {
            transferInitializing(dataSpec)
            val uri = dataSpec.uri
            val song = checkNotNull(song)
            val id = uri.pathSegments[0]
            list = null
            val size = when (uri.host) {
                Items.HLS -> {
                    if (song.segments.isEmpty()) throw NoHlsException()
                    Streams.opened(id, song.loudness)
                    at = 0
                    playlist(id, song).also { list = it }.size.toLong()
                }
                Items.PART -> {
                    val segment = uri.pathSegments.getOrNull(1)?.substringBefore('.')?.toIntOrNull()?.let(song.segments::getOrNull)
                        ?: throw IOException("potongannya tidak ada")
                    at = segment.from
                    segment.size
                }
                else -> {
                    Streams.opened(id, song.loudness)
                    at = 0
                    song.size
                }
            }
            if (dataSpec.position > size) throw IOException("di luar lagunya")
            at += dataSpec.position
            left = size - dataSpec.position
            if (dataSpec.length != C.LENGTH_UNSET.toLong()) left = minOf(left, dataSpec.length)
            opened = uri
            transferStarted(dataSpec)
            return left
        }

        override fun read(buffer: ByteArray, offset: Int, length: Int): Int {
            if (length == 0) return 0
            if (left <= 0) return C.RESULT_END_OF_INPUT
            val wanted = minOf(length.toLong(), left).toInt()
            val listed = list
            val count = if (listed != null) {
                listed.copyInto(buffer, offset, at.toInt(), at.toInt() + wanted)
                wanted
            } else {
                song!!.read(at, buffer, offset, wanted)
            }
            if (count <= 0) throw IOException("lagunya terpotong")
            at += count
            left -= count
            bytesTransferred(count)
            return count
        }

        override fun getUri(): Uri? = opened

        override fun close() {
            song?.close()
            song = null
            list = null
            if (opened != null) {
                opened = null
                transferEnded()
            }
        }
    }

    private companion object {
        /** Daftar HLS untuk potongan-potongan [song]. */
        fun playlist(id: String, song: LockedSong): ByteArray {
            val longest = song.segments.maxOf { it.lengthUs }
            val list = StringBuilder("#EXTM3U\n#EXT-X-VERSION:3\n#EXT-X-PLAYLIST-TYPE:VOD\n")
            list.append("#EXT-X-TARGETDURATION:${(longest + 999_999) / 1_000_000}\n")
            song.segments.forEachIndexed { index, segment ->
                val seconds = String.format(Locale.ROOT, "%.6f", segment.lengthUs / 1_000_000.0)
                list.append("#EXTINF:$seconds,\n${Items.SCHEME}://${Items.PART}/$id/$index.aac\n")
            }
            return list.append("#EXT-X-ENDLIST\n").toString().toByteArray()
        }
    }
}
