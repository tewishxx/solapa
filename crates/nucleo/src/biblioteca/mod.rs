//! El catálogo: qué hay, cómo se agrupa y por dónde va cada volumen.
pub mod agrupar;
pub mod almacen;
pub mod escaner;

use crate::{
    comicinfo::ComicInfo,
    lectura::{Ajuste, Direccion, Modo},
    nombres::{Nombre, Numero},
};
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::{
    collections::HashMap,
    fmt,
    sync::Arc,
    time::{SystemTime, UNIX_EPOCH},
};

/// Identificador de 128 bits. Se escribe en hexadecimal, así que sirve como nombre de archivo.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Default)]
pub struct Clave(pub [u8; 16]);

impl Clave {
    pub fn de(partes: &[&[u8]]) -> Self {
        let mut h = blake3::Hasher::new();
        for p in partes {
            h.update(&(p.len() as u64).to_le_bytes()).update(p);
        }
        let mut c = [0; 16];
        c.copy_from_slice(&h.finalize().as_bytes()[..16]);
        Self(c)
    }

    pub fn leer(s: &str) -> Option<Self> {
        let mut c = [0; 16];
        if s.len() != 32 || !s.is_ascii() {
            return None;
        }
        for (i, b) in c.iter_mut().enumerate() {
            *b = u8::from_str_radix(&s[i * 2..i * 2 + 2], 16).ok()?;
        }
        Some(Self(c))
    }

    /// Para identificadores de elementos en la interfaz.
    pub fn corta(self) -> u64 {
        u64::from_le_bytes(self.0[..8].try_into().unwrap_or_default())
    }
}
impl fmt::Display for Clave {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.iter().try_for_each(|b| write!(f, "{b:02x}"))
    }
}
impl fmt::Debug for Clave {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(self, f)
    }
}
impl Serialize for Clave {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.collect_str(self)
    }
}
impl<'de> Deserialize<'de> for Clave {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let s = String::deserialize(d)?;
        Self::leer(&s).ok_or_else(|| serde::de::Error::custom("clave no válida"))
    }
}

pub fn ahora() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Portada {
    #[default]
    Pendiente,
    Lista {
        color: [u8; 3],
        medida: (u32, u32),
    },
    /// El volumen no se puede abrir. El texto es para el registro; la interfaz vuelve a preguntar al abrirlo.
    Rota(String),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Volumen {
    /// Depende de la biblioteca y la ruta.
    pub clave: Clave,
    pub biblioteca: u32,
    pub ruta: String,
    /// Es una carpeta con imágenes sueltas.
    #[serde(default)]
    pub carpeta: bool,
    pub tam: u64,
    pub modificado: i64,
    pub agregado: i64,
    /// Identidad por contenido: la misma aunque se mueva o se renombre. Es la que servirá para sincronizar.
    #[serde(default)]
    pub huella: Option<Clave>,
    #[serde(default)]
    pub nombre: Nombre,
    #[serde(default)]
    pub info: Option<ComicInfo>,
    #[serde(default)]
    pub paginas: Option<u32>,
    #[serde(default)]
    pub portada: Portada,
    #[serde(default)]
    pub descargado: bool,
}

/// Cómo llamar a un volumen dentro de su serie. La interfaz lo traduce.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Etiqueta {
    Volumen(Numero),
    Capitulo(Numero),
    Numero(Numero),
    Texto(String),
}

impl Volumen {
    /// Bajo qué clave se guarda su progreso.
    pub fn clave_progreso(&self) -> Clave {
        self.huella.unwrap_or(self.clave)
    }

    pub fn volumen(&self) -> Option<Numero> {
        self.info.as_ref().and_then(|i| i.volumen).or(self.nombre.volumen)
    }

    pub fn capitulo(&self) -> Option<Numero> {
        self.nombre.capitulo
    }

    /// Un número suelto del nombre, o el de `ComicInfo.xml`.
    pub fn numero(&self) -> Option<Numero> {
        self.nombre.numero.or_else(|| self.info.as_ref().and_then(|i| i.numero))
    }

    pub fn etiqueta(&self) -> Etiqueta {
        if let Some(n) = self.capitulo() {
            Etiqueta::Capitulo(n)
        } else if let Some(n) = self.volumen() {
            Etiqueta::Volumen(n)
        } else if let Some(n) = self.numero() {
            Etiqueta::Numero(n)
        } else {
            Etiqueta::Texto(crate::nombres::sin_extension(crate::fuente::nombre_de(&self.ruta)).to_owned())
        }
    }

    pub fn titulo(&self) -> Option<&str> {
        self.info.as_ref().and_then(|i| i.titulo.as_deref()).or(self.nombre.titulo.as_deref())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Progreso {
    /// Primera página visible, desde 0.
    pub pagina: u32,
    pub total: u32,
    pub leido: bool,
    pub ultima: i64,
}

impl Progreso {
    pub fn en_curso(&self) -> bool {
        !self.leido && self.ultima > 0 && self.pagina > 0
    }
    pub fn fraccion(&self) -> f32 {
        if self.leido {
            1.0
        } else if self.total == 0 {
            0.0
        } else {
            ((self.pagina + 1) as f32 / self.total as f32).min(1.0)
        }
    }
}

/// Lo que se recuerda de cada serie. `None` significa «lo que toque por defecto».
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct DeSerie {
    pub modo: Option<Modo>,
    pub direccion: Option<Direccion>,
    pub ajuste: Option<Ajuste>,
    pub desplazar: bool,
    pub recortar: Option<bool>,
    pub favorita: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Serie {
    pub id: Clave,
    pub titulo: String,
    /// Título plegado, para buscar.
    pub busqueda: String,
    pub volumenes: Vec<Clave>,
    pub agregada: i64,
    pub ultima_lectura: i64,
    pub leidos: usize,
    pub en_curso: bool,
    /// El que toca leer. `None` si está todo leído.
    pub siguiente: Option<Clave>,
    pub de: DeSerie,
}

impl Serie {
    pub fn estado(&self) -> EstadoLectura {
        if self.leidos == self.volumenes.len() {
            EstadoLectura::Leido
        } else if self.leidos > 0 || self.en_curso {
            EstadoLectura::EnCurso
        } else {
            EstadoLectura::SinLeer
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EstadoLectura {
    SinLeer,
    EnCurso,
    Leido,
}

/// Foto inmutable de la biblioteca. La interfaz siempre pinta una foto completa.
#[derive(Debug, Default)]
pub struct Catalogo {
    pub series: Vec<Arc<Serie>>,
    pub volumenes: HashMap<Clave, Arc<Volumen>>,
    pub progreso: HashMap<Clave, Progreso>,
    pub serie_de: HashMap<Clave, usize>,
}

impl Catalogo {
    pub fn progreso_de(&self, v: &Volumen) -> Progreso {
        self.progreso.get(&v.clave_progreso()).or_else(|| self.progreso.get(&v.clave)).copied().unwrap_or_default()
    }

    pub fn serie(&self, id: Clave) -> Option<&Arc<Serie>> {
        self.series.iter().find(|s| s.id == id)
    }

    pub fn serie_del_volumen(&self, v: Clave) -> Option<&Arc<Serie>> {
        self.series.get(*self.serie_de.get(&v)?)
    }

    /// El volumen que sigue a `v` en su serie.
    pub fn despues_de(&self, v: Clave) -> Option<Clave> {
        let s = self.serie_del_volumen(v)?;
        let i = s.volumenes.iter().position(|x| *x == v)?;
        s.volumenes.get(i + 1).copied()
    }

    /// «Seguir leyendo»: uno por serie, lo más reciente primero.
    pub fn seguir_leyendo(&self, maximo: usize) -> Vec<Clave> {
        let mut v: Vec<_> = self
            .series
            .iter()
            .filter(|s| s.ultima_lectura > 0)
            .filter_map(|s| Some((s.ultima_lectura, s.siguiente?)))
            .collect();
        v.sort_by(|a, b| b.cmp(a));
        v.into_iter().map(|x| x.1).take(maximo).collect()
    }
}
