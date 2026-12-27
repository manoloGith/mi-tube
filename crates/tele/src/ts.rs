//! Writes MPEG transport stream, the one format that every TV accepts.

const PMT: u16 = 0x1000;
const VIDEO: u16 = 0x100;
const AUDIO: u16 = 0x101;
/// Second zero of the video, so that no time is negative.
const BASE: i64 = 90_000;

/// Writes one segment. Each one ends with its packet counters back at zero, so that any of them
/// can follow any other, or go one after another as a single stream.
pub struct Escritor {
    salida: Vec<u8>,
    cuenta: [u8; 4],
}

/// Times in 90 kHz units.
pub struct Imagen<'a> {
    pub decodificar: i64,
    pub mostrar: i64,
    pub clave: bool,
    pub datos: &'a [u8],
}

impl Escritor {
    pub fn nuevo(capacidad: usize) -> Self {
        Self { salida: Vec::with_capacity(capacidad + capacidad / 16), cuenta: [0; 4] }
    }

    pub fn terminar(self) -> Vec<u8> {
        debug_assert_eq!(self.cuenta, [0; 4]);
        self.salida
    }

    fn siguiente(&mut self, pid: u16) -> u8 {
        let i = match pid {
            0 => 0,
            PMT => 1,
            VIDEO => 2,
            _ => 3,
        };
        let n = self.cuenta[i];
        self.cuenta[i] = (n + 1) & 15;
        n
    }

    /// The tables that say what the stream holds. To be written a multiple of 16 times.
    pub fn tablas(&mut self) {
        let pat = [0, 0, 0xb0, 13, 0, 1, 0xc1, 0, 0, 0, 1, 0xe0 | (PMT >> 8) as u8, PMT as u8];
        let pista = |tipo, pid: u16| [tipo, 0xe0 | (pid >> 8) as u8, pid as u8, 0xf0, 0];
        let mut pmt = vec![0, 2, 0xb0, 23, 0, 1, 0xc1, 0, 0, 0xe0 | (VIDEO >> 8) as u8, VIDEO as u8, 0xf0, 0];
        pmt.extend(pista(0x1b, VIDEO));
        pmt.extend(pista(0x0f, AUDIO));
        for (pid, mut tabla) in [(0, pat.to_vec()), (PMT, pmt)] {
            let crc = crc32(&tabla[1..]);
            tabla.extend(crc.to_be_bytes());
            let n = self.siguiente(pid);
            self.salida.extend([0x47, 0x40 | (pid >> 8) as u8, pid as u8, 0x10 | n]);
            self.salida.extend(&tabla);
            self.salida.resize(self.salida.len() + 184 - tabla.len(), 0xff);
        }
    }

    pub fn imagen(&mut self, i: &Imagen, ultima: bool) {
        let mut pes = vec![0, 0, 1, 0xe0, 0, 0, 0x84, 0xc0, 10];
        pes.extend(marca(3, i.mostrar + BASE));
        pes.extend(marca(1, i.decodificar + BASE));
        pes.extend(i.datos);
        self.paquetes(VIDEO, &pes, Some((i.decodificar, i.clave)), ultima);
    }

    pub fn sonido(&mut self, mostrar: i64, datos: &[u8], ultimo: bool) {
        let mut pes = vec![0, 0, 1, 0xc0];
        pes.extend(((datos.len() + 8) as u16).to_be_bytes());
        pes.extend([0x84, 0x80, 5]);
        pes.extend(marca(2, mostrar + BASE));
        pes.extend(datos);
        self.paquetes(AUDIO, &pes, None, ultimo);
    }

    fn paquetes(&mut self, pid: u16, mut pes: &[u8], reloj: Option<(i64, bool)>, ultimo: bool) {
        let cabida_primero = if reloj.is_some() { 176 } else { 184 };
        let mut faltan = 1 + pes.len().saturating_sub(cabida_primero).div_ceil(184);
        if ultimo {
            // Spread the last one over more packets, until the counter comes round to zero.
            let i = if pid == VIDEO { 2 } else { 3 };
            faltan += (16 - (usize::from(self.cuenta[i]) + faltan) % 16) % 16;
        }
        let mut primero = true;
        while faltan > 0 {
            let mut adaptacion = Vec::new();
            if let (true, Some((decodificar, clave))) = (primero, reloj) {
                // Clock a little behind the first image that depends on it.
                let pcr = (decodificar + BASE - 9_000).max(0) as u64;
                adaptacion.push(if clave { 0x50 } else { 0x10 });
                adaptacion.extend(&(pcr << 15 | 0x7e00).to_be_bytes()[2..]);
            }
            let ocupa = if adaptacion.is_empty() { 0 } else { 1 + adaptacion.len() };
            // Leave at least one byte for each packet still to come.
            let n = (184 - ocupa).min(pes.len() - (faltan - 1));
            let relleno = 184 - ocupa - n;
            let hay = ocupa > 0 || relleno > 0;
            let cuenta = self.siguiente(pid);
            let inicio = if primero { 0x40 } else { 0 };
            self.salida.extend([
                0x47,
                inicio | (pid >> 8) as u8,
                pid as u8,
                if hay { 0x30 } else { 0x10 } | cuenta,
            ]);
            if hay {
                self.salida.push((183 - n) as u8);
                if adaptacion.is_empty() && relleno > 1 {
                    adaptacion.push(0);
                }
                self.salida.extend(&adaptacion);
                self.salida.resize(self.salida.len() + 183 - n - adaptacion.len(), 0xff);
            }
            self.salida.extend(&pes[..n]);
            pes = &pes[n..];
            primero = false;
            faltan -= 1;
        }
    }
}

fn marca(tipo: u8, t: i64) -> [u8; 5] {
    let t = t.max(0) as u64;
    [
        tipo << 4 | ((t >> 29) as u8 & 0x0e) | 1,
        (t >> 22) as u8,
        (t >> 14) as u8 & 0xfe | 1,
        (t >> 7) as u8,
        (t << 1) as u8 & 0xfe | 1,
    ]
}

fn crc32(d: &[u8]) -> u32 {
    d.iter().fold(u32::MAX, |crc, b| {
        (0..8).fold(crc ^ u32::from(*b) << 24, |c, _| c << 1 ^ if c >> 31 == 1 { 0x04c1_1db7 } else { 0 })
    })
}
