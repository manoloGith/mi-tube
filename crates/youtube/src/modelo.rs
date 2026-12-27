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
}

/// What to ask YouTube for in order to open a list or a channel.
#[derive(Clone, Debug, PartialEq)]
pub enum Origen {
    Pagina(String),
    Continuar(String),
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
    pub siguiente: Option<String>,
}

/// Where a YouTube link leads, other than to a video.
#[derive(Clone, Debug, PartialEq)]
pub enum Destino {
    Video(String),
    Abrir(Origen),
    Busqueda(String),
    Portada,
}
