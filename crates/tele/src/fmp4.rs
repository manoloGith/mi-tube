//! Just enough of fragmented MP4 to take YouTube's streams apart.

use std::ops::Range;

#[derive(Clone, Debug, PartialEq)]
pub enum Codec {
    /// Parameter sets, already with start codes, and bytes that hold each unit's length.
    H264 { parametros: Vec<u8>, largo: usize },
    /// ADTS profile, frequency index and channels.
    Aac { perfil: u8, frecuencia: u8, canales: u8 },
}

/// A piece of the file that can be played on its own. Times in units of `Cabecera::escala`.
#[derive(Clone, Debug, PartialEq)]
pub struct Tramo {
    pub bytes: Range<u64>,
    pub inicio: i64,
    pub duracion: i64,
}

#[derive(Clone, Debug)]
pub struct Cabecera {
    pub codec: Codec,
    pub escala: i64,
    /// Time of the media that is shown at second zero.
    pub ajuste: i64,
    pub tramos: Vec<Tramo>,
    defecto: Defecto,
}

#[derive(Clone, Copy, Debug, Default)]
struct Defecto {
    duracion: u32,
    largo: u32,
    marcas: u32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Muestra {
    pub decodificar: i64,
    pub mostrar: i64,
    pub clave: bool,
    pub datos: Range<usize>,
}

/// Reads big-endian numbers and stops with `None` at the end of the data.
struct Lector<'a>(&'a [u8]);

impl<'a> Lector<'a> {
    fn saltar(&mut self, n: usize) -> Option<&'a [u8]> {
        let (a, b) = self.0.split_at_checked(n)?;
        self.0 = b;
        Some(a)
    }
    fn n(&mut self, bytes: usize) -> Option<u64> {
        Some(self.saltar(bytes)?.iter().fold(0, |n, b| n << 8 | u64::from(*b)))
    }
    fn u32(&mut self) -> Option<u32> {
        self.n(4).map(|n| n as u32)
    }
}

/// Boxes at one level: type, position of the box and its contents.
fn cajas(d: &[u8]) -> impl Iterator<Item = ([u8; 4], usize, &[u8])> {
    let mut en = 0;
    std::iter::from_fn(move || {
        let resto = d.get(en..)?;
        let mut l = Lector(resto);
        let (corto, tipo) = (l.u32()? as usize, l.saltar(4)?);
        let (largo, cabecera) = if corto == 1 { (l.n(8)? as usize, 16) } else { (corto, 8) };
        let cuerpo = resto.get(cabecera..largo)?;
        let caja = (tipo.try_into().ok()?, en, cuerpo);
        en += largo;
        Some(caja)
    })
}

fn caja<'a>(d: &'a [u8], camino: &[&[u8; 4]]) -> Option<&'a [u8]> {
    camino.iter().try_fold(d, |d, tipo| cajas(d).find(|(t, ..)| t == *tipo).map(|(.., c)| c))
}

/// `None` if `d`, the start of the file, does not reach the end of the index yet.
pub fn cabecera(d: &[u8]) -> Option<Cabecera> {
    let moov = caja(d, &[b"moov"])?;
    let (_, en, sidx) = cajas(d).find(|(t, ..)| t == b"sidx")?;
    let fin = (en + 8 + sidx.len()) as u64;

    let trak = caja(moov, &[b"trak"])?;
    let mut mdhd = Lector(caja(trak, &[b"mdia", b"mdhd"])?);
    let version = mdhd.u32()? >> 24;
    mdhd.saltar(if version == 1 { 16 } else { 8 })?;
    let escala = i64::from(mdhd.u32()?);

    let mut ajuste = 0;
    if let Some(elst) = caja(trak, &[b"edts", b"elst"]) {
        let mut l = Lector(elst);
        let ancho = if l.u32()? >> 24 == 1 { 8 } else { 4 };
        for _ in 0..l.u32()? {
            l.saltar(ancho)?;
            let tiempo = l.n(ancho)?;
            l.saltar(4)?;
            // All ones means an empty edit.
            if tiempo != u64::MAX >> (64 - ancho * 8) {
                ajuste = tiempo as i64;
                break;
            }
        }
    }

    let stsd = caja(trak, &[b"mdia", b"minf", b"stbl", b"stsd"])?;
    let codec = cajas(stsd.get(8..)?).find_map(|(tipo, _, c)| match &tipo {
        b"avc1" | b"avc3" => h264(caja(c.get(78..)?, &[b"avcC"])?),
        b"mp4a" => aac(caja(c.get(28..)?, &[b"esds"])?),
        _ => None,
    })?;

    let mut trex = Lector(caja(moov, &[b"mvex", b"trex"])?);
    trex.saltar(12)?;
    let defecto = Defecto { duracion: trex.u32()?, largo: trex.u32()?, marcas: trex.u32()? };

    Some(Cabecera { codec, escala, ajuste, tramos: indice(sidx, fin, escala)?, defecto })
}

fn indice(sidx: &[u8], fin: u64, escala: i64) -> Option<Vec<Tramo>> {
    let mut l = Lector(sidx);
    let ancho = if l.u32()? >> 24 == 0 { 4 } else { 8 };
    l.saltar(4)?;
    let propia = i64::from(l.u32()?).max(1);
    let mut tiempo = l.n(ancho)? as i64;
    let mut en = fin + l.n(ancho)?;
    l.saltar(2)?;
    let cuantos = l.n(2)?;
    let mut tramos = Vec::with_capacity(cuantos as usize);
    for _ in 0..cuantos {
        let largo = u64::from(l.u32()? & 0x7fff_ffff);
        let duracion = i64::from(l.u32()?);
        l.saltar(4)?;
        let en_escala = |t: i64| (i128::from(t) * i128::from(escala) / i128::from(propia)) as i64;
        let (a, b) = (en_escala(tiempo), en_escala(tiempo + duracion));
        tramos.push(Tramo { bytes: en..en + largo, inicio: a, duracion: b - a });
        tiempo += duracion;
        en += largo;
    }
    Some(tramos)
}

fn h264(c: &[u8]) -> Option<Codec> {
    let mut l = Lector(c);
    l.saltar(4)?;
    let largo = (l.n(1)? & 3) as usize + 1;
    let mut parametros = Vec::new();
    for mascara in [0x1f, 0xff] {
        for _ in 0..l.n(1)? & mascara {
            let n = l.n(2)? as usize;
            parametros.extend([0, 0, 0, 1]);
            parametros.extend(l.saltar(n)?);
        }
    }
    Some(Codec::H264 { parametros, largo })
}

fn aac(c: &[u8]) -> Option<Codec> {
    // Descriptors nest: 3 (stream) holds 4 (decoder), which holds 5 (its configuration).
    let mut l = Lector(c.get(4..)?);
    loop {
        let etiqueta = l.n(1)?;
        let mut largo = 0;
        loop {
            let b = l.n(1)?;
            largo = largo << 7 | (b & 0x7f) as usize;
            if b & 0x80 == 0 {
                break;
            }
        }
        match etiqueta {
            3 => {
                l.saltar(3)?;
            }
            4 => {
                l.saltar(13)?;
            }
            5 => {
                let d = l.saltar(largo)?;
                let bits = u16::from_be_bytes([*d.first()?, *d.get(1)?]);
                let (tipo, frecuencia, canales) =
                    ((bits >> 11) as u8, (bits >> 7 & 15) as u8, (bits >> 3 & 15) as u8);
                // Over types 1 to 4 there are extensions that a decoder finds by itself.
                let perfil = if (1..=4).contains(&tipo) { tipo - 1 } else { 1 };
                return (frecuencia < 13).then_some(Codec::Aac { perfil, frecuencia, canales });
            }
            _ => {
                l.saltar(largo)?;
            }
        }
    }
}

impl Cabecera {
    /// Samples of one piece. Positions refer to `d`.
    pub fn muestras(&self, d: &[u8]) -> Option<Vec<Muestra>> {
        let mut todas = Vec::new();
        for (_, base, moof) in cajas(d).filter(|(t, ..)| t == b"moof") {
            let traf = caja(moof, &[b"traf"])?;
            let mut l = Lector(caja(traf, &[b"tfhd"])?);
            let marcas = l.u32()?;
            l.saltar(4)?;
            let mut defecto = self.defecto;
            if marcas & 1 != 0 {
                l.saltar(8)?;
            }
            if marcas & 2 != 0 {
                l.saltar(4)?;
            }
            for (bit, campo) in [(8, &mut defecto.duracion), (16, &mut defecto.largo), (32, &mut defecto.marcas)] {
                if marcas & bit != 0 {
                    *campo = l.u32()?;
                }
            }
            let mut l = Lector(caja(traf, &[b"tfdt"])?);
            let ancho = if l.u32()? >> 24 == 1 { 8 } else { 4 };
            let mut tiempo = l.n(ancho)? as i64;
            let mut en = base;
            for (_, _, trun) in cajas(traf).filter(|(t, ..)| t == b"trun") {
                let mut l = Lector(trun);
                let marcas = l.u32()?;
                let cuantas = l.u32()?;
                if marcas & 1 != 0 {
                    en = base.checked_add_signed(l.u32()? as i32 as isize)?;
                }
                let primera = if marcas & 4 != 0 { Some(l.u32()?) } else { None };
                for i in 0..cuantas {
                    let mut leer = |bit: u32, si_no: u32| if marcas & bit != 0 { l.u32() } else { Some(si_no) };
                    let duracion = leer(0x100, defecto.duracion)?;
                    let largo = leer(0x200, defecto.largo)? as usize;
                    let propias = leer(0x400, primera.filter(|_| i == 0).unwrap_or(defecto.marcas))?;
                    let desfase = i64::from(leer(0x800, 0)? as i32);
                    d.get(en..en + largo)?;
                    todas.push(Muestra {
                        decodificar: tiempo - self.ajuste,
                        mostrar: tiempo - self.ajuste + desfase,
                        clave: propias & 0x0001_0000 == 0,
                        datos: en..en + largo,
                    });
                    en += largo;
                    tiempo += i64::from(duracion);
                }
            }
        }
        Some(todas)
    }
}
