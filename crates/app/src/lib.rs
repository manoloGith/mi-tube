pub mod app;
pub mod miniaturas;
pub mod plataforma;
pub mod preferencias;
pub mod puente;
pub mod tele;

pub mod ui {
    slint::include_modules!();
}

use butaca_youtube::Cliente;
use slint::ComponentHandle;
use std::{path::Path, sync::Arc};

pub fn ejecutar(
    directorio: &Path,
    cliente: Arc<Cliente>,
    plataforma: Arc<dyn plataforma::Plataforma>,
) -> Result<(), slint::PlatformError> {
    let ventana = ui::Ventana::new()?;
    app::conectar(&ventana, cliente, plataforma, directorio);
    ventana.run()
}

#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
fn android_main(android: slint::android::AndroidApp) {
    use slint::android::android_activity::{MainEvent, PollEvent};
    let directorio = android.internal_data_path().expect("sin almacenamiento interno");
    let plataforma = unsafe {
        plataforma::android::Android::nuevo(android.vm_as_ptr().cast(), android.activity_as_ptr().cast())
    }
    .expect("sin acceso a Java");
    slint::android::init_with_event_listener(android, |evento| {
        if let PollEvent::Main(MainEvent::Resume { .. }) = evento {
            app::al_volver();
        }
    })
    .expect("no se pudo iniciar Slint");
    ejecutar(&directorio, puente::cliente(&directorio), Arc::new(plataforma)).expect("fallo de la interfaz");
}
