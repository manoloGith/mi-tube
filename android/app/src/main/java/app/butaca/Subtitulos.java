package app.butaca;

import org.json.JSONArray;
import org.json.JSONException;
import org.json.JSONObject;
import org.schabi.newpipe.extractor.stream.SubtitlesStream;

import java.io.IOException;
import java.net.HttpURLConnection;
import java.net.URL;
import java.util.ArrayList;
import java.util.List;

/**
 * Subtitles of a video, written over the picture by the player's own screen. That way a failure
 * in them never stops the video, and automatic ones and translations work like any other.
 */
final class Subtitulos {
    private static final class Frase {
        final long desde;
        long hasta;
        final String texto;

        Frase(final long desde, final long hasta, final String texto) {
            this.desde = desde;
            this.hasta = hasta;
            this.texto = texto;
        }
    }

    private final List<Frase> frases = new ArrayList<>();

    /** With `traducir`, YouTube translates them to that language. */
    static Subtitulos bajar(final SubtitlesStream pista, final String traducir)
            throws IOException, JSONException {
        final String url = pista.getContent().replaceAll("&fmt=[^&]*", "") + "&fmt=json3"
                + (traducir == null ? "" : "&tlang=" + traducir);
        final HttpURLConnection c = (HttpURLConnection) new URL(url).openConnection();
        c.setRequestProperty("User-Agent", Descargador.AGENTE);
        c.setConnectTimeout(10_000);
        c.setReadTimeout(15_000);
        try {
            final String texto = Descargador.leer(c);
            if (c.getResponseCode() != 200 || texto.isEmpty()) {
                throw new IOException("Subtítulos: código " + c.getResponseCode());
            }
            return new Subtitulos(texto);
        } finally {
            c.disconnect();
        }
    }

    Subtitulos(final String json) throws JSONException {
        final JSONArray eventos = new JSONObject(json).getJSONArray("events");
        for (int i = 0; i < eventos.length(); i++) {
            final JSONObject e = eventos.getJSONObject(i);
            final JSONArray trozos = e.optJSONArray("segs");
            // Automatic ones add line breaks as events of their own.
            if (trozos == null || e.optInt("aAppend") == 1) {
                continue;
            }
            final StringBuilder t = new StringBuilder();
            for (int j = 0; j < trozos.length(); j++) {
                t.append(trozos.getJSONObject(j).optString("utf8"));
            }
            final String texto = t.toString().trim();
            if (!texto.isEmpty()) {
                final long desde = e.optLong("tStartMs");
                // Automatic ones overlap: the new one takes the place of the last one.
                if (!frases.isEmpty()) {
                    final Frase anterior = frases.get(frases.size() - 1);
                    if (e.has("wWinId") && anterior.hasta > desde) {
                        anterior.hasta = desde;
                    }
                }
                frases.add(new Frase(desde, desde + e.optLong("dDurationMs", 3000), texto));
            }
        }
    }

    String en(final long momento) {
        // Binary search of the last one that has started.
        int a = 0;
        int b = frases.size();
        while (a < b) {
            final int medio = (a + b) >>> 1;
            if (frases.get(medio).desde <= momento) {
                a = medio + 1;
            } else {
                b = medio;
            }
        }
        final StringBuilder t = new StringBuilder();
        for (int i = Math.max(0, a - 3); i < a; i++) {
            if (frases.get(i).hasta > momento) {
                t.append(t.length() > 0 ? "\n" : "").append(frases.get(i).texto);
            }
        }
        return t.toString();
    }
}
