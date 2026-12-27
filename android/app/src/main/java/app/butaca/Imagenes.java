package app.butaca;

import android.graphics.Bitmap;
import android.graphics.BitmapFactory;
import android.util.LruCache;
import android.widget.ImageView;

import java.io.IOException;
import java.io.InputStream;
import java.net.HttpURLConnection;
import java.net.URL;
import java.util.function.Consumer;

/** Small picture loader with a cache in memory. */
final class Imagenes {
    private static final LruCache<String, Bitmap> CACHE =
            new LruCache<>((int) (Runtime.getRuntime().maxMemory() / 8)) {
                @Override
                protected int sizeOf(final String clave, final Bitmap b) {
                    return b.getByteCount();
                }
            };

    static void poner(final ImageView vista, final String url) {
        // The view may be showing another row by the time the picture arrives.
        vista.setTag(url);
        vista.setImageDrawable(null);
        pedir(url, b -> {
            if (url != null && url.equals(vista.getTag())) {
                vista.setImageBitmap(b);
            }
        });
    }

    static void pedir(final String url, final Consumer<Bitmap> listo) {
        if (url == null || url.isEmpty()) {
            return;
        }
        final Bitmap guardada = CACHE.get(url);
        if (guardada != null) {
            listo.accept(guardada);
            return;
        }
        Puente.enSegundoPlano(() -> {
            final HttpURLConnection c = (HttpURLConnection) new URL(url).openConnection();
            c.setConnectTimeout(10_000);
            c.setReadTimeout(10_000);
            try (InputStream entrada = c.getInputStream()) {
                final Bitmap b = BitmapFactory.decodeStream(entrada);
                if (b == null) {
                    throw new IOException("No es una imagen: " + url);
                }
                return b;
            } finally {
                c.disconnect();
            }
        }, b -> {
            CACHE.put(url, b);
            listo.accept(b);
        }, e -> { });
    }

    private Imagenes() {
    }
}
