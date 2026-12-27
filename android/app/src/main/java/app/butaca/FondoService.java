package app.butaca;

import android.app.Notification;
import android.app.NotificationChannel;
import android.app.NotificationManager;
import android.app.PendingIntent;
import android.app.Service;
import android.content.Intent;
import android.media.session.MediaSession;
import android.os.IBinder;

/** Keeps the sound playing with the player out of sight, with its controls in the notification. */
public final class FondoService extends Service {
    private static final String CANAL = "fondo";

    /** Set by the player before starting the service. */
    static MediaSession.Token sesion;
    static String titulo = "";
    static String canal = "";

    @Override
    public int onStartCommand(final Intent intent, final int marcas, final int numero) {
        getSystemService(NotificationManager.class).createNotificationChannel(new NotificationChannel(
                CANAL, "Reproducción en segundo plano", NotificationManager.IMPORTANCE_LOW));
        startForeground(2, new Notification.Builder(this, CANAL)
                .setSmallIcon(R.drawable.icono_aviso)
                .setContentTitle(titulo)
                .setContentText(canal)
                .setStyle(new Notification.MediaStyle().setMediaSession(sesion))
                .setContentIntent(PendingIntent.getActivity(this, 0,
                        new Intent(this, ReproductorActivity.class).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK),
                        PendingIntent.FLAG_IMMUTABLE))
                .setOngoing(true)
                .build());
        return START_NOT_STICKY;
    }

    @Override
    public IBinder onBind(final Intent intent) {
        return null;
    }
}
