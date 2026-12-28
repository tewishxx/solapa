//! CBR (RAR 1.5 a 7).
//!
//! - **No sólido:** cada página se saca con una única lectura. Se fabrica en memoria un RAR mínimo con la cabecera del
//!   original y el bloque de esa página, así que se puede pedir en paralelo y cancelar sin tocar un lector compartido.
//! - **Sólido:** se recorre en orden mientras llega por la red.
use super::{Acceso, Contenedor, Extraido, MAX_MEMORIA, MAX_PAGINA, MAX_PAGINAS, MAX_XML, es_pagina, ordenar};
use crate::{
    cancelacion::Cancelacion,
    comicinfo::{self, ComicInfo},
    fallo::{Fallo, Resultado},
    fuente::{
        Archivo,
        rango::{Extremos, LectorRango},
    },
};
use rars::{Archive, ArchiveReadOptions, ErrorKind};
use std::{collections::HashMap, ops::ControlFlow, sync::Arc};

#[derive(Clone, Copy)]
struct Ficha {
    miembro: usize,
    /// Desde la cabecera del miembro hasta el final de sus datos.
    bloque: Option<(u64, u64)>,
}

pub struct Rar {
    archivo: Arc<dyn Archivo>,
    extremos: Arc<Extremos>,
    paginas: Vec<String>,
    fichas: Vec<Ficha>,
    info: Option<Ficha>,
    solido: bool,
    /// Firma y cabecera principal, comunes a todas las páginas.
    prefijo: Vec<u8>,
}

fn traducir(e: rars::Error) -> Fallo {
    if let Some(f) = Fallo::rescatar(&e) {
        return f;
    }
    match e.kind() {
        ErrorKind::PasswordRequired | ErrorKind::BadPassword => Fallo::Cifrado,
        ErrorKind::Cancelled => Fallo::Cancelado,
        ErrorKind::ResourceLimit => Fallo::Excesivo("el RAR pide demasiada memoria".into()),
        ErrorKind::UnsupportedFeature | ErrorKind::UnsupportedFormat => {
            Fallo::NoCompatible("variante de RAR no admitida".into())
        }
        ErrorKind::ChecksumMismatch => Fallo::Danado("la suma de control no coincide".into()),
        _ => Fallo::Danado("el RAR no se puede leer".into()),
    }
}

fn opciones<'a>() -> ArchiveReadOptions<'a> {
    ArchiveReadOptions::new()
        .with_max_header_count(MAX_PAGINAS as u64 * 2)
        .with_max_member_output_bytes(MAX_PAGINA)
        .with_max_rar50_dictionary_bytes(MAX_MEMORIA as u64)
        .with_max_rar50_buffered_member_bytes(MAX_PAGINA)
}

fn leer_rar(archivo: &Arc<dyn Archivo>, extremos: &Arc<Extremos>, c: &Cancelacion) -> Resultado<Archive> {
    let lector = LectorRango::nuevo(archivo.clone(), extremos.clone(), c.clone());
    rars::ArchiveReader::read_reader_with_options(lector, opciones()).map_err(traducir)
}

impl Rar {
    pub fn abrir(archivo: Arc<dyn Archivo>, extremos: Arc<Extremos>, c: &Cancelacion) -> Resultado<Self> {
        let rar = leer_rar(&archivo, &extremos, c)?;
        let (mut paginas, mut info, mut primera) = (Vec::new(), None, None);
        for (miembro, m) in rar.member_refs().enumerate() {
            if m.is_split_before() || m.is_split_after() {
                return Err(Fallo::NoCompatible("RAR partido en varios archivos".into()));
            }
            let bloque = m.header_offset().map(|d| (d, m.packed_range().end)).filter(|(a, b)| a < b);
            if let Some((d, _)) = bloque {
                primera = Some(primera.map_or(d, |p: u64| p.min(d)));
            }
            if m.is_directory() || !m.has_payload() {
                continue;
            }
            let nombre = String::from_utf8_lossy(m.name_bytes()).replace('\\', "/");
            let ficha = Ficha { miembro, bloque };
            if es_pagina(&nombre) {
                paginas.push((nombre, ficha));
            } else if comicinfo::es_comicinfo(&nombre) && info.is_none() {
                info = Some(ficha);
            }
        }
        let solido = rar.is_solid();
        let prefijo = match primera {
            Some(p) if !solido && p < 1 << 20 => archivo.leer(0, p as usize, c)?,
            _ => Vec::new(),
        };
        let (paginas, fichas) = ordenar(paginas)?;
        Ok(Self { archivo, extremos, paginas, fichas, info, solido, prefijo })
    }

    fn contenido(&self, f: &Ficha, tope: u64, c: &Cancelacion) -> Resultado<Vec<u8>> {
        if let (Some((a, b)), false) = (f.bloque, self.prefijo.is_empty()) {
            if b - a > tope + (1 << 20) {
                return Err(Fallo::Excesivo(format!("{} MB en una página", (b - a) >> 20)));
            }
            let mut mini = self.prefijo.clone();
            mini.extend(self.archivo.leer(a, (b - a) as usize, c)?);
            let directo = rars::ArchiveReader::read_owned_with_options(mini, opciones())
                .and_then(|r| r.read_member_at_with_options(0, opciones().with_max_member_output_bytes(tope)));
            match directo {
                Ok(Some(datos)) => return Ok(datos),
                Ok(None) => {}
                Err(e) if matches!(e.kind(), ErrorKind::PasswordRequired | ErrorKind::ResourceLimit) => {
                    return Err(traducir(e));
                }
                // Un archivo raro: se intenta con el original completo antes de darlo por dañado.
                Err(_) => c.comprobar()?,
            }
        }
        leer_rar(&self.archivo, &self.extremos, c)?
            .read_member_at_with_options(f.miembro, opciones().with_max_member_output_bytes(tope))
            .map_err(traducir)?
            .ok_or(Fallo::NoExiste)
    }
}

impl Contenedor for Rar {
    fn paginas(&self) -> &[String] {
        &self.paginas
    }

    fn acceso(&self) -> Acceso {
        if self.solido { Acceso::Secuencial } else { Acceso::Aleatorio }
    }

    fn leer(&self, pagina: usize, c: &Cancelacion) -> Resultado<Vec<u8>> {
        self.contenido(self.fichas.get(pagina).ok_or(Fallo::NoExiste)?, MAX_PAGINA, c)
    }

    fn info(&self, c: &Cancelacion) -> Option<ComicInfo> {
        if self.solido {
            return None;
        }
        Some(comicinfo::leer(&self.contenido(self.info.as_ref()?, MAX_XML, c).ok()?))
    }

    fn extraer(&self, c: &Cancelacion, entregar: &mut dyn FnMut(Extraido) -> ControlFlow<()>) -> Resultado<()> {
        let rar = leer_rar(&self.archivo, &self.extremos, c)?;
        let pagina_de: HashMap<usize, usize> = self.fichas.iter().enumerate().map(|(p, f)| (f.miembro, p)).collect();
        let mut indices: Vec<usize> = pagina_de.keys().copied().chain(self.info.map(|f| f.miembro)).collect();
        indices.sort_unstable();
        // El iterador entrega en orden de archivo y descarta en silencio lo que no pedimos.
        for (miembro, r) in indices.iter().zip(rar.read_members_iter(&indices, opciones()).map_err(traducir)?) {
            c.comprobar()?;
            let datos = r.map(|(_, datos)| datos).map_err(traducir);
            // Un fallo de red o una cancelación detienen el recorrido; una página rota, no.
            if let Err(f) = &datos
                && (f.es_de_fuente() || *f == Fallo::Cancelado || *f == Fallo::Cifrado)
            {
                return Err(f.clone());
            }
            let e = match (pagina_de.get(miembro), datos) {
                (Some(p), datos) => Extraido::Pagina(*p, datos),
                (None, Ok(xml)) => Extraido::Info(comicinfo::leer(&xml)),
                (None, Err(_)) => continue,
            };
            if entregar(e).is_break() {
                return Ok(());
            }
        }
        c.comprobar()
    }
}
