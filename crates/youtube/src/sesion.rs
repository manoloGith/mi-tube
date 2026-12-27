//! Tokens, stored in the app's private directory.

use serde::{Deserialize, Serialize};
use std::hash::{BuildHasher, RandomState};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Sesion {
    pub dispositivo: String,
    pub cliente_id: String,
    pub cliente_secreto: String,
    pub visitante: String,
    pub acceso: String,
    pub renovacion: String,
    /// Unix time, in seconds.
    pub caduca: u64,
    pub nombre: String,
}

pub struct Almacen {
    ruta: PathBuf,
    datos: Mutex<Sesion>,
}

impl Almacen {
    pub fn abrir(directorio: &Path) -> Self {
        let _ = std::fs::create_dir_all(directorio);
        let ruta = directorio.join("sesion.json");
        let leida = std::fs::read(&ruta).ok().and_then(|b| serde_json::from_slice(&b).ok());
        let mut datos: Sesion = leida.unwrap_or_default();
        if datos.dispositivo.is_empty() {
            datos.dispositivo = identificador();
        }
        Self { ruta, datos: Mutex::new(datos) }
    }

    pub fn leer(&self) -> Sesion {
        self.datos.lock().unwrap().clone()
    }

    pub fn conectada(&self) -> bool {
        !self.datos.lock().unwrap().renovacion.is_empty()
    }

    pub(crate) fn cambiar(&self, f: impl FnOnce(&mut Sesion)) {
        let mut datos = self.datos.lock().unwrap();
        f(&mut datos);
        if let Err(e) = guardar(&self.ruta, &datos) {
            eprintln!("no se pudo guardar la sesión: {e}");
        }
    }
}

/// Random UUID. It only tells devices apart, it is not a secret.
fn identificador() -> String {
    let (a, b) = (RandomState::new().hash_one(1), RandomState::new().hash_one(2));
    format!(
        "{:08x}-{:04x}-4{:03x}-a{:03x}-{:012x}",
        a >> 32,
        a >> 16 & 0xffff,
        a & 0xfff,
        b >> 48 & 0xfff,
        b & 0xffff_ffff_ffff
    )
}

fn guardar(ruta: &Path, sesion: &Sesion) -> std::io::Result<()> {
    use std::io::Write;
    let temporal = ruta.with_extension("tmp");
    let mut opciones = std::fs::OpenOptions::new();
    opciones.write(true).create(true).truncate(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut opciones, 0o600);
    let mut archivo = opciones.open(&temporal)?;
    archivo.write_all(&serde_json::to_vec(sesion)?)?;
    archivo.sync_all()?;
    std::fs::rename(temporal, ruta)
}
