//! Caché en disco: bytes de páginas y portadas, con tope de tamaño y descarte de lo menos usado.
//!
//! La caché de texturas y la de píxeles decodificados viven en la interfaz, porque son de la GPU y de la vista.
use crate::fallo::{Fallo, Resultado};
use parking_lot::Mutex;
use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering::Relaxed},
    time::{Duration, SystemTime},
};

pub const MINIMO: u64 = 256 << 20;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Clase {
    Pagina,
    Portada,
}

struct Ficha {
    tam: u64,
    usado: SystemTime,
}

#[derive(Default)]
struct Indice {
    fichas: HashMap<PathBuf, Ficha>,
    total: u64,
}

pub struct Disco {
    raiz: PathBuf,
    tope: AtomicU64,
    indice: Mutex<Indice>,
    contador: AtomicU64,
}

impl Disco {
    /// Recorre lo que ya hay. Es trabajo de disco: nunca en el hilo de interfaz.
    pub fn abrir(raiz: impl Into<PathBuf>, tope: u64) -> Resultado<Self> {
        let raiz = raiz.into();
        fs::create_dir_all(&raiz).map_err(Fallo::de_disco)?;
        let mut indice = Indice::default();
        let mut pendientes = vec![raiz.clone()];
        while let Some(dir) = pendientes.pop() {
            for e in fs::read_dir(&dir).into_iter().flatten().flatten() {
                let Ok(m) = e.metadata() else { continue };
                let ruta = e.path();
                if m.is_dir() {
                    pendientes.push(ruta);
                } else if ruta.extension().is_some_and(|x| x == "tmp") {
                    // Resto de un cierre brusco.
                    let _ = fs::remove_file(ruta);
                } else {
                    indice.total += m.len();
                    let usado = m.modified().unwrap_or(SystemTime::UNIX_EPOCH);
                    indice.fichas.insert(ruta, Ficha { tam: m.len(), usado });
                }
            }
        }
        let yo = Self {
            raiz,
            tope: AtomicU64::new(tope.max(MINIMO)),
            indice: Mutex::new(indice),
            contador: AtomicU64::new(0),
        };
        yo.podar(None);
        Ok(yo)
    }

    /// `clave` y `nombre` los genera la app (hexadecimal y números); nunca vienen de un archivo.
    fn ruta(&self, clase: Clase, clave: &str, nombre: &str) -> PathBuf {
        debug_assert!(clave.bytes().chain(nombre.bytes()).all(|b| b.is_ascii_alphanumeric() || b == b'-'));
        let carpeta = match clase {
            Clase::Pagina => "paginas",
            Clase::Portada => "portadas",
        };
        self.raiz.join(carpeta).join(clave).join(nombre)
    }

    pub fn tiene(&self, clase: Clase, clave: &str, nombre: &str) -> bool {
        self.indice.lock().fichas.contains_key(&self.ruta(clase, clave, nombre))
    }

    pub fn leer(&self, clase: Clase, clave: &str, nombre: &str) -> Option<Vec<u8>> {
        let ruta = self.ruta(clase, clave, nombre);
        let anotar = {
            let mut i = self.indice.lock();
            let f = i.fichas.get_mut(&ruta)?;
            let viejo = f.usado.elapsed().unwrap_or_default() > Duration::from_secs(3600);
            f.usado = SystemTime::now();
            viejo
        };
        match fs::read(&ruta) {
            Ok(d) => {
                // El uso se guarda como fecha del archivo, y solo de vez en cuando.
                if anotar && let Ok(f) = fs::File::options().append(true).open(&ruta) {
                    let _ = f.set_modified(SystemTime::now());
                }
                Some(d)
            }
            Err(_) => {
                self.olvidar(&ruta);
                None
            }
        }
    }

    pub fn guardar(&self, clase: Clase, clave: &str, nombre: &str, datos: &[u8]) -> Resultado<()> {
        let ruta = self.ruta(clase, clave, nombre);
        let carpeta = ruta.parent().unwrap_or(&self.raiz);
        fs::create_dir_all(carpeta).map_err(Fallo::de_disco)?;
        // Escribir aparte y renombrar: un corte de luz no deja una página a medias.
        let tmp = carpeta.join(format!("{}.tmp", self.contador.fetch_add(1, Relaxed)));
        fs::write(&tmp, datos).and_then(|()| fs::rename(&tmp, &ruta)).map_err(|e| {
            let _ = fs::remove_file(&tmp);
            Fallo::de_disco(e)
        })?;
        {
            let mut i = self.indice.lock();
            let tam = datos.len() as u64;
            i.total += tam;
            if let Some(v) = i.fichas.insert(ruta.clone(), Ficha { tam, usado: SystemTime::now() }) {
                i.total -= v.tam;
            }
        }
        self.podar(Some(&ruta));
        Ok(())
    }

    fn olvidar(&self, ruta: &Path) {
        let mut i = self.indice.lock();
        if let Some(f) = i.fichas.remove(ruta) {
            i.total -= f.tam;
        }
    }

    /// Baja al 90 % del tope. Las portadas se descartan después que las páginas: son la interfaz y pesan poco.
    fn podar(&self, salvar: Option<&Path>) {
        let tope = self.tope.load(Relaxed);
        let mut sobran = Vec::new();
        {
            let mut i = self.indice.lock();
            if i.total <= tope {
                return;
            }
            let portadas = self.raiz.join("portadas");
            let mut orden: Vec<_> = i
                .fichas
                .iter()
                .filter(|(r, _)| Some(r.as_path()) != salvar)
                .map(|(r, f)| (r.starts_with(&portadas), f.usado, r.clone()))
                .collect();
            orden.sort();
            for (_, _, ruta) in orden {
                if i.total <= tope / 10 * 9 {
                    break;
                }
                if let Some(f) = i.fichas.remove(&ruta) {
                    i.total -= f.tam;
                    sobran.push(ruta);
                }
            }
        }
        self.borrar(sobran);
    }

    /// Borra archivos ya retirados del índice, salvo que entretanto alguien los haya vuelto a guardar.
    fn borrar(&self, rutas: Vec<PathBuf>) {
        for r in rutas {
            let i = self.indice.lock();
            if !i.fichas.contains_key(&r) {
                let _ = fs::remove_file(&r);
                // Solo borra la carpeta si quedó vacía.
                let _ = r.parent().map(fs::remove_dir);
            }
        }
    }

    pub fn total(&self) -> u64 {
        self.indice.lock().total
    }

    pub fn cambiar_tope(&self, tope: u64) {
        self.tope.store(tope.max(MINIMO), Relaxed);
        self.podar(None);
    }

    /// Vacía solo lo que esta caché creó.
    pub fn vaciar(&self) {
        let rutas: Vec<_> = {
            let mut i = self.indice.lock();
            i.total = 0;
            i.fichas.drain().map(|(r, _)| r).collect()
        };
        self.borrar(rutas);
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn guarda_recuerda_y_descarta_lo_viejo() {
        let t = tempfile::tempdir().unwrap();
        let d = Disco::abrir(t.path(), 0).unwrap();
        let mb = vec![7u8; 20 << 20];
        d.guardar(Clase::Portada, "aa", "p", &mb).unwrap();
        for i in 0..12 {
            d.guardar(Clase::Pagina, "bb", &i.to_string(), &mb).unwrap();
            if i > 0 {
                assert!(d.leer(Clase::Pagina, "bb", "0").is_some(), "la página en uso se conserva");
            }
        }
        assert!(d.total() <= MINIMO);
        assert!(!d.tiene(Clase::Pagina, "bb", "1"), "se fue la menos usada");
        assert!(d.tiene(Clase::Pagina, "bb", "0") && d.tiene(Clase::Pagina, "bb", "11"));
        assert!(d.tiene(Clase::Portada, "aa", "p"), "las portadas aguantan más");

        let total = d.total();
        drop(d);
        fs::write(t.path().join("paginas/bb/9.tmp"), b"resto").unwrap();
        let d = Disco::abrir(t.path(), 0).unwrap();
        assert_eq!(d.total(), total, "el índice se reconstruye sin los restos");
        d.vaciar();
        assert_eq!((d.total(), d.leer(Clase::Portada, "aa", "p")), (0, None));
    }
}
