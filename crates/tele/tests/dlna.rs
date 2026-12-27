mod comun;

use butaca_tele::{Mando, Orden, Protocolo, Situacion, Tele, reproducir};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[derive(Default)]
struct Falsa {
    acciones: Vec<String>,
    uri: String,
    ficha: String,
    estado: &'static str,
}

fn tele(falsa: &Arc<Mutex<Falsa>>) -> Tele {
    let f = falsa.clone();
    let base = comun::servir(move |p| {
        if p.ruta == "/ficha.xml" {
            return (200, br#"<?xml version="1.0"?><root xmlns="urn:schemas-upnp-org:device-1-0"><device><friendlyName>[LG] webOS</friendlyName><serviceList>
                <service><serviceType>urn:schemas-upnp-org:service:ConnectionManager:1</serviceType><controlURL>/cm</controlURL></service>
                <service><serviceType>urn:schemas-upnp-org:service:AVTransport:1</serviceType><controlURL>av/control</controlURL></service>
                </serviceList></device></root>"#.to_vec());
        }
        let accion = p.cabecera("soapaction").trim_matches('"').split('#').nth(1).unwrap().to_owned();
        let xml = roxmltree::Document::parse(&p.cuerpo).unwrap();
        let valor = |n: &str| xml.descendants().find(|h| h.tag_name().name() == n).and_then(|h| h.text()).unwrap_or("").to_owned();
        let mut f = f.lock().unwrap();
        let campos = match (p.ruta.as_str(), accion.as_str()) {
            ("/cm", "GetProtocolInfo") => "<Source></Source><Sink>http-get:*:audio/mpeg:*,http-get:*:video/mp2t:*</Sink>".into(),
            ("/av/control", "SetAVTransportURI") => {
                f.uri = valor("CurrentURI");
                f.ficha = valor("CurrentURIMetaData");
                String::new()
            }
            ("/av/control", "Play") => { f.estado = "PLAYING"; String::new() }
            ("/av/control", "Pause") => { f.estado = "PAUSED_PLAYBACK"; String::new() }
            ("/av/control", "Stop") => { f.estado = "STOPPED"; String::new() }
            ("/av/control", "GetTransportInfo") => format!("<CurrentTransportState>{}</CurrentTransportState>", f.estado),
            ("/av/control", "GetPositionInfo") => "<RelTime>0:00:01.500</RelTime>".into(),
            otra => panic!("{otra:?}"),
        };
        if !accion.starts_with("Get") {
            f.acciones.push(accion.clone());
        }
        (200, format!(r#"<s:Envelope xmlns:s="http://schemas.xmlsoap.org/soap/envelope/"><s:Body><u:{accion}Response xmlns:u="x">{campos}</u:{accion}Response></s:Body></s:Envelope>"#).into_bytes())
    });
    Tele {
        nombre: "LG".into(),
        direccion: base.strip_prefix("http://").unwrap().parse().unwrap(),
        protocolo: Protocolo::Dlna(format!("{base}/ficha.xml")),
    }
}

fn esperar(m: &Mando, que: impl Fn(&butaca_tele::Estado) -> bool) {
    let limite = Instant::now() + Duration::from_secs(15);
    while !que(&m.estado()) {
        assert!(Instant::now() < limite, "{:?}", m.estado());
        std::thread::sleep(Duration::from_millis(30));
    }
}

#[test]
fn una_tele_dlna() {
    let falsa = Arc::new(Mutex::new(Falsa::default()));
    let m = reproducir(&tele(&falsa), comun::fuente(), 5.0);
    esperar(&m, |e| e.situacion == Situacion::Reproduciendo);
    // It starts at the segment that holds second 5, which begins at 4.
    assert!((m.estado().segundo - 5.5).abs() < 0.01, "{:?}", m.estado());
    {
        let f = falsa.lock().unwrap();
        assert_eq!(f.acciones, ["Stop", "SetAVTransportURI", "Play"]);
        assert!(f.uri.ends_with("/todo-2.ts"));
        let ficha = roxmltree::Document::parse(&f.ficha).unwrap();
        let titulo = ficha.descendants().find(|n| n.tag_name().name() == "title").unwrap();
        assert_eq!(titulo.text(), Some("Prueba <1> & «dos»"));
        assert!(f.ficha.contains("http-get:*:video/mp2t:"), "el nombre que la tele da al formato");
        let r = ureq::get(&f.uri).call().unwrap();
        assert_eq!(r.headers()["content-type"], "video/mp2t");
    }
    m.ordenar(Orden::Pausar);
    esperar(&m, |e| e.situacion == Situacion::EnPausa);
    m.ordenar(Orden::Ir(10.0));
    esperar(&m, |e| e.situacion == Situacion::Reproduciendo && e.segundo > 9.0);
    assert!(falsa.lock().unwrap().uri.ends_with("/todo-5.ts"));
    falsa.lock().unwrap().estado = "STOPPED";
    esperar(&m, |e| e.situacion == Situacion::Terminado);
}
