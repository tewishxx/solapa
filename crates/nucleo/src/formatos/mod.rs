//! Los contenedores de páginas.
//!
//! El formato se decide por el contenido, nunca por la extensión. Todo archivo se trata como hostil:
//! hay topes de tamaño, de número de páginas y de memoria, y ningún nombre interno se usa como ruta de disco.
pub mod carpeta;
pub mod pdf;
pub mod rar;
pub mod siete;
pub mod zip;

use crate::{
    cancelacion::Cancelacion,
    comicinfo::ComicInfo,
    fallo::{Fallo, Resultado},
    fuente::{Archivo, es_basura, rango::Extremos},
    orden::natural,
};
use std::{ops::ControlFlow, sync::Arc};

/// Una página descomprimida no puede pasar de aquí. Los escaneos más pesados rondan los 60 MB.
pub const MAX_PAGINA: u64 = 256 << 20;
pub const MAX_PAGINAS: usize = 20_000;
/// Diccionarios y tablas de los descompresores.
pub const MAX_MEMORIA: usize = 256 << 20;
const MAX_XML: u64 = 1 << 20;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Acceso {
    /// Se puede pedir cualquier página suelta.
    Aleatorio,
    /// Hay que pasar por las anteriores: las páginas llegan por [`Contenedor::extraer`].
    Secuencial,
}

pub enum Extraido {
    /// Índice de página (en orden de lectura) y sus bytes.
    Pagina(usize, Resultado<Vec<u8>>),
    Info(ComicInfo),
}

pub trait Contenedor: Send + Sync {
    /// Nombres de las páginas, ya en orden de lectura.
    fn paginas(&self) -> &[String];

    fn acceso(&self) -> Acceso {
        Acceso::Aleatorio
    }

    /// Bytes de una página tal como se guardaron: una imagen, o un PDF de una sola página.
    fn leer(&self, pagina: usize, c: &Cancelacion) -> Resultado<Vec<u8>>;

    /// Metadatos, si se pueden leer sin recorrer el archivo.
    fn info(&self, _: &Cancelacion) -> Option<ComicInfo> {
        None
    }

    /// Recorre un contenedor secuencial una sola vez y entrega cada página en cuanto sale.
    fn extraer(&self, _: &Cancelacion, _: &mut dyn FnMut(Extraido) -> ControlFlow<()>) -> Resultado<()> {
        Err(Fallo::NoCompatible("el formato no se recorre en orden".into()))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tipo {
    Zip,
    Rar,
    Siete,
    Pdf,
}

pub fn reconocer(cabeza: &[u8]) -> Option<Tipo> {
    if cabeza.starts_with(b"PK\x03\x04") || cabeza.starts_with(b"PK\x05\x06") {
        Some(Tipo::Zip)
    } else if cabeza.starts_with(b"Rar!\x1a\x07") {
        Some(Tipo::Rar)
    } else if cabeza.starts_with(b"7z\xbc\xaf\x27\x1c") {
        Some(Tipo::Siete)
    } else if cabeza[..cabeza.len().min(1024)].windows(5).any(|v| v == b"%PDF-") {
        // El estándar permite basura antes de la firma.
        Some(Tipo::Pdf)
    } else {
        None
    }
}

pub fn abrir(archivo: Arc<dyn Archivo>, extremos: Arc<Extremos>, c: &Cancelacion) -> Resultado<Arc<dyn Contenedor>> {
    if archivo.tam() == 0 {
        return Err(Fallo::Danado("está vacío".into()));
    }
    let cont: Arc<dyn Contenedor> = match reconocer(&extremos.cabeza) {
        Some(Tipo::Zip) => Arc::new(zip::Zip::abrir(archivo, extremos, c)?),
        Some(Tipo::Rar) => Arc::new(rar::Rar::abrir(archivo, extremos, c)?),
        Some(Tipo::Siete) => Arc::new(siete::Siete::abrir(archivo, extremos, c)?),
        Some(Tipo::Pdf) => Arc::new(pdf::Pdf::abrir(archivo, extremos, c)?),
        None => return Err(Fallo::NoCompatible("no es CBZ, CBR, CB7 ni PDF".into())),
    };
    if cont.paginas().is_empty() {
        return Err(Fallo::SinPaginas);
    }
    Ok(cont)
}

const IMAGENES: &[&str] = &["jpg", "jpeg", "jpe", "jfif", "png", "webp", "gif", "bmp", "avif", "jxl"];

pub fn es_imagen(nombre: &str) -> bool {
    nombre.rsplit_once('.').is_some_and(|(_, e)| IMAGENES.iter().any(|i| e.eq_ignore_ascii_case(i)))
}

/// ¿Es una página? Descarta la basura en cualquier nivel de carpetas.
pub fn es_pagina(ruta: &str) -> bool {
    es_imagen(ruta) && !ruta.split(['/', '\\']).filter(|p| !matches!(*p, "." | "..")).any(es_basura)
}

/// Ordena las páginas y devuelve `(nombres, posición original de cada una)`.
fn ordenar<T>(mut v: Vec<(String, T)>) -> Resultado<(Vec<String>, Vec<T>)> {
    if v.len() > MAX_PAGINAS {
        return Err(Fallo::Excesivo(format!("{} páginas", v.len())));
    }
    v.sort_by(|a, b| natural(&a.0, &b.0));
    Ok(v.into_iter().unzip())
}
