//! CBZ: lee el índice del final y después solo los bytes de la página pedida, en una sola lectura.
use super::{Contenedor, MAX_PAGINA, MAX_XML, es_pagina, ordenar};
use crate::{
    cancelacion::Cancelacion,
    comicinfo::{self, ComicInfo},
    fallo::{Fallo, Resultado},
    fuente::{
        Archivo,
        rango::{Extremos, LectorRango},
    },
};
use std::{io::Read, sync::Arc};
use zip::{CompressionMethod, ZipArchive, result::ZipError};

#[derive(Clone)]
struct Ficha {
    indice: usize,
    cabecera: u64,
    comprimido: u64,
    tam: u64,
    crc: u32,
    metodo: CompressionMethod,
    cifrado: bool,
    /// Longitud del nombre en el índice; la cabecera local suele repetirla.
    nombre: usize,
}

pub struct Zip {
    archivo: Arc<dyn Archivo>,
    extremos: Arc<Extremos>,
    paginas: Vec<String>,
    fichas: Vec<Ficha>,
    info: Option<Ficha>,
}

fn traducir(e: ZipError) -> Fallo {
    if let Some(f) = Fallo::rescatar(&e) {
        return f;
    }
    match e {
        ZipError::UnsupportedArchive(ZipError::PASSWORD_REQUIRED) => Fallo::Cifrado,
        ZipError::UnsupportedArchive(m) => Fallo::NoCompatible(m.to_string()),
        _ => Fallo::Danado("el índice del ZIP no se puede leer".into()),
    }
}

impl Zip {
    pub fn abrir(archivo: Arc<dyn Archivo>, extremos: Arc<Extremos>, c: &Cancelacion) -> Resultado<Self> {
        let lector = LectorRango::nuevo(archivo.clone(), extremos.clone(), c.clone());
        let zip = ZipArchive::new(lector).map_err(traducir)?;
        let (mut paginas, mut info) = (Vec::new(), None);
        for i in 0..zip.len() {
            let Ok(e) = zip.by_index_data(i) else { continue };
            let nombre = match e.name() {
                Ok(n) => n.into_owned(),
                Err(_) => String::from_utf8_lossy(e.name_raw()).into_owned(),
            }
            .replace('\\', "/");
            if nombre.ends_with('/') {
                continue;
            }
            let ficha = Ficha {
                indice: i,
                cabecera: e.header_start(),
                comprimido: e.compressed_size(),
                tam: e.size(),
                crc: e.crc32(),
                metodo: e.compression(),
                cifrado: e.encrypted(),
                nombre: e.name_raw().len(),
            };
            if es_pagina(&nombre) {
                paginas.push((nombre, ficha));
            } else if comicinfo::es_comicinfo(&nombre) && info.is_none() {
                info = Some(ficha);
            }
        }
        let (paginas, fichas) = ordenar(paginas)?;
        Ok(Self { archivo, extremos, paginas, fichas, info })
    }

    fn contenido(&self, f: &Ficha, tope: u64, c: &Cancelacion) -> Resultado<Vec<u8>> {
        if f.cifrado {
            return Err(Fallo::Cifrado);
        }
        // El tamaño declarado puede mentir, pero si ya se pasa no hace falta ni empezar.
        if f.tam > tope || f.comprimido > tope {
            return Err(Fallo::Excesivo(format!("{} MB en una página", f.tam.max(f.comprimido) >> 20)));
        }
        if !matches!(f.metodo, CompressionMethod::Stored | CompressionMethod::Deflated) {
            return self.con_libreria(f, tope, c);
        }
        const FIJA: usize = 30;
        // El campo «extra» local puede diferir del índice: se pide un poco de más y casi siempre basta una lectura.
        let largo = FIJA + f.nombre + 256 + f.comprimido as usize;
        let mut b = self.archivo.leer(f.cabecera, largo, c)?;
        if b.len() < FIJA || !b.starts_with(b"PK\x03\x04") {
            return Err(Fallo::Danado("falta la cabecera de la página".into()));
        }
        let u16_en = |i: usize| u16::from_le_bytes([b[i], b[i + 1]]) as usize;
        let ini = FIJA + u16_en(26) + u16_en(28);
        let fin = ini + f.comprimido as usize;
        if b.len() < fin {
            let mas = self.archivo.leer(f.cabecera + b.len() as u64, fin - b.len(), c)?;
            b.extend_from_slice(&mas);
        }
        if b.len() < fin {
            return Err(Fallo::Danado("el archivo está cortado".into()));
        }
        let datos = if f.metodo == CompressionMethod::Stored {
            b.truncate(fin);
            b.drain(..ini);
            b
        } else {
            leer_con_tope(flate2::read::DeflateDecoder::new(&b[ini..fin]), f.tam, tope)?
        };
        if crc32fast::hash(&datos) != f.crc {
            return Err(Fallo::Danado("la suma de control no coincide".into()));
        }
        Ok(datos)
    }

    /// Métodos poco habituales (bzip2, LZMA, Deflate64): los resuelve el crate `zip`.
    fn con_libreria(&self, f: &Ficha, tope: u64, c: &Cancelacion) -> Resultado<Vec<u8>> {
        let lector = LectorRango::nuevo(self.archivo.clone(), self.extremos.clone(), c.clone());
        let mut zip = ZipArchive::new(lector).map_err(traducir)?;
        let e = zip.by_index(f.indice).map_err(traducir)?;
        leer_con_tope(e, f.tam, tope)
    }
}

/// Descomprime sin fiarse del tamaño declarado.
pub(super) fn leer_con_tope(r: impl Read, declarado: u64, tope: u64) -> Resultado<Vec<u8>> {
    let mut v = Vec::with_capacity(declarado.min(16 << 20) as usize);
    let n = r
        .take(tope + 1)
        .read_to_end(&mut v)
        .map_err(|e| Fallo::rescatar(&e).unwrap_or_else(|| Fallo::Danado("no se puede descomprimir".into())))?;
    if n as u64 > tope {
        return Err(Fallo::Excesivo("una página se expande sin fin".into()));
    }
    Ok(v)
}

impl Contenedor for Zip {
    fn paginas(&self) -> &[String] {
        &self.paginas
    }

    fn leer(&self, pagina: usize, c: &Cancelacion) -> Resultado<Vec<u8>> {
        self.contenido(self.fichas.get(pagina).ok_or(Fallo::NoExiste)?, MAX_PAGINA, c)
    }

    fn info(&self, c: &Cancelacion) -> Option<ComicInfo> {
        let xml = self.contenido(self.info.as_ref()?, MAX_XML, c).ok()?;
        Some(comicinfo::leer(&xml))
    }
}
