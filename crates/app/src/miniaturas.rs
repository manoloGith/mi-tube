//! Thumbnails: downloaded on a few threads and kept on disk.

use butaca_youtube::Cliente;
use slint::{Rgb8Pixel, SharedPixelBuffer};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, SystemTime};

pub type Pixeles = SharedPixelBuffer<Rgb8Pixel>;
type Tarea = (String, Box<dyn FnOnce(Pixeles) + Send>);

#[derive(Clone)]
pub struct Miniaturas(Arc<(Mutex<Vec<Tarea>>, Condvar)>);

impl Miniaturas {
    pub fn nuevo(cliente: Arc<Cliente>, directorio: &Path) -> Self {
        let _ = std::fs::create_dir_all(directorio);
        let cola = Arc::new((Mutex::new(Vec::<Tarea>::new()), Condvar::new()));
        for _ in 0..4 {
            let (cola, cliente, directorio) = (cola.clone(), cliente.clone(), directorio.to_owned());
            std::thread::spawn(move || {
                loop {
                    let mut tareas = cola.0.lock().unwrap();
                    while tareas.is_empty() {
                        tareas = cola.1.wait(tareas).unwrap();
                    }
                    let (url, listo) = tareas.pop().unwrap();
                    drop(tareas);
                    if let Some(p) = obtener(&cliente, &directorio, &url) {
                        listo(p);
                    }
                }
            });
        }
        let directorio = directorio.to_owned();
        std::thread::spawn(move || limpiar(&directorio));
        Self(cola)
    }

    /// `tareas` in the order they appear on screen.
    pub fn pedir(&self, tareas: Vec<Tarea>) {
        // Workers take from the end, so what was asked last and sits highest goes first.
        self.0.0.lock().unwrap().extend(tareas.into_iter().rev());
        self.0.1.notify_all();
    }

    /// Forgets what is still pending, when the lists it was for are gone.
    pub fn vaciar(&self) {
        self.0.0.lock().unwrap().clear();
    }
}

fn obtener(cliente: &Cliente, directorio: &Path, url: &str) -> Option<Pixeles> {
    let ruta = ruta(directorio, url);
    if let Some(p) = std::fs::read(&ruta).ok().and_then(|b| decodificar(&b)) {
        return Some(p);
    }
    let bytes = cliente.descargar(url).ok()?;
    let p = decodificar(&bytes)?;
    let _ = std::fs::write(ruta, bytes);
    Some(p)
}

fn ruta(directorio: &Path, url: &str) -> PathBuf {
    let mut h = DefaultHasher::new();
    url.hash(&mut h);
    directorio.join(format!("{:016x}", h.finish()))
}

fn decodificar(bytes: &[u8]) -> Option<Pixeles> {
    let i = image::load_from_memory(bytes).ok()?.into_rgb8();
    Some(Pixeles::clone_from_slice(i.as_raw(), i.width(), i.height()))
}

fn limpiar(directorio: &Path) {
    let limite = SystemTime::now() - Duration::from_secs(14 * 24 * 3600);
    for e in std::fs::read_dir(directorio).into_iter().flatten().flatten() {
        if e.metadata().and_then(|m| m.modified()).is_ok_and(|f| f < limite) {
            let _ = std::fs::remove_file(e.path());
        }
    }
}
