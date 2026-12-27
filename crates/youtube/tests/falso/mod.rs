//! Minimal imitation of the answers that the crate consumes. All its contents are invented.
#![allow(dead_code)]

use serde_json::{Value, json};
use std::sync::{Arc, Mutex};

pub struct Falso {
    pub base: String,
    /// "path body", in order of arrival.
    pub peticiones: Arc<Mutex<Vec<String>>>,
}

pub fn ficha(id: &str, titulo: &str, canal: &str, detalle: &[&str], duracion: &str, visto: u8) -> Value {
    let mut capas = vec![json!({ "thumbnailOverlayTimeStatusRenderer": {
        "text": { "simpleText": duracion }, "style": if duracion == "LIVE" { "LIVE" } else { "DEFAULT" } } })];
    if visto > 0 {
        capas.push(json!({ "thumbnailOverlayResumePlaybackRenderer": { "percentDurationWatched": visto } }));
    }
    let trozos: Vec<Value> =
        detalle.iter().map(|t| json!({ "lineItemRenderer": { "text": { "simpleText": t } } })).collect();
    json!({ "tileRenderer": {
        "contentType": "TILE_CONTENT_TYPE_VIDEO", "contentId": id,
        "header": { "tileHeaderRenderer": { "thumbnailOverlays": capas } },
        "metadata": { "tileMetadataRenderer": { "title": { "simpleText": titulo }, "lines": [
            { "lineRenderer": { "items": [{ "lineItemRenderer": { "text": { "runs": [{ "text": canal }] } } }] } },
            { "lineRenderer": { "items": trozos } },
        ] } },
        "onSelectCommand": { "watchEndpoint": { "videoId": id } },
        "menu": [{ "feedbackEndpoint": { "feedbackToken": format!("NO-{id}") } }, { "browseEndpoint": { "browseId": "UColla" } }],
    } })
}

fn lista(id: &str, titulo: &str, detalle: &str) -> Value {
    json!({ "tileRenderer": {
        "contentType": "TILE_CONTENT_TYPE_PLAYLIST", "contentId": id,
        "metadata": { "tileMetadataRenderer": { "title": { "simpleText": titulo }, "lines": [
            { "lineRenderer": { "items": [{ "lineItemRenderer": { "text": { "simpleText": detalle } } }] } } ] } },
        "onSelectCommand": { "browseEndpoint": { "browseId": format!("VL{id}") } },
    } })
}

/// The kind of card that searches bring since the end of 2026.
pub fn ficha_nueva(tipo: &str, id: &str, titulo: &str, partes: &[(&str, &str)], duracion: &str) -> Value {
    let partes: Vec<Value> = partes
        .iter()
        .map(|(corto, largo)| match *largo {
            "" => json!({ "text": { "content": corto } }),
            _ => json!({ "text": { "content": corto }, "accessibilityLabel": largo }),
        })
        .collect();
    let estilo = if duracion == "EN DIRECTO" { "THUMBNAIL_OVERLAY_BADGE_STYLE_LIVE" } else { "THUMBNAIL_OVERLAY_BADGE_STYLE_DEFAULT" };
    json!({ "lockupViewModel": {
        "contentType": format!("LOCKUP_CONTENT_TYPE_{tipo}"), "contentId": id,
        "contentImage": { "thumbnailViewModel": {
            "image": { "sources": [{ "url": "https://ejemplo/i.jpg", "width": 320 }] },
            "overlays": [{ "thumbnailBottomOverlayViewModel": { "badges": [{ "thumbnailBadgeViewModel": { "text": duracion, "badgeStyle": estilo } }] } }] } },
        "metadata": { "lockupMetadataViewModel": { "title": { "content": titulo },
            "metadata": { "contentMetadataViewModel": { "metadataRows": [{ "metadataParts": partes }] } } } },
    } })
}

fn continuacion(t: &str) -> Value {
    json!([{ "nextContinuationData": { "continuation": t } }])
}

fn estante(fichas: Vec<Value>) -> Value {
    json!({ "shelfRenderer": { "content": { "horizontalListRenderer": {
        "items": fichas, "continuations": continuacion("DEL-ESTANTE") } } } })
}

fn videos() -> Vec<Value> {
    vec![
        ficha("vid00000001", "Cómo se restaura un telescopio de 1890 pieza a pieza", "Taller de Óptica", &["184 mil visualizaciones", "•", "hace 2 días"], "28:14", 0),
        ficha("vid00000002", "Cocido madrileño en tres vuelcos", "La Olla Lenta", &["52 mil visualizaciones", "•", "hace 6 horas"], "17:42", 35),
        ficha("vid00000003", "Cámara en vivo: estrecho de Gibraltar", "Costa Abierta", &["318 usuarios viéndolo"], "LIVE", 0),
        ficha("vid00000004", "Por qué los puentes romanos siguen en pie: ingeniería, cal y dos mil años de paciencia", "Obra Pública", &["4K", "1,2 M de visualizaciones", "•", "hace 3 semanas"], "41:03", 100),
    ]
}

fn responder(ruta: &str, cuerpo: &str) -> (u16, String) {
    let v: Value = serde_json::from_str(cuerpo).unwrap_or(Value::Null);
    let bien = |v: Value| (200, v.to_string());
    let camino = ruta.split('?').next().unwrap();
    match camino {
        "/tv" => (200, r#"<script id="base-js" src="/s/base.js"></script>{"visitorData":"VISITA\u003d"}"#.into()),
        "/s/base.js" => (200, r#"x={clientId:"tv-1.apps.googleusercontent.com",Zz:"SECRETO1"};y={clientId:"no.apps.googleusercontent.com",Zz:"NO"}"#.into()),
        "/o/oauth2/device/code" if v["client_id"] == "tv-1.apps.googleusercontent.com" => bien(json!({
            "device_code": "DISP", "user_code": "ABC-DEF-GHJ", "verification_url": "https://www.youtube.com/activate", "interval": 1, "expires_in": 60 })),
        "/o/oauth2/token" if v["code"] == "DISP" => bien(json!({ "access_token": "A1", "refresh_token": "R1", "expires_in": 3600 })),
        "/o/oauth2/token" if v["code"] == "ESPERA" => (428, json!({ "error": "authorization_pending" }).to_string()),
        "/o/oauth2/token" if v["refresh_token"] == "R1" => bien(json!({ "access_token": "A2", "expires_in": 3600 })),
        "/o/oauth2/token" => (400, json!({ "error": "invalid_grant" }).to_string()),
        "/o/oauth2/revoke" => bien(json!({})),
        "/youtubei/v1/account/accounts_list" => bien(json!({ "contents": [
            { "accountItem": { "accountName": { "simpleText": "Otra" }, "isSelected": false } },
            { "accountItem": { "accountName": { "simpleText": "Lucía Prado" }, "isSelected": true } }] })),
        "/youtubei/v1/navigation/resolve_url" => bien(json!({ "endpoint": { "browseEndpoint": { "browseId": "UCresuelto" } } })),
        "/youtubei/v1/search" => bien(json!({ "contents": { "sectionListRenderer": { "contents": [estante(match v["params"].as_str() {
            Some("EgIQAQ==") => vec![
                videos().remove(1),
                ficha_nueva("SHORT", "vid0000000s", "Un corto", &[("Alguien", "")], ""),
                ficha_nueva("VIDEO", "vid00000005", "Pan de masa madre sin amasar", &[("La Olla Lenta", ""), ("9,1 K", "9,1 mil visualizaciones"), ("hace 1 a", "hace 1 año")], "12:20"),
            ],
            Some("EgIQAg==") => vec![ficha_nueva("CHANNEL", "UColla", "La Olla Lenta", &[("52 K", "52 mil suscriptores")], "")],
            Some("EgIQAw==") => vec![lista("PLbusca", "Recetas de cuchara", "La Olla Lenta")],
            _ => vec![],
        })] } } })),
        "/youtubei/v1/browse" if v["context"]["client"]["clientName"] == "WEB" => bien(json!({
            "metadata": { "channelMetadataRenderer": { "title": "La Olla Lenta" } },
            "contents": [
                { "videoRenderer": { "videoId": "vid00000006", "title": { "runs": [{ "text": "Lentejas de toda la vida" }] }, "lengthText": { "simpleText": "9:10" },
                    "viewCountText": { "simpleText": "3 mil visualizaciones" }, "publishedTimeText": { "simpleText": "hace 1 día" } } },
                { "shortsLockupViewModel": { "onTap": { "innertubeCommand": { "reelWatchEndpoint": { "videoId": "vid0000000s" } } },
                    "overlayMetadata": { "primaryText": { "content": "Un corto" }, "secondaryText": { "content": "9 mil visualizaciones" } } } },
                { "continuationItemRenderer": { "continuationEndpoint": { "continuationCommand": { "token": "WEB-2" } } } } ] })),
        "/youtubei/v1/browse" => bien(match (v["browseId"].as_str(), v["continuation"].as_str()) {
            (Some("FEsubscriptions"), _) => {
                let canal = |n: &str, t: &str, nuevo: bool| json!({ "tabRenderer": { "title": n,
                    "thumbnail": { "thumbnails": [{ "url": "//yt3.example/a", "width": 88 }] },
                    "presentationStyle": { "style": if nuevo { "NEW_CONTENT" } else { "NONE" } },
                    "content": { "tvSurfaceContentRenderer": { "continuation": { "reloadContinuationData": { "continuation": t } } } } } });
                json!({ "contents": [
                    { "tabRenderer": { "title": "Todo", "content": { "gridRenderer": { "items": videos(), "continuations": continuacion("SUS-2") } } } },
                    canal("La Olla Lenta", "CANAL-1", true), canal("Obra Pública", "CANAL-2", false), canal("Taller de Óptica", "CANAL-3", false) ] })
            }
            (Some("FEplaylist_aggregation"), _) => json!({ "gridRenderer": { "items": [
                lista("WL", "Watch later", ""), lista("PLviaje", "Viaje a Asturias", "12 vídeos"), lista("PLcocina", "Cocina de los domingos", "48 vídeos")] } }),
            (Some("UColla"), _) => json!({
                "channelHeaderRenderer": { "title": { "simpleText": "La Olla Lenta" }, "subscribeButtonRenderer": { "subscribed": true } },
                "contents": estante(videos()) }),
            (Some(_), _) => json!({ "contents": { "sectionListRenderer": {
                "contents": [estante(videos()), estante(vec![videos().remove(0)])], "continuations": continuacion("MAS") } } }),
            (_, Some("MAS")) => json!({ "continuationContents": { "sectionListContinuation": { "contents": [estante(vec![
                ficha("vid00000005", "Pan de masa madre sin amasar", "La Olla Lenta", &["9,1 mil visualizaciones"], "12:20", 0)])] } } }),
            _ => json!({ "gridContinuation": { "items": [videos().remove(1)] } }),
        }),
        "/youtubei/v1/like/like" | "/youtubei/v1/like/removelike" | "/youtubei/v1/subscription/subscribe" | "/youtubei/v1/feedback"
        | "/youtubei/v1/playlist/create" => bien(json!({})),
        "/youtubei/v1/browse/edit_playlist" => bien(json!({ "status": if v["playlistId"] == "WL" { "STATUS_SUCCEEDED" } else { "STATUS_FAILED" } })),
        "/youtubei/v1/playlist/get_add_to_playlist" => bien(json!({ "contents": [
            { "playlistAddToOptionRenderer": { "playlistId": "WL", "title": { "simpleText": "Ver más tarde" }, "containsSelectedVideos": "ALL" } },
            { "playlistAddToOptionRenderer": { "playlistId": "PLviaje", "title": { "simpleText": "Viaje a Asturias" }, "containsSelectedVideos": "NONE" } }] })),
        "/youtubei/v1/next" => bien(json!({
            "likeButtonRenderer": { "target": { "videoId": v["videoId"] }, "likeStatus": "LIKE" },
            "videoOwnerRenderer": { "subscribeButton": { "subscribeButtonRenderer": { "channelId": "UColla", "subscribed": true } } },
            "resultados": videos() })),
        "/youtubei/v1/player" => bien(json!({ "playbackTracking": { "videostatsWatchtimeUrl": {
            "baseUrl": "https://s.youtube.com/api/stats/watchtime?cl=1&ei=EI1&vm=VM%3D&of=OF1&len=5" } } })),
        "/api/stats/playback" | "/api/stats/watchtime" => (204, String::new()),
        "/sugerencias" => (200, r#"["coci",["cocido madrileño","cocina fácil"],[],{}]"#.into()),
        "/youtubei/v1/live_chat/get_live_chat" => bien(json!({ "continuationContents": { "liveChatContinuation": {
            "continuations": [{ "invalidationContinuationData": { "timeoutMs": 10000, "continuation": "CHAT-2" } }],
            "actions": [
                { "addChatItemAction": { "item": { "liveChatTextMessageRenderer": { "id": "1", "authorName": { "simpleText": "Ana" },
                    "message": { "runs": [{ "text": "Hola " }, { "emoji": { "emojiId": "👋" } }, { "emoji": { "isCustomEmoji": true, "shortcuts": [":ola:"] } }] },
                    "authorBadges": [{ "liveChatAuthorBadgeRenderer": { "icon": { "iconType": "MODERATOR" } } }] } } } },
                { "addChatItemAction": { "item": { "liveChatPaidMessageRenderer": { "id": "2", "authorName": { "simpleText": "Luis" }, "purchaseAmountText": { "simpleText": "5,00 €" } } } } },
                { "addChatItemAction": { "item": { "liveChatPlaceholderItemRenderer": { "id": "3" } } } } ] } } })),
        _ => (404, "{}".into()),
    }
}

pub fn arrancar() -> Falso {
    let servidor = tiny_http::Server::http("127.0.0.1:0").unwrap();
    let base = format!("http://{}", servidor.server_addr());
    let peticiones = Arc::new(Mutex::new(Vec::new()));
    let registro = peticiones.clone();
    std::thread::spawn(move || {
        for mut p in servidor.incoming_requests() {
            let mut cuerpo = String::new();
            p.as_reader().read_to_string(&mut cuerpo).unwrap();
            let permiso = p.headers().iter().find(|h| h.field.equiv("Authorization")).map(|h| h.value.to_string());
            registro.lock().unwrap().push(format!("{} [{}] {cuerpo}", p.url(), permiso.as_deref().unwrap_or("-")));
            let caducado = permiso.as_deref() == Some("Bearer VIEJO");
            let (estado, texto) = if caducado { (401, "{}".into()) } else { responder(p.url(), &cuerpo) };
            let _ = p.respond(tiny_http::Response::from_string(texto).with_status_code(estado));
        }
    });
    Falso { base, peticiones }
}
