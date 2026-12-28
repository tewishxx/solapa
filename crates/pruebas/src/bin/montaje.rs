//! Une varias capturas en una lámina para revisarlas de un vistazo: `montaje <salida> <columnas> <ancho> <capturas>…`.
use image::{RgbImage, imageops};

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let (cols, ancho): (u32, u32) = (a[2].parse().expect("columnas"), a[3].parse().expect("ancho"));
    let imgs: Vec<RgbImage> = a[4..]
        .iter()
        .map(|p| {
            let i = image::open(p).expect("captura").to_rgb8();
            let alto = i.height() * ancho / i.width();
            imageops::resize(&i, ancho, alto, imageops::FilterType::Triangle)
        })
        .collect();
    let alto = imgs.iter().map(RgbImage::height).max().unwrap_or(1) + 8;
    let mut hoja =
        RgbImage::from_pixel(cols * (ancho + 8), (imgs.len() as u32).div_ceil(cols) * alto, image::Rgb([255, 0, 160]));
    for (n, i) in imgs.iter().enumerate() {
        let n = n as u32;
        imageops::overlay(&mut hoja, i, i64::from(n % cols * (ancho + 8)), i64::from(n / cols * alto));
    }
    hoja.save(&a[1]).expect("lámina");
}
