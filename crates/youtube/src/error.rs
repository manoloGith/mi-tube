use std::fmt;

#[derive(Debug, Clone, PartialEq)]
pub enum Error {
    SinSesion,
    /// Google rejected the stored permission; the user must sign in again.
    SesionCaducada,
    Red(String),
    /// YouTube answered something this crate does not understand: it needs an update.
    Cambio(&'static str),
    Rechazado(String),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::SinSesion => write!(f, "Conecta tu cuenta para ver esto."),
            Error::SesionCaducada => write!(f, "La sesión ha caducado. Vuelve a conectar tu cuenta."),
            Error::Red(_) => write!(f, "No hay conexión con YouTube. Revisa la red y vuelve a intentarlo."),
            Error::Cambio(que) => write!(f, "YouTube ha cambiado y hay que actualizar la app ({que})."),
            Error::Rechazado(m) => write!(f, "YouTube ha rechazado la petición: {m}"),
        }
    }
}

impl std::error::Error for Error {}

impl From<ureq::Error> for Error {
    fn from(e: ureq::Error) -> Self {
        Error::Red(e.to_string())
    }
}

pub type Result<T> = std::result::Result<T, Error>;
