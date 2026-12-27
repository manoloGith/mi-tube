package app.butaca;

import android.annotation.SuppressLint;
import android.app.Activity;
import android.app.AlertDialog;
import android.app.PictureInPictureParams;
import android.content.Intent;
import android.content.SharedPreferences;
import android.content.pm.ActivityInfo;
import android.content.res.Configuration;
import android.graphics.Bitmap;
import android.graphics.Color;
import android.media.AudioManager;
import android.net.Uri;
import android.os.Build;
import android.os.Bundle;
import android.os.Handler;
import android.os.Looper;
import android.text.format.DateUtils;
import android.util.Rational;
import android.view.GestureDetector;
import android.view.Gravity;
import android.view.KeyEvent;
import android.view.MotionEvent;
import android.view.ScaleGestureDetector;
import android.view.View;
import android.view.WindowInsets;
import android.view.WindowInsetsController;
import android.view.WindowManager;
import android.widget.Button;
import android.widget.FrameLayout;
import android.widget.ImageView;
import android.widget.LinearLayout;
import android.widget.TextView;
import android.widget.Toast;

import androidx.annotation.OptIn;
import androidx.media3.common.AudioAttributes;
import androidx.media3.common.C;
import androidx.media3.common.Format;
import androidx.media3.common.ForwardingPlayer;
import androidx.media3.common.PlaybackException;
import androidx.media3.common.Player;
import androidx.media3.common.VideoSize;
import androidx.media3.common.util.UnstableApi;
import androidx.media3.exoplayer.DecoderCounters;
import androidx.media3.exoplayer.ExoPlayer;
import androidx.media3.session.MediaSession;
import androidx.media3.ui.AspectRatioFrameLayout;
import androidx.media3.ui.DefaultTimeBar;
import androidx.media3.ui.PlayerView;
import androidx.media3.ui.TimeBar;

import org.schabi.newpipe.extractor.NewPipe;
import org.schabi.newpipe.extractor.ServiceList;
import org.schabi.newpipe.extractor.localization.ContentCountry;
import org.schabi.newpipe.extractor.localization.Localization;
import org.schabi.newpipe.extractor.stream.AudioStream;
import org.schabi.newpipe.extractor.stream.Frameset;
import org.schabi.newpipe.extractor.stream.StreamInfo;
import org.schabi.newpipe.extractor.stream.StreamSegment;
import org.schabi.newpipe.extractor.stream.SubtitlesStream;

import java.io.IOException;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.HashSet;
import java.util.List;
import java.util.Locale;
import java.util.Set;

/**
 * Plays a queue of videos. Android needs a view of its own to show video, so this is the part
 * of the app that is not Slint. Videos are always fetched without the account; what does need it
 * (likes, subscriptions, history) goes through {@link Puente}.
 */
@OptIn(markerClass = UnstableApi.class)
public final class ReproductorActivity extends Activity implements Player.Listener {
    private static final int CALIDAD_INICIAL = 1080;
    private static final float[] VELOCIDADES = {0.25f, 0.5f, 0.75f, 1f, 1.25f, 1.5f, 1.75f, 2f, 2.5f, 3f};
    private static final String[] ENCAJES = {"Ver entera", "Llenar la pantalla (recorta)", "Estirar"};

    private final Handler reloj = new Handler(Looper.getMainLooper());
    private ExoPlayer reproductor;
    private Player conCola;
    private MediaSession sesion;

    private FrameLayout raiz;
    private FrameLayout marco;
    private PlayerView vista;
    private Panel panel;
    private LinearLayout barra;
    private Button botonCalidad;
    private Button botonVelocidad;
    private Button botonSubtitulos;
    private TextView rotulo;
    private TextView indicador;
    private TextView estadisticas;
    private LinearLayout fallo;
    private TextView textoFallo;
    private ImageView avance;
    private TextView tiempoAvance;

    private final List<String> ids = new ArrayList<>();
    private int indice;
    /** Changes with each video, to drop the answers about earlier ones. */
    private int turno;
    private Fuentes fuentes;
    private int altura;
    private boolean usandoHls;
    private boolean reintentado;
    private boolean soloAudio;
    private boolean completa;
    private int encaje;
    private List<Patrocinios.Parte> partes = List.of();
    private Patrocinios.Parte ultimaSaltada;
    private Subtitulos subtitulos;
    private String subtitulosElegidos = "";
    private long anotado;
    private Runnable apagado;
    private float velocidadAntes;
    private boolean acelerando;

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
                .setWakeMode(C.WAKE_MODE_NETWORK)
                .setSeekBackIncrementMs(10_000)
                .setSeekForwardIncrementMs(10_000)
                .build();
        reproductor.addListener(this);
        conCola = new ConCola(reproductor);
        sesion = new MediaSession.Builder(this, conCola).build();
        crearVista();
        getWindow().addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON);
        if (preferencias().getBoolean("recordar_velocidad", false)) {
            reproductor.setPlaybackSpeed(preferencias().getFloat("velocidad", 1));
        }
        reloj.post(vigilar);
        empezar(getIntent());
    }

    @Override
    protected void onNewIntent(final Intent intent) {
        super.onNewIntent(intent);
        // Without a video, it only comes back to the front.
        if (intent.hasExtra("ids")) {
            setIntent(intent);
            empezar(intent);
        }
    }

    /** The queue is ours, so "next" and "previous" on the screen and on headphones come here. */
    private final class ConCola extends ForwardingPlayer {
        ConCola(final Player p) {
            super(p);
        }

        private boolean hay(final int orden, final boolean suyo) {
            switch (orden) {
                case COMMAND_SEEK_TO_NEXT:
                case COMMAND_SEEK_TO_NEXT_MEDIA_ITEM:
                    return indice + 1 < ids.size() || panel != null && panel.siguiente() != null;
                case COMMAND_SEEK_TO_PREVIOUS:
                case COMMAND_SEEK_TO_PREVIOUS_MEDIA_ITEM:
                    return true;
                default:
                    return suyo;
            }
        }

        @Override
        public boolean isCommandAvailable(final int orden) {
            return hay(orden, super.isCommandAvailable(orden));
        }

        @Override
        public Commands getAvailableCommands() {
            return super.getAvailableCommands().buildUpon()
                    .addIf(COMMAND_SEEK_TO_NEXT, hay(COMMAND_SEEK_TO_NEXT, false))
                    .addIf(COMMAND_SEEK_TO_NEXT_MEDIA_ITEM, hay(COMMAND_SEEK_TO_NEXT, false))
                    .addAll(COMMAND_SEEK_TO_PREVIOUS, COMMAND_SEEK_TO_PREVIOUS_MEDIA_ITEM)
                    .build();
        }

        @Override
        public void seekToNext() {
            pasarAlSiguiente();
        }

        @Override
        public void seekToNextMediaItem() {
            pasarAlSiguiente();
        }

        @Override
        public void seekToPrevious() {
            volverAlAnterior();
        }

        @Override
        public void seekToPreviousMediaItem() {
            volverAlAnterior();
        }
    }

    // ---- Views ----

    private void crearVista() {
        raiz = new FrameLayout(this);
        raiz.setBackgroundColor(Color.BLACK);
        marco = new FrameLayout(this);
        marco.setBackgroundColor(Color.BLACK);
        vista = new PlayerView(this);
        vista.setPlayer(conCola);
        vista.setShowBuffering(PlayerView.SHOW_BUFFERING_WHEN_PLAYING);
        vista.setShowNextButton(true);
        vista.setShowPreviousButton(true);
        vista.setControllerShowTimeoutMs(3_500);
        vista.setFullscreenButtonClickListener(si -> alternarCompleta());
        marco.addView(vista, new FrameLayout.LayoutParams(-1, -1));
        ponerGestos();

        rotulo = new TextView(this);
        rotulo.setTextSize(17);
        rotulo.setTextColor(Color.WHITE);
        rotulo.setGravity(Gravity.CENTER);
        rotulo.setBackgroundColor(0xB3000000);
        rotulo.setPadding(dp(8), dp(3), dp(8), dp(3));
        rotulo.setVisibility(View.GONE);
        final FrameLayout.LayoutParams r = new FrameLayout.LayoutParams(-2, -2, Gravity.BOTTOM | Gravity.CENTER);
        r.setMargins(dp(16), 0, dp(16), dp(24));
        marco.addView(rotulo, r);

        indicador = new TextView(this);
        indicador.setTextSize(16);
        indicador.setTextColor(Color.WHITE);
        indicador.setBackgroundColor(0xB3000000);
        indicador.setPadding(dp(14), dp(8), dp(14), dp(8));
        indicador.setVisibility(View.GONE);
        final FrameLayout.LayoutParams i = new FrameLayout.LayoutParams(-2, -2, Gravity.TOP | Gravity.CENTER);
        i.topMargin = dp(56);
        marco.addView(indicador, i);

        estadisticas = new TextView(this);
        estadisticas.setTextSize(12);
        estadisticas.setTextColor(Color.WHITE);
        estadisticas.setBackgroundColor(0xB3000000);
        estadisticas.setPadding(dp(10), dp(8), dp(10), dp(8));
        estadisticas.setVisibility(View.GONE);
        final FrameLayout.LayoutParams e = new FrameLayout.LayoutParams(-2, -2, Gravity.TOP | Gravity.START);
        e.setMargins(dp(12), dp(56), 0, 0);
        marco.addView(estadisticas, e);

        avance = new ImageView(this);
        avance.setVisibility(View.GONE);
        final FrameLayout.LayoutParams a =
                new FrameLayout.LayoutParams(dp(192), dp(108), Gravity.BOTTOM | Gravity.CENTER);
        a.bottomMargin = dp(84);
        marco.addView(avance, a);
        tiempoAvance = new TextView(this);
        tiempoAvance.setTextColor(Color.WHITE);
        tiempoAvance.setTextSize(15);
        tiempoAvance.setBackgroundColor(0xB3000000);
        tiempoAvance.setPadding(dp(8), dp(2), dp(8), dp(2));
        tiempoAvance.setGravity(Gravity.CENTER);
        tiempoAvance.setVisibility(View.GONE);
        final FrameLayout.LayoutParams t = new FrameLayout.LayoutParams(-2, -2, Gravity.BOTTOM | Gravity.CENTER);
        t.bottomMargin = dp(60);
        marco.addView(tiempoAvance, t);
        final DefaultTimeBar tiempo = vista.findViewById(androidx.media3.ui.R.id.exo_progress);
        tiempo.setPlayedColor(Panel.ACENTO);
        tiempo.setScrubberColor(Panel.ACENTO);
        tiempo.setAdMarkerColor(Color.WHITE);
        tiempo.setPlayedAdMarkerColor(Color.WHITE);
        tiempo.addListener(new TimeBar.OnScrubListener() {
            @Override
            public void onScrubStart(final TimeBar b, final long p) {
                mostrarAvance(p);
            }

            @Override
            public void onScrubMove(final TimeBar b, final long p) {
                mostrarAvance(p);
            }

            @Override
            public void onScrubStop(final TimeBar b, final long p, final boolean cancelado) {
                avance.setVisibility(View.GONE);
                tiempoAvance.setVisibility(View.GONE);
            }
        });

        barra = new LinearLayout(this);
        barra.setGravity(Gravity.CENTER_VERTICAL);
        final Button atras = boton("‹", x -> onBackPressed());
        atras.setTextSize(26);
        atras.setContentDescription("Volver");
        barra.addView(atras);
        barra.addView(new View(this), new LinearLayout.LayoutParams(0, 1, 1));
        botonSubtitulos = boton("CC", x -> elegirSubtitulos());
        botonSubtitulos.setContentDescription("Subtítulos");
        botonVelocidad = boton("1×", x -> elegirVelocidad());
        botonCalidad = boton("", x -> elegirCalidad());
        final Button tele = boton("Tele", x -> pasarALaTele());
        final Button mas = boton("Más", x -> abrirMenu());
        for (final Button b : new Button[] {botonSubtitulos, botonVelocidad, botonCalidad, tele, mas}) {
            barra.addView(b);
        }
        marco.addView(barra, new FrameLayout.LayoutParams(-1, -2, Gravity.TOP));
        vista.setControllerVisibilityListener((PlayerView.ControllerVisibilityListener) v -> {
            barra.setVisibility(isInPictureInPictureMode() ? View.GONE : v);
            // Out of the way of the progress bar.
            rotulo.setTranslationY(v == View.VISIBLE ? -dp(56) : 0);
        });

        textoFallo = new TextView(this);
        textoFallo.setGravity(Gravity.CENTER);
        textoFallo.setTextSize(16);
        textoFallo.setTextColor(Color.WHITE);
        fallo = new LinearLayout(this);
        fallo.setOrientation(LinearLayout.VERTICAL);
        fallo.setGravity(Gravity.CENTER);
        fallo.setPadding(dp(24), dp(44), dp(24), dp(8));
        fallo.setBackgroundColor(0xE6000000);
        fallo.setClickable(true);
        fallo.addView(textoFallo);
        final LinearLayout salidas = new LinearLayout(this);
        salidas.setGravity(Gravity.CENTER);
        salidas.addView(boton("Reintentar", x -> cargar(0)));
        salidas.addView(boton("Abrir fuera", x -> abrirFuera()));
        fallo.addView(salidas);
        fallo.setVisibility(View.GONE);
        marco.addView(fallo, marco.indexOfChild(barra), new FrameLayout.LayoutParams(-1, -1));

        panel = new Panel(this);
        raiz.addView(panel.vista);
        raiz.addView(marco);
        raiz.addOnLayoutChangeListener((v, a1, b1, c1, d1, a2, b2, c2, d2) -> {
            if (c1 - a1 != c2 - a2 || d1 - b1 != d2 - b2) {
                raiz.post(this::colocar);
            }
        });
        raiz.setOnApplyWindowInsetsListener((v, m) -> {
            margenes = new int[] {m.getSystemWindowInsetLeft(), m.getSystemWindowInsetTop(),
                m.getSystemWindowInsetRight(), m.getSystemWindowInsetBottom()};
            colocar();
            return m;
        });
        setContentView(raiz);
    }

    private int[] margenes = {0, 0, 0, 0};

    /**
     * Upright, the video goes on top and its panel below; in a wide window (tablet, DeX), side by
     * side; lying down on a phone, or in full screen, only the video.
     */
    private void colocar() {
        final int ancho = raiz.getWidth();
        final int alto = raiz.getHeight();
        if (ancho == 0 || alto == 0) {
            return;
        }
        final boolean flotando = isInPictureInPictureMode();
        final boolean alLado = ancho >= dp(840);
        final boolean solo = flotando || completa || !alLado && ancho > alto;
        final int[] m = flotando || solo ? new int[4] : margenes;
        final FrameLayout.LayoutParams v = new FrameLayout.LayoutParams(-1, -1);
        final FrameLayout.LayoutParams p = new FrameLayout.LayoutParams(-1, -1);
        if (!solo && alLado) {
            final int panelAncho = Math.min(dp(420), ancho * 2 / 5);
            v.setMargins(m[0], m[1], panelAncho + m[2], m[3]);
            p.width = panelAncho;
            p.gravity = Gravity.END;
            p.setMargins(0, m[1], m[2], m[3]);
        } else if (!solo) {
            v.height = Math.min((ancho - m[0] - m[2]) * 9 / 16, alto * 3 / 5);
            v.setMargins(m[0], m[1], m[2], 0);
            p.setMargins(m[0], m[1] + v.height, m[2], m[3]);
        }
        marco.setLayoutParams(v);
        panel.vista.setLayoutParams(p);
        panel.vista.setVisibility(solo ? View.GONE : View.VISIBLE);
        barra.setPadding(solo ? margenes[0] : 0, solo ? margenes[1] : 0, solo ? margenes[2] : 0, 0);
        ponerBarrasDelSistema(!solo || flotando);
    }

    private void ponerBarrasDelSistema(final boolean visibles) {
        if (Build.VERSION.SDK_INT >= 30) {
            final WindowInsetsController barras = getWindow().getInsetsController();
            if (barras == null) {
                return;
            }
            if (visibles) {
                barras.show(WindowInsets.Type.systemBars());
            } else {
                barras.setSystemBarsBehavior(WindowInsetsController.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE);
                barras.hide(WindowInsets.Type.systemBars());
            }
        } else {
            getWindow().getDecorView().setSystemUiVisibility(visibles ? 0
                    : View.SYSTEM_UI_FLAG_IMMERSIVE_STICKY | View.SYSTEM_UI_FLAG_FULLSCREEN
                            | View.SYSTEM_UI_FLAG_HIDE_NAVIGATION);
        }
    }

    private void alternarCompleta() {
        final boolean acostado = raiz.getWidth() > raiz.getHeight();
        final boolean telefono = getResources().getConfiguration().smallestScreenWidthDp < 600;
        if (telefono && !isInMultiWindowMode()) {
            final VideoSize t = reproductor.getVideoSize();
            if (!completa && !acostado && t.height > t.width) {
                // An upright video fills an upright screen.
                completa = true;
            } else if (completa || acostado) {
                completa = false;
                setRequestedOrientation(ActivityInfo.SCREEN_ORIENTATION_SENSOR_PORTRAIT);
                // Turning the phone works again after a moment.
                reloj.postDelayed(() -> setRequestedOrientation(
                        ActivityInfo.SCREEN_ORIENTATION_UNSPECIFIED), 3_000);
            } else {
                completa = true;
                setRequestedOrientation(ActivityInfo.SCREEN_ORIENTATION_SENSOR_LANDSCAPE);
            }
        } else {
            completa = !completa;
        }
        colocar();
    }

    private Button boton(final String texto, final View.OnClickListener accion) {
        final Button b = new Button(this, null, android.R.attr.borderlessButtonStyle);
        b.setText(texto);
        b.setAllCaps(false);
        b.setTextColor(Color.WHITE);
        b.setMinWidth(dp(48));
        b.setMinimumWidth(dp(48));
        b.setPadding(dp(8), 0, dp(8), 0);
        b.setOnClickListener(accion);
        return b;
    }

    private int dp(final int n) {
        return Math.round(n * getResources().getDisplayMetrics().density);
    }

    void avisar(final String texto) {
        if (texto != null && !texto.isEmpty()) {
            Toast.makeText(this, texto, Toast.LENGTH_LONG).show();
        }
    }

    // ---- Gestures ----

    private final Runnable ocultarIndicador = () -> indicador.setVisibility(View.GONE);

    private void indicar(final String texto) {
        indicador.setText(texto);
        indicador.setVisibility(View.VISIBLE);
        reloj.removeCallbacks(ocultarIndicador);
        reloj.postDelayed(ocultarIndicador, 900);
    }

    @SuppressLint("ClickableViewAccessibility")
    private void ponerGestos() {
        final AudioManager sonido = getSystemService(AudioManager.class);
        final GestureDetector toques = new GestureDetector(this, new GestureDetector.SimpleOnGestureListener() {
            private float volumen;
            private float brillo;
            private int moviendo;

            @Override
            public boolean onDown(final MotionEvent e) {
                moviendo = 0;
                return true;
            }

            @Override
            public boolean onSingleTapConfirmed(final MotionEvent e) {
                if (vista.isControllerFullyVisible()) {
                    vista.hideController();
                } else {
                    vista.showController();
                }
                return true;
            }

            @Override
            public boolean onDoubleTap(final MotionEvent e) {
                final float parte = e.getX() / vista.getWidth();
                if (parte < 0.35f) {
                    reproductor.seekBack();
                    indicar("−10 s");
                } else if (parte > 0.65f) {
                    reproductor.seekForward();
                    indicar("+10 s");
                } else {
                    alternarPausa();
                }
                return true;
            }

            @Override
            public void onLongPress(final MotionEvent e) {
                if (reproductor.isPlaying()) {
                    velocidadAntes = reproductor.getPlaybackParameters().speed;
                    acelerando = true;
                    reproductor.setPlaybackSpeed(2);
                    indicar("Velocidad 2×");
                }
            }

            @Override
            public boolean onScroll(final MotionEvent a, final MotionEvent b, final float x, final float y) {
                // Only where there is nothing else to scroll.
                if (a == null || panel.vista.getVisibility() == View.VISIBLE || b.getPointerCount() > 1) {
                    return false;
                }
                if (moviendo == 0) {
                    if (Math.abs(b.getY() - a.getY()) < dp(16) || Math.abs(x) > Math.abs(y)
                            || a.getY() < dp(40) || a.getY() > vista.getHeight() - dp(40)) {
                        return false;
                    }
                    moviendo = a.getX() < vista.getWidth() / 2f ? 1 : 2;
                    volumen = (float) sonido.getStreamVolume(AudioManager.STREAM_MUSIC)
                            / sonido.getStreamMaxVolume(AudioManager.STREAM_MUSIC);
                    final float actual = getWindow().getAttributes().screenBrightness;
                    brillo = actual < 0 ? 0.5f : actual;
                }
                final float cuanto = y / (vista.getHeight() * 0.75f);
                if (moviendo == 1) {
                    brillo = Math.max(0.02f, Math.min(1, brillo + cuanto));
                    final WindowManager.LayoutParams w = getWindow().getAttributes();
                    w.screenBrightness = brillo;
                    getWindow().setAttributes(w);
                    indicar("Brillo " + Math.round(brillo * 100) + " %");
                } else {
                    volumen = Math.max(0, Math.min(1, volumen + cuanto));
                    sonido.setStreamVolume(AudioManager.STREAM_MUSIC,
                            Math.round(volumen * sonido.getStreamMaxVolume(AudioManager.STREAM_MUSIC)), 0);
                    indicar("Volumen " + Math.round(volumen * 100) + " %");
                }
                return true;
            }
        });
        final ScaleGestureDetector pellizco = new ScaleGestureDetector(this,
                new ScaleGestureDetector.SimpleOnScaleGestureListener() {
                    @Override
                    public void onScaleEnd(final ScaleGestureDetector d) {
                        encajar(d.getCurrentSpan() > ultimoPellizco ? 1 : 0);
                    }

                    @Override
                    public boolean onScaleBegin(final ScaleGestureDetector d) {
                        ultimoPellizco = d.getCurrentSpan();
                        return true;
                    }
                });
        vista.setOnTouchListener((v, e) -> {
            pellizco.onTouchEvent(e);
            toques.onTouchEvent(e);
            if (acelerando && (e.getActionMasked() == MotionEvent.ACTION_UP
                    || e.getActionMasked() == MotionEvent.ACTION_CANCEL)) {
                acelerando = false;
                reproductor.setPlaybackSpeed(velocidadAntes);
            }
            return true;
        });
    }

    private float ultimoPellizco;

    private void encajar(final int cual) {
        encaje = cual;
        vista.setResizeMode(new int[] {AspectRatioFrameLayout.RESIZE_MODE_FIT,
            AspectRatioFrameLayout.RESIZE_MODE_ZOOM, AspectRatioFrameLayout.RESIZE_MODE_FILL}[cual]);
        indicar(ENCAJES[cual]);
    }

    private void alternarPausa() {
        reproductor.setPlayWhenReady(!reproductor.getPlayWhenReady());
    }

    /** Keyboard, for DeX and tablets. */
    @Override
    public boolean dispatchKeyEvent(final KeyEvent e) {
        if (e.getAction() != KeyEvent.ACTION_DOWN || fallo.getVisibility() == View.VISIBLE
                || e.isCtrlPressed() || e.isAltPressed()) {
            return super.dispatchKeyEvent(e);
        }
        final int tecla = e.getKeyCode();
        if (tecla >= KeyEvent.KEYCODE_0 && tecla <= KeyEvent.KEYCODE_9 && reproductor.getDuration() > 0) {
            irA(reproductor.getDuration() * (tecla - KeyEvent.KEYCODE_0) / 10);
            return true;
        }
        switch (tecla) {
            case KeyEvent.KEYCODE_SPACE:
            case KeyEvent.KEYCODE_K:
                alternarPausa();
                return true;
            case KeyEvent.KEYCODE_DPAD_LEFT:
            case KeyEvent.KEYCODE_J:
                reproductor.seekBack();
                indicar("−10 s");
                return true;
            case KeyEvent.KEYCODE_DPAD_RIGHT:
            case KeyEvent.KEYCODE_L:
                reproductor.seekForward();
                indicar("+10 s");
                return true;
            case KeyEvent.KEYCODE_F:
                alternarCompleta();
                return true;
            case KeyEvent.KEYCODE_C:
                elegirSubtitulos();
                return true;
            case KeyEvent.KEYCODE_M:
                reproductor.setVolume(reproductor.getVolume() > 0 ? 0 : 1);
                indicar(reproductor.getVolume() > 0 ? "Con sonido" : "Sin sonido");
                return true;
            case KeyEvent.KEYCODE_N:
                pasarAlSiguiente();
                return true;
            case KeyEvent.KEYCODE_P:
                volverAlAnterior();
                return true;
            case KeyEvent.KEYCODE_ESCAPE:
                onBackPressed();
                return true;
            default:
                return super.dispatchKeyEvent(e);
        }
    }

    // ---- Queue ----

    private void empezar(final Intent intent) {
        final String[] nuevos = intent.getStringArrayExtra("ids");
        if (nuevos == null || nuevos.length == 0) {
            finish();
            return;
        }
        anotar();
        ids.clear();
        ids.addAll(Arrays.asList(nuevos));
        indice = Math.max(0, Math.min(intent.getIntExtra("indice", 0), ids.size() - 1));
        cargar(intent.getIntExtra("segundo", 0) * 1000L);
    }

    /** From the panel: it plays now, and the rest of the queue stays behind it. */
    void abrir(final String id) {
        anotar();
        ids.add(++indice, id);
        cargar(0);
    }

    void encolar(final String id) {
        int donde = indice + 1 + encolados++;
        if (donde > ids.size()) {
            donde = ids.size();
        }
        ids.add(donde, id);
        avisar("Añadido a la cola.");
    }

    /** Videos that the user has queued by hand after the current one. */
    private int encolados;

    private void pasarAlSiguiente() {
        anotar();
        if (indice + 1 >= ids.size()) {
            final String otro = panel.siguiente();
            if (otro == null) {
                return;
            }
            ids.add(otro);
        }
        indice++;
        encolados = Math.max(0, encolados - 1);
        cargar(0);
    }

    private void volverAlAnterior() {
        if (reproductor.getCurrentPosition() > 5_000 || indice == 0) {
            reproductor.seekTo(0);
        } else {
            anotar();
            indice--;
            cargar(0);
        }
    }

    void irA(final long posicion) {
        reproductor.seekTo(posicion);
        reproductor.setPlayWhenReady(true);
    }

    long segundo() {
        return reproductor.getCurrentPosition() / 1000;
    }

    boolean enDirecto() {
        return fuentes != null && fuentes.enDirecto();
    }

    // ---- Loading ----

    private void cargar(final long posicion) {
        reintentado = false;
        panel.vaciar(ids.get(indice));
        extraer(posicion);
    }

    private void extraer(final long pedida) {
        final int este = ++turno;
        final String id = ids.get(indice);
        final long guardada = getSharedPreferences("posiciones", MODE_PRIVATE).getLong(id, 0);
        reproductor.stop();
        reproductor.clearMediaItems();
        fuentes = null;
        usandoHls = false;
        partes = List.of();
        ultimaSaltada = null;
        subtitulos = null;
        rotulo.setVisibility(View.GONE);
        fallo.setVisibility(View.GONE);
        botonCalidad.setVisibility(View.GONE);
        botonSubtitulos.setVisibility(View.GONE);
        vista.setExtraAdGroupMarkers(null, null);
        Puente.enSegundoPlano(() -> new Fuentes(StreamInfo.getInfo(
                ServiceList.YouTube, "https://www.youtube.com/watch?v=" + id)), f -> {
            if (este != turno || isDestroyed()) {
                return;
            }
            fuentes = f;
            altura = f.elegir(preferencias().getInt("calidad", CALIDAD_INICIAL));
            final boolean seguir = pedida == 0 && guardada > 0;
            if (seguir) {
                indicar("Sigue por donde lo dejaste");
            }
            preparar(seguir ? guardada : pedida, true);
            panel.mostrar(f.info);
            marcarTiempos();
            FondoService.titulo = f.info.getName();
            FondoService.canal = f.info.getUploaderName();
            botonSubtitulos.setVisibility(f.info.getSubtitles().isEmpty() ? View.GONE : View.VISIBLE);
            repetirSubtitulos();
        }, e -> {
            if (este == turno && !isDestroyed()) {
                mostrarFallo(Errores.explicar(e));
            }
        });
        final Set<String> categorias = Patrocinios.elegidas(preferencias());
        Puente.enSegundoPlano(() -> Patrocinios.buscar(id, categorias), p -> {
            if (este == turno) {
                partes = p;
                marcarTiempos();
            }
        }, e -> { });
    }

    private void preparar(final long posicion, final boolean seguir) {
        try {
            reproductor.setMediaSource(fuentes.crear(altura, usandoHls, soloAudio));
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
        botonCalidad.setText(soloAudio ? "Audio" : altura + "p");
    }

    /** Chapters and parts to skip, on the progress bar. */
    private void marcarTiempos() {
        final List<Long> tiempos = new ArrayList<>();
        for (final StreamSegment c : panel.capitulos()) {
            tiempos.add(c.getStartTimeSeconds() * 1000L);
        }
        for (final Patrocinios.Parte p : partes) {
            tiempos.add(p.desde);
        }
        final long[] t = new long[tiempos.size()];
        for (int i = 0; i < t.length; i++) {
            t[i] = tiempos.get(i);
        }
        Arrays.sort(t);
        vista.setExtraAdGroupMarkers(t, new boolean[t.length]);
    }

    /** The picture of the moment under the finger. */
    private void mostrarAvance(final long posicion) {
        String capitulo = "";
        for (final StreamSegment c : panel.capitulos()) {
            if (c.getStartTimeSeconds() * 1000L <= posicion) {
                capitulo = "  " + c.getTitle();
            }
        }
        tiempoAvance.setText(DateUtils.formatElapsedTime(posicion / 1000) + capitulo);
        tiempoAvance.setVisibility(View.VISIBLE);
        if (fuentes == null || fuentes.info.getPreviewFrames().isEmpty()) {
            return;
        }
        Frameset mejor = null;
        for (final Frameset f : fuentes.info.getPreviewFrames()) {
            if (mejor == null || f.getFrameWidth() > mejor.getFrameWidth()) {
                mejor = f;
            }
        }
        final int[] donde = mejor.getFrameBoundsAt(posicion);
        if (donde[0] >= mejor.getUrls().size()) {
            return;
        }
        final String url = mejor.getUrls().get(donde[0]);
        avance.setTag(url + Arrays.toString(donde));
        Imagenes.pedir(url, b -> {
            final boolean dentro = donde[3] <= b.getWidth() && donde[4] <= b.getHeight();
            if (dentro && (url + Arrays.toString(donde)).equals(avance.getTag())
                    && tiempoAvance.getVisibility() == View.VISIBLE) {
                avance.setImageBitmap(Bitmap.createBitmap(
                        b, donde[1], donde[2], donde[3] - donde[1], donde[4] - donde[2]));
                avance.setVisibility(View.VISIBLE);
            }
        });
    }

    // ---- Player events ----

    @Override
    public void onPlaybackStateChanged(final int estado) {
        if (estado != Player.STATE_ENDED) {
            return;
        }
        anotar();
        if (indice + 1 < ids.size() || preferencias().getBoolean("seguir", true)) {
            pasarAlSiguiente();
        }
    }

    @Override
    public void onIsPlayingChanged(final boolean si) {
        if (!si) {
            anotar();
        }
    }

    @Override
    public void onPlayerError(final PlaybackException e) {
        android.util.Log.w("Butaca", "Fallo al reproducir", e);
        if (fuentes == null) {
            return;
        }
        final long donde = reproductor.getCurrentPosition();
        if (!usandoHls && fuentes.hayHls()) {
            usandoHls = true;
            preparar(donde, true);
        } else if (!reintentado) {
            // The addresses expire after some hours: ask for them again.
            reintentado = true;
            extraer(Math.max(1, donde));
        } else {
            mostrarFallo("La reproducción se ha interrumpido. Revisa la conexión y vuelve a intentarlo.");
        }
    }

    private final Runnable vigilar = new Runnable() {
        private int vueltas;

        @Override
        public void run() {
            final long ahora = reproductor.getCurrentPosition();
            if (reproductor.isPlaying()) {
                for (final Patrocinios.Parte p : partes) {
                    // Each part is skipped once, so that going back on purpose shows it.
                    if (ahora >= p.desde && ahora < p.hasta - 500 && p != ultimaSaltada) {
                        ultimaSaltada = p;
                        reproductor.seekTo(p.hasta);
                        indicar("Saltado: " + p.nombre);
                        break;
                    }
                }
                if (Math.abs(ahora - anotado) > 60_000) {
                    anotar();
                }
            }
            if (subtitulos != null) {
                final String t = subtitulos.en(ahora);
                if (!t.contentEquals(rotulo.getText())) {
                    rotulo.setText(t);
                }
                rotulo.setVisibility(t.isEmpty() || isInPictureInPictureMode() ? View.GONE : View.VISIBLE);
            }
            if (++vueltas % 5 == 0 && estadisticas.getVisibility() == View.VISIBLE) {
                pintarEstadisticas();
            }
            reloj.postDelayed(this, 150);
        }
    };

    /** Remembers the place here and, with the account connected, in YouTube's history. */
    private void anotar() {
        if (fuentes == null || fuentes.enDirecto() || reproductor.getDuration() <= 0) {
            return;
        }
        final long ahora = reproductor.getCurrentPosition();
        final long total = reproductor.getDuration();
        if (ahora < 5_000 || ahora == anotado || preferencias().getBoolean("incognito", false)) {
            return;
        }
        anotado = ahora;
        final String id = ids.get(indice);
        final SharedPreferences.Editor p = getSharedPreferences("posiciones", MODE_PRIVATE).edit();
        if (ahora > total * 0.95) {
            p.remove(id);
        } else {
            p.putLong(id, ahora);
        }
        p.apply();
        Puente.pedir(this, "visto",
                Puente.datos("id", id, "segundo", ahora / 1000.0, "duracion", total / 1000.0), r -> { });
    }

    // ---- Menus ----

    private void elegirDe(final String titulo, final String[] textos, final int actual,
                          final java.util.function.IntConsumer accion) {
        new AlertDialog.Builder(this)
                .setTitle(titulo)
                .setSingleChoiceItems(textos, actual, (d, i) -> {
                    d.dismiss();
                    accion.accept(i);
                })
                .show();
    }

    private void elegirCalidad() {
        if (fuentes == null) {
            return;
        }
        final List<Integer> alturas = new ArrayList<>(fuentes.calidades.descendingKeySet());
        final String[] textos = new String[alturas.size() + 1];
        for (int i = 0; i < alturas.size(); i++) {
            final int fps = fuentes.calidades.get(alturas.get(i)).getFps();
            textos[i] = alturas.get(i) + "p" + (fps > 30 ? " " + fps + " fps" : "");
        }
        textos[alturas.size()] = "Solo audio";
        elegirDe("Calidad", textos, soloAudio ? alturas.size() : alturas.indexOf(altura), i -> {
            soloAudio = i == alturas.size();
            if (!soloAudio) {
                altura = alturas.get(i);
                preferencias().edit().putInt("calidad", altura).apply();
            }
            preparar(reproductor.getCurrentPosition(), reproductor.getPlayWhenReady());
        });
    }

    private static String veces(final float v) {
        return String.format(new Locale("es"), v == Math.round(v) ? "%.0f×" : v * 10 == Math.round(v * 10)
                ? "%.1f×" : "%.2f×", v);
    }

    private void elegirVelocidad() {
        final String[] textos = new String[VELOCIDADES.length];
        int actual = -1;
        for (int i = 0; i < textos.length; i++) {
            textos[i] = VELOCIDADES[i] == 1 ? "Normal" : veces(VELOCIDADES[i]);
            if (VELOCIDADES[i] == reproductor.getPlaybackParameters().speed) {
                actual = i;
            }
        }
        elegirDe("Velocidad", textos, actual, i -> {
            reproductor.setPlaybackSpeed(VELOCIDADES[i]);
            botonVelocidad.setText(veces(VELOCIDADES[i]));
            preferencias().edit().putFloat("velocidad", VELOCIDADES[i]).apply();
        });
    }

    private void elegirSubtitulos() {
        if (fuentes == null || fuentes.info.getSubtitles().isEmpty()) {
            return;
        }
        final List<SubtitlesStream> pistas = fuentes.info.getSubtitles();
        final List<String> textos = new ArrayList<>();
        final List<String> claves = new ArrayList<>();
        textos.add("Desactivados");
        claves.add("");
        boolean espanol = false;
        for (final SubtitlesStream s : pistas) {
            textos.add(s.getDisplayLanguageName() + (s.isAutoGenerated() ? " (automáticos)" : ""));
            claves.add(clave(s));
            espanol |= s.getLanguageTag().startsWith("es");
        }
        if (!espanol) {
            textos.add("Español (traducción automática)");
            claves.add("traducir");
        }
        elegirDe("Subtítulos", textos.toArray(new String[0]),
                Math.max(0, claves.indexOf(subtitulosElegidos)), i -> {
                    subtitulosElegidos = claves.get(i);
                    // The next videos start with the same language.
                    preferencias().edit().putString("subtitulos", subtitulosElegidos).apply();
                    ponerSubtitulos();
                });
    }

    private static String clave(final SubtitlesStream s) {
        return s.getLanguageTag() + (s.isAutoGenerated() ? " a" : "");
    }

    /** Chooses for a new video what was chosen for the last one. */
    private void repetirSubtitulos() {
        subtitulosElegidos = preferencias().getString("subtitulos", "");
        ponerSubtitulos();
    }

    private void ponerSubtitulos() {
        subtitulos = null;
        rotulo.setVisibility(View.GONE);
        botonSubtitulos.setTextColor(Color.WHITE);
        if (subtitulosElegidos.isEmpty() || fuentes == null) {
            return;
        }
        SubtitlesStream elegida = null;
        String traducir = null;
        final List<SubtitlesStream> pistas = fuentes.info.getSubtitles();
        final String idioma = subtitulosElegidos.split(" ")[0];
        for (final SubtitlesStream s : pistas) {
            final boolean mejor = clave(s).equals(subtitulosElegidos);
            if (mejor || elegida == null && s.getLanguageTag().equals(idioma)) {
                elegida = s;
            }
        }
        if (elegida == null && subtitulosElegidos.equals("traducir") && !pistas.isEmpty()) {
            for (final SubtitlesStream s : pistas) {
                if (s.getLanguageTag().startsWith("es")) {
                    elegida = s;
                }
            }
            if (elegida == null) {
                elegida = pistas.get(0);
                traducir = "es";
            }
        }
        if (elegida == null) {
            return;
        }
        final int este = turno;
        final SubtitlesStream pista = elegida;
        final String a = traducir;
        Puente.enSegundoPlano(() -> Subtitulos.bajar(pista, a), s -> {
            if (este == turno) {
                subtitulos = s;
                botonSubtitulos.setTextColor(Panel.ACENTO);
            }
        }, e -> {
            if (este == turno) {
                avisar("No se han podido cargar los subtítulos.");
            }
        });
    }

    private void abrirMenu() {
        final List<String> textos = new ArrayList<>();
        final List<Runnable> acciones = new ArrayList<>();
        if (fuentes != null && fuentes.audios.size() > 1 && !usandoHls) {
            textos.add("Idioma del audio");
            acciones.add(this::elegirAudio);
        }
        final boolean repetir = reproductor.getRepeatMode() == Player.REPEAT_MODE_ONE;
        textos.add(repetir ? "Dejar de repetir" : "Repetir este vídeo");
        acciones.add(() -> reproductor.setRepeatMode(repetir ? Player.REPEAT_MODE_OFF : Player.REPEAT_MODE_ONE));
        textos.add("Encaje de la imagen");
        acciones.add(() -> elegirDe("Encaje de la imagen", ENCAJES, encaje, this::encajar));
        textos.add(apagado == null ? "Temporizador de apagado" : "Quitar el temporizador");
        acciones.add(this::elegirApagado);
        textos.add("Ventana flotante");
        acciones.add(this::flotar);
        final boolean datos = estadisticas.getVisibility() == View.VISIBLE;
        textos.add(datos ? "Ocultar estadísticas" : "Estadísticas");
        acciones.add(() -> {
            estadisticas.setVisibility(datos ? View.GONE : View.VISIBLE);
            pintarEstadisticas();
        });
        textos.add("Qué partes saltar");
        acciones.add(this::elegirPartes);
        textos.add("Ajustes del reproductor");
        acciones.add(this::abrirAjustes);
        textos.add("Abrir en otra app");
        acciones.add(this::abrirFuera);
        new AlertDialog.Builder(this)
                .setItems(textos.toArray(new String[0]), (d, i) -> acciones.get(i).run())
                .show();
    }

    private void elegirAudio() {
        final String[] textos = new String[fuentes.audios.size()];
        for (int i = 0; i < textos.length; i++) {
            final AudioStream a = fuentes.audios.get(i);
            textos[i] = Fuentes.nombre(a).isEmpty() ? "Original" : Fuentes.nombre(a);
        }
        elegirDe("Idioma del audio", textos, fuentes.audios.indexOf(fuentes.audio), i -> {
            fuentes.audio = fuentes.audios.get(i);
            preparar(reproductor.getCurrentPosition(), reproductor.getPlayWhenReady());
        });
    }

    private void elegirApagado() {
        if (apagado != null) {
            reloj.removeCallbacks(apagado);
            apagado = null;
            avisar("Temporizador quitado.");
            return;
        }
        final int[] minutos = {15, 30, 45, 60, 90};
        final String[] textos = new String[minutos.length];
        for (int i = 0; i < textos.length; i++) {
            textos[i] = minutos[i] + " minutos";
        }
        elegirDe("Parar dentro de…", textos, -1, i -> {
            apagado = () -> {
                apagado = null;
                reproductor.pause();
            };
            reloj.postDelayed(apagado, minutos[i] * 60_000L);
            avisar("Se parará dentro de " + textos[i] + ".");
        });
    }

    private void elegirPartes() {
        final Set<String> elegidas = new HashSet<>(Patrocinios.elegidas(preferencias()));
        final boolean[] marcadas = new boolean[Patrocinios.CATEGORIAS.length];
        for (int i = 0; i < marcadas.length; i++) {
            marcadas[i] = elegidas.contains(Patrocinios.CATEGORIAS[i]);
        }
        new AlertDialog.Builder(this)
                .setTitle("Saltar solo (SponsorBlock)")
                .setMultiChoiceItems(Patrocinios.NOMBRES, marcadas, (d, i, si) -> {
                    if (si) {
                        elegidas.add(Patrocinios.CATEGORIAS[i]);
                    } else {
                        elegidas.remove(Patrocinios.CATEGORIAS[i]);
                    }
                    preferencias().edit().putStringSet("saltar", new HashSet<>(elegidas)).apply();
                })
                .setPositiveButton("Hecho", null)
                .show();
    }

    private void abrirAjustes() {
        final String[] claves = {"seguir", "fondo", "minimizar", "recordar_velocidad", "incognito"};
        final boolean[] marcadas = {true, true, true, false, false};
        for (int i = 0; i < claves.length; i++) {
            marcadas[i] = preferencias().getBoolean(claves[i], marcadas[i]);
        }
        new AlertDialog.Builder(this)
                .setTitle("Ajustes del reproductor")
                .setMultiChoiceItems(new String[] {
                    "Reproducir otro vídeo al terminar", "Seguir sonando con la pantalla apagada",
                    "Ventana flotante al salir", "Recordar la velocidad",
                    "Incógnito: no guardar en el historial"}, marcadas,
                        (d, i, si) -> preferencias().edit().putBoolean(claves[i], si).apply())
                .setPositiveButton("Hecho", null)
                .show();
    }

    private void pintarEstadisticas() {
        final Format v = reproductor.getVideoFormat();
        final Format a = reproductor.getAudioFormat();
        final DecoderCounters c = reproductor.getVideoDecoderCounters();
        final StringBuilder t = new StringBuilder("Vídeo: ").append(ids.get(indice));
        if (v != null) {
            t.append("\nImagen: ").append(v.width).append("×").append(v.height)
                    .append(v.frameRate > 0 ? " a " + Math.round(v.frameRate) + " fps" : "")
                    .append("  ").append(v.codecs == null ? v.sampleMimeType : v.codecs);
        }
        if (a != null) {
            t.append("\nSonido: ").append(a.codecs == null ? a.sampleMimeType : a.codecs)
                    .append("  ").append(a.sampleRate).append(" Hz");
        }
        if (c != null) {
            t.append("\nImágenes perdidas: ").append(c.droppedBufferCount).append(" de ")
                    .append(c.renderedOutputBufferCount + c.droppedBufferCount);
        }
        t.append("\nCargado por delante: ").append(reproductor.getTotalBufferedDuration() / 1000).append(" s");
        t.append("\nVía: ").append(usandoHls || enDirecto() ? "HLS" : "DASH");
        estadisticas.setText(t);
    }

    void pasarALaTele() {
        EnlaceActivity.abrirPrincipal(this, "tele " + ids.get(indice) + " " + segundo());
        finish();
    }

    /** With a chooser, or the link would come straight back to this app. */
    private void abrirFuera() {
        final Intent ver = new Intent(Intent.ACTION_VIEW,
                Uri.parse("https://www.youtube.com/watch?v=" + ids.get(indice)));
        final Intent elegir = Intent.createChooser(ver, "Abrir con");
        elegir.putExtra(Intent.EXTRA_EXCLUDE_COMPONENTS, new android.content.ComponentName[] {
            new android.content.ComponentName(this, EnlaceActivity.class)});
        startActivity(elegir);
    }

    private void mostrarFallo(final String texto) {
        textoFallo.setText(texto);
        fallo.setVisibility(View.VISIBLE);
        if (fuentes == null) {
            avisar(texto);
        }
    }

    private SharedPreferences preferencias() {
        return getSharedPreferences("reproductor", MODE_PRIVATE);
    }

    // ---- Life cycle ----

    @Override
    public void onConfigurationChanged(final Configuration c) {
        super.onConfigurationChanged(c);
        raiz.post(this::colocar);
    }

    private boolean flotar() {
        try {
            final VideoSize t = reproductor.getVideoSize();
            final boolean vertical = t.height > t.width;
            return enterPictureInPictureMode(new PictureInPictureParams.Builder()
                    .setAspectRatio(vertical ? new Rational(9, 16) : new Rational(16, 9))
                    .build());
        } catch (final IllegalStateException | IllegalArgumentException e) {
            // Not every device has it.
            return false;
        }
    }

    /** Leaves the video in a floating window, if the user wants and the device can. */
    boolean minimizar() {
        return reproductor.isPlaying() && preferencias().getBoolean("minimizar", true) && flotar();
    }

    @Override
    public void onBackPressed() {
        if (completa) {
            alternarCompleta();
        } else if (!minimizar()) {
            finish();
        }
    }

    @Override
    protected void onUserLeaveHint() {
        super.onUserLeaveHint();
        if (!isFinishing()) {
            minimizar();
        }
    }

    @Override
    public void onPictureInPictureModeChanged(final boolean dentro, final Configuration c) {
        super.onPictureInPictureModeChanged(dentro, c);
        vista.setUseController(!dentro);
        if (dentro) {
            barra.setVisibility(View.GONE);
            indicador.setVisibility(View.GONE);
        }
        raiz.post(this::colocar);
        cerradaFlotando = !dentro && !visible;
        if (cerradaFlotando) {
            finish();
        }
    }

    private boolean visible;
    private boolean cerradaFlotando;

    @Override
    protected void onStart() {
        super.onStart();
        visible = true;
        stopService(new Intent(this, FondoService.class));
        verImagen(true);
    }

    @Override
    protected void onStop() {
        super.onStop();
        visible = false;
        anotar();
        if (!preferencias().getBoolean("fondo", true) || !reproductor.isPlaying() || isFinishing()
                || isInPictureInPictureMode()) {
            // Closing the floating window also comes through here.
            reproductor.pause();
            return;
        }
        FondoService.sesion = sesion.getPlatformToken();
        try {
            startForegroundService(new Intent(this, FondoService.class));
            verImagen(false);
        } catch (final IllegalStateException e) {
            reproductor.pause();
        }
    }

    /** With nobody looking, only the sound is downloaded. */
    private void verImagen(final boolean si) {
        reproductor.setTrackSelectionParameters(reproductor.getTrackSelectionParameters().buildUpon()
                .setTrackTypeDisabled(C.TRACK_TYPE_VIDEO, !si)
                .build());
    }

    @Override
    protected void onDestroy() {
        turno++;
        panel.cerrar();
        stopService(new Intent(this, FondoService.class));
        reloj.removeCallbacksAndMessages(null);
        sesion.release();
        reproductor.release();
        super.onDestroy();
    }
}
