//! Decodificadores. El formato se reconoce por el contenido.
use super::{Cruda, ImagenLista, MAX_LADO, MAX_PIXELES, Pedido, encajar, preparar};
use crate::{
    fallo::{Fallo, Resultado},
    formatos::{Tipo, pdf::abrir_pdf, reconocer},
};
use hayro::{RenderCache, RenderSettings, hayro_interpret::InterpreterSettings, hayro_syntax::page::Page};
use parking_lot::Mutex;
use std::{io::Cursor, sync::Arc};

/// Las imágenes muy grandes se decodifican de una en una: varias a la vez agotarían la memoria.
static GRANDES: Mutex<()> = Mutex::new(());
const GRANDE: u64 = 20_000_000;
/// JPEG XL trabaja en coma flotante y necesita varias copias: su tope es menor.
const MAX_JXL: u64 = 30_000_000;

fn roto(formato: &str) -> Fallo {
    Fallo::Danado(format!("la imagen {formato} no se puede leer"))
}

fn comprobar(w: u32, h: u32) -> Resultado<()> {
    if w == 0 || h == 0 {
        return Err(Fallo::Danado("imagen sin tamaño".into()));
    }
    if w > MAX_LADO || h > MAX_LADO || u64::from(w) * u64::from(h) > MAX_PIXELES {
        return Err(Fallo::Excesivo(format!("imagen de {w}×{h}")));
    }
    Ok(())
}

/// Tamaño de una página leyendo solo el principio. `None` si con esos bytes no basta.
pub fn dimensiones(datos: &[u8]) -> Option<(u32, u32)> {
    if reconocer(datos) == Some(Tipo::Pdf) {
        let pdf = abrir_pdf(Arc::new(datos.to_vec())).ok()?;
        let (w, h) = pdf.pages().first()?.render_dimensions();
        return Some((w.max(1.0) as u32, h.max(1.0) as u32));
    }
    let t = imagesize::blob_size(datos).ok()?;
    let (w, h) = (u32::try_from(t.width).ok()?, u32::try_from(t.height).ok()?);
    (w > 0 && h > 0).then_some((w, h))
}

/// Atajo de todo el camino: de los bytes guardados a los píxeles que se pintan.
pub fn pagina(datos: Vec<u8>, p: Pedido) -> Resultado<ImagenLista> {
    if reconocer(&datos) == Some(Tipo::Pdf) {
        // Un PDF es vectorial: se dibuja ya al tamaño pedido en lugar de reescalarlo.
        let pdf = abrir_pdf(Arc::new(datos))?;
        let pag = pdf.pages().first().ok_or(Fallo::SinPaginas)?;
        let (w, h) = pag.render_dimensions();
        let base = (w.max(1.0) as u32, h.max(1.0) as u32);
        let cruda = if p.recortar {
            // Con recorte hay que ver la página antes de saber su escala definitiva.
            dibujar(pag, escala_pdf(base, Pedido { recortar: false, ..p }) * 1.25)?
        } else {
            dibujar(pag, escala_pdf(base, p))?
        };
        let mut lista = preparar(&cruda, p)?;
        // La proporción útil se expresa en las unidades de la página, no en las del dibujo intermedio.
        let e = f64::from(base.0) / f64::from(cruda.ancho);
        lista.util = ((f64::from(lista.util.0) * e).round() as u32, (f64::from(lista.util.1) * e).round() as u32);
        lista.original = base;
        return Ok(lista);
    }
    preparar(&imagen(&datos)?, p)
}

/// Decodifica a tamaño completo, o a uno razonable si es PDF.
pub fn imagen(datos: &[u8]) -> Resultado<Cruda> {
    let pixeles = dimensiones(datos).map_or(0, |(w, h)| u64::from(w) * u64::from(h));
    let _turno = (pixeles > GRANDE).then(|| GRANDES.lock());
    if datos.starts_with(&[0xff, 0xd8]) {
        jpeg(datos)
    } else if datos.starts_with(b"\xff\x0a") || datos.starts_with(b"\0\0\0\x0cJXL \r\n\x87\n") {
        jxl(datos)
    } else if datos.get(4..8) == Some(b"ftyp") {
        avif(datos)
    } else if reconocer(datos) == Some(Tipo::Pdf) {
        let pdf = abrir_pdf(Arc::new(datos.to_vec()))?;
        let pag = pdf.pages().first().ok_or(Fallo::SinPaginas)?;
        let (w, h) = pag.render_dimensions();
        let p = Pedido { ancho: 1600, alto: 1600, recortar: false };
        dibujar(pag, escala_pdf((w.max(1.0) as u32, h.max(1.0) as u32), p))
    } else {
        general(datos)
    }
}

fn jpeg(datos: &[u8]) -> Resultado<Cruda> {
    use zune_jpeg::{
        JpegDecoder,
        zune_core::{bytestream::ZCursor, colorspace::ColorSpace, options::DecoderOptions},
    };
    let op = DecoderOptions::default()
        .jpeg_set_out_colorspace(ColorSpace::RGB)
        .set_max_width(MAX_LADO as usize)
        .set_max_height(MAX_LADO as usize)
        .set_strict_mode(false);
    let mut d = JpegDecoder::new_with_options(ZCursor::new(datos), op);
    d.decode_headers().map_err(|_| roto("JPEG"))?;
    let i = d.info().ok_or_else(|| roto("JPEG"))?;
    let (ancho, alto) = (u32::from(i.width), u32::from(i.height));
    comprobar(ancho, alto)?;
    let rgb = d.decode().map_err(|_| roto("JPEG"))?;
    if rgb.len() != ancho as usize * alto as usize * 3 {
        return Err(roto("JPEG"));
    }
    Ok(Cruda { ancho, alto, rgb })
}

/// PNG, WebP, GIF y BMP.
fn general(datos: &[u8]) -> Resultado<Cruda> {
    let mut l = image::ImageReader::new(Cursor::new(datos)).with_guessed_format().map_err(|_| roto(""))?;
    let Some(f) = l.format() else { return Err(Fallo::NoCompatible("no es una imagen conocida".into())) };
    let mut topes = image::Limits::default();
    topes.max_image_width = Some(MAX_LADO);
    topes.max_image_height = Some(MAX_LADO);
    topes.max_alloc = Some(MAX_PIXELES * 8);
    l.limits(topes);
    if let Some((w, h)) = dimensiones(datos) {
        comprobar(w, h)?;
    }
    let nombre = format!("{f:?}").to_uppercase();
    let img = l.decode().map_err(|e| match e {
        image::ImageError::Limits(_) => Fallo::Excesivo("imagen gigante".into()),
        image::ImageError::Unsupported(_) => Fallo::NoCompatible(format!("variante de {nombre}")),
        _ => roto(&nombre),
    })?;
    let (ancho, alto) = (img.width(), img.height());
    comprobar(ancho, alto)?;
    let rgb =
        if img.color().has_alpha() { sobre_blanco(img.into_rgba8().into_raw()) } else { img.into_rgb8().into_raw() };
    Ok(Cruda { ancho, alto, rgb })
}

/// El papel es blanco: lo transparente se ve como papel.
fn sobre_blanco(rgba: Vec<u8>) -> Vec<u8> {
    let mut rgb = Vec::with_capacity(rgba.len() / 4 * 3);
    for p in rgba.as_chunks::<4>().0 {
        let a = u32::from(p[3]);
        rgb.extend(p[..3].iter().map(|v| ((u32::from(*v) * a + 255 * (255 - a) + 127) / 255) as u8));
    }
    rgb
}

fn avif(datos: &[u8]) -> Resultado<Cruda> {
    use avif_decode::Image;
    let (w, h) = dimensiones(datos).ok_or_else(|| roto("AVIF"))?;
    comprobar(w, h)?;
    let img =
        avif_decode::Decoder::from_avif(datos).and_then(avif_decode::Decoder::to_image).map_err(|_| roto("AVIF"))?;
    let a8 = |v: u16| (v >> 8) as u8;
    let (w, h, rgb) = match img {
        Image::Rgb8(i) => (i.width(), i.height(), i.pixels().flat_map(|p| [p.r, p.g, p.b]).collect()),
        Image::Rgb16(i) => (i.width(), i.height(), i.pixels().flat_map(|p| [a8(p.r), a8(p.g), a8(p.b)]).collect()),
        Image::Rgba8(i) => {
            (i.width(), i.height(), sobre_blanco(i.pixels().flat_map(|p| [p.r, p.g, p.b, p.a]).collect()))
        }
        Image::Rgba16(i) => {
            let v = i.pixels().flat_map(|p| [a8(p.r), a8(p.g), a8(p.b), a8(p.a)]).collect();
            (i.width(), i.height(), sobre_blanco(v))
        }
        Image::Gray8(i) => (i.width(), i.height(), i.pixels().flat_map(|p| [p.value(); 3]).collect()),
        Image::Gray16(i) => (i.width(), i.height(), i.pixels().flat_map(|p| [a8(p.value()); 3]).collect()),
    };
    let (ancho, alto) = (w as u32, h as u32);
    comprobar(ancho, alto)?;
    Ok(Cruda { ancho, alto, rgb })
}

fn jxl(datos: &[u8]) -> Resultado<Cruda> {
    use jxl_oxide::{AllocTracker, EnumColourEncoding, JxlImage, RenderingIntent};
    let mut img = JxlImage::builder()
        .alloc_tracker(AllocTracker::with_limit(MAX_JXL as usize * 20))
        .read(Cursor::new(datos))
        .map_err(|_| roto("JPEG XL"))?;
    let (ancho, alto) = (img.width(), img.height());
    comprobar(ancho, alto)?;
    let extra = img.image_header().metadata.ec_info.len();
    if u64::from(ancho) * u64::from(alto) > MAX_JXL || extra > 1 {
        return Err(Fallo::Excesivo(format!("JPEG XL de {ancho}×{alto}")));
    }
    img.request_color_encoding(EnumColourEncoding::srgb(RenderingIntent::Relative));
    let cuadro = img.render_frame(0).map_err(|_| roto("JPEG XL"))?.image_all_channels();
    let n = cuadro.channels();
    let formato = img.pixel_format();
    let (gris, alfa) = (formato.is_grayscale(), formato.has_alpha());
    let a8 = |v: f32| (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
    if cuadro.buf().len() != ancho as usize * alto as usize * n || n == 0 {
        return Err(roto("JPEG XL"));
    }
    let colores = if gris { 1 } else { 3 };
    if n < colores + usize::from(alfa) {
        return Err(roto("JPEG XL"));
    }
    let mut rgba = Vec::with_capacity(ancho as usize * alto as usize * 4);
    for p in cuadro.buf().chunks_exact(n) {
        let c = |i: usize| a8(p[if gris { 0 } else { i }]);
        rgba.extend([c(0), c(1), c(2), if alfa { a8(p[colores]) } else { 255 }]);
    }
    Ok(Cruda { ancho, alto, rgb: sobre_blanco(rgba) })
}

fn escala_pdf(base: (u32, u32), p: Pedido) -> f32 {
    let e = (f64::from(p.ancho) / f64::from(base.0)).min(f64::from(p.alto) / f64::from(base.1));
    // Se reutilizan los mismos topes que para las imágenes.
    let grande = (base.0.saturating_mul(8), base.1.saturating_mul(8));
    let (w, _) = encajar(grande.0, grande.1, p);
    (e.min(f64::from(w) / f64::from(base.0))) as f32
}

fn dibujar(p: &Page<'_>, escala: f32) -> Resultado<Cruda> {
    let (w, h) = p.render_dimensions();
    // El lienzo de hayro mide sus lados en u16.
    let e = escala.min(16_000.0 / w.max(1.0)).min(16_000.0 / h.max(1.0)).max(1.0 / w.min(h).max(1.0));
    comprobar((w * e) as u32, (h * e) as u32)?;
    let m = hayro::render(
        p,
        &RenderCache::new(),
        &InterpreterSettings::default(),
        &RenderSettings::default(),
        &hayro::PixmapSettings { x_scale: e, y_scale: e, bg_color: hayro::vello_cpu::color::palette::css::WHITE },
    );
    let (ancho, alto) = (u32::from(m.width()), u32::from(m.height()));
    comprobar(ancho, alto)?;
    let rgb = m.data().iter().flat_map(|p| [p.r, p.g, p.b]).collect();
    Ok(Cruda { ancho, alto, rgb })
}

/// Para los PDF que hay que abrir enteros: la página ya dibujada.
pub(crate) fn pdf_a_png(p: &Page<'_>, lado: u32) -> Resultado<Vec<u8>> {
    let (w, h) = p.render_dimensions();
    let base = (w.max(1.0) as u32, h.max(1.0) as u32);
    let c = dibujar(p, escala_pdf(base, Pedido { ancho: lado, alto: lado, recortar: false }))?;
    let mut v = Vec::new();
    image::ImageEncoder::write_image(
        image::codecs::png::PngEncoder::new_with_quality(
            &mut v,
            image::codecs::png::CompressionType::Fast,
            image::codecs::png::FilterType::Sub,
        ),
        &c.rgb,
        c.ancho,
        c.alto,
        image::ExtendedColorType::Rgb8,
    )
    .map_err(|_| roto("PDF"))?;
    Ok(v)
}
