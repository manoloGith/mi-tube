//! Desktop preview. The real app is the Android library in `lib.rs`.
//!
//! `BUTACA_SERVIDOR` points it to the fake YouTube of `cargo run -p butaca-youtube --example servidor_falso`.

use std::{path::PathBuf, sync::Arc};

fn main() {
    let directorio =
        std::env::var_os("BUTACA_DATOS").map_or_else(|| std::env::temp_dir().join("butaca"), PathBuf::from);
    let cliente = match std::env::var("BUTACA_SERVIDOR") {
        Ok(base) => butaca_youtube::Cliente::con_direccion(&directorio, &base),
        Err(_) => butaca_youtube::Cliente::nuevo(&directorio),
    };
    butaca::ejecutar(&directorio, Arc::new(cliente), Arc::new(butaca::plataforma::Escritorio)).unwrap();
}
