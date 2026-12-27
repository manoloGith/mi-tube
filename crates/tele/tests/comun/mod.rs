#![allow(dead_code)]

use butaca_tele::Fuente;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::sync::Arc;

pub struct Peticion {
    pub metodo: String,
    pub ruta: String,
    pub cabeceras: Vec<(String, String)>,
    pub cuerpo: String,
}

impl Peticion {
    pub fn cabecera(&self, cual: &str) -> &str {
        self.cabeceras.iter().find(|(c, _)| c == cual).map_or("", |(_, v)| v)
    }
}

/// Web server for tests. Returns its address.
pub fn servir(f: impl Fn(&Peticion) -> (u16, Vec<u8>) + Send + Sync + 'static) -> String {
    let oyente = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", oyente.local_addr().unwrap());
    let f = Arc::new(f);
    std::thread::spawn(move || {
        for c in oyente.incoming().flatten() {
            let f = f.clone();
            std::thread::spawn(move || {
                let mut salida = c.try_clone().unwrap();
                let mut entrada = BufReader::new(c);
                let mut linea = String::new();
                entrada.read_line(&mut linea).unwrap();
                let mut partes = linea.split_whitespace().map(str::to_owned);
                let (metodo, ruta) = (partes.next().unwrap_or_default(), partes.next().unwrap_or_default());
                let mut cabeceras = Vec::new();
                loop {
                    let mut linea = String::new();
                    entrada.read_line(&mut linea).unwrap();
                    let Some((c, v)) = linea.trim().split_once(':') else { break };
                    cabeceras.push((c.to_lowercase(), v.trim().to_owned()));
                }
                let mut p = Peticion { metodo, ruta, cabeceras, cuerpo: String::new() };
                let largo = p.cabecera("content-length").parse().unwrap_or(0);
                entrada.take(largo).read_to_string(&mut p.cuerpo).unwrap();
                let (estado, datos) = f(&p);
                let _ = write!(salida, "HTTP/1.1 {estado} X\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", datos.len());
                let _ = salida.write_all(&datos);
            });
        }
    });
    base
}

/// Serves pieces of files, as YouTube does.
pub fn archivos(lista: Vec<(&'static str, Vec<u8>)>) -> String {
    servir(move |p| {
        let d = &lista.iter().find(|(n, _)| p.ruta == format!("/{n}")).unwrap().1;
        let (a, b) = p.cabecera("range").strip_prefix("bytes=").unwrap().split_once('-').unwrap();
        let (a, b) = (a.parse::<usize>().unwrap(), b.parse::<usize>().unwrap() + 1);
        (206, d[a..b.min(d.len())].to_vec())
    })
}

pub fn fuente() -> Fuente {
    let base = archivos(vec![
        ("imagen", include_bytes!("../datos/imagen.mp4").to_vec()),
        ("sonido", include_bytes!("../datos/sonido.mp4").to_vec()),
    ]);
    Fuente {
        titulo: "Prueba <1> & «dos»".into(),
        canal: "Canal".into(),
        agente: "prueba".into(),
        duracion: 11.0,
        video: Some(format!("{base}/imagen")),
        audio: Some(format!("{base}/sonido")),
        ..Default::default()
    }
}
