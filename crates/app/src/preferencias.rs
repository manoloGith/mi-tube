//! Choices of the main screen. The player keeps its own.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Datos {
    /// Show Shorts among the videos.
    pub cortos: bool,
    /// Latest searches, newest first.
    pub busquedas: Vec<String>,
}

pub struct Preferencias {
    ruta: PathBuf,
    pub datos: Datos,
}

impl Preferencias {
    pub fn abrir(directorio: &Path) -> Self {
        let ruta = directorio.join("preferencias.json");
        let datos = std::fs::read(&ruta).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        Self { ruta, datos }
    }

    pub fn cambiar(&mut self, f: impl FnOnce(&mut Datos)) {
        f(&mut self.datos);
        let _ = std::fs::write(&self.ruta, serde_json::to_vec(&self.datos).unwrap_or_default());
    }
}
