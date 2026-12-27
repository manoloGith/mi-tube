use crate::acciones::Seguimiento;
use crate::constantes as c;
use crate::error::{Error, Result};
use crate::modelo::{Coleccion, Destino, Origen, Pagina};
use crate::sesion::Almacen;
use crate::{enlaces, lector};
use regex_lite::Regex;
use serde_json::{Value, json};
use std::path::Path;
use std::sync::Mutex;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

#[derive(Clone, Debug)]
pub struct CodigoDispositivo {
    pub dispositivo: String,
    pub usuario: String,
    pub direccion: String,
    pub intervalo: u64,
    pub caduca_en: u64,
}

#[derive(Debug, PartialEq)]
pub enum Espera {
    Pendiente,
    MasDespacio,
    Lista,
}

pub struct Cliente {
    pub(crate) agente: ureq::Agent,
    pub(crate) base: String,
    pub(crate) seguimiento: Mutex<Seguimiento>,
    pub almacen: Almacen,
    turno: Mutex<()>,
}

impl Cliente {
    pub fn nuevo(directorio: &Path) -> Self {
        Self::con_direccion(directorio, c::SITIO)
    }

    /// `base` replaces youtube.com, for tests.
    pub fn con_direccion(directorio: &Path, base: &str) -> Self {
        let agente = ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(25)))
            .http_status_as_error(false)
            .user_agent(c::AGENTE)
            .proxy(None)
            .build()
            .into();
        Self { agente, base: base.into(), seguimiento: Mutex::default(), almacen: Almacen::abrir(directorio), turno: Mutex::new(()) }
    }

    // ---- Signing in ----

    /// Reads the TV page for the identifiers its sign-in uses. They are public, and they change.
    fn preparar(&self) -> Result<()> {
        let pagina = self.descargar_texto(&format!("{}/tv", self.base))?;
        let script = c::PATRONES_SCRIPT
            .iter()
            .find_map(|p| capturar(p, &pagina))
            .ok_or(Error::Cambio("página de TV"))?;
        let script = self.completar_direccion(&script[1]);
        let hallado = capturar(c::PATRON_CLIENTE, &self.descargar_texto(&script)?);
        let hallado = match hallado {
            Some(h) => h,
            None => {
                let anterior = script.replace("/dg=0/", "/exm=base/ed=1/").replace("/m=base", "/m=main");
                capturar(c::PATRON_CLIENTE, &self.descargar_texto(&anterior)?)
                    .ok_or(Error::Cambio("identificador de TV"))?
            }
        };
        let visitante = capturar(c::PATRON_VISITANTE, &pagina).map(|v| v[1].replace("\\u003d", "="));
        self.almacen.cambiar(|s| {
            s.cliente_id = hallado[1].clone();
            s.cliente_secreto = hallado[2].clone();
            s.visitante = visitante.unwrap_or_default();
        });
        Ok(())
    }

    fn completar_direccion(&self, d: &str) -> String {
        match d {
            _ if d.starts_with("//") => format!("https:{d}"),
            _ if d.starts_with('/') => format!("{}{d}", self.base),
            _ => d.into(),
        }
    }

    fn descargar_texto(&self, url: &str) -> Result<String> {
        let mut r = self.agente.get(url).call()?;
        // The script weighs several megabytes.
        Ok(r.body_mut().with_config().limit(40 << 20).read_to_string()?)
    }

    fn oauth(&self, ruta: &str, cuerpo: Value) -> Result<Value> {
        let mut r = self.agente.post(format!("{}/o/oauth2/{ruta}", self.base)).send_json(cuerpo)?;
        r.body_mut().read_json().map_err(|_| Error::Cambio("inicio de sesión"))
    }

    pub fn pedir_codigo(&self) -> Result<CodigoDispositivo> {
        self.preparar()?;
        let s = self.almacen.leer();
        let v = self.oauth(
            "device/code",
            json!({
                "client_id": s.cliente_id, "device_id": s.dispositivo,
                "model_name": "ytlr::", "scope": c::PERMISOS,
            }),
        )?;
        let (Some(dispositivo), Some(usuario)) = (v["device_code"].as_str(), v["user_code"].as_str()) else {
            return Err(rechazo(&v));
        };
        Ok(CodigoDispositivo {
            dispositivo: dispositivo.into(),
            usuario: usuario.into(),
            direccion: v["verification_url"].as_str().unwrap_or("https://www.youtube.com/activate").into(),
            intervalo: v["interval"].as_u64().unwrap_or(5),
            caduca_en: v["expires_in"].as_u64().unwrap_or(1800),
        })
    }

    pub fn comprobar_codigo(&self, codigo: &CodigoDispositivo) -> Result<Espera> {
        let s = self.almacen.leer();
        let v = self.oauth(
            "token",
            json!({
                "code": codigo.dispositivo, "client_id": s.cliente_id,
                "client_secret": s.cliente_secreto, "grant_type": c::CONCESION_DISPOSITIVO,
            }),
        )?;
        if v["refresh_token"].is_string() {
            self.guardar_acceso(&v);
            return Ok(Espera::Lista);
        }
        match v["error"].as_str() {
            Some("authorization_pending") => Ok(Espera::Pendiente),
            Some("slow_down") => Ok(Espera::MasDespacio),
            _ => Err(rechazo(&v)),
        }
    }

    fn guardar_acceso(&self, v: &Value) {
        let texto = |k: &str| v[k].as_str().unwrap_or("").to_owned();
        self.almacen.cambiar(|s| {
            s.acceso = texto("access_token");
            s.caduca = ahora() + v["expires_in"].as_u64().unwrap_or(3600);
            // Renewing does not return a new refresh token: keep the old one.
            if v["refresh_token"].is_string() {
                s.renovacion = texto("refresh_token");
            }
        });
    }

    /// `None` when nobody has signed in.
    pub(crate) fn acceso(&self, rechazado: Option<&str>) -> Result<Option<String>> {
        // One renewal at a time, even with several requests in flight.
        let _turno = self.turno.lock().unwrap();
        for intento in 0..2 {
            let s = self.almacen.leer();
            if s.renovacion.is_empty() {
                return Ok(None);
            }
            if s.caduca > ahora() + 60 && rechazado != Some(s.acceso.as_str()) {
                return Ok(Some(s.acceso));
            }
            let v = self.oauth(
                "token",
                json!({
                    "refresh_token": s.renovacion, "client_id": s.cliente_id,
                    "client_secret": s.cliente_secreto, "grant_type": "refresh_token",
                }),
            )?;
            if v["access_token"].is_string() {
                self.guardar_acceso(&v);
                return Ok(Some(self.almacen.leer().acceso));
            }
            match v["error"].as_str() {
                Some("invalid_grant") => break,
                Some("invalid_client" | "unauthorized_client") if intento == 0 => self.preparar()?,
                _ => return Err(rechazo(&v)),
            }
        }
        self.olvidar();
        Err(Error::SesionCaducada)
    }

    fn olvidar(&self) {
        self.almacen.cambiar(|s| {
            s.acceso.clear();
            s.renovacion.clear();
            s.nombre.clear();
            s.caduca = 0;
        });
    }

    /// Withdraws the permission at Google and forgets it on this device.
    /// Returns whether Google confirmed it.
    pub fn cerrar_sesion(&self) -> bool {
        let s = self.almacen.leer();
        let retirado = self
            .agente
            .post(format!("{}/o/oauth2/revoke", self.base))
            .send_form([("token", s.renovacion.as_str())])
            .is_ok_and(|r| r.status().is_success());
        self.olvidar();
        retirado
    }

    // ---- Contents ----

    pub(crate) fn consultar(&self, ruta: &str, mut cuerpo: Value) -> Result<Value> {
        let s = self.almacen.leer();
        cuerpo["context"] = json!({
            "client": {
                "clientName": c::CLIENTE, "clientVersion": c::VERSION, "clientScreen": "WATCH",
                "userAgent": c::AGENTE, "hl": "es", "gl": "ES",
                "acceptLanguage": "es", "acceptRegion": "ES", "visitorData": s.visitante,
                "tvAppInfo": { "appQuality": "TV_APP_QUALITY_FULL_ANIMATION", "zylonLeftNav": true },
                "webpSupport": false, "animatedWebpSupport": true,
            },
            "user": { "enableSafetyMode": false, "lockedSafetyMode": false },
        });
        let mut acceso = self.acceso(None)?;
        for intento in 0..2 {
            let mut peticion = self
                .agente
                .post(format!("{}/youtubei/v1/{ruta}", self.base))
                .header("Referer", "https://www.youtube.com/tv")
                .header("X-Youtube-Client-Name", c::CLIENTE_NUMERO)
                .header("X-Youtube-Client-Version", c::VERSION);
            if let Some(a) = &acceso {
                peticion = peticion.header("Authorization", format!("Bearer {a}"));
            }
            let mut r = peticion.send_json(&cuerpo)?;
            let estado = r.status().as_u16();
            let v: Option<Value> = r.body_mut().with_config().limit(40 << 20).read_json().ok();
            match (estado, v) {
                (200, Some(v)) => return Ok(v),
                (200, None) => return Err(Error::Cambio("formato de respuesta")),
                (401, _) if intento == 0 && acceso.is_some() => acceso = self.acceso(acceso.as_deref())?,
                (401, _) => return Err(Error::SesionCaducada),
                (_, v) => {
                    let mensaje = v.as_ref().and_then(|v| v["error"]["message"].as_str());
                    return Err(Error::Rechazado(mensaje.map_or(format!("código {estado}"), str::to_owned)));
                }
            }
        }
        Err(Error::SesionCaducada)
    }

    /// YouTube's answer as it comes, to find out what has changed.
    pub fn crudo(&self, ruta: &str, cuerpo: Value) -> Result<Value> {
        self.consultar(ruta, cuerpo)
    }

    /// The website's answers, without the account.
    pub(crate) fn consultar_web(&self, mut cuerpo: Value) -> Result<Value> {
        cuerpo["context"] =
            json!({ "client": { "clientName": "WEB", "clientVersion": c::VERSION_WEB, "hl": "es", "gl": "ES" } });
        let mut r = self
            .agente
            .post(format!("{}/youtubei/v1/browse", self.base))
            .header("User-Agent", c::AGENTE_WEB)
            .header("X-Youtube-Client-Name", "1")
            .header("X-Youtube-Client-Version", c::VERSION_WEB)
            .send_json(&cuerpo)?;
        if !r.status().is_success() {
            return Err(Error::Rechazado(format!("código {}", r.status())));
        }
        r.body_mut().with_config().limit(40 << 20).read_json().map_err(|_| Error::Cambio("páginas de canal"))
    }

    pub fn abrir(&self, origen: &Origen) -> Result<Pagina> {
        Ok(match origen {
            Origen::Pagina(id) => lector::pagina(&self.consultar("browse", json!({ "browseId": id }))?),
            Origen::Continuar(t) => lector::pagina(&self.consultar("browse", json!({ "continuation": t }))?),
            Origen::ContinuarBusqueda(t) => lector::resultados(&self.consultar("search", json!({ "continuation": t }))?),
            Origen::ContinuarWeb(t) => lector::pagina_web(&self.consultar_web(json!({ "continuation": t }))?),
        })
    }

    fn privado(&self, id: &str) -> Result<Pagina> {
        if !self.almacen.conectada() {
            return Err(Error::SinSesion);
        }
        self.abrir(&Origen::Pagina(id.into()))
    }

    pub fn portada(&self) -> Result<Pagina> {
        self.privado(c::PORTADA)
    }

    /// Latest videos from the subscriptions, and the channels themselves.
    pub fn suscripciones(&self) -> Result<(Pagina, Vec<Coleccion>)> {
        if !self.almacen.conectada() {
            return Err(Error::SinSesion);
        }
        let v = self.consultar("browse", json!({ "browseId": c::SUSCRIPCIONES }))?;
        Ok((lector::pagina(&v), lector::canales(&v)))
    }

    /// History, watch later and likes, followed by the user's own lists.
    pub fn biblioteca(&self) -> Result<Vec<Coleccion>> {
        let propias = self.privado(c::MIS_LISTAS)?.colecciones;
        let fijas = [
            (c::HISTORIAL, "Historial"),
            (c::VER_MAS_TARDE, "Ver más tarde"),
            (c::ME_GUSTA, "Vídeos que me gustan"),
        ];
        let repetida = |col: &Coleccion| {
            fijas.iter().any(|(id, _)| col.origen == Origen::Pagina((*id).into()))
        };
        Ok(fijas
            .iter()
            .map(|(id, titulo)| Coleccion {
                origen: Origen::Pagina((*id).into()),
                titulo: (*titulo).into(),
                detalle: String::new(),
                miniatura: String::new(),
            })
            .chain(propias.into_iter().filter(|col| !repetida(col)))
            .collect())
    }

    /// Videos, after the few channels and lists that match best.
    pub fn buscar(&self, consulta: &str) -> Result<Pagina> {
        let pedir = |filtro: &str| {
            let v = self.consultar("search", json!({ "query": consulta, "params": filtro }))?;
            Ok(lector::resultados(&v))
        };
        std::thread::scope(|s| {
            let canales = s.spawn(|| pedir(c::SOLO_CANALES));
            let listas = s.spawn(|| pedir(c::SOLO_LISTAS));
            let mut p = pedir(c::SOLO_VIDEOS);
            for (otra, cuantas) in [(canales, 3), (listas, 3)] {
                // They are an extra: the search is still good without them.
                let otra: Result<Pagina> = otra.join().expect("sin fallos internos");
                if let (Ok(p), Ok(otra)) = (&mut p, otra) {
                    p.colecciones.extend(otra.colecciones.into_iter().take(cuantas));
                }
            }
            p
        })
    }

    pub fn nombre_de_cuenta(&self) -> Result<String> {
        let v = self.consultar(
            "account/accounts_list",
            json!({ "accountReadMask": { "returnOwner": true, "returnBrandAccounts": true, "returnPersonaAccounts": false } }),
        )?;
        let nombre = lector::nombre_de_cuenta(&v).ok_or(Error::Cambio("nombre de la cuenta"))?;
        self.almacen.cambiar(|s| s.nombre = nombre.clone());
        Ok(nombre)
    }

    /// Works out where any YouTube link leads, asking YouTube when needed.
    pub fn resolver_enlace(&self, enlace: &str) -> Result<Destino> {
        if let Some(d) = enlaces::interpretar(enlace) {
            return Ok(d);
        }
        let completo = if enlace.contains("://") { enlace.to_owned() } else { format!("https://{enlace}") };
        let v = self.consultar("navigation/resolve_url", json!({ "url": completo }))?;
        let destino = v["endpoint"]["browseEndpoint"]["browseId"].as_str();
        Ok(destino.map_or(Destino::Portada, |id| Destino::Abrir(Origen::Pagina(id.into()))))
    }

    /// Pictures are public files: the account is not sent.
    pub fn descargar(&self, url: &str) -> Result<Vec<u8>> {
        let mut r = self.agente.get(url).call()?;
        if !r.status().is_success() {
            return Err(Error::Rechazado(format!("miniatura {}", r.status())));
        }
        Ok(r.body_mut().read_to_vec()?)
    }
}

fn capturar(patron: &str, texto: &str) -> Option<Vec<String>> {
    let hallado = Regex::new(patron).expect("patrón válido").captures(texto)?;
    Some(hallado.iter().map(|g| g.map_or("", |g| g.as_str()).to_owned()).collect())
}

fn ahora() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

fn rechazo(v: &Value) -> Error {
    Error::Rechazado(match v["error"].as_str().unwrap_or("respuesta desconocida") {
        "access_denied" => "no se concedió el permiso.".into(),
        "expired_token" => "el código ha caducado. Pide otro.".into(),
        otro => otro.into(),
    })
}
