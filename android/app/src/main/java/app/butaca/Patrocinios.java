package app.butaca;

import android.content.SharedPreferences;

import org.json.JSONArray;
import org.json.JSONException;
import org.json.JSONObject;

import java.io.IOException;
import java.net.HttpURLConnection;
import java.net.URL;
import java.net.URLEncoder;
import java.nio.charset.StandardCharsets;
import java.security.MessageDigest;
import java.security.NoSuchAlgorithmException;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.HashSet;
import java.util.List;
import java.util.Set;

/**
 * Parts to skip, marked by the SponsorBlock community (sponsor.ajay.app).
 * It is only told the first letters of a hash, so it does not learn which video is being watched.
 */
final class Patrocinios {
    static final String[] CATEGORIAS = {
        "sponsor", "selfpromo", "interaction", "intro", "outro", "preview", "music_offtopic", "filler"};
    static final String[] NOMBRES = {
        "Patrocinios", "Autopromoción", "«Suscríbete y dale a Me gusta»", "Cabecera", "Despedida",
        "Avances y resúmenes", "Partes sin música en videoclips", "Relleno y bromas"};
    private static final Set<String> INICIALES =
            new HashSet<>(Arrays.asList("sponsor", "selfpromo", "interaction"));

    static final class Parte {
        final long desde;
        final long hasta;
        final String nombre;

        Parte(final long desde, final long hasta, final String nombre) {
            this.desde = desde;
            this.hasta = hasta;
            this.nombre = nombre;
        }
    }

    static Set<String> elegidas(final SharedPreferences p) {
        return p.getStringSet("saltar", INICIALES);
    }

    static List<Parte> buscar(final String id, final Set<String> categorias) {
        if (categorias.isEmpty()) {
            return List.of();
        }
        try {
            final byte[] hash = MessageDigest.getInstance("SHA-256").digest(id.getBytes(StandardCharsets.UTF_8));
            final HttpURLConnection c = (HttpURLConnection) new URL(String.format(
                    "https://sponsor.ajay.app/api/skipSegments/%02x%02x?categories=%s", hash[0], hash[1],
                    URLEncoder.encode(new JSONArray(categorias).toString(), "UTF-8"))).openConnection();
            c.setConnectTimeout(8_000);
            c.setReadTimeout(8_000);
            try {
                return c.getResponseCode() == 200 ? leer(Descargador.leer(c), id) : List.of();
            } finally {
                c.disconnect();
            }
        } catch (final IOException | JSONException | NoSuchAlgorithmException e) {
            // It is an extra: without it the video plays the same.
            return List.of();
        }
    }

    private static List<Parte> leer(final String json, final String id) throws JSONException {
        final List<Parte> partes = new ArrayList<>();
        final JSONArray videos = new JSONArray(json);
        for (int i = 0; i < videos.length(); i++) {
            final JSONObject video = videos.getJSONObject(i);
            if (!id.equals(video.getString("videoID"))) {
                continue;
            }
            final JSONArray segmentos = video.getJSONArray("segments");
            for (int j = 0; j < segmentos.length(); j++) {
                final JSONObject s = segmentos.getJSONObject(j);
                if ("skip".equals(s.optString("actionType", "skip"))) {
                    final JSONArray tramo = s.getJSONArray("segment");
                    final int n = Arrays.asList(CATEGORIAS).indexOf(s.optString("category"));
                    partes.add(new Parte((long) (tramo.getDouble(0) * 1000), (long) (tramo.getDouble(1) * 1000),
                            n < 0 ? "Parte" : NOMBRES[n]));
                }
            }
        }
        return partes;
    }

    private Patrocinios() {
    }
}
