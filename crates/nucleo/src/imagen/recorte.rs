//! Quita los márgenes blancos (o negros) lisos de una página escaneada.
use super::Cruda;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Zona {
    pub x: u32,
    pub y: u32,
    pub ancho: u32,
    pub alto: u32,
}

impl Zona {
    pub fn entera(c: &Cruda) -> Self {
        Self { x: 0, y: 0, ancho: c.ancho, alto: c.alto }
    }
}

const TOLERANCIA: u8 = 24;
/// Fracción de píxeles sucios que se admite en una línea de margen: motas del escáner.
const SUCIEDAD: f32 = 0.004;
/// Nunca se quita más de esto por lado: un margen mayor suele ser parte de la composición.
const MAXIMO: f32 = 0.22;

pub fn util(c: &Cruda) -> Zona {
    let entera = Zona::entera(c);
    if c.ancho < 64 || c.alto < 64 {
        return entera;
    }
    let (w, h) = (c.ancho as usize, c.alto as usize);
    let px = |x: usize, y: usize| &c.rgb[(y * w + x) * 3..][..3];
    // El color del margen es el de las cuatro esquinas, y solo si es casi blanco o casi negro.
    let esquinas = [px(2, 2), px(w - 3, 2), px(2, h - 3), px(w - 3, h - 3)];
    let claro = esquinas.iter().all(|p| p.iter().all(|v| *v >= 255 - TOLERANCIA));
    let oscuro = esquinas.iter().all(|p| p.iter().all(|v| *v <= TOLERANCIA));
    if !claro && !oscuro {
        return entera;
    }
    let es_margen = |p: &[u8]| {
        if claro { p.iter().all(|v| *v >= 255 - TOLERANCIA) } else { p.iter().all(|v| *v <= TOLERANCIA) }
    };
    let salto = 2;
    let fila_lisa = |y: usize| {
        let sucios = (0..w).step_by(salto).filter(|x| !es_margen(px(*x, y))).count();
        sucios as f32 <= (w / salto) as f32 * SUCIEDAD
    };
    let columna_lisa = |x: usize| {
        let sucios = (0..h).step_by(salto).filter(|y| !es_margen(px(x, *y))).count();
        sucios as f32 <= (h / salto) as f32 * SUCIEDAD
    };
    let (tw, th) = ((w as f32 * MAXIMO) as usize, (h as f32 * MAXIMO) as usize);
    let arriba = (0..th).take_while(|y| fila_lisa(*y)).count();
    let abajo = (0..th).take_while(|y| fila_lisa(h - 1 - y)).count();
    let izq = (0..tw).take_while(|x| columna_lisa(*x)).count();
    let der = (0..tw).take_while(|x| columna_lisa(w - 1 - x)).count();
    // Página en blanco: todo parece margen. Se deja como está.
    if arriba == th && abajo == th && izq == tw && der == tw {
        return entera;
    }
    // Un poco de aire para que el dibujo no toque el borde.
    let aire = (w.min(h) / 100).max(2);
    let q = |n: usize| n.saturating_sub(aire);
    let (izq, der, arriba, abajo) = (q(izq), q(der), q(arriba), q(abajo));
    Zona { x: izq as u32, y: arriba as u32, ancho: (w - izq - der) as u32, alto: (h - arriba - abajo) as u32 }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn con_marco(fondo: u8, tinta: u8, margen: (usize, usize)) -> Cruda {
        let (w, h) = (400usize, 600usize);
        let mut rgb = vec![fondo; w * h * 3];
        for y in margen.1..h - margen.1 {
            for x in margen.0..w - margen.0 {
                rgb[(y * w + x) * 3..][..3].fill(tinta);
            }
        }
        Cruda { ancho: w as u32, alto: h as u32, rgb }
    }

    #[test]
    fn quita_margenes_blancos_y_negros() {
        for (f, t) in [(255, 0), (0, 200)] {
            let z = util(&con_marco(f, t, (40, 60)));
            assert_eq!((z.x, z.y, z.ancho, z.alto), (36, 56, 328, 488));
        }
    }

    #[test]
    fn no_toca_lo_que_no_debe() {
        let entera = Zona { x: 0, y: 0, ancho: 400, alto: 600 };
        assert_eq!(util(&con_marco(255, 255, (0, 0))), entera, "página en blanco");
        assert_eq!(util(&con_marco(128, 0, (40, 60))), entera, "margen de color");
        let z = util(&con_marco(255, 0, (190, 290)));
        assert!(z.ancho >= 220 && z.alto >= 330, "nunca recorta más del tope: {z:?}");
    }
}
