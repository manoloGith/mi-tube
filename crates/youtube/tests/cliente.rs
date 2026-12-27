mod falso;

use butaca_youtube::*;
use std::path::PathBuf;

fn directorio(nombre: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("butaca-prueba-{nombre}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    d
}

fn conectado(nombre: &str, falso: &falso::Falso) -> Cliente {
    let c = Cliente::con_direccion(&directorio(nombre), &falso.base);
    let codigo = c.pedir_codigo().unwrap();
    assert_eq!(codigo.usuario, "ABC-DEF-GHJ");
    assert_eq!(c.comprobar_codigo(&codigo).unwrap(), Espera::Lista);
    c
}

#[test]
fn inicio_y_cierre_de_sesion() {
    let f = falso::arrancar();
    let c = conectado("sesion", &f);
    assert!(c.almacen.conectada());
    assert_eq!(c.nombre_de_cuenta().unwrap(), "Lucía Prado");
    let otra = Cliente::con_direccion(&directorio("sesion-otra"), &f.base);
    let pendiente = CodigoDispositivo { dispositivo: "ESPERA".into(), ..otra.pedir_codigo().unwrap() };
    assert_eq!(otra.comprobar_codigo(&pendiente).unwrap(), Espera::Pendiente);
    assert!(c.cerrar_sesion());
    assert!(!c.almacen.conectada());
    assert_eq!(c.portada().unwrap_err(), Error::SinSesion);
}

#[test]
fn la_sesion_sobrevive_al_reinicio() {
    let f = falso::arrancar();
    conectado("reinicio", &f);
    let ruta = std::env::temp_dir().join(format!("butaca-prueba-reinicio-{}", std::process::id()));
    assert!(Cliente::con_direccion(&ruta, &f.base).almacen.conectada());
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let modo = std::fs::metadata(ruta.join("sesion.json")).unwrap().permissions().mode();
        assert_eq!(modo & 0o777, 0o600);
    }
}

#[test]
fn renueva_el_acceso_rechazado() {
    let f = falso::arrancar();
    let d = directorio("renueva");
    std::fs::create_dir_all(&d).unwrap();
    let guardar = |renovacion: &str| {
        std::fs::write(d.join("sesion.json"), format!(r#"{{"acceso":"VIEJO","renovacion":"{renovacion}","caduca":99999999999}}"#)).unwrap()
    };
    guardar("R1");
    let c = Cliente::con_direccion(&d, &f.base);
    assert_eq!(c.portada().unwrap().videos.len(), 4);
    assert!(f.peticiones.lock().unwrap().last().unwrap().contains("[Bearer A2]"));
    guardar("REVOCADO");
    let c = Cliente::con_direccion(&d, &f.base);
    assert_eq!(c.portada().unwrap_err(), Error::SesionCaducada);
    assert!(!c.almacen.conectada());
}

#[test]
fn contenidos() {
    let f = falso::arrancar();
    let c = conectado("contenidos", &f);
    let p = c.portada().unwrap();
    assert_eq!(p.videos.len(), 4, "sin repetidos");
    assert_eq!(p.videos[0].canal, "Taller de Óptica");
    assert_eq!(p.videos[0].detalle, "184 mil visualizaciones · hace 2 días");
    assert_eq!((p.videos[0].testigo.as_str(), p.videos[0].canal_id.as_str()), ("NO-vid00000001", "UColla"));
    assert_eq!(p.videos[1].visto, 35);
    assert!(p.videos[2].directo);
    assert_eq!(p.siguiente, Some(Origen::Continuar("MAS".into())), "la de la página, no la del estante");
    let p = c.abrir(&Origen::Continuar("MAS".into())).unwrap();
    assert_eq!((p.videos.len(), p.siguiente), (1, None));

    let (p, canales) = c.suscripciones().unwrap();
    assert_eq!(p.siguiente, Some(Origen::Continuar("SUS-2".into())));
    assert_eq!(canales.len(), 3, "«Todo» no es un canal");
    assert_eq!(canales[0].detalle, "Vídeos nuevos");
    assert_eq!(canales[0].miniatura, "https://yt3.example/a");

    let titulos: Vec<_> = c.biblioteca().unwrap().into_iter().map(|c| c.titulo).collect();
    assert_eq!(titulos, ["Historial", "Ver más tarde", "Vídeos que me gustan", "Viaje a Asturias", "Cocina de los domingos"]);
}

#[test]
fn sin_cuenta_se_puede_buscar_y_abrir_enlaces() {
    let f = falso::arrancar();
    let c = Cliente::con_direccion(&directorio("anonimo"), &f.base);
    let p = c.buscar("cocido").unwrap();
    assert_eq!((p.videos.len(), p.colecciones.len()), (3, 2));
    assert!(p.videos[1].corto);
    let p = Pagina { videos: p.videos.into_iter().filter(|v| !v.corto).collect(), ..p };
    assert_eq!((p.videos[1].canal.as_str(), p.videos[1].duracion.as_str()), ("La Olla Lenta", "12:20"));
    assert_eq!(p.videos[1].detalle, "9,1 mil visualizaciones · hace 1 año");
    assert_eq!(p.colecciones[0].origen, Origen::Pagina("UColla".into()));
    assert_eq!(p.colecciones[1].origen, Origen::Pagina("VLPLbusca".into()));
    assert_eq!(p.siguiente, Some(Origen::ContinuarBusqueda("DEL-ESTANTE".into())));
    assert!(f.peticiones.lock().unwrap().iter().all(|p| p.contains("[-]")));
    let canal = c.resolver_enlace("https://www.youtube.com/@obrapublica").unwrap();
    assert_eq!(canal, Destino::Abrir(Origen::Pagina("UCresuelto".into())));
}

#[test]
fn acciones_de_la_cuenta() {
    let f = falso::arrancar();
    let anonimo = Cliente::con_direccion(&directorio("acciones-anonimo"), &f.base);
    assert_eq!(anonimo.valorar("v", Valoracion::MeGusta), Err(Error::SinSesion));
    let c = conectado("acciones", &f);
    let ultima = || f.peticiones.lock().unwrap().last().unwrap().clone();
    c.valorar("vid00000001", Valoracion::MeGusta).unwrap();
    assert!(ultima().starts_with("/youtubei/v1/like/like [Bearer A1]"));
    c.suscribir("UColla", true).unwrap();
    assert!(ultima().contains("UColla"));
    let listas = c.listas_para("vid00000001").unwrap();
    assert_eq!(listas.iter().map(|l| l.contiene).collect::<Vec<_>>(), [true, false]);
    c.guardar_en_lista("WL", "vid00000001", false).unwrap();
    assert!(ultima().contains("removedVideoId"));
    assert!(c.guardar_en_lista("PLajena", "vid00000001", true).is_err());

    let ficha = c.ficha("vid00000001").unwrap();
    assert_eq!((ficha.valoracion, ficha.suscrito, ficha.canal_id.as_str()), (Valoracion::MeGusta, true, "UColla"));
    assert_eq!(ficha.relacionados.len(), 3, "el propio vídeo no se recomienda");
    let canal = c.canal("UColla", Pestana::Videos).unwrap();
    let nombres: Vec<_> = canal.videos.iter().map(|v| (v.id.as_str(), v.detalle.as_str(), v.corto)).collect();
    assert_eq!(nombres, [("vid00000006", "3 mil visualizaciones · hace 1 día", false), ("vid0000000s", "9 mil visualizaciones", true)]);
    assert_eq!((canal.videos[0].canal.as_str(), canal.siguiente), ("La Olla Lenta", Some(Origen::ContinuarWeb("WEB-2".into()))));
    assert!(ultima().contains("[-]"), "la web se consulta sin la cuenta");
    assert_eq!(c.canal("UColla", Pestana::Inicio).unwrap().suscrito, Some(true));
    assert_eq!(c.sugerencias("coci").unwrap(), ["cocido madrileño", "cocina fácil"]);
}

#[test]
fn historial() {
    let f = falso::arrancar();
    let c = conectado("historial", &f);
    let avisos = || {
        let p = f.peticiones.lock().unwrap();
        p.iter().filter(|p| p.starts_with("/api/stats")).cloned().collect::<Vec<_>>()
    };
    c.anotar_visto("vid00000001", 30.0, 600.0).unwrap();
    c.anotar_visto("vid00000001", 90.0, 600.0).unwrap();
    let a = avisos();
    assert_eq!(a.len(), 3, "la reproducción se crea una sola vez");
    assert!(a[0].starts_with("/api/stats/playback") && a[0].contains("vm=VM%3D") && a[0].contains("[Bearer A1]"));
    assert!(a[1].contains("st=0.000") && a[1].contains("et=30.000"));
    assert!(a[2].contains("st=30.000") && a[2].contains("et=90.000") && a[2].contains("docid=vid00000001"));
    c.anotar_visto("vid00000001", 590.0, 600.0).unwrap();
    assert!(avisos()[4].contains("et=600.000"), "casi entero cuenta como visto");
}

#[test]
fn chat_en_directo() {
    let f = falso::arrancar();
    let c = Cliente::con_direccion(&directorio("chat"), &f.base);
    let chat = c.chat("CHAT-1").unwrap();
    assert_eq!((chat.siguiente.as_deref(), chat.espera.as_secs(), chat.mensajes.len()), (Some("CHAT-2"), 5, 2));
    assert_eq!((chat.mensajes[0].texto.as_str(), chat.mensajes[0].moderador), ("Hola 👋:ola:", true));
    assert_eq!(chat.mensajes[1].importe, "5,00 €");
}
