use crate::fallo::{Fallo, Resultado};
use std::path::PathBuf;

/// Dónde guarda la app sus cosas en este equipo.
#[derive(Debug, Clone)]
pub struct Rutas {
    /// Catálogo, progreso y descargas: lo que no se puede volver a generar.
    pub datos: PathBuf,
    /// Portadas y páginas: se puede borrar sin perder nada.
    pub cache: PathBuf,
    /// Las pruebas no tocan el almacén de contraseñas de quien las ejecuta.
    pub llavero: bool,
}

impl Rutas {
    pub fn del_sistema() -> Resultado<Self> {
        let d = directories::ProjectDirs::from("app", "Solapa", "Solapa")
            .ok_or_else(|| Fallo::Disco("no se encuentra la carpeta de usuario".into()))?;
        Ok(Self { datos: d.data_local_dir().to_owned(), cache: d.cache_dir().to_owned(), llavero: true })
    }

    /// Todo dentro de una carpeta, sin llavero. Para pruebas.
    pub fn en(raiz: impl Into<PathBuf>) -> Self {
        let r = raiz.into();
        Self { datos: r.join("datos"), cache: r.join("cache"), llavero: false }
    }
}
