package app.butaca;

import org.schabi.newpipe.extractor.downloader.Downloader;
import org.schabi.newpipe.extractor.downloader.Request;
import org.schabi.newpipe.extractor.downloader.Response;
import org.schabi.newpipe.extractor.exceptions.ReCaptchaException;

import java.io.ByteArrayOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;
import java.net.HttpURLConnection;
import java.net.URL;
import java.nio.charset.StandardCharsets;
import java.util.List;
import java.util.Map;

/** Network access for the extractor. It never receives anything about the user's account. */
final class Descargador extends Downloader {
    static final String AGENTE =
            "Mozilla/5.0 (Windows NT 10.0; Win64; x64; rv:153.0) Gecko/20100101 Firefox/153.0";

    @Override
    public Response execute(final Request peticion) throws IOException, ReCaptchaException {
        final HttpURLConnection c = (HttpURLConnection) new URL(peticion.url()).openConnection();
        try {
            c.setConnectTimeout(15_000);
            c.setReadTimeout(30_000);
            c.setRequestMethod(peticion.httpMethod());
            c.setRequestProperty("User-Agent", AGENTE);
            for (final Map.Entry<String, List<String>> cabecera : peticion.headers().entrySet()) {
                c.setRequestProperty(cabecera.getKey(), String.join(", ", cabecera.getValue()));
            }
            final byte[] datos = peticion.dataToSend();
            if (datos != null) {
                c.setDoOutput(true);
                c.setFixedLengthStreamingMode(datos.length);
                try (OutputStream salida = c.getOutputStream()) {
                    salida.write(datos);
                }
            }
            final int estado = c.getResponseCode();
            if (estado == 429) {
                throw new ReCaptchaException("Demasiadas peticiones", peticion.url());
            }
            return new Response(estado, c.getResponseMessage(), c.getHeaderFields(), leer(c),
                    c.getURL().toString());
        } finally {
            c.disconnect();
        }
    }

    static String leer(final HttpURLConnection c) throws IOException {
        try (InputStream entrada = c.getResponseCode() < 400 ? c.getInputStream() : c.getErrorStream()) {
            if (entrada == null) {
                return "";
            }
            final ByteArrayOutputStream todo = new ByteArrayOutputStream();
            final byte[] trozo = new byte[16_384];
            for (int n = entrada.read(trozo); n != -1; n = entrada.read(trozo)) {
                todo.write(trozo, 0, n);
            }
            return new String(todo.toByteArray(), StandardCharsets.UTF_8);
        }
    }
}
