//! Remote control for the TVs that understand DLNA: Samsung, LG, Sony, Philips, Panasonic…

use crate::servidor::{Servidor, absoluta};
use crate::union::agente;
use crate::{Fuente, Orden, Puesto, Resultado, Situacion, Tele, contar};
use std::io::Read;
use std::sync::mpsc::RecvTimeoutError;
use std::time::{Duration, Instant};

/// It cannot seek, it is converted, and it arrives as a stream.
pub(crate) const RASGOS: &str = "DLNA.ORG_OP=00;DLNA.ORG_CI=1;DLNA.ORG_FLAGS=01700000000000000000000000000000";
const TRANSPORTE: &str = "urn:schemas-upnp-org:service:AVTransport:1";
const CONEXIONES: &str = "urn:schemas-upnp-org:service:ConnectionManager:1";

struct Aparato {
    agente: ureq::Agent,
    nombre: String,
    transporte: String,
    conexiones: Option<String>,
}

pub(crate) fn nombre(descripcion: &str) -> Option<String> {
    Aparato::leer(descripcion).ok().map(|a| a.nombre)
}

fn escapar(t: &str) -> String {
    t.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

impl Aparato {
    fn leer(descripcion: &str) -> Resultado<Self> {
        let agente = agente("Butaca/1.0 UPnP/1.0 DLNADOC/1.50");
        let mut r = agente.get(descripcion).call().map_err(|e| contar("La tele no responde")(&e))?;
        let mut texto = String::new();
        r.body_mut().as_reader().take(1 << 20).read_to_string(&mut texto).map_err(|e| e.to_string())?;
        let xml = roxmltree::Document::parse(texto.trim()).map_err(|e| contar("La tele no se explica bien")(&e))?;
        let hijo = |n: roxmltree::Node, que: &str| {
            n.children().find(|h| h.tag_name().name() == que).and_then(|h| h.text()).map(|t| t.trim().to_owned())
        };
        let base = xml.root_element().children().find(|n| n.tag_name().name() == "URLBase").and_then(|n| n.text());
        let base = base.map(str::trim).filter(|b| !b.is_empty()).unwrap_or(descripcion);
        let control = |que: &str| {
            xml.descendants()
                .filter(|n| n.tag_name().name() == "service")
                .find(|n| hijo(*n, "serviceType").is_some_and(|t| t.contains(que)))
                .and_then(|n| hijo(n, "controlURL"))
                .map(|u| absoluta(base, &u))
        };
        let nombre = xml.descendants().find(|n| n.tag_name().name() == "friendlyName").and_then(|n| n.text());
        Ok(Self {
            nombre: nombre.unwrap_or("Tele").trim().into(),
            transporte: control(":AVTransport:").ok_or("Este aparato no reproduce vídeo.")?,
            conexiones: control(":ConnectionManager:"),
            agente,
        })
    }

    /// Returns the answer's fields.
    fn pedir(&self, url: &str, servicio: &str, accion: &str, campos: &str) -> Resultado<Vec<(String, String)>> {
        let cuerpo = format!(
            "<?xml version=\"1.0\" encoding=\"utf-8\"?>\
             <s:Envelope xmlns:s=\"http://schemas.xmlsoap.org/soap/envelope/\" s:encodingStyle=\"http://schemas.xmlsoap.org/soap/encoding/\">\
             <s:Body><u:{accion} xmlns:u=\"{servicio}\">{campos}</u:{accion}></s:Body></s:Envelope>"
        );
        let mut r = self
            .agente
            .post(url)
            .header("Content-Type", "text/xml; charset=\"utf-8\"")
            .header("SOAPAction", format!("\"{servicio}#{accion}\""))
            .send(&cuerpo)
            .map_err(|e| contar("La tele no responde")(&e))?;
        let mut texto = String::new();
        let _ = r.body_mut().as_reader().take(1 << 20).read_to_string(&mut texto);
        let xml = roxmltree::Document::parse(texto.trim()).map_err(|e| contar("La tele no se explica bien")(&e))?;
        Ok(xml
            .descendants()
            .filter(|n| n.is_element() && n.children().all(|h| !h.is_element()))
            .map(|n| (n.tag_name().name().to_owned(), n.text().unwrap_or("").trim().to_owned()))
            .collect())
    }

    fn mover(&self, accion: &str, campos: &str) -> Resultado<Vec<(String, String)>> {
        self.pedir(&self.transporte, TRANSPORTE, accion, &format!("<InstanceID>0</InstanceID>{campos}"))
    }

    /// The name that this TV gives to the format we send.
    fn tipo(&self) -> String {
        let admitidos = self
            .conexiones
            .as_ref()
            .and_then(|u| self.pedir(u, CONEXIONES, "GetProtocolInfo", "").ok())
            .and_then(|c| campo(&c, "Sink"))
            .unwrap_or_default();
        ["video/vnd.dlna.mpeg-tts", "video/mpeg", "video/mp2t"]
            .into_iter()
            .find(|t| admitidos.contains(&format!("http-get:*:{t}:")))
            .unwrap_or("video/mpeg")
            .into()
    }

    fn poner(&self, servidor: &Servidor, tipo: &str, f: &Fuente, segmento: usize) -> Resultado<()> {
        let url = escapar(&servidor.continuo(segmento, tipo));
        let ficha = format!(
            "<DIDL-Lite xmlns=\"urn:schemas-upnp-org:metadata-1-0/DIDL-Lite/\" xmlns:dc=\"http://purl.org/dc/elements/1.1/\" xmlns:upnp=\"urn:schemas-upnp-org:metadata-1-0/upnp/\">\
             <item id=\"0\" parentID=\"-1\" restricted=\"1\"><dc:title>{}</dc:title><dc:creator>{}</dc:creator>\
             <upnp:class>object.item.videoItem</upnp:class><upnp:albumArtURI>{}</upnp:albumArtURI>\
             <res protocolInfo=\"http-get:*:{tipo}:{RASGOS}\">{url}</res></item></DIDL-Lite>",
            escapar(&f.titulo),
            escapar(&f.canal),
            escapar(&f.miniatura),
        );
        // Some TVs refuse a new video until the earlier one stops.
        let _ = self.mover("Stop", "");
        let r = self.mover(
            "SetAVTransportURI",
            &format!("<CurrentURI>{url}</CurrentURI><CurrentURIMetaData>{}</CurrentURIMetaData>", escapar(&ficha)),
        )?;
        if let Some(e) = campo(&r, "errorDescription").or(campo(&r, "errorCode")) {
            return Err(contar("La tele no acepta el vídeo")(&e));
        }
        self.mover("Play", "<Speed>1</Speed>").map(drop)
    }
}

fn campo(campos: &[(String, String)], cual: &str) -> Option<String> {
    campos.iter().find(|(n, _)| n == cual).map(|(_, v)| v.clone())
}

/// "1:02:03" or "1:02:03.500"
fn segundos(t: &str) -> Option<f64> {
    t.split(':').try_fold(0.0, |s, p| p.parse::<f64>().ok().map(|p| s * 60.0 + p))
}

pub(crate) fn atender(descripcion: &str, tele: &Tele, f: &Fuente, segundo: f64, p: &Puesto) -> Resultado<()> {
    if f.en_directo {
        return Err("Los directos solo se pueden enviar a teles con Google Cast.".into());
    }
    let aparato = Aparato::leer(descripcion)?;
    let servidor = Servidor::abrir(f, tele.direccion.ip())?;
    let tipo = aparato.tipo();
    // The TV counts from where the stream starts, not from the start of the video.
    let mut salto = 0.0;
    let mut empezo = false;
    let mut puesto = Instant::now();
    let mut colocar = |segundo: f64, salto: &mut f64, empezo: &mut bool| {
        let n = servidor.segmento_en(segundo);
        *salto = servidor.inicio(n);
        *empezo = false;
        puesto = Instant::now();
        p.cambiar(|e| {
            e.situacion = Situacion::Preparando;
            e.segundo = servidor.inicio(n);
        });
        aparato.poner(&servidor, &tipo, f, n).map(|()| puesto)
    };
    let mut desde = colocar(segundo, &mut salto, &mut empezo)?;
    let mut fallos = 0;
    loop {
        match p.ordenes.recv_timeout(Duration::from_millis(900)) {
            Ok(Orden::Seguir) => drop(aparato.mover("Play", "<Speed>1</Speed>")?),
            Ok(Orden::Pausar) => drop(aparato.mover("Pause", "")?),
            Ok(Orden::Ir(s)) => desde = colocar(s, &mut salto, &mut empezo)?,
            Err(RecvTimeoutError::Disconnected) => return Ok(()),
            Ok(Orden::Terminar) => {
                let _ = aparato.mover("Stop", "");
                return Ok(());
            }
            Err(RecvTimeoutError::Timeout) => {}
        }
        let situacion = match aparato.mover("GetTransportInfo", "") {
            Ok(r) => campo(&r, "CurrentTransportState").unwrap_or_default(),
            Err(e) => {
                fallos += 1;
                if fallos > 8 {
                    return Err(e);
                }
                continue;
            }
        };
        fallos = 0;
        match situacion.as_str() {
            "PLAYING" | "PAUSED_PLAYBACK" => {
                empezo = true;
                let en = aparato.mover("GetPositionInfo", "").ok().and_then(|r| segundos(&campo(&r, "RelTime")?));
                p.cambiar(|e| {
                    e.situacion =
                        if situacion == "PLAYING" { Situacion::Reproduciendo } else { Situacion::EnPausa };
                    if let Some(s) = en {
                        e.segundo = salto + s;
                    }
                });
            }
            "STOPPED" | "NO_MEDIA_PRESENT" if empezo => {
                let final_ = p.estado.lock().unwrap().segundo > f.duracion - 8.0;
                p.cambiar(|e| e.situacion = if final_ { Situacion::Terminado } else { Situacion::Detenido });
                return Ok(());
            }
            _ if !empezo && desde.elapsed() > Duration::from_secs(40) => {
                return Err("La tele no ha empezado a reproducir el vídeo.".into());
            }
            _ => {}
        }
    }
}
