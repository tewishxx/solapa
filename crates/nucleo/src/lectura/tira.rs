//! Tira vertical continua. La posición se guarda como «página y fracción», así las medidas que se van conociendo
//! nunca mueven lo que se está leyendo.
use super::disposicion::SUPUESTA;

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Ancla {
    pub pagina: usize,
    /// Parte de la página que ya pasó por el borde superior, 0..1.
    pub fraccion: f32,
}

pub struct Tira {
    /// Borde superior de cada página y, al final, el alto total.
    bordes: Vec<f32>,
}

impl Tira {
    pub fn nueva(medidas: &[Option<(u32, u32)>], ancho: f32) -> Self {
        // Lo desconocido se supone como la media de lo conocido: la barra de desplazamiento apenas cambia.
        let conocidas: Vec<f32> = medidas.iter().flatten().map(|m| m.1 as f32 / m.0.max(1) as f32).collect();
        let media = if conocidas.is_empty() {
            SUPUESTA.1 as f32 / SUPUESTA.0 as f32
        } else {
            conocidas.iter().sum::<f32>() / conocidas.len() as f32
        };
        let mut y = 0.0;
        let mut bordes = Vec::with_capacity(medidas.len() + 1);
        for m in medidas {
            bordes.push(y);
            y += ancho * m.map_or(media, |m| m.1 as f32 / m.0.max(1) as f32);
        }
        bordes.push(y);
        Self { bordes }
    }

    pub fn alto(&self) -> f32 {
        self.bordes.last().copied().unwrap_or(0.0)
    }

    pub fn pagina(&self, i: usize) -> (f32, f32) {
        match (self.bordes.get(i), self.bordes.get(i + 1)) {
            (Some(a), Some(b)) => (*a, b - a),
            _ => (self.alto(), 0.0),
        }
    }

    pub fn ancla(&self, y: f32) -> Ancla {
        let n = self.bordes.len().saturating_sub(1);
        if n == 0 {
            return Ancla::default();
        }
        let p = self.bordes[..n].partition_point(|b| *b <= y.max(0.0)).saturating_sub(1);
        let (ini, alto) = self.pagina(p);
        Ancla { pagina: p, fraccion: if alto > 0.0 { ((y - ini) / alto).clamp(0.0, 1.0) } else { 0.0 } }
    }

    pub fn posicion(&self, a: Ancla) -> f32 {
        let (ini, alto) = self.pagina(a.pagina);
        ini + alto * a.fraccion
    }

    /// Páginas que tocan la ventana `[y, y + alto)`.
    pub fn visibles(&self, y: f32, alto: f32) -> std::ops::Range<usize> {
        let n = self.bordes.len().saturating_sub(1);
        if n == 0 {
            return 0..0;
        }
        let a = self.ancla(y).pagina;
        let b = self.bordes[..n].partition_point(|b| *b < y + alto).max(a + 1);
        a..b.min(n)
    }

    /// La página que se está leyendo: la que cruza el tercio superior de la ventana.
    pub fn actual(&self, y: f32, alto: f32) -> usize {
        self.ancla(y + alto / 3.0).pagina
    }
}

/// ¿Parece un webtoon? Mediana de proporción muy alargada.
pub fn parece_tira(medidas: &[Option<(u32, u32)>]) -> bool {
    let mut r: Vec<f32> = medidas.iter().flatten().map(|m| m.1 as f32 / m.0.max(1) as f32).collect();
    if r.len() < 3 {
        return false;
    }
    r.sort_by(f32::total_cmp);
    r[r.len() / 2] > 2.2
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn conocer_una_medida_no_mueve_lo_que_se_lee() {
        let mut m = vec![None; 10];
        m[5] = Some((800, 2400));
        let antes = Tira::nueva(&m, 400.0);
        let a = antes.ancla(antes.pagina(5).0 + 300.0);
        assert_eq!(a, Ancla { pagina: 5, fraccion: 0.25 });
        m[1] = Some((800, 9000));
        let luego = Tira::nueva(&m, 400.0);
        let y = luego.posicion(a);
        assert_eq!(luego.ancla(y).pagina, 5);
        assert!((y - luego.pagina(5).0 - 300.0).abs() < 0.5, "sigue en el mismo punto de la página");
    }

    #[test]
    fn visibles_y_limites() {
        let t = Tira::nueva(&[Some((100, 100)); 5], 100.0);
        assert_eq!(t.alto(), 500.0);
        assert_eq!(t.visibles(0.0, 100.0), 0..1);
        assert_eq!(t.visibles(50.0, 100.0), 0..2);
        assert_eq!(t.visibles(450.0, 100.0), 4..5);
        assert_eq!(t.visibles(9999.0, 100.0), 4..5);
        assert_eq!(Tira::nueva(&[], 100.0).visibles(0.0, 10.0), 0..0);
    }

    #[test]
    fn reconoce_un_webtoon() {
        assert!(parece_tira(&[Some((800, 12000)), Some((800, 8000)), Some((800, 300)), None]));
        assert!(!parece_tira(&[Some((1000, 1500)); 20]));
        assert!(!parece_tira(&[Some((800, 12000)), None, None]));
    }
}
