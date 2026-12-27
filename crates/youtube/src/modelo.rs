use crate::constantes as c;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Video {
    pub id: String,
    pub titulo: String,
    pub canal: String,
    /// Views and age, already written by YouTube in the user's language.
    pub detalle: String,
    pub duracion: String,
    pub miniatura: String,
    pub directo: bool,
    /// Percentage already watched, 0 to 100.
    pub visto: u8,
    pub canal_id: String,
    /// To say "not interested". Only recommendations bring it.
    pub testigo: String,
    pub corto: bool,
}

/// What to ask YouTube for in order to open a list or a channel.
#[derive(Clone, Debug, PartialEq)]
pub enum Origen {
    Pagina(String),
    Continuar(String),
    ContinuarBusqueda(String),
    /// Pages that come from YouTube's website instead of its TV app.
    ContinuarWeb(String),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Coleccion {
    pub origen: Origen,
    pub titulo: String,
    pub detalle: String,
    pub miniatura: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Pagina {
    pub titulo: String,
    pub videos: Vec<Video>,
    pub colecciones: Vec<Coleccion>,
    /// Open it to get more of the same.
    pub siguiente: Option<Origen>,
    /// Only on channels.
    pub suscrito: Option<bool>,
}

/// Where a YouTube link leads, other than to a video.
#[derive(Clone, Debug, PartialEq)]
pub enum Destino {
    Video(String),
    Abrir(Origen),
    Busqueda(String),
    Portada,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Valoracion {
    #[default]
    Ninguna,
    MeGusta,
    NoMeGusta,
}

#[derive(Clone, Debug, Default)]
pub struct Ficha {
    pub titulo: String,
    pub valoracion: Valoracion,
    pub suscrito: bool,
    pub canal_id: String,
    pub relacionados: Vec<Video>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ListaPropia {
    pub id: String,
    pub titulo: String,
    pub contiene: bool,
}

#[derive(Clone, Debug, Default)]
pub struct ChatDirecto {
    pub mensajes: Vec<Mensaje>,
    pub siguiente: Option<String>,
    pub espera: std::time::Duration,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Mensaje {
    pub id: String,
    pub autor: String,
    pub texto: String,
    /// Money of a paid message.
    pub importe: String,
    pub propietario: bool,
    pub moderador: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Pestana {
    #[default]
    Inicio,
    Videos,
    Directos,
    Cortos,
    Listas,
}

impl Pestana {
    pub(crate) fn parametros(self) -> Option<&'static str> {
        match self {
            Pestana::Inicio => None,
            Pestana::Videos => Some(c::CANAL_VIDEOS),
            Pestana::Directos => Some(c::CANAL_DIRECTOS),
            Pestana::Cortos => Some(c::CANAL_CORTOS),
            Pestana::Listas => Some(c::CANAL_LISTAS),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Seccion {
    Musica,
    Juegos,
    Noticias,
    Deportes,
    Directos,
}

impl Seccion {
    pub(crate) fn pagina(self) -> &'static str {
        match self {
            Seccion::Musica => c::MUSICA,
            Seccion::Juegos => c::JUEGOS,
            Seccion::Noticias => c::NOTICIAS,
            Seccion::Deportes => c::DEPORTES,
            Seccion::Directos => c::DIRECTOS,
        }
    }
}
