//! Preferencias de la persona. Se guardan en la base de datos local, sin contraseñas.
use crate::lectura::{Direccion, Modo};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Origen {
    Smb { direccion: String, usuario: String, compartida: String },
    Local { ruta: String },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Biblioteca {
    pub id: u32,
    pub origen: Origen,
    /// Carpetas elegidas, relativas a la raíz del origen. `""` es la raíz.
    pub carpetas: Vec<String>,
}

impl Biblioteca {
    pub fn nombre(&self) -> String {
        match &self.origen {
            Origen::Smb { direccion, compartida, .. } => format!("{compartida} · {direccion}"),
            Origen::Local { ruta } => std::path::Path::new(ruta)
                .file_name()
                .map_or_else(|| ruta.clone(), |n| n.to_string_lossy().into_owned()),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Tema {
    #[default]
    Sistema,
    Claro,
    Oscuro,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Idioma {
    #[default]
    Sistema,
    Espanol,
    Ingles,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum FondoLector {
    #[default]
    Oscuro,
    Negro,
    Gris,
    Papel,
    Blanco,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Orden {
    #[default]
    Nombre,
    Incorporacion,
    UltimaLectura,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Ajustes {
    pub bibliotecas: Vec<Biblioteca>,
    pub tope_cache: u64,
    pub modo: Modo,
    pub direccion: Direccion,
    pub recortar: bool,
    pub fondo: FondoLector,
    /// 0,3 a 1.
    pub brillo: f32,
    pub tema: Tema,
    pub idioma: Idioma,
    /// Ancho de las portadas en la cuadrícula.
    pub portada: f32,
    pub orden: Orden,
    /// Posición y tamaño de la ventana: x, y, ancho, alto.
    pub ventana: Option<[f32; 4]>,
    pub maximizada: bool,
}

impl Default for Ajustes {
    fn default() -> Self {
        Self {
            bibliotecas: Vec::new(),
            tope_cache: 4 << 30,
            modo: Modo::default(),
            direccion: Direccion::default(),
            recortar: false,
            fondo: FondoLector::default(),
            brillo: 1.0,
            tema: Tema::default(),
            idioma: Idioma::default(),
            portada: 168.0,
            orden: Orden::default(),
            ventana: None,
            maximizada: false,
        }
    }
}
