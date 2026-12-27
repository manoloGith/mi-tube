mod comun;

use butaca_tele::{Servidor, Union};
use std::io::Read;

struct Paquete {
    pid: u16,
    inicio: bool,
    cuenta: u8,
    datos: Vec<u8>,
}

fn paquetes(ts: &[u8]) -> Vec<Paquete> {
    assert_eq!(ts.len() % 188, 0);
    ts.chunks(188)
        .map(|p| {
            assert_eq!(p[0], 0x47);
            let adaptacion = if p[3] & 0x20 != 0 { 1 + p[4] as usize } else { 0 };
            assert!(p[3] & 0x10 != 0 && adaptacion < 184);
            Paquete {
                pid: u16::from(p[1] & 0x1f) << 8 | u16::from(p[2]),
                inicio: p[1] & 0x40 != 0,
                cuenta: p[3] & 15,
                datos: p[4 + adaptacion..].to_vec(),
            }
        })
        .collect()
}

fn mostrar(pes: &[u8]) -> i64 {
    let b = |i: usize| i64::from(pes[9 + i]);
    (b(0) >> 1 & 7) << 30 | b(1) << 22 | (b(2) >> 1) << 15 | b(3) << 7 | b(4) >> 1
}

#[test]
fn segmentos_que_encajan() {
    let u = Union::abrir(&comun::fuente()).unwrap();
    assert_eq!(u.cuantos(), 6);
    assert_eq!((u.segmento_en(0.0), u.segmento_en(3.9), u.segmento_en(4.0), u.segmento_en(99.0)), (0, 1, 2, 5));
    assert!((0..6).all(|i| (u.inicio(i) - 2.0 * i as f64).abs() < 1e-6));
    assert_eq!(u.lista().matches("#EXTINF:").count(), 6);

    let mut cuentas = [0u8; 0x1001];
    let (mut imagenes, mut sonidos) = (Vec::new(), Vec::new());
    for i in 0..6 {
        let ts = paquetes(&u.segmento(i).unwrap());
        assert_eq!((ts[0].pid, ts[1].pid), (0, 0x1000), "las tablas van primero");
        for p in &ts {
            let c = &mut cuentas[p.pid as usize];
            assert_eq!(p.cuenta, *c, "sin saltos entre segmentos, pista {:x}", p.pid);
            *c = (*c + 1) & 15;
            match (p.inicio, p.pid) {
                (true, 0x100) => imagenes.push(mostrar(&p.datos)),
                (true, 0x101) => sonidos.push(mostrar(&p.datos)),
                _ => {}
            }
        }
    }
    assert_eq!(cuentas, [0; 0x1001]);
    imagenes.sort();
    assert_eq!(imagenes.len(), 11 * 25);
    assert!(imagenes.windows(2).all(|p| p[1] - p[0] == 3600), "una imagen cada 40 ms, sin faltas");
    assert!(sonidos.windows(2).all(|p| (2089..=2090).contains(&(p[1] - p[0]))), "sonido continuo");
    // The sample starts 80 ms late, as ffmpeg leaves it.
    assert_eq!(imagenes[0], 90_000 + 7_200);
    assert!((sonidos[0] - 90_000).abs() <= 2_100);
}

#[test]
fn servidor_para_la_tele() {
    let s = Servidor::abrir(&comun::fuente(), [127, 0, 0, 1].into()).unwrap();
    let leer = |url: &str| {
        let mut d = Vec::new();
        ureq::get(url).call().unwrap().body_mut().as_reader().read_to_end(&mut d).unwrap();
        d
    };
    let lista = s.lista();
    let texto = String::from_utf8(leer(&lista)).unwrap();
    let base = lista.strip_suffix("lista.m3u8").unwrap();
    let trozos: Vec<u8> =
        texto.lines().filter(|l| !l.starts_with('#')).flat_map(|l| leer(&format!("{base}{l}"))).collect();
    assert!(leer(&s.continuo(0, "video/mpeg")) == trozos, "el flujo continuo es la suma de los trozos");
    let sin_clave = lista.rsplitn(3, '/').last().unwrap();
    assert!(ureq::get(format!("{sin_clave}/otra/lista.m3u8")).call().is_err());
    if let Ok(carpeta) = std::env::var("BUTACA_GUARDAR") {
        std::fs::write(format!("{carpeta}/union.ts"), trozos).unwrap();
    }
}

#[test]
fn directo_traducido() {
    let base = comun::servir(|p| match p.ruta.as_str() {
        "/a/principal.m3u8?x=1" => {
            (200, b"#EXTM3U\n#EXT-X-MEDIA:TYPE=AUDIO,URI=\"/b/audio.m3u8\",NAME=\"es\"\nvideo.m3u8\n".to_vec())
        }
        "/a/video.m3u8" => (200, b"#EXTM3U\n#EXTINF:5,\n1.ts\n".to_vec()),
        "/a/1.ts" => (200, b"TROZO".to_vec()),
        "/b/audio.m3u8" => (200, b"#EXTM3U\n".to_vec()),
        _ => (404, vec![]),
    });
    let f = butaca_tele::Fuente { en_directo: true, hls: Some(format!("{base}/a/principal.m3u8?x=1")), ..Default::default() };
    let s = Servidor::abrir(&f, [127, 0, 0, 1].into()).unwrap();
    let sitio = s.lista().splitn(4, '/').take(3).collect::<Vec<_>>().join("/");
    let leer = |u: &str| ureq::get(u).call().unwrap().body_mut().read_to_string().unwrap();
    let principal = leer(&s.lista());
    assert!(!principal.contains(&base) && principal.contains(",NAME=\"es\""), "{principal}");
    let video = leer(&format!("{sitio}{}", principal.lines().last().unwrap()));
    assert_eq!(leer(&format!("{sitio}{}", video.lines().last().unwrap())), "TROZO");
}
