//! Pictures of each screen, against a fake YouTube: `cargo run -p butaca --example capturas -- carpeta`

#[path = "../../youtube/tests/falso/mod.rs"]
mod falso;

use butaca::ui::Ventana;
use slint::{ComponentHandle, Timer, TimerMode};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::{cell::Cell, path::PathBuf, rc::Rc, sync::Arc, time::Duration};

fn main() {
    let salida = PathBuf::from(std::env::args().nth(1).unwrap_or("capturas".into()));
    std::fs::create_dir_all(&salida).unwrap();
    let datos = std::env::temp_dir().join(format!("butaca-capturas-{}", std::process::id()));
    dibujar_miniaturas(&datos.join("miniaturas"));
    let falso = falso::arrancar();

    let ventana = Ventana::new().unwrap();
    let cliente = butaca_youtube::Cliente::con_direccion(&datos, &falso.base);
    butaca::app::conectar(&ventana, Arc::new(cliente), Arc::new(butaca::plataforma::Escritorio), &datos);
    ventana.window().set_size(slint::LogicalSize::new(400.0, 860.0));

    type Paso = (&'static str, u64, fn(&Ventana));
    let pasos: Vec<Paso> = vec![
        ("01-sin-cuenta", 700, |v| { v.set_pestana(4); v.invoke_conectar(); }),
        ("02-codigo", 500, |_| {}),
        ("", 1800, |_| {}),
        ("03-inicio", 900, |v| { v.set_pestana(1); v.invoke_cargar(1); }),
        ("04-suscripciones", 700, |v| v.set_viendo_canales(true)),
        ("05-canales", 500, |v| { v.set_pestana(3); v.invoke_cargar(4); }),
        ("06-biblioteca", 700, |v| v.invoke_pulsada(4, 1)),
        ("07-lista", 800, |v| { v.invoke_volver(); v.set_pestana(2); v.set_consulta("cocido".into()); v.invoke_buscar("cocido".into()); }),
        ("08-buscar", 700, |v| {
            v.set_teles(slint::ModelRc::from(["Android TV del salón".into(), "[LG] webOS TV".into(), "Samsung Q7 Series (55)".into()]));
            v.set_panel_teles(true);
        }),
        ("09-teles", 400, |v| {
            v.set_panel_teles(false);
            v.set_pestana(0);
            v.set_tele_activa("Android TV del salón".into());
            v.set_en_tele(true);
            v.set_tele_titulo("Cocido madrileño en tres vuelcos".into());
            v.set_tele_hay_mas(true);
            v.set_tele_segundo(312.0);
            v.set_tele_duracion(1062.0);
        }),
        ("10-en-la-tele", 400, |v| {
            v.set_en_tele(false);
            v.invoke_opciones(0, 0);
        }),
        ("15-opciones", 400, |v| v.invoke_opcion("listas".into())),
        ("16-listas", 500, |v| {
            v.set_panel_opciones(0);
            v.invoke_buscar("https://www.youtube.com/channel/UColla".into());
        }),
        ("17-canal", 900, |v| {
            v.set_detalle_abierto(false);
            v.set_pestana(2);
            v.set_consulta("coci".into());
            // A touch on the search box.
            let p = slint::LogicalPosition::new(200.0, 84.0);
            for e in [
                slint::platform::WindowEvent::PointerPressed { position: p, button: slint::platform::PointerEventButton::Left },
                slint::platform::WindowEvent::PointerReleased { position: p, button: slint::platform::PointerEventButton::Left },
            ] {
                v.window().dispatch_event(e);
            }
        }),
        ("18-sugerencias", 900, |v| {
            v.set_pestana(0);
            v.window().set_size(slint::LogicalSize::new(1360.0, 800.0));
        }),
        ("11-escritorio", 900, |v| { v.set_pestana(2); }),
        ("12-escritorio-buscar", 500, |v| { v.set_pestana(4); }),
        ("13-escritorio-cuenta", 500, |v| {
            v.set_pestana(1);
            v.window().set_size(slint::LogicalSize::new(820.0, 800.0));
        }),
        ("14-ventana-media", 700, |_| {}),
    ];
    let (n, espera) = (Rc::new(Cell::new(0usize)), Rc::new(Timer::default()));
    fn seguir(v: slint::Weak<Ventana>, pasos: Rc<Vec<Paso>>, n: Rc<Cell<usize>>, t: Rc<Timer>, salida: PathBuf) {
        let Some((nombre, ms, accion)) = pasos.get(n.get()).copied() else {
            slint::quit_event_loop().unwrap();
            return;
        };
        let t2 = t.clone();
        t.start(TimerMode::SingleShot, Duration::from_millis(ms), move || {
            let ventana = v.unwrap();
            if !nombre.is_empty() {
                let i = ventana.window().take_snapshot().unwrap();
                image::save_buffer(salida.join(format!("{nombre}.png")), i.as_bytes(), i.width(), i.height(), image::ColorType::Rgba8).unwrap();
            }
            accion(&ventana);
            n.set(n.get() + 1);
            let (v, pasos, n, t, salida) = (v.clone(), pasos.clone(), n.clone(), t2.clone(), salida.clone());
            slint::spawn_local(async move { seguir(v, pasos, n, t, salida) }).unwrap();
        });
    }
    seguir(ventana.as_weak(), Rc::new(pasos), n, espera, salida);
    ventana.run().unwrap();
}

/// Invented pictures, stored where the app would have cached the real ones.
fn dibujar_miniaturas(directorio: &std::path::Path) {
    std::fs::create_dir_all(directorio).unwrap();
    let colores = [[70, 96, 122], [150, 78, 44], [52, 118, 124], [128, 112, 84], [104, 70, 98]];
    for (i, [r, g, b]) in colores.into_iter().enumerate() {
        let imagen = image::RgbImage::from_fn(320, 180, |x, y| {
            let colina = 95.0 + 28.0 * ((x as f32 / 47.0) + i as f32 * 1.7).sin();
            let k = if y as f32 > colina { 0.55 } else { 1.25 - y as f32 / 400.0 };
            image::Rgb([r, g, b].map(|c: u8| (c as f32 * k).min(255.0) as u8))
        });
        let url = format!("https://i.ytimg.com/vi/vid0000000{}/mqdefault.jpg", i + 1);
        let mut h = DefaultHasher::new();
        url.hash(&mut h);
        imagen.save_with_format(directorio.join(format!("{:016x}", h.finish())), image::ImageFormat::Png).unwrap();
    }
}
