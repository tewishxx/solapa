//! Una carpeta con imágenes sueltas, tratada como un volumen.
use super::{Contenedor, MAX_PAGINA, es_pagina, ordenar};
use crate::{
    cancelacion::Cancelacion,
    comicinfo::{self, ComicInfo},
    fallo::{Fallo, Resultado},
    fuente::{Entrada, Fuente, Via, unir},
};
use std::sync::Arc;

pub struct Carpeta {
    fuente: Arc<dyn Fuente>,
    ruta: String,
    paginas: Vec<String>,
    info: Option<String>,
    huella: [u8; 32],
}

impl Carpeta {
    pub fn abrir(fuente: Arc<dyn Fuente>, ruta: &str, via: Via, c: &Cancelacion) -> Resultado<Self> {
        let lista = fuente.listar(ruta, via, c)?;
        let info = lista.iter().find(|e| comicinfo::es_comicinfo(&e.nombre)).map(|e| e.nombre.clone());
        let paginas: Vec<&Entrada> = lista.iter().filter(|e| !e.es_carpeta && es_pagina(&e.nombre)).collect();
        let (paginas, tamanos) = ordenar(paginas.into_iter().map(|e| (e.nombre.clone(), e.tam)).collect())?;
        if paginas.is_empty() {
            return Err(Fallo::SinPaginas);
        }
        // Identidad sin leer las imágenes: nombres y tamaños.
        let mut h = blake3::Hasher::new();
        for (n, t) in paginas.iter().zip(&tamanos) {
            h.update(n.as_bytes()).update(&[0]).update(&t.to_le_bytes());
        }
        Ok(Self { fuente, ruta: ruta.to_owned(), paginas, info, huella: *h.finalize().as_bytes() })
    }

    pub fn huella(&self) -> &[u8; 32] {
        &self.huella
    }

    fn archivo(&self, nombre: &str, tope: u64, c: &Cancelacion) -> Resultado<Vec<u8>> {
        let a = self.fuente.abrir(&unir(&self.ruta, nombre), Via::Lectura, c)?;
        if a.tam() > tope {
            return Err(Fallo::Excesivo(format!("{} MB en una página", a.tam() >> 20)));
        }
        a.leer(0, a.tam() as usize, c)
    }
}

impl Contenedor for Carpeta {
    fn paginas(&self) -> &[String] {
        &self.paginas
    }

    fn leer(&self, pagina: usize, c: &Cancelacion) -> Resultado<Vec<u8>> {
        self.archivo(self.paginas.get(pagina).ok_or(Fallo::NoExiste)?, MAX_PAGINA, c)
    }

    fn info(&self, c: &Cancelacion) -> Option<ComicInfo> {
        Some(comicinfo::leer(&self.archivo(self.info.as_ref()?, super::MAX_XML, c).ok()?))
    }
}
