package site.bftx.musik.play

import android.content.Context
import android.os.Handler
import androidx.media3.common.C
import androidx.media3.common.MediaItem
import androidx.media3.common.util.UnstableApi
import androidx.media3.datasource.DataSource
import androidx.media3.exoplayer.Renderer
import androidx.media3.exoplayer.RenderersFactory
import androidx.media3.exoplayer.audio.AudioRendererEventListener
import androidx.media3.exoplayer.audio.DefaultAudioSink
import androidx.media3.exoplayer.audio.MediaCodecAudioRenderer
import androidx.media3.exoplayer.drm.DrmSessionManagerProvider
import androidx.media3.exoplayer.hls.HlsMediaSource
import androidx.media3.exoplayer.mediacodec.MediaCodecSelector
import androidx.media3.exoplayer.metadata.MetadataOutput
import androidx.media3.exoplayer.source.MediaSource
import androidx.media3.exoplayer.source.ProgressiveMediaSource
import androidx.media3.exoplayer.text.TextOutput
import androidx.media3.exoplayer.upstream.DefaultLoadErrorHandlingPolicy
import androidx.media3.exoplayer.upstream.LoadErrorHandlingPolicy
import androidx.media3.exoplayer.video.VideoRendererEventListener
import androidx.media3.extractor.ExtractorsFactory
import androidx.media3.extractor.mp4.FragmentedMp4Extractor
import androidx.media3.extractor.mp4.Mp4Extractor
import androidx.media3.extractor.text.SubtitleParser

/** Keluaran pemutar: suara saja, lewat [equalizer]. Pemutar video dan teks bawaan Media3 tidak ikut. */
@UnstableApi
class SoundOnly(private val context: Context, private val equalizer: Penyama) : RenderersFactory {
    override fun createRenderers(
        handler: Handler,
        video: VideoRendererEventListener,
        audio: AudioRendererEventListener,
        text: TextOutput,
        metadata: MetadataOutput,
    ): Array<Renderer> {
        val sink = DefaultAudioSink.Builder(context).setAudioProcessors(arrayOf(equalizer)).build()
        return arrayOf(MediaCodecAudioRenderer(context, MediaCodecSelector.DEFAULT, handler, audio, sink))
    }
}

/**
 * Kapan unduhan yang gagal dicoba lagi. Lagu tanpa daftar HLS, lagu yang ditolak YouTube, dan lagu offline yang
 * dihapus tidak menjadi bisa dengan bertanya lagi, jadi langsung diserahkan ke [PlaybackService]. Media3 sendiri mengulangnya
 * selama tiga detik.
 */
@UnstableApi
private class Patience : DefaultLoadErrorHandlingPolicy() {
    override fun getRetryDelayMsFor(loadErrorInfo: LoadErrorHandlingPolicy.LoadErrorInfo): Long {
        val hopeless = generateSequence<Throwable>(loadErrorInfo.exception) { it.cause }
            .any { it is NoHlsException || it is RemovedException || (it is ResolveException && !it.error.offline) }
        return if (hopeless) C.TIME_UNSET else super.getRetryDelayMsFor(loadErrorInfo)
    }
}

/**
 * Pembaca lagu: daftar HLS, atau berkas MP4 utuh untuk lagu tanpa daftar HLS. Pembaca bawaan Media3
 * untuk jenis berkas lain tidak ikut.
 */
@UnstableApi
class SongSources(data: DataSource.Factory) : MediaSource.Factory {
    private val list = HlsMediaSource.Factory(data).setLoadErrorHandlingPolicy(Patience())
    private val file = ProgressiveMediaSource.Factory(
        data,
        ExtractorsFactory {
            val none = SubtitleParser.Factory.UNSUPPORTED
            arrayOf(FragmentedMp4Extractor(none), Mp4Extractor(none))
        },
    ).setLoadErrorHandlingPolicy(Patience())

    override fun createMediaSource(mediaItem: MediaItem): MediaSource =
        if (Items.isHls(mediaItem)) list.createMediaSource(mediaItem) else file.createMediaSource(mediaItem)

    override fun getSupportedTypes(): IntArray = intArrayOf(C.CONTENT_TYPE_HLS, C.CONTENT_TYPE_OTHER)

    override fun setDrmSessionManagerProvider(provider: DrmSessionManagerProvider): MediaSource.Factory {
        list.setDrmSessionManagerProvider(provider)
        file.setDrmSessionManagerProvider(provider)
        return this
    }

    override fun setLoadErrorHandlingPolicy(policy: LoadErrorHandlingPolicy): MediaSource.Factory {
        list.setLoadErrorHandlingPolicy(policy)
        file.setLoadErrorHandlingPolicy(policy)
        return this
    }
}
