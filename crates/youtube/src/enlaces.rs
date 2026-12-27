//! Understands any link to YouTube.

use crate::modelo::{Destino, Origen};

/// `None` when the link needs YouTube to resolve it (for example, `youtube.com/@canal`).
pub fn interpretar(enlace: &str) -> Option<Destino> {
    let sin_esquema = enlace.trim().split_once("://").map_or(enlace.trim(), |(_, r)| r);
    let sin_fragmento = sin_esquema.split('#').next()?;
    let (camino, consulta) = sin_fragmento.split_once('?').unwrap_or((sin_fragmento, ""));
    let mut partes = camino.split('/').filter(|p| !p.is_empty());
    let sitio = partes.next().unwrap_or("").to_lowercase();
    let partes: Vec<&str> = partes.collect();
    let parametro = |nombre: &str| {
        consulta.split('&').filter_map(|p| p.split_once('=')).find(|(k, _)| *k == nombre).map(|(_, v)| descifrar(v))
    };

    if let Some(v) = parametro("v").filter(|v| es_video(v)) {
        return Some(Destino::Video(v));
    }
    if sitio.ends_with("youtu.be") {
        return partes.first().filter(|v| es_video(v)).map(|v| Destino::Video((*v).into())).or(Some(Destino::Portada));
    }
    match partes.as_slice() {
        ["shorts" | "live" | "embed" | "v" | "e", v, ..] if es_video(v) => Some(Destino::Video((*v).into())),
        ["playlist" | "watch" | "embed", ..] if parametro("list").is_some() => {
            Some(Destino::Abrir(Origen::Pagina(format!("VL{}", parametro("list")?))))
        }
        ["channel", id, ..] if id.starts_with("UC") => Some(Destino::Abrir(Origen::Pagina((*id).into()))),
        ["results", ..] => Some(parametro("search_query").or(parametro("q")).map_or(Destino::Portada, Destino::Busqueda)),
        ["c" | "user", _, ..] => None,
        [canal] | [canal, "videos" | "featured" | "streams" | "playlists" | "shorts" | "about" | "community", ..]
            if canal.starts_with('@') =>
        {
            None
        }
        _ => Some(Destino::Portada),
    }
}

fn es_video(id: &str) -> bool {
    id.len() == 11 && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

pub(crate) fn descifrar(t: &str) -> String {
    let mut salida = Vec::with_capacity(t.len());
    let mut bytes = t.bytes();
    while let Some(b) = bytes.next() {
        match b {
            b'+' => salida.push(b' '),
            b'%' => {
                let resto = bytes.clone();
                let cifras: Vec<u8> = resto.take(2).collect();
                match std::str::from_utf8(&cifras).ok().filter(|c| c.len() == 2).and_then(|c| u8::from_str_radix(c, 16).ok()) {
                    Some(valor) => {
                        salida.push(valor);
                        bytes.nth(1);
                    }
                    None => salida.push(b'%'),
                }
            }
            _ => salida.push(b),
        }
    }
    String::from_utf8_lossy(&salida).into_owned()
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn enlaces_a_videos() {
        for e in [
            "https://www.youtube.com/watch?v=dQw4w9WgXcQ&list=PL123&t=43s",
            "https://m.youtube.com/watch?app=desktop&v=dQw4w9WgXcQ",
            "https://youtu.be/dQw4w9WgXcQ?si=abc",
            "youtube.com/shorts/dQw4w9WgXcQ",
            "https://www.youtube.com/live/dQw4w9WgXcQ?feature=share",
            "https://www.youtube-nocookie.com/embed/dQw4w9WgXcQ",
            "https://music.youtube.com/watch?v=dQw4w9WgXcQ",
        ] {
            assert_eq!(interpretar(e), Some(Destino::Video("dQw4w9WgXcQ".into())), "{e}");
        }
    }

    #[test]
    fn otros_enlaces() {
        let lista = Destino::Abrir(Origen::Pagina("VLPLabc-1".into()));
        assert_eq!(interpretar("https://www.youtube.com/playlist?list=PLabc-1"), Some(lista));
        let canal = Destino::Abrir(Origen::Pagina("UC123".into()));
        assert_eq!(interpretar("https://youtube.com/channel/UC123/videos"), Some(canal));
        assert_eq!(
            interpretar("https://www.youtube.com/results?search_query=caf%C3%A9+con%20leche+100%"),
            Some(Destino::Busqueda("café con leche 100%".into()))
        );
        assert_eq!(interpretar("https://www.youtube.com/@canal"), None);
        assert_eq!(interpretar("https://www.youtube.com/@canal/videos"), None);
        assert_eq!(interpretar("https://www.youtube.com/c/Canal"), None);
        assert_eq!(interpretar("https://www.youtube.com/"), Some(Destino::Portada));
        assert_eq!(interpretar("https://youtu.be/"), Some(Destino::Portada));
    }
}
