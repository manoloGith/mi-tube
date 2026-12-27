package app.butaca;

import android.app.Notification;
import android.app.NotificationChannel;
import android.app.NotificationManager;
import android.app.NativeActivity;
import android.app.PendingIntent;
import android.app.Service;
import android.content.Context;
import android.content.Intent;
import android.net.wifi.WifiManager;
import android.os.IBinder;
import android.os.PowerManager;

import org.json.JSONArray;
import org.json.JSONException;
import org.json.JSONObject;
import org.schabi.newpipe.extractor.NewPipe;
import org.schabi.newpipe.extractor.ServiceList;
import org.schabi.newpipe.extractor.localization.ContentCountry;
import org.schabi.newpipe.extractor.localization.Localization;
import org.schabi.newpipe.extractor.services.youtube.YoutubeParsingHelper;
import org.schabi.newpipe.extractor.stream.AudioStream;
import org.schabi.newpipe.extractor.stream.AudioTrackType;
import org.schabi.newpipe.extractor.stream.DeliveryMethod;
import org.schabi.newpipe.extractor.stream.StreamInfo;
import org.schabi.newpipe.extractor.stream.StreamType;
import org.schabi.newpipe.extractor.stream.VideoStream;

import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;

/**
 * Finds the addresses of a video for the Rust side, which sends it to the TV, and keeps the
 * phone awake meanwhile.
 */
public final class TeleService extends Service {
    private static final String CANAL = "tele";
    /** The highest that every TV of the last ten years plays in this format. */
    private static final int ALTURA_MAXIMA = 1080;

    static {
        // Already loaded by the main screen; this lets Java find its functions.
        System.loadLibrary("butaca");
    }

    private final ExecutorService segundoPlano = Executors.newSingleThreadExecutor();
    private PowerManager.WakeLock despierto;
    private WifiManager.WifiLock wifi;

    /** Implemented in `plataforma.rs`. */
    private static native void entregar(String id, String json);

    @Override
    public void onCreate() {
        super.onCreate();
        NewPipe.init(new Descargador(), new Localization("es", "ES"), new ContentCountry("ES"));
        getSystemService(NotificationManager.class).createNotificationChannel(
                new NotificationChannel(CANAL, "Ver en la tele", NotificationManager.IMPORTANCE_LOW));
        despierto = getSystemService(PowerManager.class)
                .newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "butaca:tele");
        wifi = ((WifiManager) getApplicationContext().getSystemService(Context.WIFI_SERVICE))
                .createWifiLock(WifiManager.WIFI_MODE_FULL_HIGH_PERF, "butaca:tele");
        wifi.setReferenceCounted(false);
        despierto.setReferenceCounted(false);
    }

    @Override
    public int onStartCommand(final Intent intent, final int marcas, final int numero) {
        startForeground(1, new Notification.Builder(this, CANAL)
                .setSmallIcon(R.drawable.icono_aviso)
                .setContentTitle("Enviando vídeo a la tele")
                .setContentText("Mantén el móvil en la misma wifi. Puedes apagar la pantalla.")
                .setContentIntent(PendingIntent.getActivity(this, 0,
                        new Intent(this, NativeActivity.class), PendingIntent.FLAG_IMMUTABLE))
                .setOngoing(true)
                .build());
        final String id = intent == null ? null : intent.getStringExtra("id");
        if (id == null) {
            stopSelf();
            return START_NOT_STICKY;
        }
        // The limit is a safety net: it is renewed with each video.
        despierto.acquire(12 * 3_600_000L);
        wifi.acquire();
        segundoPlano.execute(() -> {
            String json;
            try {
                json = preparar(id).toString();
            } catch (final Exception e) {
                android.util.Log.w("Butaca", "No se pudo preparar " + id, e);
                json = "{\"error\":" + JSONObject.quote(Errores.explicar(e)) + "}";
            }
            entregar(id, json);
        });
        return START_NOT_STICKY;
    }

    private static JSONObject preparar(final String id) throws Exception {
        final StreamInfo info = StreamInfo.getInfo(
                ServiceList.YouTube, "https://www.youtube.com/watch?v=" + id);
        final JSONObject v = new JSONObject()
                .put("titulo", info.getName())
                .put("canal", info.getUploaderName())
                .put("miniatura", "https://i.ytimg.com/vi/" + id + "/hqdefault.jpg")
                .put("agente", YoutubeParsingHelper.getVisionOsUserAgent(Localization.DEFAULT))
                .put("duracion", info.getDuration())
                .put("en_directo", info.getStreamType() == StreamType.LIVE_STREAM)
                .put("hls", info.getHlsUrl());

        VideoStream video = null;
        for (final VideoStream s : info.getVideoOnlyStreams()) {
            if (s.isUrl() && s.getDeliveryMethod() == DeliveryMethod.PROGRESSIVE_HTTP
                    && s.getCodec() != null && s.getCodec().startsWith("avc1")
                    && s.getHeight() <= ALTURA_MAXIMA
                    && (video == null || s.getHeight() > video.getHeight()
                            || s.getHeight() == video.getHeight() && s.getFps() > video.getFps())) {
                video = s;
            }
        }
        AudioStream audio = null;
        for (final AudioStream s : info.getAudioStreams()) {
            if (s.isUrl() && s.getDeliveryMethod() == DeliveryMethod.PROGRESSIVE_HTTP
                    && s.getCodec() != null && s.getCodec().startsWith("mp4a")
                    && (audio == null || valor(s) > valor(audio))) {
                audio = s;
            }
        }
        if (video != null && audio != null) {
            v.put("video", video.getContent()).put("audio", audio.getContent());
        }
        return v.put("patrocinios", patrocinios(id));
    }

    private static int valor(final AudioStream a) {
        final AudioTrackType tipo = a.getAudioTrackType();
        return (tipo == null || tipo == AudioTrackType.ORIGINAL ? 1_000_000 : 0) + a.getAverageBitrate();
    }

    private static JSONArray patrocinios(final String id) throws JSONException {
        final JSONArray todos = new JSONArray();
        for (final long[] p : Patrocinios.buscar(id)) {
            todos.put(new JSONArray().put(p[0]).put(p[1]));
        }
        return todos;
    }

    @Override
    public void onDestroy() {
        segundoPlano.shutdownNow();
        if (despierto.isHeld()) {
            despierto.release();
        }
        if (wifi.isHeld()) {
            wifi.release();
        }
        super.onDestroy();
    }

    @Override
    public IBinder onBind(final Intent intent) {
        return null;
    }
}
