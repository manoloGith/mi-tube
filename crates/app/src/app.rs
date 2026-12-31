//! Joins the interface with YouTube. Network work runs on threads; the state lives on the UI thread.

use crate::miniaturas::{Miniaturas, Pixeles};
use crate::plataforma::{Cola, Plataforma};
use crate::preferencias::Preferencias;
use crate::tele::{Director, Instantanea};
use crate::ui::{Clase, Fila, ListaMarcada, Pantalla, Ventana};
use butaca_tele::{Orden, Situacion, Tele};
use butaca_youtube::{
    Cliente, Coleccion, CodigoDispositivo, Destino, Error, Espera, ListaPropia, Origen, Pagina,
    Pestana, Result, Seccion, Video,
};
use slint::{ComponentHandle, Model, ModelRc, SharedString, VecModel};
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

const INICIO: usize = 0;
const NOVEDADES: usize = 1;
const CANALES: usize = 2;
const BUSCAR: usize = 3;
const BIBLIOTECA: usize = 4;
const DETALLE: usize = 5;
const PANTALLAS: usize = 6;
/// The interface adds this to ask for a fresh copy.
const RECARGAR: i32 = 10;
const VIGENCIA: Duration = Duration::from_secs(15 * 60);

/// What the screen knows about each row besides what it shows.
#[derive(Clone)]
enum Contenido {
    Video(Video),
    Coleccion(Coleccion),
}

#[derive(Clone, Default)]
struct Estado {
    contenidos: Vec<Contenido>,
    filas: Rc<VecModel<Fila>>,
    siguiente: Option<Origen>,
    cargada: Option<Instant>,
    cargando: bool,
    /// Answers to an older request are dropped.
    turno: u64,
    titulo: String,
    origen: Option<Origen>,
    /// Only on channels.
    pestana: Pestana,
    suscrito: Option<bool>,
}

impl Estado {
    fn canal(&self) -> Option<&str> {
        match &self.origen {
            Some(Origen::Pagina(id)) if id.starts_with("UC") => Some(id),
            _ => None,
        }
    }
}

struct App {
    ventana: slint::Weak<Ventana>,
    cliente: Arc<Cliente>,
    plataforma: Arc<dyn Plataforma>,
    miniaturas: Miniaturas,
    pantallas: Rc<VecModel<Pantalla>>,
    estados: RefCell<Vec<Estado>>,
    /// Lists left behind when opening one from inside another.
    anteriores: RefCell<Vec<Estado>>,
    enlace: PathBuf,
    /// Changes when a sign-in attempt is cancelled or replaced.
    intento: Arc<AtomicU64>,
    director: Director,
    teles: RefCell<Vec<Tele>>,
    tele: RefCell<Option<Tele>>,
    /// Video that waits for the user to choose a TV, and its second.
    pendiente: RefCell<Option<(String, f64)>>,
    codigo: RefCell<Option<CodigoDispositivo>>,
    aviso: slint::Timer,
    preferencias: RefCell<Preferencias>,
    espera_sugerencias: slint::Timer,
    /// Video whose menu is open, and its place.
    elegido: RefCell<Option<(usize, usize, Video)>>,
    listas: RefCell<Vec<ListaPropia>>,
}

thread_local!(static APP: RefCell<Option<Rc<App>>> = const { RefCell::new(None) });

fn en_ui(f: impl FnOnce(&Rc<App>) + Send + 'static) {
    let _ = slint::invoke_from_event_loop(move || con_app(f));
}

fn con_app(f: impl FnOnce(&Rc<App>)) {
    if let Some(app) = APP.with(|a| a.borrow().clone()) {
        f(&app);
    }
}

fn en_segundo_plano<T: Send + 'static>(
    trabajo: impl FnOnce() -> T + Send + 'static,
    despues: impl FnOnce(&Rc<App>, T) + Send + 'static,
) {
    std::thread::spawn(move || {
        let r = trabajo();
        en_ui(move |app| despues(app, r));
    });
}

pub fn conectar(v: &Ventana, cliente: Arc<Cliente>, plataforma: Arc<dyn Plataforma>, directorio: &Path) {
    let estados: Vec<Estado> = (0..PANTALLAS).map(|_| Estado::default()).collect();
    let pantallas = Rc::new(VecModel::from_iter(
        estados.iter().map(|e| Pantalla { filas: ModelRc::from(e.filas.clone()), ..Default::default() }),
    ));
    v.set_pantallas(ModelRc::from(pantallas.clone()));
    let app = Rc::new(App {
        ventana: v.as_weak(),
        miniaturas: Miniaturas::nuevo(cliente.clone(), &directorio.join("miniaturas")),
        cliente,
        director: Director::nuevo(plataforma.clone(), |i| en_ui(move |a| a.mostrar_tele(&i))),
        plataforma,
        pantallas,
        estados: RefCell::new(estados),
        anteriores: RefCell::default(),
        enlace: directorio.join("enlace.txt"),
        intento: Arc::default(),
        teles: RefCell::default(),
        tele: RefCell::default(),
        pendiente: RefCell::default(),
        codigo: RefCell::default(),
        aviso: slint::Timer::default(),
        preferencias: RefCell::new(Preferencias::abrir(directorio)),
        espera_sugerencias: slint::Timer::default(),
        elegido: RefCell::default(),
        listas: RefCell::default(),
    });
    APP.with(|a| *a.borrow_mut() = Some(app.clone()));

    v.on_pulsada(|p, n| con_app(|a| a.pulsada(p as usize, n as usize)));
    // Deferred: the row that asks for more would be replaced while it is being created.
    v.on_cargar_mas(|p| en_ui(move |a| a.cargar_mas(p as usize)));
    v.on_cargar(|p| con_app(|a| a.cargar((p % RECARGAR) as usize, p >= RECARGAR)));
    v.on_buscar(|t| con_app(|a| a.buscar(&t)));
    v.on_elegir_seccion(|n| {
        con_app(|a| {
            a.ventana().set_seccion(n);
            a.cargar(INICIO, true);
        })
    });
    v.on_escribiendo(|t| con_app(|a| a.sugerir(&t)));
    v.on_olvidar_busquedas(|| {
        con_app(|a| {
            a.preferencias.borrow_mut().cambiar(|p| p.busquedas.clear());
            a.sugerir("");
        })
    });
    v.on_elegir_pestana(|n| con_app(|a| a.elegir_pestana(n)));
    v.on_suscribir(|| con_app(|a| a.suscribir()));
    v.on_opciones(|p, n| con_app(|a| a.abrir_opciones(p as usize, n as usize)));
    v.on_opcion(|cual| con_app(|a| a.opcion(&cual)));
    v.on_marcar_lista(|n| con_app(|a| a.marcar_lista(n as usize)));
    v.on_crear_lista(|t| con_app(|a| a.crear_lista(&t)));
    v.on_alternar_cortos(|| {
        con_app(|a| {
            a.preferencias.borrow_mut().cambiar(|p| p.cortos = !p.cortos);
            a.mostrar_cuenta();
            a.renovar_todo();
        })
    });
    v.on_pausar_historial(|si| {
        con_app(|a| {
            let cliente = a.cliente.clone();
            a.hacer(if si { "Historial en pausa." } else { "El historial vuelve a guardarse." }, move || {
                cliente.pausar_historial(si)
            });
        })
    });
    v.on_borrar_historial(|| {
        con_app(|a| {
            let cliente = a.cliente.clone();
            a.hacer("Historial borrado.", move || cliente.borrar_historial());
        })
    });
    v.on_volver(|| con_app(|a| a.volver()));
    v.on_conectar(|| con_app(|a| a.conectar_cuenta()));
    v.on_cancelar_conexion(|| con_app(|a| a.cancelar_conexion("")));
    v.on_abrir_codigo(|| {
        con_app(|a| {
            if let Some(c) = &*a.codigo.borrow() {
                a.avisar_si_falla(a.plataforma.abrir_navegador(&c.direccion));
            }
        })
    });
    v.on_cerrar_sesion(|| con_app(|a| a.cerrar_sesion()));
    v.on_buscar_teles(|| con_app(|a| a.buscar_teles()));
    v.on_elegir_tele(|n| con_app(|a| a.elegir_tele(n)));
    v.on_alternar_tele(|| {
        con_app(|a| a.director.ordenar(if a.ventana().get_tele_en_pausa() { Orden::Seguir } else { Orden::Pausar }))
    });
    v.on_mover_tele(|s| con_app(|a| a.director.ordenar(Orden::Ir(f64::from(s)))));
    v.on_siguiente_en_tele(|| con_app(|a| a.director.siguiente()));
    v.on_parar_tele(|| con_app(|a| a.director.parar()));
    v.on_ajustar_enlaces(|| con_app(|a| a.avisar_si_falla(a.plataforma.ajustar_enlaces())));
    v.on_cerrar_mensaje(|| con_app(|a| a.ventana().set_mensaje("".into())));

    app.mostrar_cuenta();
    app.cargar(INICIO, false);
    app.revisar_enlace();
}

/// Called whenever the app returns to the foreground.
pub fn al_volver() {
    en_ui(|a| a.revisar_enlace());
}

impl App {
    fn ventana(&self) -> Ventana {
        self.ventana.unwrap()
    }

    fn avisar(&self, texto: impl Into<SharedString>) {
        self.ventana().set_mensaje(texto.into());
        self.aviso.start(slint::TimerMode::SingleShot, Duration::from_secs(6), || {
            con_app(|a| a.ventana().set_mensaje("".into()))
        });
    }

    fn avisar_si_falla(&self, r: std::result::Result<(), String>) {
        if r.is_err() {
            self.avisar("Android no ha podido abrirlo.");
        }
    }

    // ---- Lists ----

    fn cambiar_pantalla(&self, p: usize, f: impl FnOnce(&mut Pantalla)) {
        let mut pantalla = self.pantallas.row_data(p).unwrap();
        f(&mut pantalla);
        self.pantallas.set_row_data(p, pantalla);
    }

    fn cargar(self: &Rc<Self>, p: usize, otra_vez: bool) {
        // Videos and channels come in the same answer.
        let p = if p == CANALES { NOVEDADES } else { p };
        {
            let e = &self.estados.borrow()[p];
            let vigente = e.cargada.is_some_and(|c| c.elapsed() < VIGENCIA);
            if !otra_vez && (vigente || e.cargando) {
                return;
            }
        }
        let cliente = self.cliente.clone();
        match p {
            INICIO => {
                const SECCIONES: [Seccion; 5] =
                    [Seccion::Musica, Seccion::Juegos, Seccion::Noticias, Seccion::Deportes, Seccion::Directos];
                // The first one is the user's own home page.
                let n = self.ventana().get_seccion();
                let seccion = usize::try_from(n - 1).ok().and_then(|n| SECCIONES.get(n).copied());
                self.pedir(p, move || seccion.map_or_else(|| cliente.portada(), |s| cliente.seccion(s)));
            }
            BIBLIOTECA => self.pedir(p, move || {
                cliente.biblioteca().map(|colecciones| Pagina { colecciones, ..Default::default() })
            }),
            NOVEDADES => {
                let turno = self.empezar(CANALES);
                self.pedir(p, move || {
                    let r = cliente.suscripciones();
                    let canales = match &r {
                        Ok((_, c)) => Ok(Pagina { colecciones: c.clone(), ..Default::default() }),
                        Err(e) => Err(e.clone()),
                    };
                    en_ui(move |a| a.terminar(CANALES, turno, canales));
                    r.map(|(pagina, _)| pagina)
                });
            }
            BUSCAR => {
                let consulta = self.estados.borrow()[p].titulo.clone();
                if !consulta.is_empty() {
                    self.pedir(p, move || cliente.buscar(&consulta));
                }
            }
            _ => {
                let (origen, canal, pestana, suscrito) = {
                    let e = &self.estados.borrow()[p];
                    (e.origen.clone(), e.canal().map(str::to_owned), e.pestana, e.suscrito)
                };
                match (canal, origen) {
                    (Some(id), _) => self.pedir(p, move || {
                        let mut pagina = cliente.canal(&id, pestana)?;
                        // Only the front page says whether the user is subscribed.
                        pagina.suscrito = suscrito.or(pagina.suscrito).or_else(|| {
                            cliente.canal(&id, Pestana::Inicio).ok().and_then(|p| p.suscrito)
                        });
                        Ok(pagina)
                    }),
                    (None, Some(origen)) => self.pedir(p, move || cliente.abrir(&origen)),
                    (None, None) => {}
                }
            }
        }
    }

    fn pedir(self: &Rc<Self>, p: usize, trabajo: impl FnOnce() -> Result<Pagina> + Send + 'static) {
        let turno = self.empezar(p);
        en_segundo_plano(trabajo, move |a, r| a.terminar(p, turno, r));
    }

    fn empezar(&self, p: usize) -> u64 {
        let turno = nuevo_turno();
        let e = &mut self.estados.borrow_mut()[p];
        e.turno = turno;
        e.cargando = true;
        e.siguiente = None;
        e.contenidos.clear();
        e.filas.set_vec(Vec::new());
        self.cambiar_pantalla(p, |x| {
            x.cargando = true;
            x.colecciones = 0;
            x.aviso = "".into();
            x.pide_cuenta = false;
        });
        turno
    }

    fn terminar(self: &Rc<Self>, p: usize, turno: u64, r: Result<Pagina>) {
        if self.estados.borrow()[p].turno != turno {
            return;
        }
        self.estados.borrow_mut()[p].cargando = false;
        self.cambiar_pantalla(p, |x| x.cargando = false);
        match r {
            Ok(pagina) => {
                self.estados.borrow_mut()[p].cargada = Some(Instant::now());
                if p == DETALLE && !pagina.titulo.is_empty() && self.estados.borrow()[p].titulo.is_empty() {
                    self.estados.borrow_mut()[p].titulo = pagina.titulo.clone();
                    self.cambiar_pantalla(p, |x| x.titulo = pagina.titulo.as_str().into());
                }
                if p == DETALLE {
                    self.estados.borrow_mut()[p].suscrito = pagina.suscrito;
                    self.mostrar_canal();
                }
                self.anadir(p, pagina);
            }
            Err(e) => {
                self.estados.borrow_mut()[p].cargada = None;
                if e == Error::SesionCaducada {
                    self.mostrar_cuenta();
                }
                self.cambiar_pantalla(p, |x| {
                    x.aviso = e.to_string().into();
                    x.pide_cuenta = matches!(e, Error::SinSesion | Error::SesionCaducada);
                });
            }
        }
    }

    fn cargar_mas(self: &Rc<Self>, p: usize) {
        let (token, turno) = {
            let e = &mut self.estados.borrow_mut()[p];
            // Taking the token also stops the row from asking twice.
            let Some(token) = e.siguiente.take() else { return };
            (token, e.turno)
        };
        let cliente = self.cliente.clone();
        let pedida = token.clone();
        en_segundo_plano(
            move || cliente.abrir(&pedida),
            move |a, r| {
                if a.estados.borrow()[p].turno != turno {
                    return;
                }
                match r {
                    Ok(pagina) => a.anadir(p, pagina),
                    Err(e) => {
                        a.estados.borrow_mut()[p].siguiente = Some(token);
                        a.avisar(e.to_string());
                    }
                }
            },
        );
    }

    fn anadir(&self, p: usize, pagina: Pagina) {
        let mut imagenes = Vec::new();
        {
            let e = &mut self.estados.borrow_mut()[p];
            // The last row is the one that asks for more.
            if e.filas.row_count() > e.contenidos.len() {
                e.filas.remove(e.filas.row_count() - 1);
            }
            let mut nuevas = 0;
            // Shorts only where the user wants them, or in their own tab.
            let cortos = self.preferencias.borrow().datos.cortos || (p == DETALLE && e.pestana == Pestana::Cortos);
            let videos = pagina.videos.into_iter().filter(|v| cortos || !v.corto).map(Contenido::Video);
            for c in pagina.colecciones.into_iter().map(Contenido::Coleccion).chain(videos) {
                let repetido = |o: &Contenido| match (o, &c) {
                    (Contenido::Video(a), Contenido::Video(b)) => a.id == b.id,
                    (Contenido::Coleccion(a), Contenido::Coleccion(b)) => a.origen == b.origen,
                    _ => false,
                };
                if e.contenidos.iter().any(repetido) {
                    continue;
                }
                let fila = fila(&c);
                let (Contenido::Video(Video { miniatura, .. }) | Contenido::Coleccion(Coleccion { miniatura, .. })) = &c;
                if !miniatura.is_empty() {
                    imagenes.push((miniatura.clone(), e.turno, e.contenidos.len()));
                }
                e.filas.push(fila);
                e.contenidos.push(c);
                nuevas += 1;
            }
            let colecciones = e.contenidos.iter().filter(|c| matches!(c, Contenido::Coleccion(_))).count();
            self.cambiar_pantalla(p, |x| x.colecciones = colecciones as i32);
            // A page with nothing new would make the list ask for more for ever.
            e.siguiente = pagina.siguiente.filter(|_| nuevas > 0);
            if e.siguiente.is_some() {
                e.filas.push(Fila { clase: Clase::Mas, ..Default::default() });
            }
        }
        self.miniaturas.pedir(
            imagenes
                .into_iter()
                .map(|(url, turno, n)| {
                    let listo = move |pixeles: Pixeles| en_ui(move |a| a.poner_miniatura(turno, n, pixeles));
                    (url, Box::new(listo) as Box<dyn FnOnce(Pixeles) + Send>)
                })
                .collect(),
        );
    }

    /// The list may have been set aside meanwhile, so it is looked up by its turn.
    fn poner_miniatura(&self, turno: u64, n: usize, pixeles: Pixeles) {
        let (estados, anteriores) = (self.estados.borrow(), self.anteriores.borrow());
        if let Some(e) = estados.iter().chain(anteriores.iter()).find(|e| e.turno == turno)
            && let Some(mut f) = e.filas.row_data(n) {
                f.imagen = slint::Image::from_rgb8(pixeles);
                e.filas.set_row_data(n, f);
            }
    }

    fn pulsada(self: &Rc<Self>, p: usize, n: usize) {
        let elegido = self.estados.borrow()[p].contenidos.get(n).cloned();
        match elegido {
            Some(Contenido::Coleccion(c)) => self.abrir(c.origen, &c.titulo),
            Some(Contenido::Video(v)) => {
                // What comes next in the list follows on its own, except live streams, which never end.
                let ids = self.estados.borrow()[p].contenidos[n..]
                    .iter()
                    .filter_map(|c| match c {
                        Contenido::Video(o) if o.id == v.id || !o.directo => Some(o.id.clone()),
                        _ => None,
                    })
                    .take(50)
                    .collect();
                self.reproducir(ids);
            }
            None => {}
        }
    }

    fn abrir(self: &Rc<Self>, origen: Origen, titulo: &str) {
        let v = self.ventana();
        if v.get_detalle_abierto() {
            let actual = self.estados.borrow()[DETALLE].clone();
            self.anteriores.borrow_mut().push(actual);
        } else {
            self.anteriores.borrow_mut().clear();
        }
        self.poner_detalle(Estado {
            titulo: titulo.into(),
            origen: Some(origen),
            pestana: Pestana::Videos,
            ..Default::default()
        });
        v.set_detalle_abierto(true);
        self.cargar(DETALLE, true);
    }

    fn poner_detalle(&self, e: Estado) {
        let lista = self.pantallas.row_data(DETALLE).map_or(0, |p| p.lista + 1);
        self.pantallas.set_row_data(
            DETALLE,
            Pantalla {
                titulo: e.titulo.as_str().into(),
                filas: ModelRc::from(e.filas.clone()),
                lista,
                colecciones: e.contenidos.iter().filter(|c| matches!(c, Contenido::Coleccion(_))).count() as i32,
                ..Default::default()
            },
        );
        self.estados.borrow_mut()[DETALLE] = e;
        self.mostrar_canal();
    }

    fn volver(self: &Rc<Self>) {
        let anterior = self.anteriores.borrow_mut().pop();
        match anterior {
            Some(e) => {
                let incompleta = e.cargada.is_none();
                self.poner_detalle(e);
                if incompleta {
                    self.cargar(DETALLE, true);
                }
            }
            None => self.ventana().set_detalle_abierto(false),
        }
    }

    fn buscar(self: &Rc<Self>, texto: &str) {
        let texto = texto.trim();
        if texto.is_empty() {
            return;
        }
        let bajo = texto.to_lowercase();
        if !texto.contains(' ') && (bajo.contains("youtube.com/") || bajo.contains("youtu.be/")) {
            return self.seguir_enlace(texto);
        }
        self.espera_sugerencias.stop();
        self.ventana().set_sugerencias(ModelRc::default());
        self.preferencias.borrow_mut().cambiar(|p| {
            p.busquedas.retain(|b| b != texto);
            p.busquedas.insert(0, texto.into());
            p.busquedas.truncate(20);
        });
        self.estados.borrow_mut()[BUSCAR].titulo = texto.into();
        self.cargar(BUSCAR, true);
    }

    /// While typing: the user's own earlier searches first, then YouTube's.
    fn sugerir(self: &Rc<Self>, texto: &str) {
        let texto = texto.trim().to_owned();
        let propias: Vec<String> = {
            let p = self.preferencias.borrow();
            let bajo = texto.to_lowercase();
            p.datos.busquedas.iter().filter(|b| b.to_lowercase().starts_with(&bajo) && **b != texto).take(if texto.is_empty() { 12 } else { 4 }).cloned().collect()
        };
        let v = self.ventana();
        v.set_sugerencias_propias(propias.len() as i32);
        v.set_sugerencias(modelo_de_textos(&propias));
        self.espera_sugerencias.stop();
        if texto.is_empty() || texto.contains("://") {
            return;
        }
        self.espera_sugerencias.start(slint::TimerMode::SingleShot, Duration::from_millis(250), move || {
            let (texto, propias) = (texto.clone(), propias.clone());
            con_app(|a| {
                let cliente = a.cliente.clone();
                let pedida = texto.clone();
                en_segundo_plano(
                    move || cliente.sugerencias(&pedida),
                    move |a, r| {
                        let v = a.ventana();
                        // The user may have gone on typing, or searched already.
                        if let (Ok(nuevas), true) = (r, v.get_consulta().trim() == texto && v.get_escribiendo_ahora()) {
                            let mut todas = propias;
                            todas.extend(nuevas.into_iter().filter(|n| *n != texto).take(10));
                            let mut vistas = std::collections::HashSet::new();
                            todas.retain(|t| vistas.insert(t.clone()));
                            v.set_sugerencias(modelo_de_textos(&todas));
                        }
                    },
                );
            });
        });
    }

    // ---- Channel ----

    fn mostrar_canal(&self) {
        let (estados, v) = (self.estados.borrow(), self.ventana());
        let e = &estados[DETALLE];
        v.set_es_canal(e.canal().is_some());
        v.set_canal_pestana(match e.pestana {
            Pestana::Inicio | Pestana::Videos => 0,
            Pestana::Directos => 1,
            Pestana::Cortos => 2,
            Pestana::Listas => 3,
        });
        v.set_canal_suscrito(e.suscrito.unwrap_or(false));
        v.set_canal_se_puede_suscribir(e.suscrito.is_some() && self.cliente.almacen.conectada());
    }

    fn elegir_pestana(self: &Rc<Self>, n: i32) {
        let pestana = [Pestana::Videos, Pestana::Directos, Pestana::Cortos, Pestana::Listas][n.clamp(0, 3) as usize];
        self.estados.borrow_mut()[DETALLE].pestana = pestana;
        self.mostrar_canal();
        self.cargar(DETALLE, true);
    }

    fn suscribir(self: &Rc<Self>) {
        let (canal, si) = {
            let e = &mut self.estados.borrow_mut()[DETALLE];
            let Some(canal) = e.canal().map(str::to_owned) else { return };
            let si = !e.suscrito.unwrap_or(false);
            e.suscrito = Some(si);
            (canal, si)
        };
        self.mostrar_canal();
        let cliente = self.cliente.clone();
        en_segundo_plano(
            move || cliente.suscribir(&canal, si),
            move |a, r| match r {
                Ok(()) => a.estados.borrow_mut()[NOVEDADES].cargada = None,
                Err(e) => {
                    a.estados.borrow_mut()[DETALLE].suscrito = Some(!si);
                    a.mostrar_canal();
                    a.avisar(e.to_string());
                }
            },
        );
    }

    // ---- Menu of each video ----

    /// Runs something on the account and says how it went.
    fn hacer(&self, bien: &str, trabajo: impl FnOnce() -> Result<()> + Send + 'static) {
        let bien = bien.to_owned();
        en_segundo_plano(trabajo, move |a, r| a.avisar(r.map_or_else(|e| e.to_string(), |()| bien)));
    }

    fn abrir_opciones(&self, p: usize, n: usize) {
        let Some(Contenido::Video(video)) = self.estados.borrow()[p].contenidos.get(n).cloned() else { return };
        let v = self.ventana();
        v.set_opciones_titulo(video.titulo.as_str().into());
        v.set_opciones_canal(!video.canal_id.is_empty());
        v.set_opciones_interesa(!video.testigo.is_empty());
        v.set_opciones_listas(ModelRc::default());
        v.set_panel_opciones(1);
        *self.elegido.borrow_mut() = Some((p, n, video));
    }

    fn opcion(self: &Rc<Self>, cual: &str) {
        let Some((p, n, video)) = self.elegido.borrow().clone() else { return };
        let v = self.ventana();
        let cliente = self.cliente.clone();
        if cual != "listas" {
            v.set_panel_opciones(0);
        }
        match cual {
            "despues" => self.hacer("Guardado en Ver más tarde.", move || cliente.guardar_en_lista("WL", &video.id, true)),
            "listas" => {
                v.set_panel_opciones(2);
                en_segundo_plano(
                    move || cliente.listas_para(&video.id),
                    |a, r| match r {
                        Ok(l) => a.mostrar_listas(l),
                        Err(e) => {
                            a.ventana().set_panel_opciones(0);
                            a.avisar(e.to_string());
                        }
                    },
                );
            }
            "canal" => self.abrir(Origen::Pagina(video.canal_id), &video.canal),
            "tele" => self.pasar_a_la_tele(video.id, 0.0),
            "compartir" => {
                self.avisar_si_falla(self.plataforma.compartir(&format!("https://youtu.be/{}", video.id)));
            }
            "no-interesa" => {
                let e = &mut self.estados.borrow_mut()[p];
                if matches!(e.contenidos.get(n), Some(Contenido::Video(o)) if o.id == video.id) {
                    // The pictures still on their way are placed by position: start a new count.
                    e.contenidos.remove(n);
                    e.filas.remove(n);
                    e.turno = nuevo_turno();
                }
                self.hacer("No se te recomendará.", move || cliente.no_me_interesa(&video.testigo));
            }
            _ => {}
        }
    }

    fn mostrar_listas(&self, listas: Vec<ListaPropia>) {
        let filas = listas.iter().map(|l| ListaMarcada { titulo: l.titulo.as_str().into(), marcada: l.contiene });
        self.ventana().set_opciones_listas(ModelRc::new(VecModel::from_iter(filas)));
        *self.listas.borrow_mut() = listas;
    }

    fn marcar_lista(self: &Rc<Self>, n: usize) {
        let Some((_, _, video)) = self.elegido.borrow().clone() else { return };
        let Some(lista) = self.listas.borrow().get(n).cloned() else { return };
        let poner = move |a: &Rc<App>, si: bool| {
            let mut listas = a.listas.borrow().clone();
            if let Some(l) = listas.get_mut(n) {
                l.contiene = si;
            }
            a.mostrar_listas(listas);
        };
        let si = !lista.contiene;
        poner(self, si);
        let cliente = self.cliente.clone();
        en_segundo_plano(
            move || cliente.guardar_en_lista(&lista.id, &video.id, si),
            move |a, r| {
                if let Err(e) = r {
                    poner(a, !si);
                    a.avisar(e.to_string());
                }
            },
        );
    }

    fn crear_lista(&self, titulo: &str) {
        let titulo = titulo.trim().to_owned();
        let Some((_, _, video)) = self.elegido.borrow().clone() else { return };
        if titulo.is_empty() {
            return;
        }
        self.ventana().set_panel_opciones(0);
        self.estados.borrow_mut()[BIBLIOTECA].cargada = None;
        let cliente = self.cliente.clone();
        self.hacer("Lista creada con este vídeo.", move || cliente.crear_lista(&titulo, &video.id));
    }

    // ---- Playback ----

    fn reproducir(&self, ids: Vec<String>) {
        match &*self.tele.borrow() {
            None => self.avisar_si_falla(self.plataforma.reproducir(&Cola { ids, indice: 0 })),
            Some(tele) => self.director.poner(tele.clone(), ids, 0.0),
        }
    }

    // ---- Links ----

    /// The Android side leaves here the link that opened the app.
    fn revisar_enlace(self: &Rc<Self>) {
        let Ok(texto) = std::fs::read_to_string(&self.enlace) else { return };
        let _ = std::fs::remove_file(&self.enlace);
        // "tele <video> <second>": the player asks to go on watching on the TV.
        if let Some((id, segundo)) = texto.strip_prefix("tele ").and_then(|r| r.split_once(' ')) {
            return self.pasar_a_la_tele(id.into(), segundo.trim().parse().unwrap_or(0.0));
        }
        self.seguir_enlace(texto.trim());
    }

    fn seguir_enlace(self: &Rc<Self>, enlace: &str) {
        let (cliente, enlace) = (self.cliente.clone(), enlace.to_owned());
        en_segundo_plano(
            move || cliente.resolver_enlace(&enlace),
            |a, r| match r {
                Ok(Destino::Video(id)) => a.reproducir(vec![id]),
                Ok(Destino::Abrir(origen)) => a.abrir(origen, ""),
                Ok(Destino::Busqueda(t)) => {
                    let v = a.ventana();
                    v.set_detalle_abierto(false);
                    v.set_pestana(2);
                    v.set_consulta(t.as_str().into());
                    a.buscar(&t);
                }
                Ok(Destino::Portada) => {}
                Err(e) => a.avisar(e.to_string()),
            },
        );
    }

    // ---- Account ----

    fn mostrar_cuenta(&self) {
        let (s, v) = (self.cliente.almacen.leer(), self.ventana());
        v.set_conectada(self.cliente.almacen.conectada());
        v.set_nombre(s.nombre.as_str().into());
        v.set_ver_cortos(self.preferencias.borrow().datos.cortos);
    }

    fn conectar_cuenta(self: &Rc<Self>) {
        let v = self.ventana();
        if v.get_ocupada() || !v.get_codigo().is_empty() {
            return;
        }
        v.set_ocupada(true);
        v.set_aviso_cuenta("".into());
        let numero = self.intento.fetch_add(1, Ordering::SeqCst) + 1;
        let cliente = self.cliente.clone();
        en_segundo_plano(
            move || cliente.pedir_codigo(),
            move |a, r| {
                a.ventana().set_ocupada(false);
                match r {
                    Ok(c) => a.esperar_permiso(c, numero),
                    Err(e) => a.ventana().set_aviso_cuenta(e.to_string().into()),
                }
            },
        );
    }

    fn esperar_permiso(self: &Rc<Self>, codigo: CodigoDispositivo, numero: u64) {
        let v = self.ventana();
        let direccion = codigo.direccion.trim_start_matches("https://").trim_start_matches("www.");
        v.set_direccion(direccion.into());
        v.set_codigo(codigo.usuario.as_str().into());
        *self.codigo.borrow_mut() = Some(codigo.clone());
        let (cliente, intento) = (self.cliente.clone(), self.intento.clone());
        std::thread::spawn(move || {
            let limite = Instant::now() + Duration::from_secs(codigo.caduca_en);
            let mut pausa = codigo.intervalo.max(1);
            let r = loop {
                std::thread::sleep(Duration::from_secs(pausa));
                if intento.load(Ordering::SeqCst) != numero {
                    return;
                }
                match cliente.comprobar_codigo(&codigo) {
                    Ok(Espera::Lista) => break Ok(()),
                    Ok(Espera::MasDespacio) => pausa += 5,
                    // The network often drops while the user is in the browser.
                    Ok(Espera::Pendiente) | Err(Error::Red(_)) => {}
                    Err(e) => break Err(e),
                }
                if Instant::now() > limite {
                    break Err(Error::Rechazado("el código ha caducado. Pide otro.".into()));
                }
            };
            if r.is_ok() {
                let _ = cliente.nombre_de_cuenta();
            }
            en_ui(move |a| match r {
                Ok(()) => {
                    a.cancelar_conexion("");
                    a.mostrar_cuenta();
                    a.renovar_todo();
                    a.ventana().set_pestana(0);
                }
                Err(e) => a.cancelar_conexion(&e.to_string()),
            });
        });
    }

    fn cancelar_conexion(&self, aviso: &str) {
        self.intento.fetch_add(1, Ordering::SeqCst);
        *self.codigo.borrow_mut() = None;
        let v = self.ventana();
        v.set_codigo("".into());
        v.set_aviso_cuenta(aviso.into());
    }

    fn renovar_todo(self: &Rc<Self>) {
        self.miniaturas.vaciar();
        for p in [INICIO, NOVEDADES, BIBLIOTECA] {
            self.cargar(p, true);
        }
    }

    fn cerrar_sesion(self: &Rc<Self>) {
        let cliente = self.cliente.clone();
        en_segundo_plano(
            move || cliente.cerrar_sesion(),
            |a, retirado| {
                a.mostrar_cuenta();
                a.renovar_todo();
                a.ventana().set_aviso_cuenta(
                    if retirado {
                        "Cuenta desconectada y permiso retirado."
                    } else {
                        "Cuenta desconectada en este móvil. Google no ha confirmado la retirada del permiso: puedes quitarlo en myaccount.google.com/connections."
                    }
                    .into(),
                );
            },
        );
    }

    // ---- TV ----

    fn buscar_teles(self: &Rc<Self>) {
        let v = self.ventana();
        if v.get_buscando_teles() {
            return;
        }
        v.set_buscando_teles(true);
        en_segundo_plano(butaca_tele::buscar::teles, |a, teles| {
            a.ventana().set_buscando_teles(false);
            a.poner_teles(teles);
        });
    }

    fn poner_teles(&self, teles: Vec<Tele>) {
        let v = self.ventana();
        v.set_teles(ModelRc::new(VecModel::from_iter(teles.iter().map(|t| SharedString::from(&t.nombre)))));
        *self.teles.borrow_mut() = teles;
        self.marcar_tele();
    }

    fn marcar_tele(&self) {
        let (tele, v) = (self.tele.borrow(), self.ventana());
        let n = tele.as_ref().and_then(|t| self.teles.borrow().iter().position(|o| o == t));
        v.set_tele_elegida(n.map_or(-1, |n| n as i32));
        v.set_tele_activa(tele.as_ref().map(|t| t.nombre.as_str()).unwrap_or("").into());
    }

    /// -1 goes back to watching on this device.
    fn elegir_tele(&self, n: i32) {
        let elegida = usize::try_from(n).ok().and_then(|n| self.teles.borrow().get(n).cloned());
        self.ventana().set_panel_teles(false);
        if elegida.is_none() {
            self.director.parar();
        }
        let pendiente = self.pendiente.borrow_mut().take();
        match (&elegida, pendiente) {
            (Some(t), Some((id, segundo))) => self.director.poner(t.clone(), vec![id], segundo),
            (Some(t), None) => self.avisar(format!("Lo que elijas se verá en {}.", t.nombre)),
            (None, Some((id, _))) => self.avisar_si_falla(self.plataforma.reproducir(&Cola { ids: vec![id], indice: 0 })),
            (None, None) => {}
        }
        *self.tele.borrow_mut() = elegida;
        self.marcar_tele();
    }

    /// The player asks to go on watching on the TV.
    fn pasar_a_la_tele(self: &Rc<Self>, id: String, segundo: f64) {
        if let Some(t) = &*self.tele.borrow() {
            return self.director.poner(t.clone(), vec![id], segundo);
        }
        *self.pendiente.borrow_mut() = Some((id, segundo));
        self.ventana().set_panel_teles(true);
        self.buscar_teles();
    }

    fn mostrar_tele(&self, i: &Instantanea) {
        let v = self.ventana();
        v.set_en_tele(i.activa);
        v.set_tele_titulo(i.titulo.as_str().into());
        v.set_tele_en_pausa(i.estado.situacion == Situacion::EnPausa);
        v.set_tele_preparando(i.estado.situacion == Situacion::Preparando);
        v.set_tele_segundo(i.estado.segundo as f32);
        v.set_tele_duracion(i.estado.duracion as f32);
        v.set_tele_sola(i.estado.directo);
        v.set_tele_hay_mas(i.hay_mas);
        if let Some(f) = &i.estado.fallo {
            self.avisar(f.as_str());
        }
    }
}

fn nuevo_turno() -> u64 {
    static TURNOS: AtomicU64 = AtomicU64::new(1);
    TURNOS.fetch_add(1, Ordering::Relaxed)
}

fn modelo_de_textos(textos: &[String]) -> ModelRc<SharedString> {
    ModelRc::new(VecModel::from_iter(textos.iter().map(SharedString::from)))
}

fn fila(c: &Contenido) -> Fila {
    match c {
        Contenido::Video(v) => Fila {
            clase: Clase::Video,
            clave: v.id.as_str().into(),
            titulo: v.titulo.as_str().into(),
            linea: v.canal.as_str().into(),
            detalle: v.detalle.as_str().into(),
            duracion: v.duracion.as_str().into(),
            directo: v.directo,
            visto: f32::from(v.visto) / 100.0,
            ..Default::default()
        },
        Contenido::Coleccion(c) => Fila {
            clase: Clase::Coleccion,
            titulo: c.titulo.as_str().into(),
            linea: c.detalle.as_str().into(),
            ..Default::default()
        },
    }
}
