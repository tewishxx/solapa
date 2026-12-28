//! El único tipo de error que ve la interfaz.
//!
//! Cada variante corresponde a un mensaje distinto con su solución. Ninguna guarda credenciales.
use std::io;

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum Fallo {
    // --- red ---
    #[error("no se encuentra el equipo en la red")]
    NasNoEncontrado,
    #[error("el equipo responde, pero no ofrece SMB")]
    SmbDesactivado,
    #[error("usuario o contraseña incorrectos")]
    CredencialesMalas,
    #[error("el usuario no tiene permiso en esta carpeta")]
    SinPermiso,
    #[error("esa carpeta compartida no existe")]
    CompartidaNoExiste,
    #[error("se perdió la conexión")]
    SinConexion,
    #[error("el equipo no contesta a tiempo")]
    SinRespuesta,
    // --- archivos ---
    #[error("el archivo ya no está")]
    NoExiste,
    #[error("archivo dañado: {0}")]
    Danado(String),
    #[error("archivo protegido con contraseña")]
    Cifrado,
    #[error("formato no compatible: {0}")]
    NoCompatible(String),
    #[error("demasiado grande para abrirlo con seguridad: {0}")]
    Excesivo(String),
    #[error("no contiene páginas")]
    SinPaginas,
    // --- otros ---
    #[error("cancelado")]
    Cancelado,
    #[error("disco local: {0}")]
    Disco(String),
    #[error("almacén de contraseñas: {0}")]
    Llavero(String),
}

pub type Resultado<T> = Result<T, Fallo>;

impl Fallo {
    /// Fallos de red pasajeros: merece la pena volver a intentarlo.
    pub fn es_de_conexion(&self) -> bool {
        matches!(self, Self::NasNoEncontrado | Self::SinConexion | Self::SinRespuesta | Self::SmbDesactivado)
    }

    /// Fallos que afectan a la fuente entera y no a un archivo.
    pub fn es_de_fuente(&self) -> bool {
        self.es_de_conexion() || matches!(self, Self::CredencialesMalas | Self::CompartidaNoExiste)
    }

    /// Para meter un fallo por una API que solo acepta `io::Error` y recuperarlo después.
    pub fn en_io(self) -> io::Error {
        io::Error::other(self)
    }

    /// Busca un `Fallo` escondido en una cadena de errores ajena.
    pub fn rescatar(error: &(dyn std::error::Error + 'static)) -> Option<Self> {
        let mut actual = Some(error);
        while let Some(e) = actual {
            if let Some(f) = e.downcast_ref::<Self>() {
                return Some(f.clone());
            }
            if let Some(f) = e.downcast_ref::<io::Error>().and_then(|e| e.get_ref()) {
                if let Some(f) = f.downcast_ref::<Self>() {
                    return Some(f.clone());
                }
                if let Some(f) = Self::rescatar(f) {
                    return Some(f);
                }
            }
            actual = e.source();
        }
        None
    }

    /// Error de E/S del disco local.
    pub fn de_disco(e: io::Error) -> Self {
        if let Some(f) = e.get_ref().and_then(|i| i.downcast_ref::<Self>()) {
            return f.clone();
        }
        match e.kind() {
            io::ErrorKind::NotFound => Self::NoExiste,
            io::ErrorKind::PermissionDenied => Self::SinPermiso,
            _ => Self::Disco(e.kind().to_string()),
        }
    }
}
