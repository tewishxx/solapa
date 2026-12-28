//! De bytes a píxeles del tamaño justo.
pub mod decodificar;
pub mod recorte;

use crate::fallo::{Fallo, Resultado};
use fast_image_resize as fir;

/// Por encima de esto no se decodifica: 80 Mpx son 240 MB en RGB.
pub const MAX_PIXELES: u64 = 80_000_000;
pub const MAX_LADO: u32 = 60_000;
/// Tope del resultado, para que un zoom grande no agote la memoria.
const MAX_SALIDA: f64 = 36_000_000.0;
/// Ampliar en CPU da letras más nítidas que dejar que lo haga la GPU, pero solo compensa hasta cierto punto.
const MAX_AMPLIACION: f64 = 2.5;
/// Alto de cada tira. Las GPU admiten texturas de 16.384 px; las páginas de webtoon pasan de ahí.
pub const ALTO_TIRA: u32 = 4096;

/// Imagen decodificada sin transparencia.
#[derive(Clone)]
pub struct Cruda {
    pub ancho: u32,
    pub alto: u32,
    pub rgb: Vec<u8>,
}

/// Cuánto sitio hay para la página, en píxeles físicos.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Pedido {
    /// `u32::MAX` si no hay límite en ese sentido.
    pub ancho: u32,
    pub alto: u32,
    pub recortar: bool,
}

pub struct Tira {
    pub y: u32,
    pub alto: u32,
    /// BGRA opaco, como lo espera la GPU.
    pub bgra: Vec<u8>,
}

pub struct ImagenLista {
    pub ancho: u32,
    pub alto: u32,
    /// Tamaño de la página en el archivo.
    pub original: (u32, u32),
    /// Tamaño tras quitar márgenes; igual a `original` si no se recortó.
    pub util: (u32, u32),
    pub tiras: Vec<Tira>,
}

impl ImagenLista {
    pub fn bytes(&self) -> usize {
        self.tiras.iter().map(|t| t.bgra.len()).sum()
    }
}

fn redimensionar(c: &Cruda, zona: recorte::Zona, ancho: u32, alto: u32) -> Resultado<Vec<u8>> {
    let mal = |_| Fallo::Danado("no se puede reescalar la imagen".into());
    let origen = fir::images::ImageRef::new(c.ancho, c.alto, &c.rgb, fir::PixelType::U8x3)
        .map_err(|_| Fallo::Danado("imagen con un tamaño incoherente".into()))?;
    let mut destino = fir::images::Image::new(ancho, alto, fir::PixelType::U8x3);
    let filtro = fir::ResizeAlg::Convolution(fir::FilterType::Lanczos3);
    let op = fir::ResizeOptions::new().resize_alg(filtro).use_alpha(false).crop(
        f64::from(zona.x),
        f64::from(zona.y),
        f64::from(zona.ancho),
        f64::from(zona.alto),
    );
    fir::Resizer::new().resize(&origen, &mut destino, &op).map_err(mal)?;
    Ok(destino.into_vec())
}

/// Tamaño final de una zona de `w`×`h` dentro del hueco pedido.
pub fn encajar(w: u32, h: u32, p: Pedido) -> (u32, u32) {
    let (wf, hf) = (f64::from(w.max(1)), f64::from(h.max(1)));
    let mut e = (f64::from(p.ancho) / wf).min(f64::from(p.alto) / hf).min(MAX_AMPLIACION);
    if wf * hf * e * e > MAX_SALIDA {
        e = (MAX_SALIDA / (wf * hf)).sqrt();
    }
    (((wf * e).round() as u32).max(1), ((hf * e).round() as u32).max(1))
}

/// Recorta si se pide, ajusta al tamaño de pantalla y prepara los píxeles para la GPU.
pub fn preparar(c: &Cruda, p: Pedido) -> Resultado<ImagenLista> {
    let zona = if p.recortar { recorte::util(c) } else { recorte::Zona::entera(c) };
    let (ancho, alto) = encajar(zona.ancho, zona.alto, p);
    let entera = (ancho, alto) == (c.ancho, c.alto) && zona == recorte::Zona::entera(c);
    let nueva = if entera { None } else { Some(redimensionar(c, zona, ancho, alto)?) };
    let rgb = nueva.as_deref().unwrap_or(&c.rgb);
    let fila = ancho as usize * 3;
    let tiras = (0..alto)
        .step_by(ALTO_TIRA as usize)
        .map(|y| {
            let a = ALTO_TIRA.min(alto - y);
            let trozo = &rgb[y as usize * fila..(y + a) as usize * fila];
            let mut bgra = vec![255u8; trozo.len() / 3 * 4];
            for (d, o) in bgra.as_chunks_mut::<4>().0.iter_mut().zip(trozo.as_chunks::<3>().0) {
                (d[0], d[1], d[2]) = (o[2], o[1], o[0]);
            }
            Tira { y, alto: a, bgra }
        })
        .collect();
    Ok(ImagenLista { ancho, alto, original: (c.ancho, c.alto), util: (zona.ancho, zona.alto), tiras })
}

/// Color que mejor representa una portada: el tono más presente, dando algo más de peso a los vivos.
pub fn color_dominante(c: &Cruda) -> [u8; 3] {
    let mut cubos = vec![(0f32, [0f32; 3]); 512];
    let total = c.rgb.len() / 3;
    for p in c.rgb.as_chunks::<3>().0.iter().step_by((total / 20_000).max(1)) {
        let (max, min) = (p[0].max(p[1]).max(p[2]), p[0].min(p[1]).min(p[2]));
        let peso = 0.35 + f32::from(max - min) / 255.0;
        let cubo = &mut cubos[(p[0] as usize >> 5) << 6 | (p[1] as usize >> 5) << 3 | p[2] as usize >> 5];
        cubo.0 += peso;
        for (s, v) in cubo.1.iter_mut().zip(p) {
            *s += f32::from(*v) * peso;
        }
    }
    let (peso, suma) = cubos.into_iter().max_by(|a, b| a.0.total_cmp(&b.0)).unwrap_or_default();
    suma.map(|s| if peso > 0.0 { (s / peso) as u8 } else { 60 })
}

/// JPEG para guardar una portada en la caché.
pub fn a_jpeg(c: &Cruda) -> Resultado<Vec<u8>> {
    let mut v = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut v, 86)
        .encode(&c.rgb, c.ancho, c.alto, image::ExtendedColorType::Rgb8)
        .map_err(|_| Fallo::Disco("no se pudo guardar la portada".into()))?;
    Ok(v)
}

/// Miniatura que cabe en `ancho`×`alto`. Nunca amplía.
pub fn miniatura(c: &Cruda, ancho: u32, alto: u32) -> Resultado<Cruda> {
    let p = Pedido { ancho: ancho.min(c.ancho), alto: alto.min(c.alto), recortar: false };
    let (w, h) = encajar(c.ancho, c.alto, p);
    if (w, h) == (c.ancho, c.alto) {
        return Ok(c.clone());
    }
    Ok(Cruda { ancho: w, alto: h, rgb: redimensionar(c, recorte::Zona::entera(c), w, h)? })
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn lisa(ancho: u32, alto: u32, color: [u8; 3]) -> Cruda {
        Cruda { ancho, alto, rgb: color.repeat((ancho * alto) as usize) }
    }

    #[test]
    fn encaja_y_respeta_los_topes() {
        let p = |ancho, alto| Pedido { ancho, alto, recortar: false };
        assert_eq!(encajar(2000, 3000, p(1000, 1000)), (667, 1000));
        assert_eq!(encajar(800, 12000, p(1600, u32::MAX)), (1549, 23238), "la tira se frena en el tope de salida");
        assert_eq!(encajar(100, 100, p(9000, 9000)), (250, 250), "no se amplía sin fin");
        assert_eq!(encajar(1, 60000, p(1, 1)), (1, 1));
    }

    #[test]
    fn las_tiras_cubren_la_pagina_entera_en_bgra() {
        let i = preparar(&lisa(10, 9000, [1, 2, 3]), Pedido { ancho: 10, alto: u32::MAX, recortar: false }).unwrap();
        assert_eq!(i.tiras.iter().map(|t| (t.y, t.alto)).collect::<Vec<_>>(), [(0, 4096), (4096, 4096), (8192, 808)]);
        assert_eq!(&i.tiras[2].bgra[..4], &[3, 2, 1, 255]);
        assert_eq!(i.bytes(), 10 * 9000 * 4);
    }

    #[test]
    fn color_dominante_prefiere_lo_mas_presente() {
        let mut c = lisa(100, 100, [200, 30, 30]);
        c.rgb[..3 * 2000].fill(255);
        assert_eq!(color_dominante(&c), [200, 30, 30]);
    }
}
