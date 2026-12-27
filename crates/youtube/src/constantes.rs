//! Values that YouTube changes from time to time.
//!
//! When something stops working, look here first and compare with SmartTube:
//! <https://github.com/yuliskov/MediaServiceCore> (`innertube/utils/Constants.kt`,
//! `browse/v2/BrowseApiHelper.kt` and `app/models/ClientData.java`).

pub const SITIO: &str = "https://www.youtube.com";
pub const SUGERENCIAS: &str = "https://suggestqueries.google.com/complete/search";

pub const CLIENTE: &str = "TVHTML5";
pub const CLIENTE_NUMERO: &str = "7";
pub const VERSION: &str = "7.20260901.15.00";
pub const AGENTE: &str = "Mozilla/5.0 (Linux armeabi-v7a; Android 7.1.2; Fire OS 6.0) Cobalt/22.lts.3.306369-gold (unlike Gecko) v8/8.8.278.8-jit gles Starboard/13, Amazon_ATV_mediatek8695_2019/NS6294 (Amazon, AFTMM, Wireless) com.amazon.firetv.youtube/22.3.r2.v66.0";

/// The website, for the tabs of a channel, which the TV app does not have.
pub const VERSION_WEB: &str = "2.20260901.00.00";
pub const AGENTE_WEB: &str =
    "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/150.0.0.0 Safari/537.36";

pub const PORTADA: &str = "default";
pub const SUSCRIPCIONES: &str = "FEsubscriptions";
pub const HISTORIAL: &str = "FEhistory";
pub const VER_MAS_TARDE: &str = "VLWL";
pub const ME_GUSTA: &str = "VLLL";
pub const MIS_LISTAS: &str = "FEplaylist_aggregation";

pub const MUSICA: &str = "FEtopics_music";
pub const JUEGOS: &str = "FEtopics_gaming";
pub const NOTICIAS: &str = "FEtopics_news";
pub const DEPORTES: &str = "FEtopics_sports";
pub const DIRECTOS: &str = "FEtopics_live";

/// Tabs of a channel.
pub const CANAL_VIDEOS: &str = "EgZ2aWRlb3PyBgQKAjoA";
pub const CANAL_CORTOS: &str = "EgZzaG9ydHPyBgUKA5oBAA==";
pub const CANAL_DIRECTOS: &str = "EgdzdHJlYW1z8gYECgJ6AA==";
pub const CANAL_LISTAS: &str = "EglwbGF5bGlzdHPyBgQKAkIA";

/// Search filters. Without one, Shorts take almost every result.
pub const SOLO_VIDEOS: &str = "EgIQAQ==";
pub const SOLO_CANALES: &str = "EgIQAg==";
pub const SOLO_LISTAS: &str = "EgIQAw==";

pub const PERMISOS: &str =
    "http://gdata.youtube.com https://www.googleapis.com/auth/youtube-paid-content";
pub const CONCESION_DISPOSITIVO: &str = "http://oauth.net/grant_type/device/1.0";

/// Where the TV page points to its script. The first match wins.
pub const PATRONES_SCRIPT: &[&str] = &[
    r#"id="base-js" src="(.*?)""#,
    r"\.src = '(.*?m=base)'",
    r"\.src = '(.*?)'; .\.id = 'base-js'",
];
/// Public id and "secret" of the TV app inside that script. The first match is the right one.
pub const PATRON_CLIENTE: &str =
    r#"clientId:"([-\w]+\.apps\.googleusercontent\.com)",\n?[$\w]+:"(\w+)""#;
pub const PATRON_VISITANTE: &str = r#""visitorData":"(.*?)""#;
