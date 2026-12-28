//! Genera los iconos de Solapa a partir de los SVG de `assets/icono/`.
//!
//! - `icono lamina <salida.png> <a.svg> <b.svg>…`: lámina comparativa a 16, 32, 128 y 1024 px
//!   sobre fondo claro y oscuro.
//! - `icono generar`: `solapa.icns`, `solapa.ico` y los PNG sueltos.
use anyhow::{Context, Result, bail};
use image::{Rgba, RgbaImage, imageops};
use resvg::{tiny_skia, usvg};
use std::{fs, path::Path};

fn dibujar(svg: &Path, lado: u32) -> Result<RgbaImage> {
    let datos = fs::read(svg).with_context(|| svg.display().to_string())?;
    let arbol = usvg::Tree::from_data(&datos, &usvg::Options::default(), &usvg::Resolvers::default())?;
    let mut lienzo = tiny_skia::Pixmap::new(lado, lado).context("lienzo")?;
    let t = arbol.size();
    let escala = tiny_skia::Transform::from_scale(lado as f32 / t.width(), lado as f32 / t.height());
    resvg::render(&arbol, escala, &mut lienzo.as_mut());
    // tiny-skia trabaja con alfa premultiplicado; PNG, ICNS e ICO no.
    let datos: Vec<u8> = lienzo
        .pixels()
        .iter()
        .flat_map(|p| {
            let c = p.demultiply();
            [c.red(), c.green(), c.blue(), c.alpha()]
        })
        .collect();
    RgbaImage::from_raw(lado, lado, datos).context("tamaño inesperado")
}

fn lamina(salida: &str, svgs: &[String]) -> Result<()> {
    let (fila, columna) = (540, 1500);
    let mut hoja = RgbaImage::from_pixel(columna, fila * svgs.len() as u32, Rgba([255; 4]));
    for (i, svg) in svgs.iter().enumerate() {
        let y0 = i as u32 * fila;
        for (mitad, fondo) in [(0, Rgba([236, 236, 238, 255])), (1, Rgba([30, 30, 32, 255]))] {
            let x0 = mitad * columna / 2;
            for y in y0..y0 + fila {
                for x in x0..x0 + columna / 2 {
                    hoja.put_pixel(x, y, fondo);
                }
            }
            let mut pegar = |lado: u32, zoom: u32, x: u32, y: u32| -> Result<()> {
                let mut img = dibujar(Path::new(svg), lado)?;
                if zoom > 1 {
                    img = imageops::resize(&img, lado * zoom, lado * zoom, imageops::FilterType::Nearest);
                } else if lado == 1024 {
                    img = imageops::resize(&img, 440, 440, imageops::FilterType::Lanczos3);
                }
                imageops::overlay(&mut hoja, &img, (x0 + x) as i64, (y0 + y) as i64);
                Ok(())
            };
            pegar(1024, 1, 20, 50)?;
            pegar(128, 1, 490, 40)?;
            pegar(32, 1, 640, 40)?;
            pegar(16, 1, 690, 48)?;
            pegar(16, 8, 490, 200)?;
            pegar(32, 4, 490, 360)?;
        }
    }
    hoja.save(salida)?;
    Ok(())
}

fn generar() -> Result<()> {
    let base = Path::new("assets/icono");
    let png = base.join("png");
    fs::create_dir_all(&png)?;
    // El dibujo pequeño sustituye al grande por debajo de 48 px.
    let mac = |l: u32| base.join(if l <= 32 { "solapa-mac-pequeno.svg" } else { "solapa-mac.svg" });
    let win = |l: u32| base.join(if l <= 32 { "solapa-win-pequeno.svg" } else { "solapa-win.svg" });

    let mut familia = icns::IconFamily::new();
    for (tipo, lado) in [
        (icns::IconType::RGBA32_16x16, 16),
        (icns::IconType::RGBA32_16x16_2x, 32),
        (icns::IconType::RGBA32_32x32, 32),
        (icns::IconType::RGBA32_32x32_2x, 64),
        (icns::IconType::RGBA32_128x128, 128),
        (icns::IconType::RGBA32_128x128_2x, 256),
        (icns::IconType::RGBA32_256x256, 256),
        (icns::IconType::RGBA32_256x256_2x, 512),
        (icns::IconType::RGBA32_512x512, 512),
        (icns::IconType::RGBA32_512x512_2x, 1024),
    ] {
        let img = dibujar(&mac(lado), lado)?;
        img.save(png.join(format!("mac-{lado}.png")))?;
        let img = icns::Image::from_data(icns::PixelFormat::RGBA, lado, lado, img.into_raw())?;
        familia.add_icon_with_type(&img, tipo)?;
    }
    familia.write(fs::File::create(base.join("solapa.icns"))?)?;

    let mut dir = ico::IconDir::new(ico::ResourceType::Icon);
    for lado in [16, 20, 24, 32, 40, 48, 64, 96, 128, 256] {
        let img = dibujar(&win(lado), lado)?;
        img.save(png.join(format!("win-{lado}.png")))?;
        dir.add_entry(ico::IconDirEntry::encode(&ico::IconImage::from_rgba_data(lado, lado, img.into_raw()))?);
    }
    dir.write(fs::File::create(base.join("solapa.ico"))?)?;
    Ok(())
}

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("lamina") if args.len() > 2 => lamina(&args[1], &args[2..]),
        Some("generar") => generar(),
        _ => bail!("uso: icono lamina <salida.png> <svg>… | icono generar"),
    }
}
