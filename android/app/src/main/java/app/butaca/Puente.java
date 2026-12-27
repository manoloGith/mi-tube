package app.butaca;

import android.content.Context;
import android.os.Handler;
import android.os.Looper;

import org.json.JSONException;
import org.json.JSONObject;

import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;
import java.util.function.Consumer;

/** Asks the Rust side for whatever needs the user's account. The answers arrive on the main thread. */
final class Puente {
    static {
        System.loadLibrary("butaca");
    }

    private static final ExecutorService HILOS = Executors.newCachedThreadPool();
    private static final Handler PRINCIPAL = new Handler(Looper.getMainLooper());

    /** Implemented in `plataforma.rs`. */
    private static native String llamar(String directorio, String accion, String datos);

    static void pedir(final Context c, final String accion, final JSONObject datos,
                      final Consumer<JSONObject> listo) {
        final String directorio = c.getFilesDir().getAbsolutePath();
        HILOS.execute(() -> {
            JSONObject r;
            try {
                r = new JSONObject(llamar(directorio, accion, datos.toString()));
            } catch (final JSONException e) {
                r = datos("error", "Fallo interno.");
            }
            final JSONObject respuesta = r;
            PRINCIPAL.post(() -> listo.accept(respuesta));
        });
    }

    /** Runs something that needs the network, and hands the result over on the main thread. */
    static <T> void enSegundoPlano(final Trabajo<T> trabajo, final Consumer<T> bien,
                                   final Consumer<Exception> mal) {
        HILOS.execute(() -> {
            try {
                final T r = trabajo.hacer();
                PRINCIPAL.post(() -> bien.accept(r));
            } catch (final Exception e) {
                android.util.Log.w("Butaca", "Fallo en segundo plano", e);
                PRINCIPAL.post(() -> mal.accept(e));
            }
        });
    }

    interface Trabajo<T> {
        T hacer() throws Exception;
    }

    /** Pairs of name and value. */
    static JSONObject datos(final Object... pares) {
        final JSONObject o = new JSONObject();
        try {
            for (int i = 0; i < pares.length; i += 2) {
                o.put((String) pares[i], pares[i + 1]);
            }
        } catch (final JSONException e) {
            throw new IllegalArgumentException(e);
        }
        return o;
    }

    private Puente() {
    }
}
