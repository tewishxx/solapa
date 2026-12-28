//! De dónde salen los cómics.
//!
//! Estas dos interfaces son **de solo lectura por diseño**: no hay forma de escribir, renombrar ni borrar
//! en el NAS porque no existe el método. No se añadirá ninguno.
//!
//! Las rutas son relativas a la raíz de la fuente, con `/` como separador y sin `/` inicial. La raíz es `""`.
pub mod busqueda;
pub mod local;
pub mod rango;
pub mod smb;

use crate::{cancelacion::Cancelacion, fallo::Resultado};
use std::sync::Arc;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entrada {
    pub nombre: String,
    pub es_carpeta: bool,
    pub tam: u64,
    /// Segundos desde 1970. 0 si no se sabe.
    pub modificado: i64,
}

/// A qué conexión va cada lectura: lo que se está leyendo no espera detrás del trabajo de fondo.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Via {
    Lectura,
    Fondo,
}

pub trait Fuente: Send + Sync {
    fn listar(&self, ruta: &str, via: Via, c: &Cancelacion) -> Resultado<Vec<Entrada>>;
    fn abrir(&self, ruta: &str, via: Via, c: &Cancelacion) -> Resultado<Arc<dyn Archivo>>;
}

/// Lectura por posición, segura entre hilos y sin cursor compartido.
pub trait Archivo: Send + Sync {
    fn tam(&self) -> u64;
    /// Devuelve menos de `largo` bytes solo al llegar al final.
    fn leer(&self, desde: u64, largo: usize, c: &Cancelacion) -> Resultado<Vec<u8>>;
}

/// Une dos trozos de ruta relativa.
pub fn unir(base: &str, nombre: &str) -> String {
    if base.is_empty() { nombre.to_owned() } else { format!("{base}/{nombre}") }
}

/// Carpeta que contiene a `ruta`, o `""` si está en la raíz.
pub fn carpeta_de(ruta: &str) -> &str {
    ruta.rsplit_once('/').map_or("", |(c, _)| c)
}

pub fn nombre_de(ruta: &str) -> &str {
    ruta.rsplit_once('/').map_or(ruta, |(_, n)| n)
}

/// Una ruta guardada o recibida no puede salirse de la raíz de la fuente.
pub fn ruta_segura(ruta: &str) -> bool {
    ruta.is_empty() || (!ruta.contains('\0') && ruta.split('/').all(|p| !p.is_empty() && p != "." && p != ".."))
}

/// Basura que dejan los sistemas y Synology. No son cómics ni páginas.
pub fn es_basura(nombre: &str) -> bool {
    nombre.starts_with('.')
        || nombre.starts_with("~$")
        || ["@eaDir", "#recycle", "#snapshot", "@tmp", "__MACOSX", "Thumbs.db", "desktop.ini"]
            .iter()
            .any(|b| nombre.eq_ignore_ascii_case(b))
}
