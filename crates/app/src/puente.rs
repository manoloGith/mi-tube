//! What the Java player asks of the account. It sends the name of an action and its data as JSON,
//! and always gets JSON back, with `error` when something fails.

use butaca_youtube::{Cliente, Result, Valoracion};
use serde_json::{Value, json};
use std::path::Path;
use std::sync::{Arc, OnceLock};

/// The same client for the interface and for the player, or each one would renew the session on its own.
pub fn cliente(directorio: &Path) -> Arc<Cliente> {
    static CLIENTE: OnceLock<Arc<Cliente>> = OnceLock::new();
    CLIENTE.get_or_init(|| Arc::new(Cliente::nuevo(directorio))).clone()
}

pub fn llamar(c: &Cliente, accion: &str, datos: &str) -> String {
    let d: Value = serde_json::from_str(datos).unwrap_or(Value::Null);
    responder(c, accion, &d).unwrap_or_else(|e| json!({ "error": e.to_string() })).to_string()
}

fn responder(c: &Cliente, accion: &str, d: &Value) -> Result<Value> {
    let texto = |k: &str| d[k].as_str().unwrap_or("");
    let si = d["si"] == true;
    let bien = json!({});
    Ok(match accion {
        "conectada" => json!({ "conectada": c.almacen.conectada() }),
        "ficha" => {
            let f = c.ficha(texto("id"))?;
            let relacionados: Vec<Value> = f
                .relacionados
                .iter()
                .filter(|v| !v.corto)
                .map(|v| {
                    json!({
                        "id": v.id, "titulo": v.titulo, "canal": v.canal, "detalle": v.detalle,
                        "duracion": v.duracion, "miniatura": v.miniatura, "visto": v.visto,
                    })
                })
                .collect();
            json!({
                "valoracion": match f.valoracion {
                    Valoracion::MeGusta => 1,
                    Valoracion::NoMeGusta => -1,
                    Valoracion::Ninguna => 0,
                },
                "titulo": f.titulo, "suscrito": f.suscrito, "canal_id": f.canal_id, "relacionados": relacionados,
            })
        }
        "valorar" => {
            let v = match d["valoracion"].as_i64() {
                Some(1) => Valoracion::MeGusta,
                Some(-1) => Valoracion::NoMeGusta,
                _ => Valoracion::Ninguna,
            };
            c.valorar(texto("id"), v).map(|()| bien)?
        }
        "suscribir" => c.suscribir(texto("canal"), si).map(|()| bien)?,
        "listas" => {
            let listas = c.listas_para(texto("id"))?;
            let listas: Vec<Value> = listas
                .iter()
                .map(|l| json!({ "id": l.id, "titulo": l.titulo, "contiene": l.contiene }))
                .collect();
            json!({ "listas": listas })
        }
        "guardar" => c.guardar_en_lista(texto("lista"), texto("id"), si).map(|()| bien)?,
        "crear_lista" => c.crear_lista(texto("titulo"), texto("id")).map(|()| bien)?,
        "visto" => {
            let numero = |k: &str| d[k].as_f64().unwrap_or(0.0);
            c.anotar_visto(texto("id"), numero("segundo"), numero("duracion")).map(|()| bien)?
        }
        "chat" => {
            let chat = c.chat(texto("testigo"))?;
            let mensajes: Vec<Value> = chat
                .mensajes
                .iter()
                .map(|m| {
                    json!({
                        "id": m.id, "autor": m.autor, "texto": m.texto, "importe": m.importe,
                        "propietario": m.propietario, "moderador": m.moderador,
                    })
                })
                .collect();
            json!({ "mensajes": mensajes, "siguiente": chat.siguiente, "espera": chat.espera.as_millis() as u64 })
        }
        _ => json!({ "error": "acción desconocida" }),
    })
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn siempre_responde() {
        let c = Cliente::con_direccion(&std::env::temp_dir().join("butaca-puente"), "http://127.0.0.1:1");
        assert_eq!(llamar(&c, "conectada", ""), r#"{"conectada":false}"#);
        for accion in ["ficha", "valorar", "suscribir", "listas", "guardar", "crear_lista", "visto", "chat", "otra"] {
            let v: Value = serde_json::from_str(&llamar(&c, accion, r#"{"id":"x"}"#)).unwrap();
            assert!(v["error"].is_string(), "{accion}");
        }
    }
}
