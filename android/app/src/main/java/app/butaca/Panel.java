package app.butaca;

import android.app.AlertDialog;
import android.content.Intent;
import android.graphics.Color;
import android.graphics.Outline;
import android.graphics.Typeface;
import android.graphics.drawable.GradientDrawable;
import android.net.Uri;
import android.os.Handler;
import android.os.Looper;
import android.text.Html;
import android.text.SpannableStringBuilder;
import android.text.Spanned;
import android.text.TextUtils;
import android.text.method.LinkMovementMethod;
import android.text.style.ClickableSpan;
import android.text.style.URLSpan;
import android.view.Gravity;
import android.view.View;
import android.view.ViewGroup;
import android.view.ViewOutlineProvider;
import android.widget.EditText;
import android.widget.FrameLayout;
import android.widget.HorizontalScrollView;
import android.widget.ImageView;
import android.widget.LinearLayout;
import android.widget.TextView;

import androidx.recyclerview.widget.LinearLayoutManager;
import androidx.recyclerview.widget.RecyclerView;

import org.json.JSONArray;
import org.json.JSONObject;
import org.schabi.newpipe.extractor.Image;
import org.schabi.newpipe.extractor.InfoItem;
import org.schabi.newpipe.extractor.ListExtractor.InfoItemsPage;
import org.schabi.newpipe.extractor.Page;
import org.schabi.newpipe.extractor.ServiceList;
import org.schabi.newpipe.extractor.comments.CommentsInfo;
import org.schabi.newpipe.extractor.comments.CommentsInfoItem;
import org.schabi.newpipe.extractor.stream.Description;
import org.schabi.newpipe.extractor.stream.StreamInfo;
import org.schabi.newpipe.extractor.stream.StreamInfoItem;
import org.schabi.newpipe.extractor.stream.StreamSegment;

import java.net.HttpURLConnection;
import java.net.URL;
import java.text.NumberFormat;
import java.util.ArrayList;
import java.util.List;
import java.util.Locale;

/** What goes with the video: its details, what to watch next, comments, live chat and chapters. */
final class Panel {
    static final int FONDO = 0xFF14110F;
    static final int ALZADO = 0xFF2B2420;
    static final int TEXTO = 0xFFF6EFE8;
    static final int TENUE = 0xFFB3A69B;
    static final int ACENTO = 0xFFFFB454;

    private static final int SIGUIENTES = 0;
    private static final int COMENTARIOS = 1;
    private static final int CHAT = 2;
    private static final int CAPITULOS = 3;
    private static final String[] PESTANAS = {"Siguientes", "Comentarios", "Chat", "Capítulos"};

    /** A video of the list below. */
    static final class Relacionado {
        String id;
        String titulo;
        String detalle;
        String duracion;
        String miniatura;
        int visto;
    }

    final RecyclerView vista;
    private final ReproductorActivity actividad;
    private final Handler reloj = new Handler(Looper.getMainLooper());
    private final Adaptador adaptador = new Adaptador();
    private final LinearLayout cabecera;
    private final LinearLayout pestanas;
    private final TextView titulo;
    private final TextView datos;
    private final TextView descripcion;
    private final ImageView avatar;
    private final TextView canal;
    private final TextView suscriptores;
    private final TextView suscribir;
    private final TextView meGusta;
    private final TextView noMeGusta;

    /** Changes with each video, to drop the answers about earlier ones. */
    private int turno;
    private String id = "";
    private StreamInfo info;
    private String canalId = "";
    private boolean suscrito;
    private int valoracion;
    private long votos = -1;
    private long votosEnContra = -1;
    private int pestana = SIGUIENTES;

    private final List<Relacionado> relacionados = new ArrayList<>();
    private final List<CommentsInfoItem> comentarios = new ArrayList<>();
    private Page masComentarios;
    private boolean pidiendoComentarios;
    private String avisoComentarios = "";
    private final List<JSONObject> chat = new ArrayList<>();
    private String testigoChat;
    private boolean leyendoChat;

    Panel(final ReproductorActivity actividad) {
        this.actividad = actividad;
        vista = new RecyclerView(actividad);
        vista.setBackgroundColor(FONDO);
        vista.setLayoutManager(new LinearLayoutManager(actividad));
        vista.setItemAnimator(null);

        cabecera = columna();
        cabecera.setPadding(0, dp(14), 0, dp(6));
        titulo = texto(19, TEXTO, true);
        datos = texto(14, TENUE, false);
        descripcion = texto(15, TEXTO, false);
        descripcion.setMaxLines(2);
        descripcion.setEllipsize(TextUtils.TruncateAt.END);
        final View.OnClickListener desplegar = v -> {
            final boolean abierta = descripcion.getMaxLines() > 2;
            descripcion.setMaxLines(abierta ? 2 : Integer.MAX_VALUE);
            descripcion.setMovementMethod(abierta ? null : LinkMovementMethod.getInstance());
        };
        for (final TextView t : new TextView[] {titulo, datos, descripcion}) {
            t.setPadding(dp(16), dp(3), dp(16), dp(3));
            t.setOnClickListener(desplegar);
            cabecera.addView(t);
        }

        final LinearLayout filaCanal = new LinearLayout(actividad);
        filaCanal.setGravity(Gravity.CENTER_VERTICAL);
        filaCanal.setPadding(dp(16), dp(12), dp(16), dp(10));
        avatar = new ImageView(actividad);
        redondear(avatar, 21);
        filaCanal.addView(avatar, new LinearLayout.LayoutParams(dp(42), dp(42)));
        final LinearLayout nombres = columna();
        canal = texto(16, TEXTO, true);
        canal.setMaxLines(1);
        suscriptores = texto(13, TENUE, false);
        nombres.addView(canal);
        nombres.addView(suscriptores);
        nombres.setPadding(dp(12), 0, dp(8), 0);
        filaCanal.addView(nombres, new LinearLayout.LayoutParams(0, -2, 1));
        suscribir = pastilla("Suscribirse");
        suscribir.setOnClickListener(v -> suscribir());
        filaCanal.addView(suscribir);
        final View.OnClickListener irAlCanal = v -> irAlCanal();
        avatar.setOnClickListener(irAlCanal);
        nombres.setOnClickListener(irAlCanal);
        cabecera.addView(filaCanal);

        final LinearLayout acciones = new LinearLayout(actividad);
        acciones.setPadding(dp(16), 0, dp(8), dp(6));
        meGusta = pastilla("Me gusta");
        meGusta.setOnClickListener(v -> valorar(1));
        noMeGusta = pastilla("No me gusta");
        noMeGusta.setOnClickListener(v -> valorar(-1));
        final TextView guardar = pastilla("Guardar");
        guardar.setOnClickListener(v -> guardar());
        final TextView compartir = pastilla("Compartir");
        compartir.setOnClickListener(v -> compartir());
        final TextView tele = pastilla("Tele");
        tele.setOnClickListener(v -> actividad.pasarALaTele());
        for (final TextView b : new TextView[] {meGusta, noMeGusta, guardar, compartir, tele}) {
            final LinearLayout.LayoutParams p = new LinearLayout.LayoutParams(-2, -2);
            p.rightMargin = dp(8);
            acciones.addView(b, p);
        }
        cabecera.addView(deslizable(acciones));

        pestanas = new LinearLayout(actividad);
        pestanas.setPadding(dp(8), dp(6), dp(8), 0);
        cabecera.addView(deslizable(pestanas));

        vista.setAdapter(adaptador);
        vista.addOnScrollListener(new RecyclerView.OnScrollListener() {
            @Override
            public void onScrolled(final RecyclerView v, final int dx, final int dy) {
                final LinearLayoutManager m = (LinearLayoutManager) v.getLayoutManager();
                if (pestana == COMENTARIOS && m.findLastVisibleItemPosition() > adaptador.getItemCount() - 5) {
                    pedirMasComentarios();
                }
            }
        });
    }

    // ---- Contents ----

    /** A new video begins: forget the last one. */
    void vaciar(final String nuevo) {
        turno++;
        id = nuevo;
        info = null;
        canalId = "";
        suscrito = false;
        valoracion = 0;
        votos = -1;
        votosEnContra = -1;
        relacionados.clear();
        comentarios.clear();
        masComentarios = null;
        pidiendoComentarios = false;
        avisoComentarios = "";
        chat.clear();
        testigoChat = null;
        leyendoChat = false;
        reloj.removeCallbacksAndMessages(null);
        titulo.setText("Cargando…");
        datos.setText("");
        descripcion.setText("");
        descripcion.setMaxLines(2);
        canal.setText("");
        suscriptores.setText("");
        avatar.setImageDrawable(null);
        suscribir.setVisibility(View.GONE);
        elegir(SIGUIENTES);
        pintar();
        vista.scrollToPosition(0);
        pedirFicha();
    }

    void mostrar(final StreamInfo nueva) {
        info = nueva;
        titulo.setText(info.getName());
        final List<String> partes = new ArrayList<>();
        if (info.getViewCount() >= 0) {
            partes.add(numero(info.getViewCount()) + (actividad.enDirecto() ? " viéndolo" : " visualizaciones"));
        }
        if (info.getUploadDate() != null) {
            partes.add(android.text.format.DateFormat.getMediumDateFormat(actividad)
                    .format(java.util.Date.from(info.getUploadDate().getInstant())));
        } else if (info.getTextualUploadDate() != null) {
            partes.add(info.getTextualUploadDate());
        }
        datos.setText(String.join(" · ", partes));
        descripcion.setText(enriquecer(info.getDescription()));
        canal.setText(info.getUploaderName());
        if (info.getUploaderSubscriberCount() > 0) {
            suscriptores.setText(numero(info.getUploaderSubscriberCount()) + " suscriptores");
        }
        Imagenes.poner(avatar, imagen(info.getUploaderAvatars(), 88));
        final String url = info.getUploaderUrl();
        if (canalId.isEmpty() && url != null && url.contains("/channel/")) {
            canalId = url.substring(url.indexOf("/channel/") + 9);
        }
        votos = info.getLikeCount();
        testigoChat = info.getLiveChatContinuation();
        if (relacionados.isEmpty()) {
            for (final InfoItem i : info.getRelatedItems()) {
                if (i instanceof StreamInfoItem && !((StreamInfoItem) i).isShortFormContent()) {
                    relacionados.add(relacionado((StreamInfoItem) i));
                }
            }
        }
        pedirVotosEnContra();
        // With a live chat, that is what people come for.
        elegir(testigoChat != null && actividad.enDirecto() ? CHAT : SIGUIENTES);
        pintar();
    }

    /** What to play when the queue ends. */
    String siguiente() {
        return relacionados.isEmpty() ? null : relacionados.get(0).id;
    }

    private static Relacionado relacionado(final StreamInfoItem i) {
        final Relacionado r = new Relacionado();
        r.id = EnlaceActivity.video(i.getUrl());
        r.titulo = i.getName();
        r.detalle = unir(i.getUploaderName(),
                i.getViewCount() > 0 ? numero(i.getViewCount()) + " visualizaciones" : null, i.getTextualUploadDate());
        r.duracion = i.getDuration() > 0 ? android.text.format.DateUtils.formatElapsedTime(i.getDuration()) : "";
        r.miniatura = "https://i.ytimg.com/vi/" + r.id + "/mqdefault.jpg";
        return r;
    }

    /** What only the account knows: likes, subscription and personal recommendations. */
    private void pedirFicha() {
        final int este = turno;
        Puente.pedir(actividad, "ficha", Puente.datos("id", id), r -> {
            if (este != turno || r.has("error")) {
                return;
            }
            // In case the video itself cannot be opened.
            if (info == null && !r.optString("titulo").isEmpty()) {
                titulo.setText(r.optString("titulo"));
            }
            valoracion = r.optInt("valoracion");
            suscrito = r.optBoolean("suscrito");
            if (!r.optString("canal_id").isEmpty()) {
                canalId = r.optString("canal_id");
            }
            final JSONArray lista = r.optJSONArray("relacionados");
            if (lista != null && lista.length() > 0) {
                relacionados.clear();
                for (int i = 0; i < lista.length(); i++) {
                    final JSONObject v = lista.optJSONObject(i);
                    final Relacionado n = new Relacionado();
                    n.id = v.optString("id");
                    n.titulo = v.optString("titulo");
                    n.detalle = unir(v.optString("canal"), v.optString("detalle"));
                    n.duracion = v.optString("duracion");
                    n.miniatura = v.optString("miniatura");
                    n.visto = v.optInt("visto");
                    relacionados.add(n);
                }
            }
            pintar();
        });
        Puente.pedir(actividad, "conectada", Puente.datos(), r -> {
            if (este == turno) {
                suscribir.setVisibility(r.optBoolean("conectada") ? View.VISIBLE : View.GONE);
            }
        });
    }

    /** YouTube hides them; returnyoutubedislike.com estimates them. */
    private void pedirVotosEnContra() {
        final int este = turno;
        final String pedido = id;
        Puente.enSegundoPlano(() -> {
            final HttpURLConnection c = (HttpURLConnection) new URL(
                    "https://returnyoutubedislikeapi.com/votes?videoId=" + pedido).openConnection();
            c.setConnectTimeout(8_000);
            c.setReadTimeout(8_000);
            try {
                return new JSONObject(Descargador.leer(c));
            } finally {
                c.disconnect();
            }
        }, r -> {
            if (este == turno) {
                votosEnContra = r.optLong("dislikes", -1);
                if (votos < 0) {
                    votos = r.optLong("likes", -1);
                }
                pintarVotos();
            }
        }, e -> { });
    }

    private void pintar() {
        pintarVotos();
        suscribir.setText(suscrito ? "Suscrito" : "Suscribirse");
        resaltar(suscribir, !suscrito);
        pestanas.removeAllViews();
        for (int i = 0; i < PESTANAS.length; i++) {
            if (i == CHAT && testigoChat == null || i == CAPITULOS && capitulos().isEmpty()) {
                continue;
            }
            final int cual = i;
            final TextView t = texto(15, i == pestana ? ACENTO : TENUE, true);
            t.setText(PESTANAS[i]);
            t.setPadding(dp(12), dp(12), dp(12), dp(12));
            t.setOnClickListener(v -> elegir(cual));
            pestanas.addView(t);
        }
        adaptador.notifyDataSetChanged();
    }

    private void pintarVotos() {
        meGusta.setText("Me gusta" + (votos > 0 ? " · " + numero(votos) : ""));
        noMeGusta.setText("No me gusta" + (votosEnContra > 0 ? " · " + numero(votosEnContra) : ""));
        resaltar(meGusta, valoracion == 1);
        resaltar(noMeGusta, valoracion == -1);
    }

    private void elegir(final int nueva) {
        pestana = nueva;
        if (nueva == COMENTARIOS && comentarios.isEmpty()) {
            pedirComentarios();
        }
        if (nueva == CHAT) {
            leerChat();
        }
        pintar();
    }

    List<StreamSegment> capitulos() {
        return info == null || info.getStreamSegments() == null ? List.of() : info.getStreamSegments();
    }

    // ---- Actions on the account ----

    private void valorar(final int cual) {
        final int antes = valoracion;
        valoracion = antes == cual ? 0 : cual;
        pintarVotos();
        final int este = turno;
        Puente.pedir(actividad, "valorar", Puente.datos("id", id, "valoracion", valoracion), r -> {
            if (r.has("error") && este == turno) {
                valoracion = antes;
                pintarVotos();
                actividad.avisar(r.optString("error"));
            }
        });
    }

    private void suscribir() {
        if (canalId.isEmpty()) {
            return;
        }
        suscrito = !suscrito;
        pintar();
        final int este = turno;
        Puente.pedir(actividad, "suscribir", Puente.datos("canal", canalId, "si", suscrito), r -> {
            if (r.has("error") && este == turno) {
                suscrito = !suscrito;
                pintar();
                actividad.avisar(r.optString("error"));
            }
        });
    }

    private void irAlCanal() {
        if (!canalId.isEmpty()) {
            actividad.minimizar();
            EnlaceActivity.abrirPrincipal(actividad, "https://www.youtube.com/channel/" + canalId);
        }
    }

    private void guardar() {
        final String video = id;
        Puente.pedir(actividad, "listas", Puente.datos("id", video), r -> {
            final JSONArray listas = r.optJSONArray("listas");
            if (listas == null) {
                actividad.avisar(r.optString("error"));
                return;
            }
            final String[] nombres = new String[listas.length()];
            final boolean[] marcadas = new boolean[nombres.length];
            for (int i = 0; i < nombres.length; i++) {
                nombres[i] = listas.optJSONObject(i).optString("titulo");
                marcadas[i] = listas.optJSONObject(i).optBoolean("contiene");
            }
            if (actividad.isFinishing()) {
                return;
            }
            new AlertDialog.Builder(actividad)
                    .setTitle("Guardar en…")
                    .setMultiChoiceItems(nombres, marcadas, (d, i, si) -> Puente.pedir(actividad, "guardar",
                            Puente.datos("lista", listas.optJSONObject(i).optString("id"), "id", video, "si", si),
                            e -> {
                                if (e.has("error")) {
                                    actividad.avisar(e.optString("error"));
                                }
                            }))
                    .setPositiveButton("Hecho", null)
                    .setNeutralButton("Lista nueva", (d, i) -> crearLista(video))
                    .show();
        });
    }

    private void crearLista(final String video) {
        final EditText nombre = new EditText(actividad);
        nombre.setHint("Nombre de la lista");
        nombre.setSingleLine();
        new AlertDialog.Builder(actividad)
                .setTitle("Lista nueva")
                .setView(nombre)
                .setNegativeButton("Cancelar", null)
                .setPositiveButton("Crear", (d, i) -> Puente.pedir(actividad, "crear_lista",
                        Puente.datos("titulo", nombre.getText().toString().trim(), "id", video),
                        r -> actividad.avisar(r.optString("error", "Lista creada con este vídeo."))))
                .show();
    }

    private void compartir() {
        final long segundo = actividad.segundo();
        final String enlace = "https://youtu.be/" + id;
        final String[] opciones = {"El vídeo desde el principio",
            "Desde " + android.text.format.DateUtils.formatElapsedTime(segundo)};
        new AlertDialog.Builder(actividad)
                .setTitle("Compartir")
                .setItems(opciones, (d, i) -> actividad.startActivity(Intent.createChooser(
                        new Intent(Intent.ACTION_SEND)
                                .setType("text/plain")
                                .putExtra(Intent.EXTRA_TEXT, i == 0 ? enlace : enlace + "?t=" + segundo), null)))
                .show();
    }

    // ---- Comments ----

    private void pedirComentarios() {
        if (pidiendoComentarios || !avisoComentarios.isEmpty()) {
            return;
        }
        pidiendoComentarios = true;
        final int este = turno;
        final String url = "https://www.youtube.com/watch?v=" + id;
        Puente.enSegundoPlano(() -> CommentsInfo.getInfo(ServiceList.YouTube, url), c -> {
            if (este == turno) {
                pidiendoComentarios = false;
                comentarios.addAll(c.getRelatedItems());
                masComentarios = c.getNextPage();
                avisoComentarios = c.isCommentsDisabled() ? "Los comentarios están desactivados."
                        : comentarios.isEmpty() ? "Todavía no hay comentarios." : "";
                adaptador.notifyDataSetChanged();
            }
        }, e -> {
            if (este == turno) {
                pidiendoComentarios = false;
                avisoComentarios = "No se han podido cargar los comentarios.";
                adaptador.notifyDataSetChanged();
            }
        });
    }

    private void pedirMasComentarios() {
        if (pidiendoComentarios || !Page.isValid(masComentarios)) {
            return;
        }
        pidiendoComentarios = true;
        final int este = turno;
        pedirPagina(masComentarios, p -> {
            if (este == turno) {
                pidiendoComentarios = false;
                comentarios.addAll(p.getItems());
                masComentarios = p.getNextPage();
                adaptador.notifyDataSetChanged();
            }
        });
    }

    private void pedirPagina(final Page pagina,
                             final java.util.function.Consumer<InfoItemsPage<CommentsInfoItem>> listo) {
        final String url = "https://www.youtube.com/watch?v=" + id;
        Puente.enSegundoPlano(() -> CommentsInfo.getMoreItems(ServiceList.YouTube, url, pagina), listo, e -> {
            pidiendoComentarios = false;
            actividad.avisar("No se han podido cargar más comentarios.");
        });
    }

    private void abrirRespuestas(final CommentsInfoItem comentario) {
        final LinearLayout lista = columna();
        lista.setPadding(dp(8), dp(8), dp(8), dp(8));
        final android.widget.ScrollView desplazable = new android.widget.ScrollView(actividad);
        desplazable.addView(lista);
        final AlertDialog dialogo = new AlertDialog.Builder(actividad)
                .setTitle("Respuestas")
                .setView(desplazable)
                .setPositiveButton("Cerrar", null)
                .show();
        final TextView mas = pastilla("Cargar más");
        mas.setGravity(Gravity.CENTER);
        final Page[] siguiente = {comentario.getReplies()};
        final Runnable[] cargar = new Runnable[1];
        cargar[0] = () -> {
            mas.setText("Cargando…");
            pedirPagina(siguiente[0], p -> {
                if (!dialogo.isShowing()) {
                    return;
                }
                lista.removeView(mas);
                for (final CommentsInfoItem c : p.getItems()) {
                    final View v = vistaComentario();
                    rellenarComentario(v, c, false);
                    lista.addView(v);
                }
                siguiente[0] = p.getNextPage();
                if (Page.isValid(siguiente[0])) {
                    mas.setText("Cargar más");
                    lista.addView(mas);
                }
            });
        };
        mas.setOnClickListener(v -> cargar[0].run());
        lista.addView(mas);
        cargar[0].run();
    }

    // ---- Live chat ----

    private void leerChat() {
        if (leyendoChat || testigoChat == null) {
            return;
        }
        leyendoChat = true;
        final int este = turno;
        Puente.pedir(actividad, "chat", Puente.datos("testigo", testigoChat), r -> {
            if (este != turno) {
                return;
            }
            leyendoChat = false;
            final JSONArray nuevos = r.optJSONArray("mensajes");
            for (int i = 0; nuevos != null && i < nuevos.length(); i++) {
                // The newest on top, next to the video.
                chat.add(0, nuevos.optJSONObject(i));
            }
            while (chat.size() > 200) {
                chat.remove(chat.size() - 1);
            }
            if (!r.isNull("siguiente")) {
                testigoChat = r.optString("siguiente");
            }
            if (pestana == CHAT) {
                if (nuevos != null && nuevos.length() > 0) {
                    adaptador.notifyDataSetChanged();
                }
                reloj.postDelayed(this::leerChat, Math.max(1500, r.optLong("espera", 5000)));
            }
        });
    }

    // ---- Rows ----

    private static final int FILA_CABECERA = 0;
    private static final int FILA_VIDEO = 1;
    private static final int FILA_COMENTARIO = 2;
    private static final int FILA_CHAT = 3;
    private static final int FILA_CAPITULO = 4;
    private static final int FILA_AVISO = 5;

    private static final class Hueco extends RecyclerView.ViewHolder {
        Hueco(final View v) {
            super(v);
            v.setLayoutParams(new RecyclerView.LayoutParams(-1, -2));
        }
    }

    private final class Adaptador extends RecyclerView.Adapter<Hueco> {
        private int filas() {
            switch (pestana) {
                case COMENTARIOS: return comentarios.size();
                case CHAT: return chat.size();
                case CAPITULOS: return capitulos().size();
                default: return relacionados.size();
            }
        }

        @Override
        public int getItemCount() {
            return 1 + Math.max(1, filas());
        }

        @Override
        public int getItemViewType(final int n) {
            if (n == 0) {
                return FILA_CABECERA;
            }
            if (filas() == 0) {
                return FILA_AVISO;
            }
            return pestana == COMENTARIOS ? FILA_COMENTARIO : pestana == CHAT ? FILA_CHAT
                    : pestana == CAPITULOS ? FILA_CAPITULO : FILA_VIDEO;
        }

        @Override
        public Hueco onCreateViewHolder(final ViewGroup padre, final int tipo) {
            switch (tipo) {
                case FILA_CABECERA:
                    if (cabecera.getParent() != null) {
                        ((ViewGroup) cabecera.getParent()).removeView(cabecera);
                    }
                    final Hueco h = new Hueco(cabecera);
                    // There is only one, and it keeps its state.
                    h.setIsRecyclable(false);
                    return h;
                case FILA_VIDEO: return new Hueco(vistaVideo());
                case FILA_COMENTARIO: return new Hueco(vistaComentario());
                default:
                    final TextView t = texto(15, TEXTO, false);
                    t.setPadding(dp(16), dp(8), dp(16), dp(8));
                    return new Hueco(t);
            }
        }

        @Override
        public void onBindViewHolder(final Hueco h, final int n) {
            switch (getItemViewType(n)) {
                case FILA_VIDEO: rellenarVideo(h.itemView, relacionados.get(n - 1)); break;
                case FILA_COMENTARIO: rellenarComentario(h.itemView, comentarios.get(n - 1), true); break;
                case FILA_CHAT: rellenarChat((TextView) h.itemView, chat.get(n - 1)); break;
                case FILA_CAPITULO: rellenarCapitulo((TextView) h.itemView, capitulos().get(n - 1)); break;
                case FILA_AVISO:
                    final TextView t = (TextView) h.itemView;
                    t.setTextColor(TENUE);
                    t.setOnClickListener(null);
                    t.setText(pestana == COMENTARIOS && !avisoComentarios.isEmpty() ? avisoComentarios
                            : pestana == CHAT ? "Esperando mensajes…" : "Cargando…");
                    break;
                default: break;
            }
        }
    }

    private View vistaVideo() {
        final LinearLayout fila = new LinearLayout(actividad);
        fila.setPadding(dp(16), dp(7), dp(8), dp(7));
        final FrameLayout marco = new FrameLayout(actividad);
        redondear(marco, 10);
        marco.setBackgroundColor(ALZADO);
        final ImageView foto = new ImageView(actividad);
        foto.setScaleType(ImageView.ScaleType.CENTER_CROP);
        marco.addView(foto, new FrameLayout.LayoutParams(-1, -1));
        final TextView duracion = texto(12, Color.WHITE, true);
        duracion.setBackgroundColor(0xCC000000);
        duracion.setPadding(dp(5), dp(1), dp(5), dp(1));
        final FrameLayout.LayoutParams p = new FrameLayout.LayoutParams(-2, -2, Gravity.BOTTOM | Gravity.END);
        p.setMargins(0, 0, dp(5), dp(6));
        marco.addView(duracion, p);
        final View visto = new View(actividad);
        visto.setBackgroundColor(ACENTO);
        marco.addView(visto, new FrameLayout.LayoutParams(0, dp(3), Gravity.BOTTOM));
        fila.addView(marco, new LinearLayout.LayoutParams(dp(152), dp(86)));
        final LinearLayout textos = columna();
        textos.setPadding(dp(12), 0, dp(8), 0);
        final TextView nombre = texto(15, TEXTO, true);
        nombre.setMaxLines(3);
        nombre.setEllipsize(TextUtils.TruncateAt.END);
        final TextView detalle = texto(13, TENUE, false);
        detalle.setMaxLines(2);
        detalle.setEllipsize(TextUtils.TruncateAt.END);
        textos.addView(nombre);
        textos.addView(detalle);
        fila.addView(textos, new LinearLayout.LayoutParams(0, -2, 1));
        fila.setTag(new View[] {foto, duracion, visto, nombre, detalle});
        return fila;
    }

    private void rellenarVideo(final View fila, final Relacionado r) {
        final View[] v = (View[]) fila.getTag();
        Imagenes.poner((ImageView) v[0], r.miniatura);
        ((TextView) v[1]).setText(r.duracion);
        v[1].setVisibility(r.duracion.isEmpty() ? View.GONE : View.VISIBLE);
        v[2].getLayoutParams().width = dp(152) * r.visto / 100;
        v[2].requestLayout();
        ((TextView) v[3]).setText(r.titulo);
        ((TextView) v[4]).setText(r.detalle);
        fila.setOnClickListener(x -> actividad.abrir(r.id));
        fila.setOnLongClickListener(x -> {
            actividad.encolar(r.id);
            return true;
        });
    }

    private View vistaComentario() {
        final LinearLayout fila = new LinearLayout(actividad);
        fila.setPadding(dp(16), dp(10), dp(16), dp(10));
        final ImageView foto = new ImageView(actividad);
        redondear(foto, 17);
        fila.addView(foto, new LinearLayout.LayoutParams(dp(34), dp(34)));
        final LinearLayout textos = columna();
        textos.setPadding(dp(12), 0, 0, 0);
        final TextView autor = texto(13, TENUE, false);
        final TextView cuerpo = texto(15, TEXTO, false);
        cuerpo.setPadding(0, dp(3), 0, dp(4));
        final TextView pie = texto(13, TENUE, false);
        final TextView respuestas = texto(14, ACENTO, true);
        respuestas.setPadding(0, dp(8), dp(16), dp(8));
        textos.addView(autor);
        textos.addView(cuerpo);
        textos.addView(pie);
        textos.addView(respuestas);
        fila.addView(textos, new LinearLayout.LayoutParams(0, -2, 1));
        fila.setTag(new View[] {foto, autor, cuerpo, pie, respuestas});
        return fila;
    }

    private void rellenarComentario(final View fila, final CommentsInfoItem c, final boolean conRespuestas) {
        final View[] v = (View[]) fila.getTag();
        Imagenes.poner((ImageView) v[0], imagen(c.getUploaderAvatars(), 48));
        ((TextView) v[1]).setText(unir(c.isPinned() ? "Fijado" : null,
                c.getUploaderName() + (c.isChannelOwner() ? " (autor del vídeo)" : ""),
                c.getTextualUploadDate()));
        final TextView cuerpo = (TextView) v[2];
        cuerpo.setText(enriquecer(c.getCommentText()));
        cuerpo.setMovementMethod(LinkMovementMethod.getInstance());
        final String gustos = c.getTextualLikeCount();
        ((TextView) v[3]).setText(unir(gustos == null || gustos.isEmpty() ? null : gustos + " Me gusta",
                c.isHeartedByUploader() ? "Le gusta al autor" : null));
        final boolean hay = conRespuestas && c.getReplies() != null;
        v[4].setVisibility(hay ? View.VISIBLE : View.GONE);
        ((TextView) v[4]).setText(c.getReplyCount() == 1 ? "Ver 1 respuesta"
                : c.getReplyCount() > 1 ? "Ver " + c.getReplyCount() + " respuestas" : "Ver respuestas");
        v[4].setOnClickListener(x -> abrirRespuestas(c));
    }

    private void rellenarChat(final TextView t, final JSONObject m) {
        final SpannableStringBuilder s = new SpannableStringBuilder();
        final String importe = m.optString("importe");
        if (!importe.isEmpty()) {
            s.append(importe).append("  ");
        }
        s.append(m.optString("autor"));
        final int fin = s.length();
        final int color = m.optBoolean("propietario") || !importe.isEmpty() ? ACENTO
                : m.optBoolean("moderador") ? 0xFF7CB7FF : TENUE;
        s.setSpan(new android.text.style.ForegroundColorSpan(color), 0, fin, 0);
        s.setSpan(new android.text.style.StyleSpan(Typeface.BOLD), 0, fin, 0);
        s.append("  ").append(m.optString("texto"));
        t.setTextColor(TEXTO);
        t.setOnClickListener(null);
        t.setText(s);
    }

    private void rellenarCapitulo(final TextView t, final StreamSegment c) {
        final SpannableStringBuilder s = new SpannableStringBuilder(
                android.text.format.DateUtils.formatElapsedTime(c.getStartTimeSeconds()));
        s.setSpan(new android.text.style.ForegroundColorSpan(ACENTO), 0, s.length(), 0);
        s.append("   ").append(c.getTitle());
        t.setTextColor(TEXTO);
        t.setText(s);
        t.setOnClickListener(v -> actividad.irA(c.getStartTimeSeconds() * 1000L));
    }

    // ---- Texts and pieces ----

    /** Links inside a description or a comment: moments of this video, or other places. */
    private CharSequence enriquecer(final Description d) {
        if (d == null) {
            return "";
        }
        final CharSequence texto = d.type() == Description.Type.HTML
                ? Html.fromHtml(d.content(), Html.FROM_HTML_MODE_COMPACT) : d.content();
        final SpannableStringBuilder s = new SpannableStringBuilder(texto);
        for (final URLSpan enlace : s.getSpans(0, s.length(), URLSpan.class)) {
            final int desde = s.getSpanStart(enlace);
            final int hasta = s.getSpanEnd(enlace);
            final String url = enlace.getURL();
            s.removeSpan(enlace);
            s.setSpan(new ClickableSpan() {
                @Override
                public void onClick(final View v) {
                    seguir(url);
                }
            }, desde, hasta, Spanned.SPAN_EXCLUSIVE_EXCLUSIVE);
        }
        int fin = s.length();
        while (fin > 0 && Character.isWhitespace(s.charAt(fin - 1))) {
            fin--;
        }
        return s.subSequence(0, fin);
    }

    private void seguir(final String url) {
        if (id.equals(EnlaceActivity.video(url)) && EnlaceActivity.segundo(url) > 0) {
            actividad.irA(EnlaceActivity.segundo(url) * 1000L);
            return;
        }
        final Intent ver = new Intent(Intent.ACTION_VIEW, Uri.parse(url));
        if (url.matches("https?://([a-z]+\\.)?(youtube\\.com|youtu\\.be)/.*") && !url.contains("/redirect")) {
            ver.setClass(actividad, EnlaceActivity.class);
        }
        try {
            actividad.startActivity(ver);
        } catch (final android.content.ActivityNotFoundException e) {
            actividad.avisar("No hay ninguna app para abrir ese enlace.");
        }
    }

    static String numero(final long n) {
        final NumberFormat f = NumberFormat.getInstance(new Locale("es", "ES"));
        f.setMaximumFractionDigits(1);
        if (n >= 1_000_000) {
            return f.format(Math.floor(n / 100_000.0) / 10) + " M";
        }
        return n >= 10_000 ? f.format(n / 1000) + " mil" : f.format(n);
    }

    private static String unir(final String... partes) {
        final List<String> hay = new ArrayList<>();
        for (final String p : partes) {
            if (p != null && !p.isEmpty()) {
                hay.add(p);
            }
        }
        return String.join(" · ", hay);
    }

    /** The smallest picture that reaches the given width. */
    private static String imagen(final List<Image> todas, final int ancho) {
        String mejor = null;
        int suyo = Integer.MAX_VALUE;
        for (final Image i : todas) {
            if (mejor == null || i.getWidth() >= ancho && i.getWidth() < suyo) {
                mejor = i.getUrl();
                suyo = i.getWidth() >= ancho ? i.getWidth() : Integer.MAX_VALUE;
            }
        }
        return mejor;
    }

    private int dp(final int n) {
        return Math.round(n * actividad.getResources().getDisplayMetrics().density);
    }

    private LinearLayout columna() {
        final LinearLayout l = new LinearLayout(actividad);
        l.setOrientation(LinearLayout.VERTICAL);
        return l;
    }

    private HorizontalScrollView deslizable(final View v) {
        final HorizontalScrollView s = new HorizontalScrollView(actividad);
        s.setHorizontalScrollBarEnabled(false);
        s.addView(v);
        return s;
    }

    private TextView texto(final int tamano, final int color, final boolean grueso) {
        final TextView t = new TextView(actividad);
        t.setTextSize(tamano);
        t.setTextColor(color);
        t.setLinkTextColor(ACENTO);
        if (grueso) {
            t.setTypeface(Typeface.create("sans-serif-medium", Typeface.NORMAL));
        }
        return t;
    }

    private TextView pastilla(final String que) {
        final TextView t = texto(14, TEXTO, true);
        t.setText(que);
        t.setGravity(Gravity.CENTER);
        t.setMinHeight(dp(44));
        t.setPadding(dp(16), dp(8), dp(16), dp(8));
        t.setClickable(true);
        resaltar(t, false);
        return t;
    }

    private void resaltar(final TextView t, final boolean si) {
        final GradientDrawable f = new GradientDrawable();
        f.setCornerRadius(dp(22));
        f.setColor(si ? ACENTO : ALZADO);
        t.setBackground(f);
        t.setTextColor(si ? 0xFF2A1800 : TEXTO);
    }

    private void redondear(final View v, final int radio) {
        v.setClipToOutline(true);
        v.setOutlineProvider(new ViewOutlineProvider() {
            @Override
            public void getOutline(final View o, final Outline contorno) {
                contorno.setRoundRect(0, 0, o.getWidth(), o.getHeight(), dp(radio));
            }
        });
    }

    void cerrar() {
        turno++;
        reloj.removeCallbacksAndMessages(null);
    }
}
