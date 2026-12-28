//! Una carpeta de este equipo como biblioteca.
use super::{Archivo, Entrada, Fuente, Via, ruta_segura};
use crate::{
    cancelacion::Cancelacion,
    fallo::{Fallo, Resultado},
};
use std::{
    fs::{File, Metadata},
    io,
    path::PathBuf,
    sync::Arc,
    time::UNIX_EPOCH,
};

pub struct FuenteLocal {
    raiz: PathBuf,
}

impl FuenteLocal {
    pub fn nueva(raiz: impl Into<PathBuf>) -> Self {
        Self { raiz: raiz.into() }
    }

    fn resolver(&self, ruta: &str) -> Resultado<PathBuf> {
        // En Windows, `\` también separa: no se acepta dentro de un nombre.
        if !ruta_segura(ruta) || (cfg!(windows) && ruta.contains(['\\', ':'])) {
            return Err(Fallo::NoExiste);
        }
        Ok(ruta.split('/').filter(|p| !p.is_empty()).fold(self.raiz.clone(), |r, p| r.join(p)))
    }

    /// Un disco externo desconectado no es una biblioteca vacía.
    fn traducir(&self, e: io::Error) -> Fallo {
        if e.kind() == io::ErrorKind::NotFound && !self.raiz.exists() { Fallo::SinConexion } else { Fallo::de_disco(e) }
    }
}

fn modificado(m: &Metadata) -> i64 {
    m.modified().ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs() as i64)
}

impl Fuente for FuenteLocal {
    fn listar(&self, ruta: &str, _: Via, c: &Cancelacion) -> Resultado<Vec<Entrada>> {
        let mut lista = Vec::new();
        for e in std::fs::read_dir(self.resolver(ruta)?).map_err(|e| self.traducir(e))? {
            c.comprobar()?;
            let Ok(e) = e else { continue };
            // `metadata` de la ruta sigue enlaces; el escáner limita la profundidad.
            let (Ok(m), Ok(nombre)) = (std::fs::metadata(e.path()), e.file_name().into_string()) else { continue };
            lista.push(Entrada { nombre, es_carpeta: m.is_dir(), tam: m.len(), modificado: modificado(&m) });
        }
        Ok(lista)
    }

    fn abrir(&self, ruta: &str, _: Via, c: &Cancelacion) -> Resultado<Arc<dyn Archivo>> {
        c.comprobar()?;
        let archivo = ArchivoLocal::abrir(self.resolver(ruta)?).map_err(|e| self.traducir(e))?;
        Ok(Arc::new(archivo))
    }
}

pub struct ArchivoLocal {
    archivo: File,
    tam: u64,
}

impl ArchivoLocal {
    pub fn abrir(ruta: impl Into<PathBuf>) -> io::Result<Self> {
        let archivo = File::open(ruta.into())?;
        let m = archivo.metadata()?;
        if !m.is_file() {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        Ok(Self { archivo, tam: m.len() })
    }
}

#[cfg(unix)]
fn leer_en(f: &File, b: &mut [u8], d: u64) -> io::Result<usize> {
    std::os::unix::fs::FileExt::read_at(f, b, d)
}
#[cfg(windows)]
fn leer_en(f: &File, b: &mut [u8], d: u64) -> io::Result<usize> {
    std::os::windows::fs::FileExt::seek_read(f, b, d)
}

impl Archivo for ArchivoLocal {
    fn tam(&self) -> u64 {
        self.tam
    }

    fn leer(&self, desde: u64, largo: usize, c: &Cancelacion) -> Resultado<Vec<u8>> {
        let largo = (largo as u64).min(self.tam.saturating_sub(desde)) as usize;
        let mut datos = vec![0; largo];
        let mut hecho = 0;
        while hecho < largo {
            c.comprobar()?;
            let fin = largo.min(hecho + (4 << 20));
            match leer_en(&self.archivo, &mut datos[hecho..fin], desde + hecho as u64) {
                Ok(0) => break,
                Ok(n) => hecho += n,
                Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
                Err(e) => return Err(Fallo::de_disco(e)),
            }
        }
        datos.truncate(hecho);
        Ok(datos)
    }
}
