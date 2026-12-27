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
    assert_eq!(p.videos[1].visto, 35);
    assert!(p.videos[2].directo);
    assert_eq!(p.siguiente.as_deref(), Some("MAS"), "la de la página, no la del estante");
    let p = c.abrir(&Origen::Continuar("MAS".into())).unwrap();
    assert_eq!((p.videos.len(), p.siguiente.as_deref()), (1, None));

    let (p, canales) = c.suscripciones().unwrap();
    assert_eq!(p.siguiente.as_deref(), Some("SUS-2"));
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
    assert_eq!((p.videos.len(), p.colecciones.len()), (2, 2), "los cortos no cuentan");
    assert_eq!((p.videos[1].canal.as_str(), p.videos[1].duracion.as_str()), ("La Olla Lenta", "12:20"));
    assert_eq!(p.videos[1].detalle, "9,1 mil visualizaciones · hace 1 año");
    assert_eq!(p.colecciones[0].origen, Origen::Pagina("UColla".into()));
    assert_eq!(p.colecciones[1].origen, Origen::Pagina("VLPLbusca".into()));
    assert_eq!(p.siguiente.as_deref(), Some("DEL-ESTANTE"));
    assert!(f.peticiones.lock().unwrap().iter().all(|p| p.contains("[-]")));
    let canal = c.resolver_enlace("https://www.youtube.com/@obrapublica").unwrap();
    assert_eq!(canal, Destino::Abrir(Origen::Pagina("UCresuelto".into())));
}
