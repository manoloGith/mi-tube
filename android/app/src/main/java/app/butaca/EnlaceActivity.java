package app.butaca;

import android.app.Activity;
import android.app.NativeActivity;
import android.content.Context;
import android.content.Intent;
import android.net.Uri;
import android.os.Bundle;

import java.io.File;
import java.io.FileOutputStream;
import java.io.IOException;
import java.nio.charset.StandardCharsets;
import java.util.regex.Matcher;
import java.util.regex.Pattern;

/** Decides what opens each link: videos go to the player, the rest to the main screen. */
public final class EnlaceActivity extends Activity {
    private static final String ID = "([A-Za-z0-9_-]{11})(?![A-Za-z0-9_-])";
    private static final Pattern VIDEO = Pattern.compile(
            "(?:[?&]v=|youtu\\.be/|/shorts/|/live/|/embed/|/v/|^vnd\\.youtube:(?://)?)" + ID);
    private static final Pattern ENLACE = Pattern.compile("(?:https?://|vnd\\.youtube:)\\S+");
    private static final Pattern MOMENTO =
            Pattern.compile("[?&#](?:t|start)=(?:(\\d+)h)?(?:(\\d+)m)?(?:(\\d+)s?)?(?:&|#|$)");

    @Override
    protected void onCreate(final Bundle estado) {
        super.onCreate(estado);
        final String enlace = leer(getIntent());
        if (enlace != null) {
            final String id = video(enlace);
            if (id != null) {
                startActivity(new Intent(this, ReproductorActivity.class)
                        .putExtra("ids", new String[] {id})
                        .putExtra("segundo", segundo(enlace))
                        .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK));
            } else {
                abrirPrincipal(this, enlace);
            }
        }
        finish();
    }

    private static String leer(final Intent intent) {
        final Uri datos = intent.getData();
        if (datos != null) {
            return datos.toString();
        }
        final String texto = intent.getStringExtra(Intent.EXTRA_TEXT);
        if (texto == null) {
            return null;
        }
        final Matcher m = ENLACE.matcher(texto);
        return m.find() ? m.group() : null;
    }

    static String video(final String enlace) {
        final Matcher m = VIDEO.matcher(enlace);
        // "/embed/videoseries" is a playlist that looks like a video.
        return m.find() && !"videoseries".equals(m.group(1)) ? m.group(1) : null;
    }

    static int segundo(final String enlace) {
        final Matcher m = MOMENTO.matcher(enlace);
        if (!m.find()) {
            return 0;
        }
        int total = 0;
        for (int i = 1; i <= 3; i++) {
            final String cifra = m.group(i);
            total = total * 60 + (cifra == null || cifra.length() > 6 ? 0 : Integer.parseInt(cifra));
        }
        return total;
    }

    /** Leaves a message for the Rust side, which reads it as soon as it is in the foreground. */
    static void abrirPrincipal(final Context contexto, final String mensaje) {
        try (FileOutputStream f = new FileOutputStream(new File(contexto.getFilesDir(), "enlace.txt"))) {
            f.write(mensaje.getBytes(StandardCharsets.UTF_8));
        } catch (final IOException e) {
            android.util.Log.w("Butaca", "No se pudo guardar el enlace", e);
        }
        contexto.startActivity(new Intent(contexto, NativeActivity.class)
                .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK));
    }
}
