package app.butaca;

import android.app.Activity;
import android.app.AlertDialog;
import android.app.PictureInPictureParams;
import android.content.Intent;
import android.content.SharedPreferences;
import android.content.res.Configuration;
import android.net.Uri;
import android.os.Bundle;
import android.os.Handler;
import android.os.Looper;
import android.util.Rational;
import android.view.Gravity;
import android.view.KeyEvent;
import android.view.View;
import android.view.WindowInsets;
import android.view.WindowInsetsController;
import android.view.WindowManager;
import android.widget.Button;
import android.widget.FrameLayout;
import android.widget.LinearLayout;
import android.widget.TextView;
import android.widget.Toast;

import androidx.annotation.OptIn;
import androidx.media3.common.AudioAttributes;
import androidx.media3.common.C;
import androidx.media3.common.PlaybackException;
import androidx.media3.common.Player;
import androidx.media3.common.util.UnstableApi;
import androidx.media3.exoplayer.ExoPlayer;
import androidx.media3.session.MediaSession;
import androidx.media3.ui.PlayerView;

import org.schabi.newpipe.extractor.NewPipe;
import org.schabi.newpipe.extractor.ServiceList;
import org.schabi.newpipe.extractor.localization.ContentCountry;
import org.schabi.newpipe.extractor.localization.Localization;
import org.schabi.newpipe.extractor.stream.StreamInfo;

import java.io.IOException;
import java.util.ArrayList;
import java.util.List;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;

/**
 * Plays a queue of videos. Android needs a view of its own to show video, so this is the part
 * of the app that is not Slint. It receives public video ids and nothing about the account.
 */
@OptIn(markerClass = UnstableApi.class)
public final class ReproductorActivity extends Activity implements Player.Listener {
    private static final int CALIDAD_INICIAL = 1080;

    private final ExecutorService segundoPlano = Executors.newSingleThreadExecutor();
    private final Handler reloj = new Handler(Looper.getMainLooper());
    private ExoPlayer reproductor;
    private MediaSession sesion;
    private PlayerView vista;
    private LinearLayout barra;
    private TextView aviso;
    private LinearLayout fallo;
    private Button botonCalidad;
    private Button botonSiguiente;

    private String[] ids = {};
    private int indice;
    /** Changes with each video, to drop the answers about earlier ones. */
    private int turno;
    private Fuentes fuentes;
    private int altura;
    private boolean usandoHls;
    private List<long[]> patrocinios = List.of();
    private long ultimoSalto = -1;

    @Override
    protected void onCreate(final Bundle estado) {
        super.onCreate(estado);
        NewPipe.init(new Descargador(), new Localization("es", "ES"), new ContentCountry("ES"));
        reproductor = new ExoPlayer.Builder(this)
                .setAudioAttributes(new AudioAttributes.Builder()
                        .setUsage(C.USAGE_MEDIA)
                        .setContentType(C.AUDIO_CONTENT_TYPE_MOVIE)
                        .build(), true)
                .setHandleAudioBecomingNoisy(true)
                .setSeekBackIncrementMs(10_000)
                .setSeekForwardIncrementMs(10_000)
                .build();
        reproductor.addListener(this);
        sesion = new MediaSession.Builder(this, reproductor).build();
        crearVista();
        getWindow().addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON);
        reloj.post(vigilar);
        empezar(getIntent());
    }

    @Override
    protected void onNewIntent(final Intent intent) {
        super.onNewIntent(intent);
        setIntent(intent);
        empezar(intent);
    }

    /** Keyboard, for DeX and tablets. */
    @Override
    public boolean dispatchKeyEvent(final KeyEvent e) {
        if (e.getAction() == KeyEvent.ACTION_DOWN && fallo.getVisibility() != View.VISIBLE) {
            switch (e.getKeyCode()) {
                case KeyEvent.KEYCODE_SPACE:
                case KeyEvent.KEYCODE_K:
                    reproductor.setPlayWhenReady(!reproductor.getPlayWhenReady());
                    return true;
                case KeyEvent.KEYCODE_DPAD_LEFT:
                case KeyEvent.KEYCODE_J:
                    reproductor.seekBack();
                    return true;
                case KeyEvent.KEYCODE_DPAD_RIGHT:
                case KeyEvent.KEYCODE_L:
                    reproductor.seekForward();
                    return true;
                case KeyEvent.KEYCODE_N:
                    pasarA(indice + 1);
                    return true;
                case KeyEvent.KEYCODE_ESCAPE:
                    finish();
                    return true;
                default:
                    break;
            }
        }
        return super.dispatchKeyEvent(e);
    }

    private void crearVista() {
        final FrameLayout raiz = new FrameLayout(this);
        vista = new PlayerView(this);
        vista.setPlayer(reproductor);
        vista.setShowBuffering(PlayerView.SHOW_BUFFERING_WHEN_PLAYING);
        vista.setShowNextButton(false);
        vista.setShowPreviousButton(false);
        vista.setControllerShowTimeoutMs(3_500);
        raiz.addView(vista, new FrameLayout.LayoutParams(-1, -1));

        barra = new LinearLayout(this);
        barra.setGravity(Gravity.END);
        botonSiguiente = boton("Siguiente", v -> pasarA(indice + 1));
        botonCalidad = boton("Calidad", v -> elegirCalidad());
        barra.addView(botonSiguiente);
        barra.addView(botonCalidad);
        barra.addView(boton("Ver en la tele", v -> pasarALaTele()));
        raiz.addView(barra, new FrameLayout.LayoutParams(-1, -2, Gravity.TOP));
        vista.setControllerVisibilityListener(
                (PlayerView.ControllerVisibilityListener) v -> barra.setVisibility(v));

        aviso = new TextView(this);
        aviso.setGravity(Gravity.CENTER);
        aviso.setTextSize(17);
        aviso.setPadding(0, 0, 0, dp(16));
        fallo = new LinearLayout(this);
        fallo.setOrientation(LinearLayout.VERTICAL);
        fallo.setGravity(Gravity.CENTER);
        fallo.setPadding(dp(32), dp(72), dp(32), dp(32));
        fallo.setBackgroundColor(0xE6000000);
        fallo.setClickable(true);
        fallo.addView(aviso);
        fallo.addView(boton("Reintentar", v -> cargar(0)));
        fallo.addView(boton("Abrir en la app o la web de YouTube", v -> abrirFuera()));
        fallo.setVisibility(View.GONE);
        raiz.addView(fallo, 1, new FrameLayout.LayoutParams(-1, -1));

        // The bar stays clear of the camera cut-out and the system bars.
        raiz.setOnApplyWindowInsetsListener((v, i) -> {
            barra.setPadding(dp(8) + i.getSystemWindowInsetLeft(), dp(4) + i.getSystemWindowInsetTop(),
                    dp(8) + i.getSystemWindowInsetRight(), 0);
            return i;
        });
        setContentView(raiz);
        ajustarPantalla(getResources().getConfiguration());
    }

    private Button boton(final String texto, final View.OnClickListener accion) {
        final Button b = new Button(this, null, android.R.attr.borderlessButtonStyle);
        b.setText(texto);
        b.setAllCaps(false);
        b.setTextColor(0xFFFFFFFF);
        b.setOnClickListener(accion);
        return b;
    }

    private int dp(final int n) {
        return Math.round(n * getResources().getDisplayMetrics().density);
    }

    private void empezar(final Intent intent) {
        final String[] nuevos = intent.getStringArrayExtra("ids");
        if (nuevos == null || nuevos.length == 0) {
            finish();
            return;
        }
        ids = nuevos;
        indice = Math.max(0, Math.min(intent.getIntExtra("indice", 0), ids.length - 1));
        cargar(intent.getIntExtra("segundo", 0) * 1000L);
    }

    private void pasarA(final int nuevo) {
        if (nuevo < ids.length) {
            indice = nuevo;
            cargar(0);
        }
    }

    private void cargar(final long posicion) {
        final int este = ++turno;
        final String id = ids[indice];
        reproductor.stop();
        reproductor.clearMediaItems();
        fuentes = null;
        usandoHls = false;
        patrocinios = List.of();
        ultimoSalto = -1;
        fallo.setVisibility(View.GONE);
        botonSiguiente.setVisibility(indice + 1 < ids.length ? View.VISIBLE : View.GONE);
        botonCalidad.setVisibility(View.GONE);
        segundoPlano.execute(() -> {
            try {
                final Fuentes f = new Fuentes(StreamInfo.getInfo(
                        ServiceList.YouTube, "https://www.youtube.com/watch?v=" + id));
                reloj.post(() -> {
                    if (este == turno && !isDestroyed()) {
                        fuentes = f;
                        altura = f.elegir(preferencias().getInt("calidad", CALIDAD_INICIAL));
                        preparar(posicion, true);
                    }
                });
                final List<long[]> partes = Patrocinios.buscar(id);
                reloj.post(() -> {
                    if (este == turno) {
                        patrocinios = partes;
                    }
                });
            } catch (final Exception e) {
                android.util.Log.w("Butaca", "No se pudo abrir " + id, e);
                reloj.post(() -> {
                    if (este == turno && !isDestroyed()) {
                        mostrarFallo(Errores.explicar(e));
                    }
                });
            }
        });
    }

    private void preparar(final long posicion, final boolean seguir) {
        try {
            reproductor.setMediaSource(fuentes.crear(altura, usandoHls));
        } catch (final IOException e) {
            if (!usandoHls && fuentes.hayHls()) {
                usandoHls = true;
                preparar(posicion, seguir);
            } else {
                mostrarFallo("YouTube no ha ofrecido ningún formato reproducible.");
            }
            return;
        }
        if (posicion > 0 && !fuentes.enDirecto()) {
            reproductor.seekTo(posicion);
        }
        reproductor.prepare();
        reproductor.setPlayWhenReady(seguir);
        // The HLS version chooses the quality by itself, according to the connection.
        final boolean elegible = !usandoHls && !fuentes.enDirecto() && fuentes.calidades.size() > 1;
        botonCalidad.setVisibility(elegible ? View.VISIBLE : View.GONE);
        botonCalidad.setText(altura + "p");
    }

    // ---- Player events ----

    @Override
    public void onPlaybackStateChanged(final int estado) {
        if (estado == Player.STATE_ENDED) {
            pasarA(indice + 1);
        }
    }

    @Override
    public void onPlayerError(final PlaybackException e) {
        android.util.Log.w("Butaca", "Fallo al reproducir", e);
        if (fuentes == null) {
            return;
        }
        if (!usandoHls && fuentes.hayHls()) {
            usandoHls = true;
            preparar(reproductor.getCurrentPosition(), true);
            return;
        }
        mostrarFallo("La reproducción se ha interrumpido. Revisa la conexión y vuelve a intentarlo.");
    }

    /** Jumps over the sponsored parts. */
    private final Runnable vigilar = new Runnable() {
        @Override
        public void run() {
            if (reproductor.isPlaying()) {
                final long ahora = reproductor.getCurrentPosition();
                for (final long[] p : patrocinios) {
                    // Each part is skipped once, so that going back on purpose shows it.
                    if (ahora >= p[0] && ahora < p[1] - 500 && p[0] != ultimoSalto) {
                        ultimoSalto = p[0];
                        reproductor.seekTo(p[1]);
                        Toast.makeText(ReproductorActivity.this, "Patrocinio saltado", Toast.LENGTH_SHORT).show();
                        break;
                    }
                }
            }
            reloj.postDelayed(this, 400);
        }
    };

    // ---- Buttons ----

    private void elegirCalidad() {
        if (fuentes == null) {
            return;
        }
        final List<Integer> alturas = new ArrayList<>(fuentes.calidades.descendingKeySet());
        final String[] textos = new String[alturas.size()];
        for (int i = 0; i < textos.length; i++) {
            textos[i] = alturas.get(i) + "p";
        }
        new AlertDialog.Builder(this)
                .setTitle("Calidad máxima")
                .setSingleChoiceItems(textos, alturas.indexOf(altura), (dialogo, i) -> {
                    dialogo.dismiss();
                    altura = alturas.get(i);
                    preferencias().edit().putInt("calidad", altura).apply();
                    preparar(reproductor.getCurrentPosition(), reproductor.getPlayWhenReady());
                })
                .show();
    }

    private void pasarALaTele() {
        final long segundo = reproductor.getCurrentPosition() / 1000;
        EnlaceActivity.abrirPrincipal(this, "tele " + ids[indice] + " " + segundo);
        finish();
    }

    /** With a chooser, or the link would come straight back to this app. */
    private void abrirFuera() {
        final Intent ver = new Intent(Intent.ACTION_VIEW,
                Uri.parse("https://www.youtube.com/watch?v=" + ids[indice]));
        final Intent elegir = Intent.createChooser(ver, "Abrir con");
        elegir.putExtra(Intent.EXTRA_EXCLUDE_COMPONENTS, new android.content.ComponentName[] {
            new android.content.ComponentName(this, EnlaceActivity.class)});
        startActivity(elegir);
    }

    private void mostrarFallo(final String texto) {
        aviso.setText(texto);
        fallo.setVisibility(View.VISIBLE);
    }

    private SharedPreferences preferencias() {
        return getSharedPreferences("reproductor", MODE_PRIVATE);
    }

    // ---- Screen and life cycle ----

    @Override
    public void onConfigurationChanged(final Configuration c) {
        super.onConfigurationChanged(c);
        ajustarPantalla(c);
    }

    private void ajustarPantalla(final Configuration c) {
        final boolean apaisada = c.orientation == Configuration.ORIENTATION_LANDSCAPE;
        if (android.os.Build.VERSION.SDK_INT >= 30) {
            final WindowInsetsController barras = getWindow().getInsetsController();
            if (barras == null) {
                return;
            }
            if (apaisada) {
                barras.setSystemBarsBehavior(
                        WindowInsetsController.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE);
                barras.hide(WindowInsets.Type.systemBars());
            } else {
                barras.show(WindowInsets.Type.systemBars());
            }
        } else {
            getWindow().getDecorView().setSystemUiVisibility(!apaisada ? 0
                    : View.SYSTEM_UI_FLAG_IMMERSIVE_STICKY | View.SYSTEM_UI_FLAG_FULLSCREEN
                            | View.SYSTEM_UI_FLAG_HIDE_NAVIGATION);
        }
    }

    @Override
    protected void onUserLeaveHint() {
        super.onUserLeaveHint();
        if (reproductor.isPlaying()) {
            enterPictureInPictureMode(new PictureInPictureParams.Builder()
                    .setAspectRatio(new Rational(16, 9))
                    .build());
        }
    }

    @Override
    public void onPictureInPictureModeChanged(final boolean dentro, final Configuration c) {
        super.onPictureInPictureModeChanged(dentro, c);
        vista.setUseController(!dentro);
        if (dentro) {
            barra.setVisibility(View.GONE);
        }
    }

    @Override
    protected void onStop() {
        super.onStop();
        // Closing the floating window also comes through here.
        reproductor.pause();
    }

    @Override
    protected void onDestroy() {
        turno++;
        reloj.removeCallbacksAndMessages(null);
        segundoPlano.shutdownNow();
        sesion.release();
        reproductor.release();
        super.onDestroy();
    }
}
