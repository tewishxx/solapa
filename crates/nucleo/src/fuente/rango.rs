//! Adaptador `Read + Seek` sobre un [`Archivo`] remoto.
//!
//! Los formatos leen a trocitos; la red quiere pocas lecturas grandes. La ventana empieza pequeña tras cada salto
//! y crece mientras se lee seguido. La cabeza y la cola del archivo se guardan aparte: ahí están los índices.
use super::Archivo;
use crate::{cancelacion::Cancelacion, fallo::Resultado};
use std::{
    io::{self, Read, Seek, SeekFrom},
    sync::Arc,
};

pub const EXTREMO: usize = 64 << 10;
const VENTANA_MIN: usize = 16 << 10;
const VENTANA_MAX: usize = 4 << 20;

/// Primeros y últimos 64 KB: sirven para reconocer el formato, identificar el volumen y leer el índice.
pub struct Extremos {
    pub cabeza: Vec<u8>,
    pub cola: Vec<u8>,
}

impl Extremos {
    pub fn leer(a: &dyn Archivo, c: &Cancelacion) -> Resultado<Self> {
        let cabeza = a.leer(0, EXTREMO, c)?;
        let desde = a.tam().saturating_sub(EXTREMO as u64);
        let cola = if desde == 0 { cabeza.clone() } else { a.leer(desde, EXTREMO, c)? };
        Ok(Self { cabeza, cola })
    }
}

pub struct LectorRango {
    archivo: Arc<dyn Archivo>,
    extremos: Arc<Extremos>,
    c: Cancelacion,
    pos: u64,
    bufer: Vec<u8>,
    inicio: u64,
    ventana: usize,
}

impl LectorRango {
    pub fn nuevo(archivo: Arc<dyn Archivo>, extremos: Arc<Extremos>, c: Cancelacion) -> Self {
        Self { archivo, extremos, c, pos: 0, bufer: Vec::new(), inicio: 0, ventana: VENTANA_MIN }
    }

    fn servir(origen: &[u8], inicio: u64, pos: u64, salida: &mut [u8]) -> usize {
        let Some(d) = pos.checked_sub(inicio).filter(|d| *d < origen.len() as u64) else { return 0 };
        let resto = &origen[d as usize..];
        let n = resto.len().min(salida.len());
        salida[..n].copy_from_slice(&resto[..n]);
        n
    }
}

impl Read for LectorRango {
    fn read(&mut self, salida: &mut [u8]) -> io::Result<usize> {
        let tam = self.archivo.tam();
        if salida.is_empty() || self.pos >= tam {
            return Ok(0);
        }
        // También cuando se sirve desde memoria: un archivo pequeño puede dar trabajo para horas.
        self.c.comprobar().map_err(crate::fallo::Fallo::en_io)?;
        let ini_cola = tam.saturating_sub(self.extremos.cola.len() as u64);
        for (origen, inicio) in
            [(&self.bufer, self.inicio), (&self.extremos.cabeza, 0), (&self.extremos.cola, ini_cola)]
        {
            let n = Self::servir(origen, inicio, self.pos, salida);
            if n > 0 {
                self.pos += n as u64;
                return Ok(n);
            }
        }
        let seguido = self.pos == self.inicio + self.bufer.len() as u64 && !self.bufer.is_empty();
        self.ventana = if seguido { (self.ventana * 4).min(VENTANA_MAX) } else { VENTANA_MIN };
        let largo = self.ventana.max(salida.len().min(VENTANA_MAX));
        self.bufer = self.archivo.leer(self.pos, largo, &self.c).map_err(crate::fallo::Fallo::en_io)?;
        self.inicio = self.pos;
        let n = Self::servir(&self.bufer, self.inicio, self.pos, salida);
        self.pos += n as u64;
        Ok(n)
    }
}

impl Seek for LectorRango {
    fn seek(&mut self, a: SeekFrom) -> io::Result<u64> {
        let nueva = match a {
            SeekFrom::Start(p) => Some(p),
            SeekFrom::End(d) => self.archivo.tam().checked_add_signed(d),
            SeekFrom::Current(d) => self.pos.checked_add_signed(d),
        };
        self.pos = nueva.ok_or(io::ErrorKind::InvalidInput)?;
        Ok(self.pos)
    }
}
