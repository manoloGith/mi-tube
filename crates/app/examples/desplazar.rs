//! Checks that the first row is whole after going down and back up: `cargo run -p butaca --example desplazar -- carpeta`

use butaca::ui::{Clase, Fila, Pantalla, Ventana};
use i_slint_core::{input::TouchPhase, lengths::LogicalPoint, platform::InternalEvent};
use slint::platform::WindowEvent;
use slint::{ComponentHandle, ModelRc, VecModel};
use std::{path::PathBuf, time::Duration};

async fn pausa(ms: u64) {
    let (listo, espera) = std::sync::mpsc::channel::<()>();
    slint::Timer::single_shot(Duration::from_millis(ms), move || drop(listo));
    std::future::poll_fn(|cx| {
        if espera.try_recv() == Err(std::sync::mpsc::TryRecvError::Disconnected) {
            return std::task::Poll::Ready(());
        }
        let w = cx.waker().clone();
        slint::Timer::single_shot(Duration::from_millis(4), move || w.wake());
        std::task::Poll::Pending
    })
    .await
}

/// A finger that moves `d` pixels and lets go while still moving.
async fn dedo(v: &Ventana, d: f32, pasos: u32) {
    let y0 = if d > 0.0 { 250.0 } else { 700.0 };
    let tocar = |y: f32, phase| {
        let toque = InternalEvent::Touch { id: 0, position: LogicalPoint::new(180.0, y), phase, event_time: None, history: Default::default() };
        v.window().dispatch_event(WindowEvent::internal(toque));
    };
    tocar(y0, TouchPhase::Started);
    for i in 1..=pasos {
        pausa(12).await;
        tocar(y0 + d * i as f32 / pasos as f32, TouchPhase::Moved);
    }
    tocar(y0 + d, TouchPhase::Ended);
}

fn filas(semilla: usize) -> ModelRc<Fila> {
    let titulos = ["Corto", "Un título que ya ocupa dos renglones en la pantalla del móvil", "Un título larguísimo de los que hay ahora en YouTube, con tantas palabras y tantos detalles que se va a tres o cuatro renglones en el móvil"];
    ModelRc::new(VecModel::from_iter((0..60).map(|i| Fila {
        clase: Clase::Video,
        titulo: titulos[(i * 7 + i / 5 + semilla) % 3].into(),
        linea: format!("Canal {i}").into(),
        detalle: if (i + semilla) % 4 == 0 { "".into() } else { "hace 2 días".into() },
        duracion: "10:00".into(),
        ..Default::default()
    })))
}

fn main() {
    let salida = PathBuf::from(std::env::args().nth(1).unwrap_or("capturas".into()));
    std::fs::create_dir_all(&salida).unwrap();
    let v = Ventana::new().unwrap();
    v.window().set_size(slint::LogicalSize::new(400.0, 860.0));
    let w = v.as_weak();
    slint::spawn_local(async move {
        let v = w.unwrap();
        let mut mal = 0;
        for semilla in 0..4 {
            v.set_pantallas(ModelRc::from([Pantalla::default()]));
            pausa(60).await;
            v.set_pantallas(ModelRc::from([Pantalla { filas: filas(semilla), ..Default::default() }]));
            pausa(200).await;
            let antes = v.window().take_snapshot().unwrap();
            for _ in 0..1 + semilla % 3 {
                dedo(&v, -300.0, 14).await;
                pausa(500).await;
            }
            pausa(1500).await;
            let abajo = v.window().take_snapshot().unwrap();
            image::save_buffer(salida.join(format!("{semilla:02}-abajo.png")), abajo.as_bytes(), abajo.width(), abajo.height(), image::ColorType::Rgba8).unwrap();
            // Until the picture stops changing, and one more.
            let mut ultima = v.window().take_snapshot().unwrap();
            for vez in 0..30 {
                dedo(&v, 440.0, 3).await;
                pausa(1800).await;
                let ahora = v.window().take_snapshot().unwrap();
                let quieta = ahora.as_bytes() == ultima.as_bytes();
                let arriba = ahora.as_bytes() == antes.as_bytes();
                ultima = ahora;
                if arriba || quieta { break; }
                // The first row in view but cut.
                image::save_buffer(salida.join(format!("{semilla:02}-{vez}.png")), ultima.as_bytes(), ultima.width(), ultima.height(), image::ColorType::Rgba8).unwrap();
            }
            let bien = ultima.as_bytes() == antes.as_bytes();
            println!("{semilla}: {}", if bien { "entera" } else { "RECORTADA" });
            if !bien {
                mal += 1;
                image::save_buffer(salida.join(format!("{semilla:02}-final.png")), ultima.as_bytes(), ultima.width(), ultima.height(), image::ColorType::Rgba8).unwrap();
            }
        }
        // Another list takes the place of one that had been scrolled, as when going back from a channel.
        // Then the window turns to several columns and back.
        for (nombre, ancho) in [("cambio", 400.0), ("cambio-ancha", 1000.0)] {
            v.window().set_size(slint::LogicalSize::new(ancho, 860.0));
            let otra = Pantalla { filas: filas(1), lista: 1, ..Default::default() };
            v.set_pantallas(ModelRc::from([Pantalla::default()]));
            pausa(100).await;
            v.set_pantallas(ModelRc::from([otra.clone()]));
            pausa(300).await;
            let antes = v.window().take_snapshot().unwrap();
            let pantallas = std::rc::Rc::new(VecModel::from(vec![Pantalla { filas: filas(0), lista: 2, ..Default::default() }]));
            v.set_pantallas(pantallas.clone().into());
            pausa(300).await;
            dedo(&v, -300.0, 14).await;
            pausa(if ancho > 500.0 { 1500 } else { 100 }).await;
            slint::Model::set_row_data(&*pantallas, 0, otra);
            pausa(1800).await;
            let ahora = v.window().take_snapshot().unwrap();
            image::save_buffer(salida.join(format!("{nombre}.png")), ahora.as_bytes(), ahora.width(), ahora.height(), image::ColorType::Rgba8).unwrap();
            let bien = ahora.as_bytes() == antes.as_bytes();
            println!("{nombre}: {}", if bien { "entera" } else { "RECORTADA" });
            mal += !bien as i32;
        }
        println!("{mal} recortadas");
        slint::quit_event_loop().unwrap();
        if mal > 0 { std::process::exit(1); }
    })
    .unwrap();
    v.run().unwrap();
}
