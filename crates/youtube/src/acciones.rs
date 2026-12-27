//! What changes something in the user's account, and what surrounds a video while it plays.

use crate::cliente::Cliente;
use crate::constantes as c;
use crate::error::{Error, Result};
use crate::lector::{self, recorrer, texto};
use crate::modelo::{ChatDirecto, Ficha, ListaPropia, Mensaje, Origen, Pagina, Pestana, Seccion, Valoracion};
use serde_json::{Value, json};
use std::time::{Duration, Instant};

/// Playback already reported to the history: video, its addresses, last second and when.
#[derive(Default)]
pub(crate) struct Seguimiento(Option<(String, Vec<(String, String)>, f64, Instant)>);

impl Cliente {
    fn exigir_cuenta(&self) -> Result<()> {
        if self.almacen.conectada() { Ok(()) } else { Err(Error::SinSesion) }
    }

    fn accion(&self, ruta: &str, cuerpo: Value) -> Result<Value> {
        self.exigir_cuenta()?;
        self.consultar(ruta, cuerpo)
    }

    pub fn valorar(&self, video: &str, v: Valoracion) -> Result<()> {
        let ruta = match v {
            Valoracion::MeGusta => "like/like",
            Valoracion::NoMeGusta => "like/dislike",
            Valoracion::Ninguna => "like/removelike",
        };
        self.accion(ruta, json!({ "target": { "videoId": video } })).map(drop)
    }

    pub fn suscribir(&self, canal: &str, si: bool) -> Result<()> {
        let ruta = if si { "subscription/subscribe" } else { "subscription/unsubscribe" };
        self.accion(ruta, json!({ "channelIds": [canal], "params": "" })).map(drop)
    }

    /// The user's lists, and whether each one holds the video.
    pub fn listas_para(&self, video: &str) -> Result<Vec<ListaPropia>> {
        let v = self.accion("playlist/get_add_to_playlist", json!({ "videoIds": [video] }))?;
        let mut listas = Vec::new();
        recorrer(&v, "playlistAddToOptionRenderer", &mut |l| {
            if let Some(id) = l["playlistId"].as_str() {
                listas.push(ListaPropia {
                    id: id.into(),
                    titulo: texto(&l["title"]),
                    contiene: l["containsSelectedVideos"] == "ALL",
                });
            }
        });
        if listas.is_empty() { Err(Error::Cambio("tus listas")) } else { Ok(listas) }
    }

    pub fn guardar_en_lista(&self, lista: &str, video: &str, si: bool) -> Result<()> {
        let accion = if si {
            json!({ "action": "ACTION_ADD_VIDEO", "addedVideoId": video })
        } else {
            json!({ "action": "ACTION_REMOVE_VIDEO_BY_VIDEO_ID", "removedVideoId": video })
        };
        let v = self.accion("browse/edit_playlist", json!({ "playlistId": lista, "actions": [accion] }))?;
        match v["status"].as_str() {
            Some("STATUS_FAILED") => Err(Error::Rechazado("no se ha podido cambiar la lista.".into())),
            _ => Ok(()),
        }
    }

    pub fn crear_lista(&self, titulo: &str, video: &str) -> Result<()> {
        self.accion("playlist/create", json!({ "title": titulo, "videoIds": [video] })).map(drop)
    }

    /// `testigo` comes with each recommended video.
    pub fn no_me_interesa(&self, testigo: &str) -> Result<()> {
        self.accion("feedback", json!({ "feedbackTokens": [testigo] })).map(drop)
    }

    /// State of the video in the account and what to watch next.
    pub fn ficha(&self, video: &str) -> Result<Ficha> {
        let v = self.consultar("next", json!({ "videoId": video, "racyCheckOk": true, "contentCheckOk": true }))?;
        let mut f = Ficha::default();
        recorrer(&v, "likeButtonRenderer", &mut |b| {
            if b["target"]["videoId"] == video {
                f.valoracion = match b["likeStatus"].as_str() {
                    Some("LIKE") => Valoracion::MeGusta,
                    Some("DISLIKE") => Valoracion::NoMeGusta,
                    _ => Valoracion::Ninguna,
                };
            }
        });
        recorrer(&v, "videoOwnerRenderer", &mut |d| {
            recorrer(d, "subscribeButtonRenderer", &mut |b| {
                if f.canal_id.is_empty() {
                    f.canal_id = b["channelId"].as_str().unwrap_or("").into();
                    f.suscrito = b["subscribed"] == true;
                }
            });
        });
        recorrer(&v, "videoMetadataRenderer", &mut |m| f.titulo = texto(&m["title"]));
        f.relacionados = lector::pagina(&v).videos;
        f.relacionados.retain(|r| r.id != video);
        Ok(f)
    }

    pub fn canal(&self, id: &str, pestana: Pestana) -> Result<Pagina> {
        if let Some(parametros) = pestana.parametros() {
            let mut p = lector::pagina_web(&self.consultar_web(json!({ "browseId": id, "params": parametros }))?);
            for v in &mut p.videos {
                v.canal = p.titulo.clone();
                v.canal_id = id.into();
            }
            return Ok(p);
        }
        let v = self.consultar("browse", json!({ "browseId": id }))?;
        let mut p = lector::pagina(&v);
        recorrer(&v, "channelHeaderRenderer", &mut |h| {
            recorrer(h, "subscribeButtonRenderer", &mut |b| p.suscrito = Some(b["subscribed"] == true));
        });
        Ok(p)
    }

    pub fn seccion(&self, s: Seccion) -> Result<Pagina> {
        self.abrir(&Origen::Pagina(s.pagina().into()))
    }

    /// Suggestions while typing.
    pub fn sugerencias(&self, principio: &str) -> Result<Vec<String>> {
        let url = if self.base == c::SITIO { c::SUGERENCIAS.to_owned() } else { format!("{}/sugerencias", self.base) };
        let mut r = self
            .agente
            .get(url)
            .query_pairs([("client", "firefox"), ("ds", "yt"), ("hl", "es"), ("oe", "utf-8"), ("q", principio)])
            .call()?;
        let v: Value = r.body_mut().read_json().map_err(|_| Error::Cambio("sugerencias"))?;
        Ok(v[1].as_array().into_iter().flatten().filter_map(|s| s.as_str().map(str::to_owned)).collect())
    }

    // ---- Live chat ----

    pub fn chat(&self, testigo: &str) -> Result<ChatDirecto> {
        let v = self.consultar("live_chat/get_live_chat", json!({ "continuation": testigo }))?;
        let v = &v["continuationContents"]["liveChatContinuation"];
        let mut chat = ChatDirecto { espera: Duration::from_secs(5), ..Default::default() };
        for siguiente in v["continuations"].as_array().into_iter().flatten() {
            for datos in siguiente.as_object().into_iter().flat_map(|o| o.values()) {
                if let Some(t) = datos["continuation"].as_str() {
                    chat.siguiente = Some(t.into());
                    let ms = datos["timeoutMs"].as_u64().unwrap_or(5000);
                    // Messages in between arrive together: a shorter wait keeps the chat alive.
                    chat.espera = Duration::from_millis(ms.clamp(1500, 5000));
                }
            }
        }
        for accion in v["actions"].as_array().into_iter().flatten() {
            let item = &accion["addChatItemAction"]["item"];
            for (tipo, m) in item.as_object().into_iter().flatten() {
                if !matches!(
                    tipo.as_str(),
                    "liveChatTextMessageRenderer" | "liveChatPaidMessageRenderer" | "liveChatMembershipItemRenderer"
                ) {
                    continue;
                }
                let mut insignias = Vec::new();
                recorrer(&m["authorBadges"], "iconType", &mut |i| insignias.push(i.as_str().unwrap_or("").to_owned()));
                let cuerpo = if m["message"].is_null() { &m["headerSubtext"] } else { &m["message"] };
                chat.mensajes.push(Mensaje {
                    id: m["id"].as_str().unwrap_or("").into(),
                    autor: texto(&m["authorName"]),
                    texto: con_emojis(cuerpo),
                    importe: texto(&m["purchaseAmountText"]),
                    propietario: insignias.iter().any(|i| i == "OWNER"),
                    moderador: insignias.iter().any(|i| i == "MODERATOR"),
                });
            }
        }
        Ok(chat)
    }

    // ---- History ----

    /// Tells the account up to where a video has been watched, so that it shows in the history
    /// and other devices go on from there.
    pub fn anotar_visto(&self, video: &str, segundo: f64, duracion: f64) -> Result<()> {
        self.exigir_cuenta()?;
        let mut guardado = self.seguimiento.lock().unwrap();
        let vigente = guardado.0.as_ref().filter(|(v, _, _, cuando)| {
            v == video && cuando.elapsed() < Duration::from_secs(30 * 60)
        });
        let nuevo = vigente.is_none();
        let (campos, antes) = match vigente {
            Some((_, campos, antes, _)) => (campos.clone(), *antes),
            None => (self.datos_de_seguimiento(video)?, if segundo < 180.0 { 0.0 } else { segundo }),
        };
        let casi_entero = duracion > 0.0 && duracion - segundo < duracion * 0.05;
        let en = |s: f64| format!("{s:.3}");
        let (desde, hasta) = if casi_entero { (duracion, duracion) } else { (antes, segundo) };
        if nuevo || casi_entero {
            let mut propios = vec![("len", en(duracion)), ("cmt", en(desde))];
            if casi_entero {
                propios.push(("final", "1".into()));
            }
            self.avisar("playback", &campos, &propios)?;
        }
        let propios =
            [("len", en(duracion)), ("st", en(desde)), ("et", en(hasta)), ("cmt", en(hasta)), ("final", "1".into())];
        self.avisar("watchtime", &campos, &propios)?;
        guardado.0 = Some((video.into(), campos, hasta, Instant::now()));
        Ok(())
    }

    fn datos_de_seguimiento(&self, video: &str) -> Result<Vec<(String, String)>> {
        let cpn = nonce();
        let v = self.consultar(
            "player",
            json!({ "videoId": video, "cpn": cpn, "racyCheckOk": true, "contentCheckOk": true }),
        )?;
        let url = v["playbackTracking"]["videostatsWatchtimeUrl"]["baseUrl"]
            .as_str()
            .ok_or(Error::Cambio("historial"))?;
        let mut campos: Vec<(String, String)> = url
            .split_once('?')
            .map_or("", |(_, q)| q)
            .split('&')
            .filter_map(|p| p.split_once('='))
            .filter(|(k, _)| matches!(*k, "ei" | "vm" | "of"))
            .map(|(k, v)| (k.into(), crate::enlaces::descifrar(v)))
            .collect();
        campos.push(("docid".into(), video.into()));
        campos.push(("cpn".into(), cpn));
        Ok(campos)
    }

    fn avisar(&self, cual: &str, campos: &[(String, String)], propios: &[(&str, String)]) -> Result<()> {
        let acceso = self.acceso(None)?.ok_or(Error::SinSesion)?;
        let r = self
            .agente
            .get(format!("{}/api/stats/{cual}", self.base))
            .query_pairs([("ns", "yt"), ("ver", "2")])
            .query_pairs(campos.iter().map(|(k, v)| (k.as_str(), v.as_str())))
            .query_pairs(propios.iter().map(|(k, v)| (*k, v.as_str())))
            .header("Authorization", format!("Bearer {acceso}"))
            .call()?;
        if r.status().is_success() { Ok(()) } else { Err(Error::Rechazado(format!("código {}", r.status()))) }
    }

    pub fn borrar_historial(&self) -> Result<()> {
        self.accion("history/clear_watch_history", json!({})).map(drop)
    }

    pub fn pausar_historial(&self, si: bool) -> Result<()> {
        let ruta = if si { "history/pause_watch_history" } else { "history/resume_watch_history" };
        self.accion(ruta, json!({})).map(drop)
    }
}

/// Chat messages mix text and emoji, and the channel's own emoji only have a name.
fn con_emojis(v: &Value) -> String {
    let Some(trozos) = v["runs"].as_array() else { return texto(v) };
    trozos
        .iter()
        .map(|t| {
            let e = &t["emoji"];
            match (t["text"].as_str(), e["isCustomEmoji"] == true) {
                (Some(t), _) => t.to_owned(),
                (None, true) => e["shortcuts"][0].as_str().unwrap_or("").to_owned(),
                (None, false) => e["emojiId"].as_str().unwrap_or("").to_owned(),
            }
        })
        .collect()
}

/// Identifier of one playback, as YouTube's player makes them.
fn nonce() -> String {
    use std::hash::{BuildHasher, RandomState};
    const LETRAS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let azar = [RandomState::new().hash_one(1), RandomState::new().hash_one(2)];
    (0..16).map(|i| LETRAS[(azar[i / 8] >> (8 * (i % 8)) & 63) as usize] as char).collect()
}
