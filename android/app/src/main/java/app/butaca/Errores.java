package app.butaca;

import org.schabi.newpipe.extractor.exceptions.AgeRestrictedContentException;
import org.schabi.newpipe.extractor.exceptions.ContentNotAvailableException;
import org.schabi.newpipe.extractor.exceptions.GeographicRestrictionException;
import org.schabi.newpipe.extractor.exceptions.PaidContentException;
import org.schabi.newpipe.extractor.exceptions.PrivateContentException;
import org.schabi.newpipe.extractor.exceptions.ReCaptchaException;
import org.schabi.newpipe.extractor.exceptions.SignInConfirmNotBotException;

import java.io.IOException;

final class Errores {
    static String explicar(final Exception e) {
        if (e instanceof AgeRestrictedContentException) {
            return "Este vídeo tiene restricción de edad y YouTube solo lo muestra con la cuenta iniciada.";
        } else if (e instanceof PrivateContentException) {
            return "Este vídeo es privado.";
        } else if (e instanceof PaidContentException) {
            return "Este vídeo es de pago o solo para miembros del canal.";
        } else if (e instanceof GeographicRestrictionException) {
            return "Este vídeo no está disponible en tu país.";
        } else if (e instanceof SignInConfirmNotBotException || e instanceof ReCaptchaException) {
            return "YouTube ha limitado temporalmente esta conexión. Prueba más tarde o con otra red.";
        } else if (e instanceof ContentNotAvailableException) {
            return "Este vídeo no está disponible.";
        } else if (e instanceof IOException) {
            return "No hay conexión con YouTube. Revisa la red y vuelve a intentarlo.";
        }
        return "YouTube ha cambiado y hay que actualizar el reproductor.";
    }

    private Errores() {
    }
}
