//! Turns the answers of YouTube's TV interface into our model.
//!
//! It looks for the pieces by name at any depth instead of following a fixed path,
//! so that it survives most reshuffles of the page around them.

use crate::modelo::{Coleccion, Origen, Pagina, Video};
use serde_json::Value;

pub fn pagina(v: &Value) -> Pagina {
    let mut p = Pagina { siguiente: continuacion(v, false).map(Origen::Continuar), ..Default::default() };
    // YouTube is moving from the first kind of card to the second, page by page.
    recorrer(v, "tileRenderer", &mut |f| leer_ficha(f, &mut p));
    recorrer(v, "lockupViewModel", &mut |f| leer_ficha_nueva(f, &mut p, true));
    recorrer(v, "entityMetadataRenderer", &mut |e| {
        if p.titulo.is_empty() {
            p.titulo = texto(&e["title"]);
        }
    });
    recorrer(v, "channelHeaderRenderer", &mut |e| {
        if p.titulo.is_empty() {
            p.titulo = texto(&e["title"]);
        }
    });
    p
}

/// Search results come in a single shelf, so there the shelf's token is the one that counts.
pub fn resultados(v: &Value) -> Pagina {
    Pagina { siguiente: continuacion(v, true).map(Origen::ContinuarBusqueda), ..pagina(v) }
}

/// One tab of a channel, as the website brings it. Its cards leave the channel's name out.
pub fn pagina_web(v: &Value) -> Pagina {
    let mut p = Pagina::default();
    recorrer(v, "channelMetadataRenderer", &mut |m| p.titulo = texto(&m["title"]));
    recorrer(v, "continuationItemRenderer", &mut |c| {
        if let Some(t) = c["continuationEndpoint"]["continuationCommand"]["token"].as_str() {
            p.siguiente = Some(Origen::ContinuarWeb(t.into()));
        }
    });
    recorrer(v, "lockupViewModel", &mut |f| leer_ficha_nueva(f, &mut p, false));
    let mut anadir_video = |id: &str, titulo: String, detalle: Vec<String>, duracion: String, directo, corto| {
        if !id.is_empty() && !titulo.is_empty() {
            let v = Video {
                id: id.into(),
                titulo,
                detalle: detalle.into_iter().filter(|t| !t.is_empty()).collect::<Vec<_>>().join(" · "),
                duracion: if directo { "EN DIRECTO".into() } else { duracion },
                miniatura: format!("https://i.ytimg.com/vi/{id}/mqdefault.jpg"),
                directo,
                corto,
                ..Default::default()
            };
            anadir(v, &mut p);
        }
    };
    recorrer(v, "videoRenderer", &mut |f| {
        let mut directo = false;
        recorrer(&f["thumbnailOverlays"], "style", &mut |e| directo |= e == "LIVE");
        let detalle = vec![texto(&f["viewCountText"]), texto(&f["publishedTimeText"])];
        anadir_video(f["videoId"].as_str().unwrap_or(""), texto(&f["title"]), detalle, texto(&f["lengthText"]), directo, false);
    });
    recorrer(v, "shortsLockupViewModel", &mut |f| {
        let id = f["onTap"]["innertubeCommand"]["reelWatchEndpoint"]["videoId"].as_str().unwrap_or("");
        let datos = &f["overlayMetadata"];
        anadir_video(id, texto(&datos["primaryText"]), vec![texto(&datos["secondaryText"])], String::new(), false, true);
    });
    p
}

/// Subscribed channels: the TV shows them as tabs of the subscriptions page.
pub fn canales(v: &Value) -> Vec<Coleccion> {
    let mut canales = Vec::new();
    recorrer(v, "tabRenderer", &mut |t| {
        let Some(token) = t["content"]["tvSurfaceContentRenderer"]["continuation"]["reloadContinuationData"]
            ["continuation"]
            .as_str()
        else {
            return;
        };
        // Only channels carry a picture; "All" and other filters do not.
        let miniatura = miniatura(&t["thumbnail"]);
        if miniatura.is_empty() {
            return;
        }
        let nuevo = t["presentationStyle"]["style"] == "NEW_CONTENT";
        canales.push(Coleccion {
            origen: Origen::Continuar(token.into()),
            titulo: texto(&t["title"]),
            detalle: if nuevo { "Vídeos nuevos".into() } else { String::new() },
            miniatura,
        });
    });
    canales
}

pub fn nombre_de_cuenta(v: &Value) -> Option<String> {
    let mut nombre = None;
    recorrer(v, "accountItem", &mut |c| {
        if nombre.is_none() || c["isSelected"] == true {
            nombre = Some(texto(&c["accountName"]));
        }
    });
    nombre.filter(|n| !n.is_empty())
}

fn leer_ficha(f: &Value, p: &mut Pagina) {
    let datos = &f["metadata"]["tileMetadataRenderer"];
    let cabecera = &f["header"]["tileHeaderRenderer"];
    let titulo = texto(&datos["title"]);
    let mut lineas = lineas(datos);
    let orden = &f["onSelectCommand"];
    let id = f["contentId"].as_str().unwrap_or("");

    match f["contentType"].as_str().unwrap_or("") {
        tipo @ ("TILE_CONTENT_TYPE_VIDEO" | "TILE_CONTENT_TYPE_SHORTS") => {
            let id = orden["watchEndpoint"]["videoId"].as_str().or(orden["reelWatchEndpoint"]["videoId"].as_str()).unwrap_or(id);
            if id.is_empty() || titulo.is_empty() {
                return;
            }
            let mut v = Video {
                id: id.into(),
                titulo,
                miniatura: format!("https://i.ytimg.com/vi/{id}/mqdefault.jpg"),
                ..Default::default()
            };
            completar(f, &mut v);
            v.corto = tipo.ends_with("SHORTS");
            if v.corto {
                v.detalle = lineas.concat().join(" · ");
            } else {
                repartir(&mut lineas, &mut v);
            }
            for capa in cabecera["thumbnailOverlays"].as_array().into_iter().flatten() {
                let tiempo = &capa["thumbnailOverlayTimeStatusRenderer"];
                if tiempo.is_object() {
                    v.directo = tiempo["style"] == "LIVE";
                    v.duracion = if v.directo { "EN DIRECTO".into() } else { texto(&tiempo["text"]) };
                }
                if let Some(n) = capa["thumbnailOverlayResumePlaybackRenderer"]["percentDurationWatched"].as_u64() {
                    v.visto = n.min(100) as u8;
                }
            }
            anadir(v, p);
        }
        "TILE_CONTENT_TYPE_PLAYLIST" | "TILE_CONTENT_TYPE_CHANNEL" => {
            let destino = orden["browseEndpoint"]["browseId"]
                .as_str()
                .map(str::to_owned)
                .or_else(|| orden["watchEndpoint"]["playlistId"].as_str().map(|l| format!("VL{l}")))
                .or_else(|| match id {
                    "" => None,
                    _ if id.starts_with("UC") || id.starts_with("VL") => Some(id.to_owned()),
                    _ => Some(format!("VL{id}")),
                });
            if let (Some(destino), false) = (destino, titulo.is_empty()) {
                p.colecciones.push(Coleccion {
                    origen: Origen::Pagina(destino),
                    titulo,
                    detalle: lineas.concat().join(" · "),
                    miniatura: miniatura(&cabecera["thumbnail"]),
                });
            }
        }
        // Search suggestions and promotional tiles are left out on purpose.
        _ => {}
    }
}

fn leer_ficha_nueva(f: &Value, p: &mut Pagina, con_canal: bool) {
    let datos = &f["metadata"]["lockupMetadataViewModel"];
    let titulo = texto(&datos["title"]);
    let id = f["contentId"].as_str().unwrap_or("");
    if id.is_empty() || titulo.is_empty() {
        return;
    }
    let mut lineas: Vec<Vec<String>> = datos["metadata"]["contentMetadataViewModel"]["metadataRows"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|fila| {
            let partes = fila["metadataParts"].as_array().into_iter().flatten();
            // The label is the long version: "688 mil visualizaciones" instead of "688 K".
            let leer = |p: &Value| p["accessibilityLabel"].as_str().map_or_else(|| texto(&p["text"]), str::to_owned);
            partes.map(leer).filter(|t| !t.is_empty()).collect()
        })
        .filter(|l: &Vec<String>| !l.is_empty())
        .collect();

    match f["contentType"].as_str().unwrap_or("") {
        tipo @ ("LOCKUP_CONTENT_TYPE_VIDEO" | "LOCKUP_CONTENT_TYPE_SHORT") => {
            let mut v = Video {
                id: id.into(),
                titulo,
                miniatura: format!("https://i.ytimg.com/vi/{id}/mqdefault.jpg"),
                ..Default::default()
            };
            completar(f, &mut v);
            v.corto = tipo.ends_with("SHORT");
            if con_canal {
                repartir(&mut lineas, &mut v);
            } else {
                v.detalle = lineas.concat().join(" · ");
            }
            recorrer(&f["contentImage"], "thumbnailBadgeViewModel", &mut |b| {
                let t = texto(&b["text"]);
                if b["badgeStyle"].as_str().is_some_and(|e| e.ends_with("_LIVE")) {
                    v.directo = true;
                    v.duracion = "EN DIRECTO".into();
                } else if v.duracion.is_empty() && t.contains(':') {
                    v.duracion = t;
                }
            });
            recorrer(&f["contentImage"], "thumbnailOverlayProgressBarViewModel", &mut |b| {
                v.visto = b["startPercent"].as_u64().unwrap_or(0).min(100) as u8;
            });
            anadir(v, p);
        }
        tipo @ ("LOCKUP_CONTENT_TYPE_PLAYLIST" | "LOCKUP_CONTENT_TYPE_PODCAST" | "LOCKUP_CONTENT_TYPE_CHANNEL") => {
            let canal = tipo.ends_with("CHANNEL");
            let mut imagen = String::new();
            recorrer(&f["contentImage"], "image", &mut |i| {
                if imagen.is_empty() {
                    imagen = miniatura(i);
                }
            });
            p.colecciones.push(Coleccion {
                origen: Origen::Pagina(if canal || id.starts_with("VL") { id.into() } else { format!("VL{id}") }),
                titulo,
                detalle: lineas.concat().join(" · "),
                miniatura: imagen,
            });
        }
        _ => {}
    }
}

/// What the card's menu knows: the channel, and how to say "not interested".
fn completar(f: &Value, v: &mut Video) {
    recorrer(f, "browseId", &mut |b| {
        if let Some(id) = b.as_str().filter(|b| v.canal_id.is_empty() && b.starts_with("UC")) {
            v.canal_id = id.into();
        }
    });
    recorrer(f, "feedbackToken", &mut |t| {
        if let Some(t) = t.as_str().filter(|_| v.testigo.is_empty()) {
            v.testigo = t.into();
        }
    });
}

/// The channel comes first, sometimes on a line of its own and sometimes followed by the rest.
fn repartir(lineas: &mut [Vec<String>], v: &mut Video) {
    if let Some(primera) = lineas.first_mut() {
        v.canal = primera.remove(0);
        v.detalle = lineas.concat().join(" · ");
    }
}

/// The same video may come in two shelves of the home page.
fn anadir(v: Video, p: &mut Pagina) {
    if !p.videos.iter().any(|o| o.id == v.id) {
        p.videos.push(v);
    }
}

/// Texts of each line. No line is empty.
fn lineas(datos: &Value) -> Vec<Vec<String>> {
    datos["lines"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|l| {
            l["lineRenderer"]["items"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|i| {
                    let i = &i["lineItemRenderer"];
                    let t = texto(&i["text"]);
                    if t.is_empty() { texto(&i["badge"]["metadataBadgeRenderer"]["label"]) } else { t }
                })
                .filter(|t| !matches!(t.as_str(), "" | "•" | "·"))
                .collect()
        })
        .filter(|l: &Vec<String>| !l.is_empty())
        .collect()
}

/// The page's own "next" token. Each shelf has one too, which only makes that shelf longer.
fn continuacion(v: &Value, de_estante: bool) -> Option<String> {
    let mut nivel = vec![v];
    while !nivel.is_empty() {
        let mut inferior = Vec::new();
        for nodo in nivel {
            match nodo {
                Value::Object(o) => {
                    if let Some(t) = o.get("nextContinuationData").and_then(|d| d["continuation"].as_str()) {
                        return Some(t.into());
                    }
                    inferior.extend(o.iter().filter(|(k, _)| de_estante || *k != "horizontalListRenderer").map(|(_, v)| v));
                }
                Value::Array(a) => inferior.extend(a),
                _ => {}
            }
        }
        nivel = inferior;
    }
    None
}

pub(crate) fn recorrer<'a>(v: &'a Value, clave: &str, f: &mut dyn FnMut(&'a Value)) {
    match v {
        Value::Object(o) => {
            for (k, hijo) in o {
                if k == clave {
                    f(hijo);
                }
                recorrer(hijo, clave, f);
            }
        }
        Value::Array(a) => a.iter().for_each(|hijo| recorrer(hijo, clave, f)),
        _ => {}
    }
}

/// Texts come as a plain string, as `simpleText`, as `content` or split into `runs`.
pub(crate) fn texto(v: &Value) -> String {
    if let Some(t) = v.as_str().or(v["simpleText"].as_str()).or(v["content"].as_str()) {
        return t.trim().into();
    }
    let trozos = v["runs"].as_array().into_iter().flatten();
    trozos.filter_map(|r| r["text"].as_str()).collect::<String>().trim().into()
}

/// The smallest picture that still looks sharp on a list row.
fn miniatura(v: &Value) -> String {
    let todas = v["thumbnails"].as_array().or(v["sources"].as_array()).map(Vec::as_slice).unwrap_or(&[]);
    let elegida = todas.iter().find(|t| t["width"].as_u64() >= Some(300)).or(todas.last());
    let url = elegida.and_then(|t| t["url"].as_str()).unwrap_or("");
    if url.starts_with("//") { format!("https:{url}") } else { url.into() }
}
