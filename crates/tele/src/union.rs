//! Joins YouTube's separate picture and sound into segments that a TV can play.

use crate::fmp4::{self, Cabecera, Codec, Muestra};
use crate::ts::{Escritor, Imagen};
use crate::{Fuente, Resultado, contar};
use std::io::Read;
use std::sync::{Arc, Mutex};
use std::time::Duration;

struct Trozo {
    bytes: Vec<u8>,
    muestras: Vec<Muestra>,
}

struct Pista {
    url: String,
    cabecera: Cabecera,
    /// Last pieces: the sound ones do not match the picture ones and are used twice.
    recientes: Mutex<Vec<(usize, Arc<Trozo>)>>,
}

pub struct Union {
    agente: ureq::Agent,
    video: Pista,
    audio: Pista,
}

pub(crate) fn agente(nombre: &str) -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_connect(Some(Duration::from_secs(10)))
        .timeout_recv_response(Some(Duration::from_secs(15)))
        .timeout_recv_body(Some(Duration::from_secs(60)))
        .user_agent(nombre)
        .proxy(None)
        .build()
        .into()
}

fn bajar(agente: &ureq::Agent, url: &str, desde: u64, hasta: u64) -> Resultado<Vec<u8>> {
    let mut fallo = String::new();
    for intento in 0..3 {
        std::thread::sleep(Duration::from_millis(400 * intento));
        let r = agente.get(url).header("Range", format!("bytes={desde}-{}", hasta - 1)).call();
        match r {
            Ok(mut r) if r.status().as_u16() == 206 => {
                let mut datos = Vec::with_capacity((hasta - desde) as usize);
                match r.body_mut().as_reader().take(hasta - desde).read_to_end(&mut datos) {
                    Ok(_) => return Ok(datos),
                    Err(e) => fallo = e.to_string(),
                }
            }
            Ok(r) => fallo = format!("código {}", r.status()),
            Err(e) => fallo = e.to_string(),
        }
    }
    Err(contar("YouTube no entrega el vídeo")(&fallo))
}

impl Pista {
    fn abrir(agente: &ureq::Agent, url: &str) -> Resultado<Self> {
        let mut hasta = 128 << 10;
        loop {
            let d = bajar(agente, url, 0, hasta)?;
            if let Some(cabecera) = fmp4::cabecera(&d) {
                return Ok(Self { url: url.into(), cabecera, recientes: Mutex::default() });
            }
            if hasta >= 8 << 20 || (d.len() as u64) < hasta {
                return Err("El formato del vídeo no sirve para la tele.".into());
            }
            hasta *= 4;
        }
    }

    fn trozo(&self, agente: &ureq::Agent, i: usize) -> Resultado<Arc<Trozo>> {
        if let Some((_, t)) = self.recientes.lock().unwrap().iter().find(|(n, _)| *n == i) {
            return Ok(t.clone());
        }
        let r = &self.cabecera.tramos[i].bytes;
        let bytes = bajar(agente, &self.url, r.start, r.end)?;
        let muestras = self.cabecera.muestras(&bytes).ok_or("El vídeo ha llegado incompleto.")?;
        let t = Arc::new(Trozo { bytes, muestras });
        let mut recientes = self.recientes.lock().unwrap();
        recientes.push((i, t.clone()));
        if recientes.len() > 3 {
            recientes.remove(0);
        }
        Ok(t)
    }

    fn a_90k(&self, t: i64) -> i64 {
        (i128::from(t) * 90_000 / i128::from(self.cabecera.escala)) as i64
    }
}

impl Union {
    pub fn abrir(f: &Fuente) -> Resultado<Self> {
        let (Some(video), Some(audio)) = (&f.video, &f.audio) else {
            return Err("Este vídeo no tiene un formato que la tele acepte.".into());
        };
        let agente = agente(&f.agente);
        let (v, a) = std::thread::scope(|s| {
            let a = s.spawn(|| Pista::abrir(&agente, audio));
            (Pista::abrir(&agente, video), a.join().expect("sin fallos internos"))
        });
        let (video, audio) = (v?, a?);
        match (&video.cabecera.codec, &audio.cabecera.codec) {
            (Codec::H264 { .. }, Codec::Aac { .. }) if !video.cabecera.tramos.is_empty() => {
                Ok(Self { agente, video, audio })
            }
            _ => Err("Este vídeo no tiene un formato que la tele acepte.".into()),
        }
    }

    pub fn cuantos(&self) -> usize {
        self.video.cabecera.tramos.len()
    }

    /// Start of a segment, in seconds.
    pub fn inicio(&self, i: usize) -> f64 {
        let c = &self.video.cabecera;
        (c.tramos[i].inicio - c.tramos[0].inicio) as f64 / c.escala as f64
    }

    pub fn duracion(&self, i: usize) -> f64 {
        self.video.cabecera.tramos[i].duracion as f64 / self.video.cabecera.escala as f64
    }

    /// Segment that holds the given second.
    pub fn segmento_en(&self, segundo: f64) -> usize {
        (0..self.cuantos()).rev().find(|i| self.inicio(*i) <= segundo).unwrap_or(0)
    }

    pub fn lista(&self) -> String {
        use std::fmt::Write;
        let mayor = (0..self.cuantos()).map(|i| self.duracion(i)).fold(1.0, f64::max).ceil();
        let mut t = format!("#EXTM3U\n#EXT-X-VERSION:3\n#EXT-X-PLAYLIST-TYPE:VOD\n#EXT-X-TARGETDURATION:{mayor}\n");
        for i in 0..self.cuantos() {
            let _ = write!(t, "#EXTINF:{:.5},\n{i}.ts\n", self.duracion(i));
        }
        t + "#EXT-X-ENDLIST\n"
    }

    pub fn segmento(&self, i: usize) -> Resultado<Vec<u8>> {
        let (Codec::H264 { parametros, largo }, &Codec::Aac { perfil, frecuencia, canales }) =
            (&self.video.cabecera.codec, &self.audio.cabecera.codec)
        else {
            unreachable!("comprobado al abrir")
        };
        // The sound of a segment is the one that starts while its picture is on.
        let limite = |i: usize| self.video.a_90k(self.video.cabecera.tramos[i].inicio);
        let desde = if i == 0 { i64::MIN } else { limite(i) };
        let hasta = if i + 1 == self.cuantos() { i64::MAX } else { limite(i + 1) };
        let de_audio: Vec<usize> = (0..self.audio.cabecera.tramos.len())
            .filter(|n| {
                let t = &self.audio.cabecera.tramos[*n];
                let margen = self.audio.cabecera.escala / 5;
                self.audio.a_90k(t.inicio - margen) < hasta && self.audio.a_90k(t.inicio + t.duracion + margen) > desde
            })
            .collect();
        let (v, trozos) = std::thread::scope(|s| {
            let a = s.spawn(|| de_audio.iter().map(|n| self.audio.trozo(&self.agente, *n)).collect::<Resultado<Vec<_>>>());
            (self.video.trozo(&self.agente, i), a.join().expect("sin fallos internos"))
        });
        let (v, trozos) = (v?, trozos?);

        let mut sonidos: Vec<(i64, &[u8])> = Vec::new();
        for t in &trozos {
            for m in &t.muestras {
                let cuando = self.audio.a_90k(m.mostrar);
                if cuando >= desde && cuando < hasta {
                    sonidos.push((cuando, &t.bytes[m.datos.clone()]));
                }
            }
        }

        let mut e = Escritor::nuevo(v.bytes.len() + sonidos.iter().map(|s| s.1.len() + 40).sum::<usize>());
        let (total, mut escritas, mut puestos) = (v.muestras.len(), 0, 0);
        let mut datos = Vec::new();
        let sonar = |e: &mut Escritor, n: usize| {
            let (cuando, cuadro) = sonidos[n];
            let mut adts = Vec::with_capacity(cuadro.len() + 7);
            let l = cuadro.len() + 7;
            adts.extend([
                0xff,
                0xf1,
                perfil << 6 | frecuencia << 2 | canales >> 2,
                canales << 6 | (l >> 11) as u8 & 3,
                (l >> 3) as u8,
                (l as u8) << 5 | 0x1f,
                0xfc,
            ]);
            adts.extend(cuadro);
            e.sonido(cuando, &adts, n + 1 == sonidos.len());
        };
        for (n, m) in v.muestras.iter().enumerate() {
            while escritas < 16 && n * 16 >= escritas * total {
                e.tablas();
                escritas += 1;
            }
            let decodificar = self.video.a_90k(m.decodificar);
            while puestos < sonidos.len() && sonidos[puestos].0 <= decodificar {
                sonar(&mut e, puestos);
                puestos += 1;
            }
            datos.clear();
            datos.extend([0, 0, 0, 1, 9, 0xf0]);
            if m.clave {
                datos.extend(parametros);
            }
            con_marcas(&v.bytes[m.datos.clone()], *largo, &mut datos).ok_or("El vídeo ha llegado incompleto.")?;
            let imagen =
                Imagen { decodificar, mostrar: self.video.a_90k(m.mostrar), clave: m.clave, datos: &datos };
            e.imagen(&imagen, n + 1 == total);
        }
        (puestos..sonidos.len()).for_each(|n| sonar(&mut e, n));
        (escritas..16).for_each(|_| e.tablas());
        Ok(e.terminar())
    }
}

/// MP4 puts the length before each unit; a transport stream, a start code.
fn con_marcas(mut d: &[u8], largo: usize, salida: &mut Vec<u8>) -> Option<()> {
    while !d.is_empty() {
        let (cabeza, resto) = d.split_at_checked(largo)?;
        let n = cabeza.iter().fold(0usize, |n, b| n << 8 | usize::from(*b));
        let (unidad, resto) = resto.split_at_checked(n)?;
        // Type 9 is the delimiter, which has already been written.
        if unidad.first().is_some_and(|b| b & 31 != 9) {
            salida.extend([0, 0, 1]);
            salida.extend(unidad);
        }
        d = resto;
    }
    Some(())
}
