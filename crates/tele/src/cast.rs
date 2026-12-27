//! Remote control for Google Cast: Android TV, Google TV, Chromecast and recent Samsung and LG TVs.

use crate::servidor::{HLS, Servidor};
use crate::{Fuente, Orden, Puesto, Resultado, Situacion, Tele, contar};
use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::pki_types::{CertificateDer, ServerName, UnixTime};
use rustls::{ClientConfig, ClientConnection, DigitallySignedStruct, SignatureScheme, StreamOwned};
use serde_json::{Value, json};
use std::io::{ErrorKind, Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::sync::Arc;
use std::sync::mpsc::TryRecvError;
use std::time::{Duration, Instant};

/// Google's own player, which every device brings.
const REPRODUCTOR: &str = "CC1AD845";
const CONEXION: &str = "urn:x-cast:com.google.cast.tp.connection";
const LATIDO: &str = "urn:x-cast:com.google.cast.tp.heartbeat";
const RECEPTOR: &str = "urn:x-cast:com.google.cast.receiver";
const MEDIOS: &str = "urn:x-cast:com.google.cast.media";

/// Cast devices sign their own certificates, so there is nothing to check them against.
/// Nothing private goes through here: only the local address of the video and its title.
#[derive(Debug)]
struct SinAutoridad(Arc<rustls::crypto::CryptoProvider>);

impl ServerCertVerifier for SinAutoridad {
    fn verify_server_cert(
        &self,
        _: &CertificateDer<'_>,
        _: &[CertificateDer<'_>],
        _: &ServerName<'_>,
        _: &[u8],
        _: UnixTime,
    ) -> Result<ServerCertVerified, rustls::Error> {
        Ok(ServerCertVerified::assertion())
    }
    fn verify_tls12_signature(
        &self,
        m: &[u8],
        c: &CertificateDer<'_>,
        d: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls12_signature(m, c, d, &self.0.signature_verification_algorithms)
    }
    fn verify_tls13_signature(
        &self,
        m: &[u8],
        c: &CertificateDer<'_>,
        d: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls13_signature(m, c, d, &self.0.signature_verification_algorithms)
    }
    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.0.signature_verification_algorithms.supported_schemes()
    }
}

struct Canal<F: Read + Write> {
    flujo: F,
    recibido: Vec<u8>,
    numero: u32,
}

struct Mensaje {
    origen: String,
    espacio: String,
    cuerpo: Value,
}

fn conectar(d: SocketAddr) -> Resultado<Canal<StreamOwned<ClientConnection, TcpStream>>> {
    // TVs on the local network do not offer post-quantum algorithms either.
    #[allow(deprecated)]
    let proveedor = Arc::new(rustls::crypto::ring::default_provider());
    let config = ClientConfig::builder_with_provider(proveedor.clone())
        .with_safe_default_protocol_versions()
        .map_err(|e| e.to_string())?
        .dangerous()
        .with_custom_certificate_verifier(Arc::new(SinAutoridad(proveedor)))
        .with_no_client_auth();
    let mal = contar("La tele no responde");
    let tcp = TcpStream::connect_timeout(&d, Duration::from_secs(6)).map_err(|e| mal(&e))?;
    tcp.set_read_timeout(Some(Duration::from_millis(200))).map_err(|e| mal(&e))?;
    tcp.set_write_timeout(Some(Duration::from_secs(10))).map_err(|e| mal(&e))?;
    let tls = ClientConnection::new(Arc::new(config), ServerName::IpAddress(d.ip().into())).map_err(|e| mal(&e))?;
    Ok(Canal { flujo: StreamOwned::new(tls, tcp), recibido: Vec::new(), numero: 0 })
}

fn campo_texto(salida: &mut Vec<u8>, etiqueta: u8, texto: &str) {
    salida.push(etiqueta << 3 | 2);
    let mut n = texto.len();
    while n >= 0x80 {
        salida.push(n as u8 | 0x80);
        n >>= 7;
    }
    salida.push(n as u8);
    salida.extend(texto.bytes());
}

fn entero(d: &mut &[u8]) -> Option<u64> {
    let mut n = 0;
    for i in 0..10 {
        let (b, resto) = d.split_first()?;
        *d = resto;
        n |= u64::from(b & 0x7f) << (7 * i);
        if b & 0x80 == 0 {
            return Some(n);
        }
    }
    None
}

impl<F: Read + Write> Canal<F> {
    fn enviar(&mut self, destino: &str, espacio: &str, mut cuerpo: Value) -> Resultado<u32> {
        self.numero += 1;
        if (espacio == RECEPTOR || espacio == MEDIOS) && cuerpo["requestId"].is_null() {
            cuerpo["requestId"] = self.numero.into();
        }
        let mut m = vec![8, 0];
        campo_texto(&mut m, 2, "sender-0");
        campo_texto(&mut m, 3, destino);
        campo_texto(&mut m, 4, espacio);
        m.extend([5 << 3, 0]);
        campo_texto(&mut m, 6, &cuerpo.to_string());
        let mut todo = (m.len() as u32).to_be_bytes().to_vec();
        todo.extend(m);
        self.flujo
            .write_all(&todo)
            .and_then(|()| self.flujo.flush())
            .map_err(|e| contar("Se ha perdido la conexión con la tele")(&e))?;
        Ok(self.numero)
    }

    /// Waits a moment for a message; `None` if there is none yet.
    fn recibir(&mut self) -> Resultado<Option<Mensaje>> {
        loop {
            if let Some(largo) = self.recibido.first_chunk::<4>().map(|b| u32::from_be_bytes(*b) as usize) {
                if largo > 1 << 20 {
                    return Err("La tele ha enviado datos que no se entienden.".into());
                }
                if self.recibido.len() >= 4 + largo {
                    let m: Vec<u8> = self.recibido.drain(..4 + largo).skip(4).collect();
                    if let Some(m) = leer(&m) {
                        return Ok(Some(m));
                    }
                    continue;
                }
            }
            let mut trozo = [0; 4096];
            match self.flujo.read(&mut trozo) {
                Ok(0) => return Err("La tele ha cerrado la conexión.".into()),
                Ok(n) => self.recibido.extend(&trozo[..n]),
                Err(e) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => return Ok(None),
                Err(e) if e.kind() == ErrorKind::Interrupted => {}
                Err(e) => return Err(contar("Se ha perdido la conexión con la tele")(&e)),
            }
        }
    }
}

fn leer(mut d: &[u8]) -> Option<Mensaje> {
    let mut textos: [String; 7] = Default::default();
    while !d.is_empty() {
        let etiqueta = entero(&mut d)?;
        match etiqueta & 7 {
            0 => drop(entero(&mut d)?),
            2 => {
                let n = entero(&mut d)? as usize;
                let (valor, resto) = d.split_at_checked(n)?;
                d = resto;
                if let Some(t) = textos.get_mut((etiqueta >> 3) as usize) {
                    *t = String::from_utf8_lossy(valor).into_owned();
                }
            }
            _ => return None,
        }
    }
    let [_, _, origen, _, espacio, _, cuerpo] = textos;
    Some(Mensaje { origen, espacio, cuerpo: serde_json::from_str(&cuerpo).unwrap_or(Value::Null) })
}

pub(crate) fn atender(tele: &Tele, f: &Fuente, segundo: f64, p: &Puesto) -> Resultado<()> {
    llevar(conectar(tele.direccion)?, tele, f, segundo, p)
}

/// How the TV gets the video: straight from YouTube, or through the phone.
enum Camino {
    Directo(String),
    Puente(Servidor),
}

fn llevar<F: Read + Write>(mut c: Canal<F>, tele: &Tele, f: &Fuente, segundo: f64, p: &Puesto) -> Resultado<()> {
    c.enviar("receiver-0", CONEXION, json!({ "type": "CONNECT" }))?;
    c.enviar("receiver-0", RECEPTOR, json!({ "type": "LAUNCH", "appId": REPRODUCTOR }))?;

    // Straight from YouTube frees the phone, when both let it. If not, the phone does the work.
    let mut camino = match &f.hls {
        Some(hls) => Camino::Directo(hls.clone()),
        None => Camino::Puente(Servidor::abrir(f, tele.direccion.ip())?),
    };
    let (mut app, mut app_sesion) = (String::new(), String::new());
    let mut sesion: Option<i64> = None;
    let mut carga = 0;
    let mut cargado = Instant::now();
    let mut empezo = false;
    let (mut latido, mut consulta, mut oido) = (Instant::now(), Instant::now(), Instant::now());
    let abierto = Instant::now();
    // Orders wait until the video is there to receive them.
    let mut pendientes: Vec<Orden> = Vec::new();

    let cargar = |c: &mut Canal<F>, app: &str, camino: &Camino| {
        let url = match camino {
            Camino::Directo(u) => u.clone(),
            Camino::Puente(s) => s.lista(),
        };
        let mut medio = json!({
            "contentId": url, "contentUrl": url, "contentType": HLS,
            "streamType": if f.en_directo { "LIVE" } else { "BUFFERED" },
            "metadata": { "metadataType": 0, "title": f.titulo, "subtitle": f.canal, "images": [{ "url": f.miniatura }] },
        });
        if matches!(camino, Camino::Puente(_)) && !f.en_directo {
            medio["hlsSegmentFormat"] = "ts".into();
            medio["hlsVideoSegmentFormat"] = "mpeg2_ts".into();
        }
        let mut orden = json!({ "type": "LOAD", "autoplay": true, "media": medio });
        if !f.en_directo {
            orden["currentTime"] = segundo.into();
        }
        c.enviar(app, MEDIOS, orden)
    };

    loop {
        loop {
            match p.ordenes.try_recv() {
                // Another video is on its way: leave the player open for it.
                Err(TryRecvError::Disconnected) => return Ok(()),
                Ok(Orden::Terminar) => {
                    if !app_sesion.is_empty() {
                        let _ = c.enviar("receiver-0", RECEPTOR, json!({ "type": "STOP", "sessionId": app_sesion }));
                    }
                    return Ok(());
                }
                Ok(o) => pendientes.push(o),
                Err(TryRecvError::Empty) => break,
            }
        }
        if let (Some(s), true) = (sesion, empezo) {
            for o in pendientes.drain(..) {
                let orden = match o {
                    Orden::Seguir => json!({ "type": "PLAY", "mediaSessionId": s }),
                    Orden::Pausar => json!({ "type": "PAUSE", "mediaSessionId": s }),
                    Orden::Ir(t) => {
                        p.cambiar(|e| e.segundo = t);
                        json!({ "type": "SEEK", "mediaSessionId": s, "currentTime": t })
                    }
                    Orden::Terminar => unreachable!("se atiende al recibirla"),
                };
                c.enviar(&app, MEDIOS, orden)?;
            }
        }
        if latido.elapsed() > Duration::from_secs(5) {
            latido = Instant::now();
            c.enviar("receiver-0", LATIDO, json!({ "type": "PING" }))?;
        }
        if !app.is_empty() && consulta.elapsed() > Duration::from_secs(1) {
            consulta = Instant::now();
            c.enviar(&app, MEDIOS, json!({ "type": "GET_STATUS" }))?;
        }
        if oido.elapsed() > Duration::from_secs(20) {
            return Err("La tele ha dejado de responder.".into());
        }
        if app.is_empty() && abierto.elapsed() > Duration::from_secs(25) {
            return Err("La tele no ha abierto el reproductor.".into());
        }

        let mut rechazado = false;
        if let Some(m) = c.recibir()? {
            oido = Instant::now();
            match (m.espacio.as_str(), m.cuerpo["type"].as_str().unwrap_or("")) {
                (LATIDO, "PING") => drop(c.enviar(&m.origen, LATIDO, json!({ "type": "PONG" }))?),
                (RECEPTOR, "LAUNCH_ERROR") => return Err("La tele no ha podido abrir el reproductor.".into()),
                (RECEPTOR, "RECEIVER_STATUS") => {
                    let apps = m.cuerpo["status"]["applications"].as_array();
                    let nuestra = apps.into_iter().flatten().find(|a| a["appId"] == REPRODUCTOR);
                    match nuestra {
                        Some(a) if app.is_empty() => {
                            app = a["transportId"].as_str().unwrap_or("").into();
                            app_sesion = a["sessionId"].as_str().unwrap_or("").into();
                            c.enviar(&app, CONEXION, json!({ "type": "CONNECT" }))?;
                            carga = cargar(&mut c, &app, &camino)?;
                            cargado = Instant::now();
                        }
                        None if !app.is_empty() => {
                            p.cambiar(|e| e.situacion = Situacion::Detenido);
                            return Ok(());
                        }
                        _ => {}
                    }
                }
                (CONEXION, "CLOSE") if m.origen == app && !app.is_empty() => {
                    p.cambiar(|e| e.situacion = Situacion::Detenido);
                    return Ok(());
                }
                (MEDIOS, "LOAD_FAILED" | "LOAD_CANCELLED" | "INVALID_REQUEST") => {
                    rechazado = !empezo && m.cuerpo["requestId"] == carga;
                }
                (MEDIOS, "MEDIA_STATUS") => {
                    for s in m.cuerpo["status"].as_array().into_iter().flatten() {
                        let numero = s["mediaSessionId"].as_i64();
                        // Leftovers of an earlier video do not count: ours is the one that answers our LOAD.
                        if sesion.is_none() && m.cuerpo["requestId"] == carga {
                            sesion = numero;
                        }
                        if sesion.is_none() || numero != sesion {
                            continue;
                        }
                        let motivo = s["idleReason"].as_str().unwrap_or("");
                        match s["playerState"].as_str().unwrap_or("") {
                            estado @ ("PLAYING" | "PAUSED" | "BUFFERING") => {
                                empezo |= estado != "BUFFERING";
                                p.cambiar(|e| {
                                    e.situacion = match estado {
                                        "PLAYING" => Situacion::Reproduciendo,
                                        "PAUSED" => Situacion::EnPausa,
                                        _ => e.situacion,
                                    };
                                    e.directo = matches!(camino, Camino::Directo(_));
                                    if let Some(t) = s["currentTime"].as_f64() {
                                        e.segundo = t;
                                    }
                                });
                            }
                            "IDLE" if motivo == "FINISHED" && empezo => {
                                p.cambiar(|e| e.situacion = Situacion::Terminado);
                                return Ok(());
                            }
                            "IDLE" if motivo == "ERROR" && empezo => {
                                return Err("La tele ha interrumpido el vídeo.".into());
                            }
                            "IDLE" if motivo == "ERROR" => {
                                rechazado = true;
                            }
                            "IDLE" if empezo && !motivo.is_empty() => {
                                p.cambiar(|e| e.situacion = Situacion::Detenido);
                                return Ok(());
                            }
                            _ => {}
                        }
                    }
                }
                _ => {}
            }
        }
        let paciencia = Duration::from_secs(if matches!(camino, Camino::Directo(_)) { 12 } else { 40 });
        if !app.is_empty() && !empezo && (rechazado || cargado.elapsed() > paciencia) {
            if matches!(camino, Camino::Puente(_)) {
                return Err("La tele no ha podido reproducir el vídeo.".into());
            }
            camino = Camino::Puente(Servidor::abrir(f, tele.direccion.ip())?);
            carga = cargar(&mut c, &app, &camino)?;
            sesion = None;
            cargado = Instant::now();
        }
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use crate::{Estado, Protocolo};
    use std::net::TcpListener;
    use std::sync::Mutex;
    use std::sync::mpsc::channel;

    fn canal(s: TcpStream) -> Canal<TcpStream> {
        s.set_read_timeout(Some(Duration::from_millis(20))).unwrap();
        Canal { flujo: s, recibido: Vec::new(), numero: 0 }
    }

    /// A TV that cannot open YouTube's address by itself, but does open ours.
    #[test]
    fn del_directo_al_puente() {
        let oyente = TcpListener::bind("127.0.0.1:0").unwrap();
        let direccion = oyente.local_addr().unwrap();
        let tele = std::thread::spawn(move || {
            let mut c = canal(oyente.accept().unwrap().0);
            let (mut cargas, mut ordenes) = (Vec::new(), Vec::new());
            let mut estado = "";
            loop {
                let m = match c.recibir() {
                    Ok(Some(m)) => m,
                    Ok(None) => continue,
                    Err(_) => return (cargas, ordenes),
                };
                assert_eq!(m.origen, "sender-0");
                let tipo = m.cuerpo["type"].as_str().unwrap().to_owned();
                let mut decir = |espacio: &str, v: Value| {
                    c.enviar("sender-0", espacio, v).unwrap();
                };
                let pedido = m.cuerpo["requestId"].clone();
                let medios = |estado: &str, n: i64| {
                    json!({ "type": "MEDIA_STATUS", "requestId": pedido, "status": [{ "mediaSessionId": n, "playerState": estado, "currentTime": 7.5 }] })
                };
                match tipo.as_str() {
                    "LAUNCH" => decir(RECEPTOR, json!({ "type": "RECEIVER_STATUS", "status": { "applications": [
                        { "appId": REPRODUCTOR, "transportId": "app-1", "sessionId": "ses-1" }] } })),
                    "LOAD" => {
                        cargas.push(m.cuerpo.clone());
                        if cargas.len() == 1 {
                            // What another app left playing is not our video.
                            decir(MEDIOS, json!({ "type": "MEDIA_STATUS", "requestId": 0, "status": [{ "mediaSessionId": 0, "playerState": "PLAYING", "currentTime": 99 }] }));
                            decir(MEDIOS, json!({ "type": "MEDIA_STATUS", "requestId": pedido, "status": [{ "mediaSessionId": 1, "playerState": "IDLE", "idleReason": "ERROR" }] }));
                        } else {
                            estado = "PLAYING";
                            decir(MEDIOS, medios(estado, 2));
                        }
                    }
                    "PAUSE" | "SEEK" | "PLAY" => {
                        if tipo == "PAUSE" {
                            estado = "PAUSED";
                        }
                        ordenes.push(m.cuerpo.clone());
                        decir(MEDIOS, medios(estado, 2));
                    }
                    "STOP" => ordenes.push(m.cuerpo.clone()),
                    _ => {}
                }
            }
        });

        let imagen = include_bytes!("../tests/datos/imagen.mp4").to_vec();
        let sonido = include_bytes!("../tests/datos/sonido.mp4").to_vec();
        let web = TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", web.local_addr().unwrap());
        std::thread::spawn(move || {
            for mut s in web.incoming().flatten() {
                let mut d = [0; 2048];
                let n = s.read(&mut d).unwrap();
                let archivo = if d[..n].starts_with(b"GET /i") { &imagen } else { &sonido };
                write!(s, "HTTP/1.1 206 X\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", archivo.len()).unwrap();
                s.write_all(archivo).unwrap();
            }
        });
        let f = Fuente {
            titulo: "Prueba".into(),
            duracion: 11.0,
            agente: "prueba".into(),
            hls: Some("https://ejemplo/directo.m3u8".into()),
            video: Some(format!("{base}/i")),
            audio: Some(format!("{base}/s")),
            ..Default::default()
        };
        let (enviar, ordenes) = channel();
        let estado = Arc::new(Mutex::new(Estado::default()));
        let puesto = Puesto { ordenes, estado: estado.clone() };
        let t = Tele { nombre: "Tele".into(), direccion, protocolo: Protocolo::Cast };
        let hilo = std::thread::spawn(move || {
            llevar(canal(TcpStream::connect(direccion).unwrap()), &t, &f, 3.0, &puesto)
        });
        let esperar = |s: Situacion| {
            let limite = Instant::now() + Duration::from_secs(10);
            while estado.lock().unwrap().situacion != s {
                assert!(Instant::now() < limite, "{:?}", estado.lock().unwrap());
                std::thread::sleep(Duration::from_millis(10));
            }
        };
        esperar(Situacion::Reproduciendo);
        let ahora = estado.lock().unwrap().clone();
        assert_eq!((ahora.segundo, ahora.directo), (7.5, false));
        enviar.send(Orden::Ir(9.0)).unwrap();
        enviar.send(Orden::Pausar).unwrap();
        esperar(Situacion::EnPausa);
        enviar.send(Orden::Terminar).unwrap();
        hilo.join().unwrap().unwrap();
        let (cargas, ordenes) = tele.join().unwrap();
        assert_eq!(cargas[0]["media"]["contentId"], "https://ejemplo/directo.m3u8");
        assert!(cargas[1]["media"]["contentId"].as_str().unwrap().ends_with("/lista.m3u8"));
        assert_eq!(cargas[1]["currentTime"], 3.0);
        let tipos: Vec<_> = ordenes.iter().map(|o| o["type"].as_str().unwrap()).collect();
        assert_eq!(tipos, ["SEEK", "PAUSE", "STOP"]);
        assert_eq!((&ordenes[0]["mediaSessionId"], &ordenes[0]["currentTime"]), (&json!(2), &json!(9.0)));
    }
}
