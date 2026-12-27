//! Finds the TVs of the network: Google Cast by mDNS, the rest by SSDP.

use crate::{Protocolo, Tele};
use std::collections::BTreeMap;
use std::net::{IpAddr, SocketAddr, UdpSocket};
use std::time::{Duration, Instant};

const ESPERA: Duration = Duration::from_secs(4);

/// Takes about four seconds.
pub fn teles() -> Vec<Tele> {
    let (mut teles, otras) = std::thread::scope(|s| {
        let dlna = s.spawn(por_dlna);
        (por_cast(), dlna.join().unwrap_or_default())
    });
    // A TV that offers both is used through Cast, which lets it seek.
    for t in otras {
        if !teles.iter().any(|o| o.direccion.ip() == t.direccion.ip()) {
            teles.push(t);
        }
    }
    teles.sort_by_key(|a| a.nombre.to_lowercase());
    teles
}

fn preguntar(destino: &str, pregunta: &[u8], mut leer: impl FnMut(&[u8], SocketAddr)) {
    let Ok(s) = UdpSocket::bind("0.0.0.0:0") else { return };
    let _ = s.set_read_timeout(Some(Duration::from_millis(250)));
    let empezado = Instant::now();
    let mut envios = 0;
    let mut datos = [0; 9000];
    while empezado.elapsed() < ESPERA {
        // Multicast gets lost easily on wifi.
        if empezado.elapsed() >= Duration::from_millis(900) * envios && envios < 3 {
            let _ = s.send_to(pregunta, destino);
            envios += 1;
        }
        if let Ok((n, quien)) = s.recv_from(&mut datos) {
            leer(&datos[..n], quien);
        }
    }
}

// ---- Google Cast ----

fn por_cast() -> Vec<Tele> {
    // One question: PTR for _googlecast._tcp.local, with the answer sent straight to us.
    let mut pregunta = vec![0, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0];
    for parte in ["_googlecast", "_tcp", "local"] {
        pregunta.push(parte.len() as u8);
        pregunta.extend(parte.bytes());
    }
    pregunta.extend([0, 0, 12, 0x80, 1]);
    let mut teles: BTreeMap<IpAddr, Tele> = BTreeMap::new();
    preguntar("224.0.0.251:5353", &pregunta, |d, quien| {
        if let Some(t) = leer_mdns(d, quien.ip()) {
            teles.insert(quien.ip(), t);
        }
    });
    teles.into_values().collect()
}

fn leer_mdns(d: &[u8], ip: IpAddr) -> Option<Tele> {
    let n16 = |i: usize| Some(usize::from(*d.get(i)?) << 8 | usize::from(*d.get(i + 1)?));
    let mut en = 12;
    for _ in 0..n16(4)? {
        en = tras_nombre(d, en)? + 4;
    }
    let (mut puerto, mut nombre, mut es_cast) = (8009, None, false);
    for _ in 0..n16(6)? + n16(8)? + n16(10)? {
        let suyo = en;
        en = tras_nombre(d, en)?;
        let (tipo, largo) = (n16(en)?, n16(en + 8)?);
        let datos = d.get(en + 10..en + 10 + largo)?;
        es_cast |= tipo == 12 && nombre_en(d, suyo).starts_with("_googlecast.");
        if tipo == 33 {
            puerto = n16(en + 14)? as u16;
        }
        if tipo == 16 {
            let mut resto = datos;
            while let Some((n, r)) = resto.split_first() {
                let (campo, r) = r.split_at_checked(usize::from(*n))?;
                let campo = String::from_utf8_lossy(campo);
                match campo.split_once('=') {
                    Some(("fn", v)) => nombre = Some(v.to_owned()),
                    // Bit 0: it has a screen. Speakers do not.
                    Some(("ca", v)) if v.parse::<u32>().is_ok_and(|c| c & 1 == 0) => return None,
                    _ => {}
                }
                resto = r;
            }
        }
        en += 10 + largo;
    }
    es_cast.then(|| Tele {
        nombre: nombre.unwrap_or_else(|| format!("Google Cast ({ip})")),
        direccion: (ip, puerto).into(),
        protocolo: Protocolo::Cast,
    })
}

fn tras_nombre(d: &[u8], mut en: usize) -> Option<usize> {
    loop {
        match *d.get(en)? {
            0 => return Some(en + 1),
            n if n >= 0xc0 => return Some(en + 2),
            n => en += 1 + usize::from(n),
        }
    }
}

fn nombre_en(d: &[u8], mut en: usize) -> String {
    let mut t = String::new();
    for _ in 0..32 {
        match d.get(en).copied() {
            Some(n) if n >= 0xc0 => {
                en = usize::from(n & 0x3f) << 8 | usize::from(d.get(en + 1).copied().unwrap_or(0));
            }
            Some(n) if n > 0 => {
                let fin = en + 1 + usize::from(n);
                t += &String::from_utf8_lossy(d.get(en + 1..fin).unwrap_or(&[]));
                t.push('.');
                en = fin;
            }
            _ => break,
        }
    }
    t
}

// ---- DLNA ----

fn por_dlna() -> Vec<Tele> {
    let pregunta = "M-SEARCH * HTTP/1.1\r\nHOST: 239.255.255.250:1900\r\nMAN: \"ssdp:discover\"\r\nMX: 2\r\n\
                    ST: urn:schemas-upnp-org:device:MediaRenderer:1\r\n\r\n";
    let mut vistas: BTreeMap<String, SocketAddr> = BTreeMap::new();
    preguntar("239.255.255.250:1900", pregunta.as_bytes(), |d, quien| {
        let texto = String::from_utf8_lossy(d);
        let direccion = texto.lines().find_map(|l| {
            let (clave, valor) = l.split_once(':')?;
            clave.trim().eq_ignore_ascii_case("location").then(|| valor.trim().to_owned())
        });
        // The description has to come from whoever answers, not from somewhere else.
        if let Some(u) = direccion.filter(|u| u.starts_with(&format!("http://{}", quien.ip()))) {
            vistas.insert(u, quien);
        }
    });
    vistas
        .into_iter()
        .filter_map(|(u, quien)| {
            let nombre = crate::dlna::nombre(&u)?;
            Some(Tele { nombre, direccion: quien, protocolo: Protocolo::Dlna(u) })
        })
        .collect()
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn respuesta(ca: &str) -> Vec<u8> {
        let mut d = vec![0, 0, 0x84, 0, 0, 0, 0, 1, 0, 0, 0, 2];
        d.extend(b"\x0b_googlecast\x04_tcp\x05local\0"); // en 12
        d.extend([0, 12, 0, 1, 0, 0, 0, 120, 0, 7]);
        d.extend(b"\x04Tele\xc0\x0c"); // en 48
        d.extend([0xc0, 50, 0, 33, 0, 1, 0, 0, 0, 120, 0, 8, 0, 0, 0, 0, 0x1f, 0x49, 0xc0, 12]);
        let txt = format!("\x04{ca}\x12fn=Tele del salón");
        d.extend([0xc0, 50, 0, 16, 0, 1, 0, 0, 0, 120, 0, txt.len() as u8]);
        d.extend(txt.bytes());
        d
    }

    #[test]
    fn respuesta_de_cast() {
        let ip: IpAddr = [192, 168, 1, 40].into();
        let t = leer_mdns(&respuesta("ca=5"), ip).unwrap();
        assert_eq!((t.nombre.as_str(), t.direccion), ("Tele del salón", (ip, 8009).into()));
        assert_eq!(leer_mdns(&respuesta("ca=4"), ip), None, "un altavoz no es una tele");
        for n in 0..respuesta("ca=5").len() {
            leer_mdns(&respuesta("ca=5")[..n], ip);
        }
    }
}
