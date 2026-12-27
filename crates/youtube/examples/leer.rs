//! Shows what the parser gets out of saved answers: `cargo run --example leer -- respuesta.json`

fn main() {
    for ruta in std::env::args().skip(1) {
        let texto = std::fs::read_to_string(&ruta).unwrap();
        let inicio = texto.find('{').unwrap();
        let v = serde_json::Deserializer::from_str(&texto[inicio..]).into_iter().next().unwrap().unwrap();
        let p = butaca_youtube::lector::pagina(&v);
        let canales = butaca_youtube::lector::canales(&v);
        println!(
            "\n{ruta}\n  título «{}», {} vídeos, {} listas, {} canales, siguiente: {}",
            p.titulo, p.videos.len(), p.colecciones.len(), canales.len(),
            p.siguiente.as_deref().map_or("no".into(), |t| format!("sí ({} letras)", t.len())),
        );
        p.videos.iter().take(3).for_each(|v| println!("  {v:?}"));
        p.colecciones.iter().take(2).for_each(|l| println!("  {l:?}"));
        canales.iter().take(2).for_each(|c| println!("  {:?} {:?} {:?}", c.titulo, c.detalle, c.miniatura));
    }
}
