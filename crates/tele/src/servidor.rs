//! Small web server that the TV reads from. It only answers under a path that cannot be guessed.

use crate::union::{Union, agente};
use crate::{Fuente, Resultado, contar};
use std::hash::{BuildHasher, RandomState};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{IpAddr, TcpListener, TcpStream, UdpSocket};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::time::Duration;

pub const HLS: &str = "application/x-mpegurl";

struct Contenido {
    clave: String,
    union: Option<Union>,
    /// For live streams: the original addresses, which the TV asks for by their number.
    originales: Mutex<Vec<String>>,
    agente: ureq::Agent,
    /// Type that the TV wants to see on the continuous stream.
    tipo: Mutex<String>,
    cerrado: AtomicBool,
}

/// Dropping it closes the server.
pub struct Servidor {
    contenido: Arc<Contenido>,
    base: String,
    puerto: u16,
}

/// Address of this device as seen from `otro`.
pub(crate) fn ip_local(otro: IpAddr) -> Resultado<IpAddr> {
    let s = UdpSocket::bind(if otro.is_ipv4() { "0.0.0.0:0" } else { "[::]:0" });
    s.and_then(|s| s.connect((otro, 9)).and_then(|()| s.local_addr()))
        .map(|a| a.ip())
        .map_err(|e| contar("No hay conexión con la tele")(&e))
}

impl Servidor {
    pub fn abrir(fuente: &Fuente, tele: IpAddr) -> Resultado<Self> {
        let (union, originales) = match (&fuente.hls, fuente.en_directo) {
            (Some(hls), true) => (None, vec![hls.clone()]),
            (None, true) => return Err("Este directo no se puede enviar a la tele.".into()),
            _ => (Some(Union::abrir(fuente)?), Vec::new()),
        };
        let oyente = TcpListener::bind("0.0.0.0:0").map_err(|e| contar("No se pudo preparar el envío")(&e))?;
        let puerto = oyente.local_addr().map_err(|e| e.to_string())?.port();
        let azar = || RandomState::new().hash_one(0);
        let contenido = Arc::new(Contenido {
            clave: format!("{:016x}{:016x}", azar(), azar()),
            union,
            originales: Mutex::new(originales),
            agente: agente(&fuente.agente),
            tipo: Mutex::new("video/mpeg".into()),
            cerrado: AtomicBool::new(false),
        });
        let base = format!("http://{}:{puerto}/{}", ip_local(tele)?, contenido.clave);
        let compartido = contenido.clone();
        std::thread::spawn(move || {
            for conexion in oyente.incoming() {
                if compartido.cerrado.load(Ordering::Relaxed) {
                    break;
                }
                if let Ok(c) = conexion {
                    let contenido = compartido.clone();
                    std::thread::spawn(move || contenido.atender(c));
                }
            }
        });
        Ok(Self { contenido, base, puerto })
    }

    /// In pieces, with the whole video available from the start.
    pub fn lista(&self) -> String {
        match self.contenido.union {
            Some(_) => format!("{}/lista.m3u8", self.base),
            None => format!("{}/d/0", self.base),
        }
    }

    pub fn segmento_en(&self, segundo: f64) -> usize {
        self.contenido.union.as_ref().map_or(0, |u| u.segmento_en(segundo))
    }

    pub fn inicio(&self, segmento: usize) -> f64 {
        self.contenido.union.as_ref().map_or(0.0, |u| u.inicio(segmento))
    }

    /// As a single stream, from the given segment to the end.
    pub fn continuo(&self, segmento: usize, tipo: &str) -> String {
        *self.contenido.tipo.lock().unwrap() = tipo.into();
        format!("{}/todo-{segmento}.ts", self.base)
    }
}

impl Drop for Servidor {
    fn drop(&mut self) {
        self.contenido.cerrado.store(true, Ordering::Relaxed);
        // Wakes up the thread that waits for connections.
        let _ = TcpStream::connect(("127.0.0.1", self.puerto));
    }
}

impl Contenido {
    fn atender(&self, conexion: TcpStream) {
        let _ = conexion.set_read_timeout(Some(Duration::from_secs(30)));
        // While paused, a TV may stop reading for a long time.
        let _ = conexion.set_write_timeout(Some(Duration::from_secs(3 * 3600)));
        let _ = conexion.set_nodelay(true);
        let Ok(mut salida) = conexion.try_clone() else { return };
        let mut entrada = BufReader::new(conexion.take(1 << 20));
        loop {
            let mut primera = String::new();
            if entrada.read_line(&mut primera).unwrap_or(0) == 0 {
                return;
            }
            let mut mantener = primera.trim_end().ends_with("HTTP/1.1");
            loop {
                let mut linea = String::new();
                if entrada.read_line(&mut linea).unwrap_or(0) == 0 {
                    return;
                }
                let linea = linea.trim_end().to_ascii_lowercase();
                if linea.is_empty() {
                    break;
                }
                mantener &= linea != "connection: close";
            }
            let mut partes = primera.split_whitespace();
            let (metodo, ruta) = (partes.next().unwrap_or(""), partes.next().unwrap_or(""));
            let sin_cuerpo = metodo == "HEAD";
            let ruta = ruta.split('?').next().unwrap_or("");
            let propia = ruta.strip_prefix('/').and_then(|r| r.strip_prefix(self.clave.as_str()));
            let Some(ruta) = propia.filter(|_| !self.cerrado.load(Ordering::Relaxed)) else {
                let _ = responder(&mut salida, "404 Not Found", "text/plain", b"", false, false);
                return;
            };
            let ruta = ruta.trim_start_matches('/');
            if let Some(n) = ruta.strip_prefix("todo-").and_then(|r| r.strip_suffix(".ts")) {
                let _ = self.continuo(&mut salida, n.parse().unwrap_or(0), sin_cuerpo);
                return;
            }
            let r = match self.buscar(ruta) {
                Ok((tipo, datos)) => responder(&mut salida, "200 OK", &tipo, &datos, sin_cuerpo, mantener),
                Err(estado) => responder(&mut salida, estado, "text/plain", b"", sin_cuerpo, mantener),
            };
            if r.is_err() || !mantener {
                return;
            }
        }
    }

    fn buscar(&self, ruta: &str) -> Result<(String, Vec<u8>), &'static str> {
        const NO: &str = "404 Not Found";
        const MAL: &str = "502 Bad Gateway";
        if let Some(n) = ruta.strip_prefix("d/") {
            return self.pasar(n.parse().map_err(|_| NO)?).map_err(|_| MAL);
        }
        let union = self.union.as_ref().ok_or(NO)?;
        if ruta == "lista.m3u8" {
            return Ok((HLS.into(), union.lista().into_bytes()));
        }
        let n: usize = ruta.strip_suffix(".ts").and_then(|n| n.parse().ok()).ok_or(NO)?;
        if n >= union.cuantos() {
            return Err(NO);
        }
        Ok(("video/mp2t".into(), union.segmento(n).map_err(|_| MAL)?))
    }

    /// Live streams go through as they are, with their addresses changed for ours.
    fn pasar(&self, n: usize) -> Resultado<(String, Vec<u8>)> {
        let url = self.originales.lock().unwrap().get(n).cloned().ok_or("dirección desconocida")?;
        let mut r = self.agente.get(&url).call().map_err(|e| e.to_string())?;
        let tipo = r.headers().get("content-type").and_then(|t| t.to_str().ok()).unwrap_or("video/mp2t").to_owned();
        let mut datos = Vec::new();
        r.body_mut().as_reader().take(64 << 20).read_to_end(&mut datos).map_err(|e| e.to_string())?;
        if datos.starts_with(b"#EXTM3U") {
            let texto = String::from_utf8_lossy(&datos).into_owned();
            return Ok((HLS.into(), self.traducir(&url, &texto).into_bytes()));
        }
        Ok((tipo, datos))
    }

    fn traducir(&self, url: &str, lista: &str) -> String {
        let mut originales = self.originales.lock().unwrap();
        let mut nuestra = |d: &str| {
            let d = absoluta(url, d);
            let n = originales.iter().rposition(|o| *o == d).unwrap_or_else(|| {
                originales.push(d);
                originales.len() - 1
            });
            format!("/{}/d/{n}", self.clave)
        };
        let mut t = String::with_capacity(lista.len());
        for linea in lista.lines() {
            match linea.split_once("URI=\"").and_then(|(a, r)| r.split_once('"').map(|(d, b)| (a, d, b))) {
                Some((a, d, b)) if linea.starts_with('#') => t += &format!("{a}URI=\"{}\"{b}", nuestra(d)),
                _ if linea.starts_with('#') || linea.trim().is_empty() => t += linea,
                _ => t += &nuestra(linea.trim()),
            }
            t.push('\n');
        }
        t
    }

    fn continuo(&self, salida: &mut TcpStream, desde: usize, sin_cuerpo: bool) -> std::io::Result<()> {
        let Some(union) = self.union.as_ref().filter(|u| desde < u.cuantos()) else {
            return responder(salida, "404 Not Found", "text/plain", b"", sin_cuerpo, false);
        };
        let tipo = self.tipo.lock().unwrap().clone();
        write!(
            salida,
            "HTTP/1.1 200 OK\r\nContent-Type: {tipo}\r\nConnection: close\r\nAccept-Ranges: none\r\n\
             transferMode.dlna.org: Streaming\r\ncontentFeatures.dlna.org: {}\r\n\r\n",
            crate::dlna::RASGOS
        )?;
        if sin_cuerpo {
            return Ok(());
        }
        // The next pieces are prepared while the TV reads the current one.
        std::thread::scope(|s| {
            let (enviar, recibir) = mpsc::sync_channel(2);
            s.spawn(move || {
                for i in desde..union.cuantos() {
                    let Ok(d) = union.segmento(i) else { return };
                    if self.cerrado.load(Ordering::Relaxed) || enviar.send(d).is_err() {
                        return;
                    }
                }
            });
            recibir.into_iter().try_for_each(|d| salida.write_all(&d))
        })
    }
}

fn responder(
    salida: &mut TcpStream,
    estado: &str,
    tipo: &str,
    datos: &[u8],
    sin_cuerpo: bool,
    mantener: bool,
) -> std::io::Result<()> {
    let conexion = if mantener { "keep-alive" } else { "close" };
    write!(
        salida,
        "HTTP/1.1 {estado}\r\nContent-Type: {tipo}\r\nContent-Length: {}\r\nConnection: {conexion}\r\n\
         Access-Control-Allow-Origin: *\r\nCache-Control: no-cache\r\n\r\n",
        datos.len()
    )?;
    if sin_cuerpo { Ok(()) } else { salida.write_all(datos) }
}

pub(crate) fn absoluta(base: &str, d: &str) -> String {
    if d.contains("://") {
        return d.into();
    }
    let sitio = base.find("://").map_or(0, |i| i + 3);
    let fin_sitio = base[sitio..].find('/').map_or(base.len(), |i| sitio + i);
    if d.starts_with('/') {
        return format!("{}{d}", &base[..fin_sitio]);
    }
    let camino = base.split('?').next().unwrap_or(base);
    let carpeta = camino.rfind('/').filter(|i| *i >= fin_sitio).unwrap_or(camino.len());
    format!("{}/{d}", &camino[..carpeta])
}
