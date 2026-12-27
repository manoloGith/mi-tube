package app.butaca;

import android.net.Uri;

import androidx.annotation.OptIn;
import androidx.media3.common.MediaItem;
import androidx.media3.common.util.UnstableApi;
import androidx.media3.datasource.DataSource;
import androidx.media3.datasource.DefaultHttpDataSource;
import androidx.media3.exoplayer.dash.DashMediaSource;
import androidx.media3.exoplayer.dash.manifest.DashManifestParser;
import androidx.media3.exoplayer.hls.HlsMediaSource;
import androidx.media3.exoplayer.source.MediaSource;
import androidx.media3.exoplayer.source.MergingMediaSource;
import androidx.media3.exoplayer.source.ProgressiveMediaSource;

import org.schabi.newpipe.extractor.localization.Localization;
import org.schabi.newpipe.extractor.services.youtube.YoutubeParsingHelper;
import org.schabi.newpipe.extractor.services.youtube.dashmanifestcreators.CreationException;
import org.schabi.newpipe.extractor.services.youtube.dashmanifestcreators.YoutubeOtfDashManifestCreator;
import org.schabi.newpipe.extractor.services.youtube.dashmanifestcreators.YoutubeProgressiveDashManifestCreator;
import org.schabi.newpipe.extractor.stream.AudioStream;
import org.schabi.newpipe.extractor.stream.AudioTrackType;
import org.schabi.newpipe.extractor.stream.DeliveryMethod;
import org.schabi.newpipe.extractor.stream.Stream;
import org.schabi.newpipe.extractor.stream.StreamInfo;
import org.schabi.newpipe.extractor.stream.StreamType;
import org.schabi.newpipe.extractor.stream.VideoStream;

import java.io.ByteArrayInputStream;
import java.io.IOException;
import java.nio.charset.StandardCharsets;
import java.util.ArrayList;
import java.util.List;
import java.util.TreeMap;

/** What can be played of one video: a video stream for each quality, and the best audio. */
@OptIn(markerClass = UnstableApi.class)
final class Fuentes {
    final StreamInfo info;
    /** Height in pixels to stream. */
    final TreeMap<Integer, VideoStream> calidades = new TreeMap<>();
    /** One for each language, with the original first. */
    final List<AudioStream> audios = new ArrayList<>();
    AudioStream audio;
    private final DataSource.Factory red;

    Fuentes(final StreamInfo info) {
        this.info = info;
        red = new DefaultHttpDataSource.Factory()
                .setUserAgent(YoutubeParsingHelper.getVisionOsUserAgent(Localization.DEFAULT))
                .setAllowCrossProtocolRedirects(true)
                .setConnectTimeoutMs(15_000)
                .setReadTimeoutMs(20_000);
        for (final VideoStream v : info.getVideoOnlyStreams()) {
            if (v.isUrl() && v.getHeight() > 0) {
                calidades.merge(v.getHeight(), v, (a, b) -> preferencia(b) > preferencia(a) ? b : a);
            }
        }
        for (final AudioStream a : info.getAudioStreams()) {
            if (!a.isUrl()) {
                continue;
            }
            int i = 0;
            while (i < audios.size() && !nombre(audios.get(i)).equals(nombre(a))) {
                i++;
            }
            if (i == audios.size()) {
                audios.add(a);
            } else if (a.getAverageBitrate() > audios.get(i).getAverageBitrate()) {
                audios.set(i, a);
            }
        }
        audios.sort((a, b) -> Integer.compare(valor(b), valor(a)));
        audio = audios.isEmpty() ? null : audios.get(0);
    }

    static String nombre(final AudioStream a) {
        return a.getAudioTrackName() == null ? "" : a.getAudioTrackName();
    }

    boolean enDirecto() {
        return info.getStreamType() == StreamType.LIVE_STREAM;
    }

    boolean hayHls() {
        return info.getHlsUrl() != null && !info.getHlsUrl().isEmpty();
    }

    /** The highest quality that does not go over the limit, or the lowest one there is. */
    int elegir(final int limite) {
        if (calidades.isEmpty()) {
            return 0;
        }
        final Integer altura = calidades.floorKey(limite);
        return altura != null ? altura : calidades.firstKey();
    }

    MediaSource crear(final int altura, final boolean usarHls, final boolean soloAudio) throws IOException {
        if (soloAudio && audio != null && !enDirecto()) {
            return crear(audio);
        }
        final VideoStream video = calidades.get(altura);
        if (hayHls() && (usarHls || enDirecto() || video == null || audio == null)) {
            return new HlsMediaSource.Factory(red).createMediaSource(MediaItem.fromUri(info.getHlsUrl()));
        }
        if (video != null && audio != null) {
            return new MergingMediaSource(true, true, crear(video), crear(audio));
        }
        for (final VideoStream v : info.getVideoStreams()) {
            if (v.isUrl()) {
                return progresiva(v);
            }
        }
        throw new IOException("YouTube no ha ofrecido ningún formato reproducible");
    }

    private MediaSource crear(final Stream s) throws IOException {
        // A generated index makes the player ask for small pieces, so that seeking is quick
        // and YouTube does not slow the download down.
        final String manifiesto;
        try {
            manifiesto = s.getDeliveryMethod() == DeliveryMethod.DASH
                    ? YoutubeOtfDashManifestCreator.fromOtfStreamingUrl(
                            s.getContent(), s.getItagItem(), info.getDuration())
                    : YoutubeProgressiveDashManifestCreator.fromProgressiveStreamingUrl(
                            s.getContent(), s.getItagItem(), info.getDuration());
        } catch (final CreationException e) {
            if (s.getDeliveryMethod() == DeliveryMethod.PROGRESSIVE_HTTP) {
                return progresiva(s);
            }
            throw new IOException(e);
        }
        final Uri uri = Uri.parse(s.getContent());
        return new DashMediaSource.Factory(red).createMediaSource(
                new DashManifestParser().parse(uri,
                        new ByteArrayInputStream(manifiesto.getBytes(StandardCharsets.UTF_8))),
                MediaItem.fromUri(uri));
    }

    private MediaSource progresiva(final Stream s) {
        return new ProgressiveMediaSource.Factory(red).createMediaSource(MediaItem.fromUri(s.getContent()));
    }

    /** Between streams of the same height, the one that every phone decodes in hardware. */
    private static int preferencia(final VideoStream v) {
        final String codec = v.getCodec() == null ? "" : v.getCodec();
        final int formato = codec.startsWith("avc") ? 3 : codec.startsWith("vp") ? 2 : 1;
        return formato * 1000 + v.getFps();
    }

    private static int valor(final AudioStream a) {
        final AudioTrackType tipo = a.getAudioTrackType();
        final boolean original = tipo == null || tipo == AudioTrackType.ORIGINAL;
        return (original ? 1_000_000 : 0) + a.getAverageBitrate();
    }
}
