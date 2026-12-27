package app.butaca;

import org.json.JSONArray;
import org.json.JSONException;
import org.json.JSONObject;

import java.io.IOException;
import java.net.HttpURLConnection;
import java.net.URL;
import java.nio.charset.StandardCharsets;
import java.security.MessageDigest;
import java.security.NoSuchAlgorithmException;
import java.util.ArrayList;
import java.util.List;

/**
 * Sponsored parts marked by the SponsorBlock community (sponsor.ajay.app).
 * It is only told the first letters of a hash, so it does not learn which video is being watched.
 */
final class Patrocinios {
    private static final String CATEGORIAS = "%5B%22sponsor%22,%22selfpromo%22,%22interaction%22%5D";

    /** Start and end of each part, in milliseconds. */
    static List<long[]> buscar(final String id) {
        try {
            final byte[] hash = MessageDigest.getInstance("SHA-256").digest(id.getBytes(StandardCharsets.UTF_8));
            final String inicio = String.format("%02x%02x", hash[0], hash[1]);
            final HttpURLConnection c = (HttpURLConnection) new URL(
                    "https://sponsor.ajay.app/api/skipSegments/" + inicio + "?categories=" + CATEGORIAS)
                    .openConnection();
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

    static List<long[]> leer(final String json, final String id) throws JSONException {
        final List<long[]> partes = new ArrayList<>();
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
                    partes.add(new long[] {
                        (long) (tramo.getDouble(0) * 1000), (long) (tramo.getDouble(1) * 1000)});
                }
            }
        }
        return partes;
    }

    private Patrocinios() {
    }
}
