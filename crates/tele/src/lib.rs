//! Shows a video on any TV of the network, with nothing installed on it.
//!
//! YouTube delivers picture and sound apart, and TVs expect them together. This crate joins
//! them on the fly ([`union`]), offers the result on the local network ([`servidor`]) and tells
//! the TV to play it, through Google Cast ([`cast`]) or DLNA ([`dlna`]).

pub mod buscar;
mod cast;
mod dlna;
pub mod fmp4;
pub mod servidor;
mod ts;
pub mod union;

use std::net::SocketAddr;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};

pub use servidor::Servidor;
pub use union::Union;

#[derive(Clone, Debug, PartialEq)]
pub enum Protocolo {
    Cast,
    /// Address of the device's description.
    Dlna(String),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Tele {
    pub nombre: String,
    pub direccion: SocketAddr,
    pub protocolo: Protocolo,
}

/// The addresses of a video on YouTube, as the Android side finds them.
#[derive(Clone, Debug, Default)]
pub struct Fuente {
    pub titulo: String,
    pub canal: String,
    pub miniatura: String,
    pub agente: String,
    pub duracion: f64,
    pub en_directo: bool,
    /// H.264 picture and AAC sound, in fragmented MP4.
    pub video: Option<String>,
    pub audio: Option<String>,
    pub hls: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Orden {
    Seguir,
    Pausar,
    /// Second of the video.
    Ir(f64),
    Terminar,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Situacion {
    #[default]
    Preparando,
    Reproduciendo,
    EnPausa,
    /// It reached the end.
    Terminado,
    /// Somebody stopped it from the TV, or something else is on now.
    Detenido,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Estado {
    pub situacion: Situacion,
    pub segundo: f64,
    pub duracion: f64,
    /// The TV reads straight from YouTube and does not need the phone.
    pub directo: bool,
    pub fallo: Option<String>,
}

/// Remote control of one video on one TV. Dropping it leaves the TV as it is.
pub struct Mando {
    ordenes: Sender<Orden>,
    estado: Arc<Mutex<Estado>>,
}

impl Mando {
    pub fn ordenar(&self, orden: Orden) {
        let _ = self.ordenes.send(orden);
    }

    pub fn estado(&self) -> Estado {
        self.estado.lock().unwrap().clone()
    }
}

/// Starts playing `fuente` on `tele`, from the given second.
pub fn reproducir(tele: &Tele, fuente: Fuente, segundo: f64) -> Mando {
    let (ordenes, recibidas) = channel();
    let estado = Arc::new(Mutex::new(Estado {
        segundo,
        duracion: if fuente.en_directo { 0.0 } else { fuente.duracion },
        ..Default::default()
    }));
    let (tele, compartido) = (tele.clone(), estado.clone());
    std::thread::spawn(move || {
        let puesto = Puesto { ordenes: recibidas, estado: compartido.clone() };
        let r = match &tele.protocolo {
            Protocolo::Cast => cast::atender(&tele, &fuente, segundo, &puesto),
            Protocolo::Dlna(descripcion) => dlna::atender(descripcion, &tele, &fuente, segundo, &puesto),
        };
        if let Err(e) = r {
            compartido.lock().unwrap().fallo = Some(e);
        }
    });
    Mando { ordenes, estado }
}

/// The side of the thread that talks to the TV.
struct Puesto {
    ordenes: Receiver<Orden>,
    estado: Arc<Mutex<Estado>>,
}

impl Puesto {
    fn cambiar(&self, f: impl FnOnce(&mut Estado)) {
        f(&mut self.estado.lock().unwrap());
    }
}

pub(crate) type Resultado<T> = Result<T, String>;

pub(crate) fn contar(que: &str) -> impl Fn(&dyn std::fmt::Display) -> String + '_ {
    move |e| format!("{que} ({e})")
}
