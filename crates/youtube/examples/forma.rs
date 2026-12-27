//! Outlines the shape of YouTube's real answers, to bring `lector.rs` up to date.

use butaca_youtube::Cliente;
use serde_json::{Value, json};
use std::collections::BTreeMap;

fn contar(v: &Value, n: &mut BTreeMap<String, usize>) {
    match v {
        Value::Object(o) => o.iter().for_each(|(k, h)| {
            if k.ends_with("Renderer") || k.ends_with("ViewModel") || k.contains("ontinuation") {
                *n.entry(k.clone()).or_default() += 1;
            }
            contar(h, n);
        }),
        Value::Array(a) => a.iter().for_each(|h| contar(h, n)),
        _ => {}
    }
}

fn primeras<'a>(v: &'a Value, clave: &str, salida: &mut Vec<&'a Value>) {
    match v {
        Value::Object(o) => o.iter().for_each(|(k, h)| {
            if k == clave {
                salida.push(h);
            }
            primeras(h, clave, salida);
        }),
        Value::Array(a) => a.iter().for_each(|h| primeras(h, clave, salida)),
        _ => {}
    }
}

fn aligerar(v: &mut Value) {
    match v {
        Value::Object(o) => {
            o.retain(|k, _| !k.contains("racking") && !["menu", "onLongPressCommand", "accessibility", "onFocusCommand"].contains(&k.as_str()));
            o.values_mut().for_each(aligerar);
        }
        Value::Array(a) => a.iter_mut().for_each(aligerar),
        Value::String(s) if s.len() > 90 => *s = s.chars().take(60).collect(),
        _ => {}
    }
}

fn main() {
    let c = Cliente::nuevo(&std::env::temp_dir().join("butaca-forma"));
    c.pedir_codigo().unwrap();
    for (ruta, cuerpo) in [
        ("search", json!({ "query": "telescopio" })),
        ("browse", json!({ "browseId": "UCLA_DiR1FfKNvjuUpBHmylQ" })),
    ] {
        println!("FORMA {ruta} {cuerpo}");
        let v = match c.crudo(ruta, cuerpo) {
            Ok(v) => v,
            Err(e) => {
                println!("  {e}");
                continue;
            }
        };
        let mut n = BTreeMap::new();
        contar(&v, &mut n);
        println!("FORMA {n:?}");
        for clave in ["tileRenderer", "compactVideoRenderer", "videoRenderer", "lockupViewModel"] {
            let mut fichas = Vec::new();
            primeras(&v, clave, &mut fichas);
            for f in fichas.into_iter().take(2) {
                let mut f = f.clone();
                aligerar(&mut f);
                println!("FORMA {clave} {}", serde_json::to_string(&f).unwrap());
            }
        }
        if n.len() < 6 {
            let mut v = v.clone();
            aligerar(&mut v);
            println!("FORMA {}", serde_json::to_string(&v).unwrap().chars().take(3000).collect::<String>());
        }
    }
}
