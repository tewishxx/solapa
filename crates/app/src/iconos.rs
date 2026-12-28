//! Iconos propios de trazo, 20×20. Se tiñen con el color del texto.
use gpui_kit::{AssetSource, Pixels, Result, SharedString, Styled, Svg, svg};
use std::borrow::Cow;

macro_rules! iconos {
    ($($n:literal),* $(,)?) => {
        const TODOS: &[(&str, &[u8])] = &[$((concat!("iconos/", $n, ".svg"), include_bytes!(concat!("../iconos/", $n, ".svg")))),*];
    };
}
iconos!(
    "abajo",
    "adelante",
    "ajustes",
    "alto",
    "ancho",
    "aviso",
    "buscar",
    "carpeta",
    "cerrar",
    "completa",
    "corazon",
    "corazon-lleno",
    "descarga",
    "doble",
    "mas",
    "mas-signo",
    "minis",
    "opciones",
    "original",
    "pantalla",
    "roto",
    "servidor",
    "tira",
    "unica",
    "visto",
    "volver",
    "win-cerrar",
    "win-max",
    "win-min",
    "win-rest",
);

pub struct Recursos;

impl AssetSource for Recursos {
    fn load(&self, ruta: &str) -> Result<Option<Cow<'static, [u8]>>> {
        if ruta == "marca.svg" {
            return Ok(Some(Cow::Borrowed(include_bytes!("../../../assets/icono/solapa-mac.svg"))));
        }
        Ok(TODOS.iter().find(|(n, _)| *n == ruta).map(|(_, d)| Cow::Borrowed(*d)))
    }

    fn list(&self, _: &str) -> Result<Vec<SharedString>> {
        Ok(TODOS.iter().map(|(n, _)| (*n).into()).collect())
    }
}

pub fn icono(nombre: &str, lado: Pixels) -> Svg {
    debug_assert!(
        TODOS.iter().any(|(n, _)| n.strip_prefix("iconos/").and_then(|n| n.strip_suffix(".svg")) == Some(nombre)),
        "icono desconocido: {nombre}"
    );
    svg().path(format!("iconos/{nombre}.svg")).size(lado).flex_none()
}
