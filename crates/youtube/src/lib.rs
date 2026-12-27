//! Everything that depends on YouTube, apart from playback.
//!
//! It talks to the interface that YouTube's own TV app uses, the same way SmartTube does.
//! It is not documented and it changes: when it breaks, this is the only crate to update.

mod acciones;
mod cliente;
pub mod constantes;
pub mod enlaces;
mod error;
pub mod lector;
mod modelo;
mod sesion;

pub use cliente::{Cliente, CodigoDispositivo, Espera};
pub use error::{Error, Result};
pub use modelo::{
    ChatDirecto, Coleccion, Destino, Ficha, ListaPropia, Mensaje, Origen, Pagina, Pestana, Seccion, Valoracion, Video,
};
pub use sesion::Almacen;
