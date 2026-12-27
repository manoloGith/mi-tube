//! Plays a queue on a TV. It lives on its own thread, so that it goes on with the screen off.

use crate::plataforma::Plataforma;
use butaca_tele::{Estado, Fuente, Mando, Orden, Situacion, Tele};
use serde_json::Value;
use std::sync::mpsc::{RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// What the interface shows.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Instantanea {
    pub activa: bool,
    pub titulo: String,
    pub hay_mas: bool,
    pub estado: Estado,
}

enum Mensaje {
    Poner { tele: Tele, ids: Vec<String>, segundo: f64 },
    Fuente { id: String, json: String },
    Orden(Orden),
    Siguiente,
    Parar,
}

/// Where Android leaves the addresses. There is only one director at a time.
static BUZON: Mutex<Option<Sender<Mensaje>>> = Mutex::new(None);

pub fn entregar(id: &str, json: &str) {
    if let Some(b) = &*BUZON.lock().unwrap() {
        let _ = b.send(Mensaje::Fuente { id: id.into(), json: json.into() });
    }
}

pub struct Director(Sender<Mensaje>);

struct Sesion {
    tele: Tele,
    ids: Vec<String>,
    segundo: f64,
    titulo: String,
    mando: Option<Mando>,
    patrocinios: Vec<(f64, f64)>,
    saltado: Option<f64>,
}

impl Director {
    pub fn nuevo(plataforma: Arc<dyn Plataforma>, contar: impl Fn(Instantanea) + Send + 'static) -> Self {
        let (enviar, recibir) = channel();
        *BUZON.lock().unwrap() = Some(enviar.clone());
        std::thread::spawn(move || {
            let mut sesion: Option<Sesion> = None;
            let mut ultima = Instantanea::default();
            loop {
                let espera = Duration::from_millis(if sesion.is_some() { 400 } else { 3_600_000 });
                let mut fallo = None;
                match recibir.recv_timeout(espera) {
                    Ok(Mensaje::Poner { tele, ids, segundo }) if !ids.is_empty() => {
                        // On the same TV the new video replaces the earlier one by itself.
                        if let Some(m) = sesion.take().filter(|s| s.tele != tele).and_then(|s| s.mando) {
                            m.ordenar(Orden::Terminar);
                        }
                        fallo = plataforma.preparar_para_tele(&ids[0]).err().map(|_| "Android no ha podido preparar el envío.".into());
                        sesion = Some(Sesion {
                            tele,
                            ids,
                            segundo,
                            titulo: String::new(),
                            mando: None,
                            patrocinios: Vec::new(),
                            saltado: None,
                        });
                    }
                    Ok(Mensaje::Fuente { id, json }) => {
                        if let Some(s) = sesion.as_mut().filter(|s| s.ids[0] == id && s.mando.is_none()) {
                            match leer(&json) {
                                Ok((fuente, patrocinios)) => {
                                    s.titulo = fuente.titulo.clone();
                                    s.patrocinios = patrocinios;
                                    s.mando = Some(butaca_tele::reproducir(&s.tele, fuente, s.segundo));
                                }
                                Err(e) => fallo = Some(e),
                            }
                        }
                    }
                    Ok(Mensaje::Orden(o)) => {
                        if let Some(m) = sesion.as_ref().and_then(|s| s.mando.as_ref()) {
                            m.ordenar(o);
                        }
                    }
                    Ok(Mensaje::Siguiente) => pasar(&mut sesion, &*plataforma),
                    Ok(Mensaje::Parar) => {
                        if let Some(m) = sesion.take().and_then(|s| s.mando) {
                            m.ordenar(Orden::Terminar);
                        }
                        plataforma.soltar_tele();
                    }
                    Ok(Mensaje::Poner { .. }) | Err(RecvTimeoutError::Timeout) => {}
                    Err(RecvTimeoutError::Disconnected) => return,
                }

                let mut ahora = Instantanea::default();
                if let Some(s) = &mut sesion {
                    let mut estado = s.mando.as_ref().map(Mando::estado).unwrap_or_default();
                    estado.fallo = fallo.or(estado.fallo);
                    if estado.situacion == Situacion::Reproduciendo {
                        let dentro = |p: &&(f64, f64)| estado.segundo >= p.0 && estado.segundo < p.1 - 1.0;
                        // Once each, so that going back on purpose shows it.
                        if let Some(p) = s.patrocinios.iter().find(dentro).filter(|p| s.saltado != Some(p.0)) {
                            s.saltado = Some(p.0);
                            s.mando.as_ref().expect("está reproduciendo").ordenar(Orden::Ir(p.1));
                        }
                    }
                    ahora = Instantanea { activa: true, titulo: s.titulo.clone(), hay_mas: s.ids.len() > 1, estado };
                }
                match ahora.estado.situacion {
                    _ if ahora.estado.fallo.is_some() => {
                        sesion = None;
                        ahora.activa = false;
                        plataforma.soltar_tele();
                    }
                    Situacion::Terminado => pasar(&mut sesion, &*plataforma),
                    Situacion::Detenido => {
                        sesion = None;
                        ahora = Instantanea::default();
                        plataforma.soltar_tele();
                    }
                    _ => {}
                }
                if ahora != ultima {
                    contar(ahora.clone());
                    ultima = ahora;
                }
            }
        });
        Self(enviar)
    }

    pub fn poner(&self, tele: Tele, ids: Vec<String>, segundo: f64) {
        let _ = self.0.send(Mensaje::Poner { tele, ids, segundo });
    }

    pub fn ordenar(&self, orden: Orden) {
        let _ = self.0.send(Mensaje::Orden(orden));
    }

    pub fn siguiente(&self) {
        let _ = self.0.send(Mensaje::Siguiente);
    }

    pub fn parar(&self) {
        let _ = self.0.send(Mensaje::Parar);
    }
}

fn pasar(sesion: &mut Option<Sesion>, plataforma: &dyn Plataforma) {
    if let Some(s) = sesion.as_mut().filter(|s| s.ids.len() > 1) {
        s.ids.remove(0);
        s.segundo = 0.0;
        s.titulo.clear();
        s.patrocinios.clear();
        s.saltado = None;
        // Letting the remote go would close the TV's player: the next video takes its place.
        s.mando = None;
        if plataforma.preparar_para_tele(&s.ids[0]).is_ok() {
            return;
        }
    }
    if let Some(m) = sesion.take().and_then(|s| s.mando) {
        m.ordenar(Orden::Terminar);
    }
    plataforma.soltar_tele();
}

fn leer(json: &str) -> Result<(Fuente, Vec<(f64, f64)>), String> {
    let v: Value = serde_json::from_str(json).map_err(|_| "No se ha podido preparar el vídeo.".to_owned())?;
    if let Some(e) = v["error"].as_str() {
        return Err(e.into());
    }
    let texto = |c: &str| v[c].as_str().unwrap_or("").to_owned();
    let opcional = |c: &str| v[c].as_str().filter(|t| !t.is_empty()).map(str::to_owned);
    let tramos = v["patrocinios"].as_array().into_iter().flatten();
    let patrocinios = tramos.filter_map(|p| Some((p[0].as_f64()? / 1000.0, p[1].as_f64()? / 1000.0))).collect();
    let fuente = Fuente {
        titulo: texto("titulo"),
        canal: texto("canal"),
        miniatura: texto("miniatura"),
        agente: texto("agente"),
        duracion: v["duracion"].as_f64().unwrap_or(0.0),
        en_directo: v["en_directo"].as_bool().unwrap_or(false),
        video: opcional("video"),
        audio: opcional("audio"),
        hls: opcional("hls"),
    };
    Ok((fuente, patrocinios))
}
