//! Dónde cae cada página en la pantalla. Todo en las mismas unidades que `caja`.
use super::{Ajuste, Direccion};

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

/// Proporción supuesta mientras no se conoce la página: la de un tomo de manga.
pub const SUPUESTA: (u32, u32) = (1000, 1500);

/// Tamaño del pliego con todas sus páginas a la misma altura, y su escala respecto a los píxeles originales.
fn escala(medidas: &[(u32, u32)], ajuste: Ajuste, caja: (f32, f32), densidad: f32) -> (f32, f32, f32) {
    // Se igualan las alturas a la mayor: dos escaneos de distinto tamaño se ven como un solo pliego.
    let alto = medidas.iter().map(|m| m.1).max().unwrap_or(1).max(1) as f32;
    let ancho: f32 = medidas.iter().map(|m| m.0 as f32 * alto / m.1.max(1) as f32).sum::<f32>().max(1.0);
    let e = match ajuste {
        Ajuste::Pantalla => (caja.0 / ancho).min(caja.1 / alto),
        Ajuste::Ancho => caja.0 / ancho,
        Ajuste::Alto => caja.1 / alto,
        Ajuste::Original => 1.0 / densidad,
    };
    (ancho, alto, e)
}

/// Rectángulos de las páginas de un pliego, en orden de lectura, centrados si caben.
/// `densidad` son los píxeles físicos por unidad; solo importa en tamaño original.
pub fn colocar(
    medidas: &[(u32, u32)],
    ajuste: Ajuste,
    caja: (f32, f32),
    densidad: f32,
    zoom: f32,
    dir: Direccion,
) -> (Vec<Rect>, (f32, f32)) {
    let (ancho, alto, e) = escala(medidas, ajuste, caja, densidad);
    let e = e * zoom;
    let total = (ancho * e, alto * e);
    let (mut x, y) = (((caja.0 - total.0) / 2.0).max(0.0), ((caja.1 - total.1) / 2.0).max(0.0));
    if dir.invertida() {
        x += total.0;
    }
    let r = medidas
        .iter()
        .map(|m| {
            let w = m.0 as f32 * alto / m.1.max(1) as f32 * e;
            if dir.invertida() {
                x -= w;
            }
            let r = Rect { x, y, w, h: total.1 };
            if !dir.invertida() {
                x += w;
            }
            r
        })
        .collect();
    (r, total)
}

/// Cuánto se puede desplazar el contenido en un eje: de `-exceso` a `0`.
pub fn exceso(total: f32, caja: f32) -> f32 {
    (total - caja).max(0.0)
}

/// Nuevo desplazamiento para que el punto bajo el cursor no se mueva al cambiar el zoom.
/// `origen` es la posición del contenido sin desplazar (antes y después, por el centrado).
pub fn anclar(cursor: f32, desplazado: f32, origen: (f32, f32), factor: f32) -> f32 {
    let dentro = cursor - origen.0 - desplazado;
    cursor - origen.1 - dentro * factor
}

/// Resistencia al pasar un límite: cada vez cede menos. (skill `apple-design`, §9)
pub fn goma(pasado: f32, dimension: f32) -> f32 {
    const C: f32 = 0.55;
    let x = pasado.abs();
    if dimension <= 0.0 { 0.0 } else { pasado.signum() * (x * dimension * C) / (dimension + C * x) }
}

/// Dónde acabaría un gesto soltado a `v` unidades por segundo. (skill `apple-design`, §6)
pub fn proyectar(v: f32) -> f32 {
    const D: f32 = 0.99;
    v / 1000.0 * D / (1.0 - D)
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use Direccion::*;

    const P: (u32, u32) = (1000, 1500);

    fn cerca(a: Rect, b: Rect) {
        let d = (a.x - b.x).abs() + (a.y - b.y).abs() + (a.w - b.w).abs() + (a.h - b.h).abs();
        assert!(d < 0.01, "{a:?} ≠ {b:?}");
    }

    #[test]
    fn una_pagina_centrada() {
        let (r, _) = colocar(&[P], Ajuste::Pantalla, (1200.0, 900.0), 2.0, 1.0, IzquierdaADerecha);
        cerca(r[0], Rect { x: 300.0, y: 0.0, w: 600.0, h: 900.0 });
        let (_, t) = colocar(&[P], Ajuste::Ancho, (1200.0, 900.0), 2.0, 1.0, IzquierdaADerecha);
        assert_eq!((t.0.round(), t.1.round()), (1200.0, 1800.0));
        let (_, t) = colocar(&[P], Ajuste::Original, (1200.0, 900.0), 2.0, 1.0, IzquierdaADerecha);
        assert_eq!((t.0.round(), t.1.round()), (500.0, 750.0), "un píxel de imagen es un píxel físico");
    }

    #[test]
    fn en_manga_la_primera_va_a_la_derecha() {
        let (l, _) = colocar(&[P, P], Ajuste::Pantalla, (1400.0, 900.0), 1.0, 1.0, IzquierdaADerecha);
        let (m, _) = colocar(&[P, P], Ajuste::Pantalla, (1400.0, 900.0), 1.0, 1.0, DerechaAIzquierda);
        assert_eq!((l[0].x, l[1].x), (100.0, 700.0));
        assert_eq!((m[0].x, m[1].x), (700.0, 100.0));
        assert_eq!(l[0].x + l[0].w, l[1].x, "sin rendija en el centro");
    }

    #[test]
    fn paginas_desiguales_quedan_a_la_misma_altura() {
        let (r, _) =
            colocar(&[(1000, 1500), (2000, 3000)], Ajuste::Pantalla, (1200.0, 900.0), 1.0, 1.0, IzquierdaADerecha);
        cerca(r[0], Rect { x: 0.0, y: 0.0, w: 600.0, h: 900.0 });
        cerca(r[1], Rect { x: 600.0, y: 0.0, w: 600.0, h: 900.0 });
    }

    #[test]
    fn el_punto_bajo_el_cursor_no_se_mueve() {
        let nuevo = anclar(400.0, -50.0, (100.0, 0.0), 2.0);
        // Antes, el punto era (400-100+50)=350 del contenido; después es 700.
        assert_eq!(400.0 - nuevo, 700.0);
    }

    #[test]
    fn la_goma_cede_cada_vez_menos_y_nunca_se_pasa() {
        let (a, b, c) = (goma(50.0, 800.0), goma(100.0, 800.0), goma(1e6, 800.0));
        assert!(a > 0.0 && b > a && b - a < a && c < 800.0);
        assert_eq!(goma(-50.0, 800.0), -a);
    }
}
