//! Checks against the real YouTube, without an account, whether the crate still understands it.

use butaca_youtube::{Cliente, Destino, Origen, Pestana, Seccion};

fn main() {
    let datos = std::env::temp_dir().join(format!("butaca-real-{}", std::process::id()));
    let c = Cliente::nuevo(&datos);
    let mut fallos = 0;
    let mut mirar = |que: &str, r: Result<String, String>| match r {
        Ok(t) => println!("bien   {que}: {t}"),
        Err(e) => {
            fallos += 1;
            println!("FALLO  {que}: {e}");
        }
    };
    let algo = |p: butaca_youtube::Pagina| {
        let v = p.videos.first().ok_or("ningún vídeo")?;
        Ok(format!(
            "«{}», {} vídeos, {} listas, sigue: {}; {} | {} | {} | {}",
            p.titulo, p.videos.len(), p.colecciones.len(), p.siguiente.is_some(), v.titulo, v.canal, v.detalle, v.duracion
        ))
    };
    let abrir = |o: Origen| c.abrir(&o).map_err(|e| e.to_string()).and_then(algo);

    // It only asks for the code: nobody will type it, and it expires by itself.
    mirar("código para conectar la cuenta", c.pedir_codigo().map(|k| format!("{} letras, en {}", k.usuario.len(), k.direccion)).map_err(|e| e.to_string()));
    let r = c.buscar("telescopio");
    let siguiente = r.as_ref().ok().and_then(|p| p.siguiente.clone());
    mirar("búsqueda", r.map_err(|e| e.to_string()).and_then(algo));
    if let Some(s) = siguiente {
        mirar("más resultados", c.seguir_buscando(&s).map_err(|e| e.to_string()).and_then(algo));
    }
    let canal = c.resolver_enlace("https://www.youtube.com/@NASA").map_err(|e| e.to_string());
    mirar("enlace a un canal", canal.clone().map(|d| format!("{d:?}")));
    if let Ok(Destino::Abrir(o)) = canal {
        mirar("canal", abrir(o));
    }
    for (que, t) in [("vídeos", Pestana::Videos), ("directos", Pestana::Directos), ("cortos", Pestana::Cortos), ("listas", Pestana::Listas)] {
        let r = c.canal("UCLA_DiR1FfKNvjuUpBHmylQ", t).map_err(|e| e.to_string());
        mirar(&format!("canal, {que}"), r.map(|p| format!("{} vídeos, {} listas, suscrito: {:?}, sigue: {}", p.videos.len(), p.colecciones.len(), p.suscrito, p.siguiente.is_some())));
    }
    for s in [Seccion::Musica, Seccion::Juegos, Seccion::Noticias, Seccion::Deportes, Seccion::Directos, Seccion::Cine] {
        mirar(&format!("sección {s:?}"), c.seccion(s).map_err(|e| e.to_string()).and_then(algo));
    }
    mirar("sugerencias", c.sugerencias("telesc").map(|s| format!("{s:?}")).map_err(|e| e.to_string()));
    let ficha = c.ficha("aqz-KE-bpKQ").map_err(|e| e.to_string());
    mirar("ficha", ficha.map(|f| format!("canal {}, {} relacionados", f.canal_id, f.relacionados.len())));
    mirar("lista", abrir(Origen::Pagina("VLPLrAXtmErZgOeiKm4sgNOknGvNjby9efdf".into())));
    let _ = std::fs::remove_dir_all(datos);
    std::process::exit(fallos.min(1));
}
