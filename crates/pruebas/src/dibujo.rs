//! Portadas y páginas dibujadas con formas simples y numeradas.
use image::{DynamicImage, ImageFormat, Rgb, RgbImage};
use std::io::Cursor;

/// Azar repetible.
#[derive(Clone)]
pub struct Azar(u64);
impl Azar {
    pub fn nuevo(semilla: u64) -> Self {
        Self(semilla.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1)
    }
    pub fn sig(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    pub fn hasta(&mut self, n: u32) -> u32 {
        (self.sig() >> 33) as u32 % n.max(1)
    }
    pub fn entre(&mut self, a: f32, b: f32) -> f32 {
        a + (b - a) * (self.hasta(10_000) as f32 / 10_000.0)
    }
}

const PALETAS: &[[u32; 5]] = &[
    [0x12263a, 0x06bcc1, 0xc5d8d1, 0xf4edea, 0xf4d1ae],
    [0x2b2d42, 0x8d99ae, 0xedf2f4, 0xef233c, 0xd90429],
    [0x264653, 0x2a9d8f, 0xe9c46a, 0xf4a261, 0xe76f51],
    [0x0b132b, 0x1c2541, 0x3a506b, 0x5bc0be, 0xfffffa],
    [0x3d0c11, 0xd80032, 0xf78ca2, 0xf9dec9, 0x1a1a1a],
    [0x1b4332, 0x2d6a4f, 0x74c69d, 0xd8f3dc, 0xffb703],
    [0x222831, 0x393e46, 0xffd369, 0xeeeeee, 0xc84b31],
    [0x003049, 0xd62828, 0xf77f00, 0xfcbf49, 0xeae2b7],
    [0x4a4e69, 0x9a8c98, 0xc9ada7, 0xf2e9e4, 0x22223b],
    [0x05668d, 0x028090, 0x00a896, 0x02c39a, 0xf0f3bd],
];

fn rgb(c: u32) -> Rgb<u8> {
    Rgb([(c >> 16) as u8, (c >> 8) as u8, c as u8])
}

fn rect(i: &mut RgbImage, x: i32, y: i32, w: i32, h: i32, c: Rgb<u8>) {
    let (iw, ih) = (i.width() as i32, i.height() as i32);
    for yy in y.max(0)..(y + h).min(ih) {
        for xx in x.max(0)..(x + w).min(iw) {
            i.put_pixel(xx as u32, yy as u32, c);
        }
    }
}

fn circulo(i: &mut RgbImage, cx: f32, cy: f32, r: f32, c: Rgb<u8>) {
    let (iw, ih) = (i.width() as i32, i.height() as i32);
    for y in ((cy - r) as i32).max(0)..((cy + r) as i32 + 1).min(ih) {
        let d = (r * r - (y as f32 - cy).powi(2)).max(0.0).sqrt();
        for x in ((cx - d) as i32).max(0)..((cx + d) as i32).min(iw) {
            i.put_pixel(x as u32, y as u32, c);
        }
    }
}

/// Fuente de 5×7 para letras y cifras; lo demás se deja en blanco.
fn glifo(c: char) -> [u8; 7] {
    let c = match c.to_ascii_uppercase() {
        'Á' | 'á' => 'A',
        'É' | 'é' => 'E',
        'Í' | 'í' => 'I',
        'Ó' | 'ó' => 'O',
        'Ú' | 'ú' => 'U',
        'Ñ' | 'ñ' => 'N',
        c => c,
    };
    match c {
        '0' => [14, 17, 19, 21, 25, 17, 14],
        '1' => [4, 12, 4, 4, 4, 4, 14],
        '2' => [14, 17, 1, 2, 4, 8, 31],
        '3' => [31, 2, 4, 2, 1, 17, 14],
        '4' => [2, 6, 10, 18, 31, 2, 2],
        '5' => [31, 16, 30, 1, 1, 17, 14],
        '6' => [6, 8, 16, 30, 17, 17, 14],
        '7' => [31, 1, 2, 4, 8, 8, 8],
        '8' => [14, 17, 17, 14, 17, 17, 14],
        '9' => [14, 17, 17, 15, 1, 2, 12],
        'A' => [14, 17, 17, 31, 17, 17, 17],
        'B' => [30, 17, 17, 30, 17, 17, 30],
        'C' => [14, 17, 16, 16, 16, 17, 14],
        'D' => [28, 18, 17, 17, 17, 18, 28],
        'E' => [31, 16, 16, 30, 16, 16, 31],
        'F' => [31, 16, 16, 30, 16, 16, 16],
        'G' => [14, 17, 16, 23, 17, 17, 15],
        'H' => [17, 17, 17, 31, 17, 17, 17],
        'I' => [14, 4, 4, 4, 4, 4, 14],
        'J' => [7, 2, 2, 2, 2, 18, 12],
        'K' => [17, 18, 20, 24, 20, 18, 17],
        'L' => [16, 16, 16, 16, 16, 16, 31],
        'M' => [17, 27, 21, 21, 17, 17, 17],
        'N' => [17, 17, 25, 21, 19, 17, 17],
        'O' => [14, 17, 17, 17, 17, 17, 14],
        'P' => [30, 17, 17, 30, 16, 16, 16],
        'Q' => [14, 17, 17, 17, 21, 18, 13],
        'R' => [30, 17, 17, 30, 20, 18, 17],
        'S' => [15, 16, 16, 14, 1, 1, 30],
        'T' => [31, 4, 4, 4, 4, 4, 4],
        'U' => [17, 17, 17, 17, 17, 17, 14],
        'V' => [17, 17, 17, 17, 17, 10, 4],
        'W' => [17, 17, 17, 21, 21, 21, 10],
        'X' => [17, 17, 10, 4, 10, 17, 17],
        'Y' => [17, 17, 17, 10, 4, 4, 4],
        'Z' => [31, 1, 2, 4, 8, 16, 31],
        '/' => [0, 1, 2, 4, 8, 16, 0],
        '-' => [0, 0, 0, 31, 0, 0, 0],
        '?' => [14, 17, 1, 2, 4, 0, 4],
        _ => [0; 7],
    }
}

pub fn texto(i: &mut RgbImage, x: i32, y: i32, tam: i32, t: &str, c: Rgb<u8>) {
    for (n, ch) in t.chars().enumerate() {
        for (f, bits) in glifo(ch).iter().enumerate() {
            for col in 0..5 {
                if bits & (16 >> col) != 0 {
                    rect(i, x + (n as i32 * 6 + col) * tam, y + f as i32 * tam, tam, tam, c);
                }
            }
        }
    }
}

/// Portada: un paisaje geométrico con su título.
pub fn portada(titulo: &str, numero: u32, ancho: u32, alto: u32) -> RgbImage {
    let semilla = titulo.bytes().fold(7u64, |h, b| h.wrapping_mul(31).wrapping_add(u64::from(b)));
    let mut a = Azar::nuevo(semilla);
    let mut p = PALETAS[a.hasta(PALETAS.len() as u32) as usize];
    p.rotate_left(a.hasta(5) as usize);
    let estilo = a.hasta(5);
    let mut v = Azar::nuevo(semilla ^ (u64::from(numero) << 20));
    let (w, h) = (ancho as f32, alto as f32);
    let mut i = RgbImage::from_pixel(ancho, alto, rgb(p[0]));
    match estilo {
        0 => {
            circulo(&mut i, w * v.entre(0.3, 0.7), h * v.entre(0.3, 0.5), w * v.entre(0.2, 0.34), rgb(p[4]));
            for (k, c) in p[1..4].iter().enumerate() {
                let (base, amp, fr) = (h * (0.55 + 0.14 * k as f32), h * 0.06, v.entre(1.0, 3.0));
                for x in 0..ancho {
                    let y = base + amp * (x as f32 / w * fr * 6.0 + k as f32 * 2.0 + numero as f32).sin();
                    rect(&mut i, x as i32, y as i32, 1, alto as i32, rgb(*c));
                }
            }
        }
        1 => {
            for k in (1..9).rev() {
                let r = w * 0.09 * k as f32;
                circulo(&mut i, w * 0.5, h * 0.58, r, rgb(p[1 + (k + numero as usize) % 4]));
            }
        }
        2 => {
            for k in 0..14 {
                let (bw, x) = (w * v.entre(0.08, 0.2), w * v.entre(-0.05, 0.95));
                let bh = h * v.entre(0.2, 0.6);
                rect(&mut i, x as i32, (h - bh) as i32, bw as i32, bh as i32, rgb(p[1 + k % 4]));
            }
            circulo(&mut i, w * v.entre(0.2, 0.8), h * 0.24, w * 0.1, rgb(p[4]));
        }
        3 => {
            let paso = w / 6.0;
            for f in 0..(h / paso) as i32 + 1 {
                for c in 0..6 {
                    let col = rgb(p[1 + v.hasta(4) as usize]);
                    let (x, y) = (c as f32 * paso, f as f32 * paso);
                    match v.hasta(3) {
                        0 => circulo(&mut i, x + paso / 2.0, y + paso / 2.0, paso * 0.45, col),
                        1 => rect(&mut i, x as i32, y as i32, paso as i32, paso as i32, col),
                        _ => {}
                    }
                }
            }
        }
        _ => {
            for x in 0..ancho as i32 {
                for y in 0..alto as i32 {
                    let d = (x + y + numero as i32 * 40) / (ancho as i32 / 7).max(1);
                    i.put_pixel(x as u32, y as u32, rgb(p[(d % 5) as usize]));
                }
            }
            circulo(&mut i, w * 0.5, h * 0.55, w * 0.3, rgb(p[0]));
        }
    }
    let banda = (h * 0.17) as i32;
    rect(&mut i, 0, 0, ancho as i32, banda, rgb(p[0]));
    let palabras: Vec<&str> = titulo.split(' ').collect();
    let mitad = palabras.len().div_ceil(2);
    let lineas = [palabras[..mitad].join(" "), palabras[mitad..].join(" ")];
    let largo = lineas.iter().map(|l| l.chars().count()).max().unwrap_or(1).max(4) as i32;
    let t = ((ancho as i32 * 9 / 10) / (largo * 6)).clamp(1, banda / 18);
    for (k, l) in lineas.iter().enumerate() {
        texto(&mut i, ancho as i32 / 20, banda / 8 + k as i32 * t * 9, t, l, rgb(p[3]));
    }
    if numero > 0 {
        let t = ancho as i32 / 60;
        texto(&mut i, ancho as i32 / 20, alto as i32 - t * 11, t, &numero.to_string(), rgb(p[3]));
    }
    i
}

/// Página interior con viñetas, bocadillos y su número bien grande.
pub fn pagina(n: u32, total: u32, ancho: u32, alto: u32) -> RgbImage {
    let mut a = Azar::nuevo(u64::from(n) * 977 + 5);
    let mut i = RgbImage::from_pixel(ancho, alto, Rgb([255; 3]));
    let (w, h) = (ancho as i32, alto as i32);
    let (m, g) = (w / 18, w / 60 + 2);
    let filas = 3;
    let fh = (h - 2 * m - g * (filas - 1)) / filas;
    for f in 0..filas {
        let cols = 1 + a.hasta(3) as i32;
        let cw = (w - 2 * m - g * (cols - 1)) / cols;
        for c in 0..cols {
            let (x, y) = (m + c * (cw + g), m + f * (fh + g));
            rect(&mut i, x, y, cw, fh, Rgb([20; 3]));
            let b = (w / 300).max(1);
            let gris = 110 + a.hasta(110) as u8;
            rect(&mut i, x + b, y + b, cw - 2 * b, fh - 2 * b, Rgb([gris, gris, gris.saturating_sub(8)]));
            let r = fh.min(cw) as f32 * a.entre(0.15, 0.3);
            circulo(&mut i, x as f32 + cw as f32 * 0.6, y as f32 + fh as f32 * 0.65, r, Rgb([gris / 3; 3]));
            // Bocadillo con texto menudo: sirve para juzgar la nitidez.
            let (bw, bh) = (cw * 6 / 10, fh / 4);
            rect(&mut i, x + g, y + g, bw, bh, Rgb([255; 3]));
            let t = (w / 700).max(1);
            texto(&mut i, x + g * 2, y + g * 2, t, "LA PAGINA SE LEE BIEN", Rgb([15; 3]));
            texto(&mut i, x + g * 2, y + g * 2 + t * 10, t, "HASTA EN PEQUENO", Rgb([15; 3]));
        }
    }
    let s = n.to_string();
    let t = w / 40;
    let tw = s.len() as i32 * 6 * t;
    rect(&mut i, (w - tw) / 2 - t, h / 2 - 5 * t, tw + t, 9 * t, Rgb([255; 3]));
    texto(&mut i, (w - tw) / 2, h / 2 - 4 * t, t, &s, Rgb([200, 40, 30]));
    texto(&mut i, w / 2 - 30, h - m + g / 2, (w / 500).max(1), &format!("{n}/{total}"), Rgb([90; 3]));
    i
}

pub fn jpeg(i: &RgbImage, calidad: u8) -> Vec<u8> {
    let mut v = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut v, calidad).encode_image(i).expect("JPEG en memoria");
    v
}

/// `png`, `webp`, `gif`, `avif`, `jxl` o `jpg`.
pub fn codificar(i: &RgbImage, ext: &str) -> Vec<u8> {
    let mut v = Cursor::new(Vec::new());
    let d = || DynamicImage::ImageRgb8(i.clone());
    match ext {
        "png" => d().write_to(&mut v, ImageFormat::Png).expect("PNG"),
        "webp" => d().write_to(&mut v, ImageFormat::WebP).expect("WebP"),
        "gif" => DynamicImage::ImageRgba8(d().to_rgba8()).write_to(&mut v, ImageFormat::Gif).expect("GIF"),
        "avif" => {
            let px: Vec<rgb::RGB8> = i.pixels().map(|p| rgb::RGB8::new(p[0], p[1], p[2])).collect();
            let img = imgref::Img::new(px.as_slice(), i.width() as usize, i.height() as usize);
            return ravif::Encoder::new().with_speed(10).with_quality(80.0).encode_rgb(img).expect("AVIF").avif_file;
        }
        "jxl" => {
            use zune_core::{bit_depth::BitDepth, colorspace::ColorSpace, options::EncoderOptions};
            let op = EncoderOptions::new(i.width() as usize, i.height() as usize, ColorSpace::RGB, BitDepth::Eight);
            let mut s = Vec::new();
            zune_jpegxl::JxlSimpleEncoder::new(i.as_raw(), op).encode(&mut s).expect("JXL");
            return s;
        }
        _ => return jpeg(i, 88),
    }
    v.into_inner()
}
