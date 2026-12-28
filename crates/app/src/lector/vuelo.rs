//! De la portada a la página y de vuelta: el único momento coreografiado de la app.
//!
//! Un solo progreso 0→1 lo mueve todo. Lo lleva un resorte sin rebote, así que se puede dar la vuelta a mitad de
//! camino sin saltos: sigue desde donde esté y con la velocidad que llevara.
use super::{a_px, paginas::Pieza};
use crate::{
    diseno::{ABRIR, CERRAR, FUNDIDO, RADIO_PORTADA},
    texturas::{Textura, cubrir},
};
use gpui_kit::{
    AnyElement, Bounds, Corners, IntoElement, ParentElement, Pixels, Point, SpringState, Styled, canvas, div, point,
    size,
};
use std::time::{Duration, Instant};

/// De dónde sale la portada.
pub struct Origen {
    pub hueco: Option<Bounds<Pixels>>,
    pub portada: Option<Textura>,
    pub manga: bool,
}

pub struct Vuelo {
    hueco: Option<Bounds<Pixels>>,
    portada: Option<Textura>,
    manga: bool,
    s: SpringState,
    destino: f32,
    /// Con el reloj parado hasta el primer cuadro: así no se salta el principio si ese cuadro tarda.
    ultimo: Option<Instant>,
}

impl Vuelo {
    pub fn abrir(o: Origen) -> Self {
        Self {
            hueco: o.hueco,
            portada: o.portada,
            manga: o.manga,
            s: SpringState { position: 0., velocity: 0. },
            destino: 1.,
            ultimo: None,
        }
    }

    pub fn de_vuelta(hueco: Option<Bounds<Pixels>>, portada: Option<Textura>) -> Self {
        Self { hueco, portada, manga: false, s: SpringState { position: 1., velocity: 0. }, destino: 0., ultimo: None }
    }

    pub fn cerrar(&mut self, hueco: Option<Bounds<Pixels>>) {
        self.destino = 0.;
        self.hueco = hueco.or(self.hueco);
    }

    pub fn progreso(&self) -> f32 {
        self.s.position.clamp(0., 1.)
    }

    /// Avanza un cuadro. Devuelve `Some(true)` al terminar de abrir y `Some(false)` al terminar de cerrar.
    pub fn avanzar(&mut self, reducido: bool) -> Option<bool> {
        let ahora = Instant::now();
        let dt = self.ultimo.map_or(Duration::from_millis(8), |u| ahora - u).min(Duration::from_millis(34));
        self.ultimo = Some(ahora);
        if reducido || self.hueco.is_none() {
            // Sin desplazamiento: solo fundido, a velocidad constante.
            let paso = dt.as_secs_f32() / FUNDIDO.as_secs_f32();
            self.s.velocity = 0.;
            self.s.position =
                if self.destino > 0. { (self.s.position + paso).min(1.) } else { (self.s.position - paso).max(0.) };
        } else {
            let r = if self.destino > 0. { ABRIR } else { CERRAR };
            self.s = r.step(self.s, self.destino, dt.as_secs_f32());
        }
        ((self.s.position - self.destino).abs() < 0.004).then_some(self.destino > 0.)
    }

    pub(super) fn escena(&self, piezas: &[Pieza], provisional: Option<&Textura>, reducido: bool) -> Escena {
        Escena {
            p: self.progreso(),
            hueco: if reducido { None } else { self.hueco },
            portada: self.portada.clone().or_else(|| provisional.cloned()),
            manga: self.manga,
            piezas: piezas.to_vec(),
        }
    }
}

pub(super) struct Escena {
    p: f32,
    hueco: Option<Bounds<Pixels>>,
    portada: Option<Textura>,
    manga: bool,
    piezas: Vec<Pieza>,
}

fn mezclar(a: Bounds<Pixels>, b: Bounds<Pixels>, t: f32) -> Bounds<Pixels> {
    let m = |x: Pixels, y: Pixels| x + (y - x) * t;
    Bounds::new(
        point(m(a.origin.x, b.origin.x), m(a.origin.y, b.origin.y)),
        size(m(a.size.width, b.size.width), m(a.size.height, b.size.height)),
    )
}

/// Algo que pintar con una opacidad. GPUI solo la aplica por elemento, así que cada una es una capa.
struct Capa {
    opacidad: f32,
    t: Textura,
    visible: Bounds<Pixels>,
    imagen: Bounds<Pixels>,
    esquinas: Corners<Pixels>,
}

impl Escena {
    fn capas(&self) -> Vec<Capa> {
        let (p, o) = (self.p, Point::default());
        let mut v = Vec::new();
        for (n, pieza) in self.piezas.iter().enumerate() {
            let final_ = a_px(pieza.r, o);
            let Some(hueco) = self.hueco.filter(|_| n == 0) else {
                // La otra página del pliego aparece en su sitio en la segunda mitad.
                let opacidad = if self.hueco.is_some() { (p * 2. - 1.).clamp(0., 1.) } else { p };
                if let Some(t) = pieza.textura.as_ref().or(self.portada.as_ref().filter(|_| n == 0)) {
                    let esquinas = Corners::default();
                    v.push(Capa { opacidad, t: t.clone(), visible: final_, imagen: final_, esquinas });
                }
                continue;
            };
            let visible = mezclar(hueco, final_, p);
            let esquinas = Corners::all(RADIO_PORTADA * (1. - p));
            // La portada estaba recortada a 2:3; al crecer se descubre entera.
            let imagen = |t: &Textura| mezclar(cubrir(hueco, t.ancho, t.alto, self.manga), final_, p);
            if let Some(t) = &self.portada {
                v.push(Capa { opacidad: 1., t: t.clone(), visible, imagen: imagen(t), esquinas });
            }
            if let Some(t) = &pieza.textura {
                // Si se sigue por otra página, la portada se funde con ella por el camino.
                let opacidad = if self.portada.is_some() { (p * 1.6 - 0.4).clamp(0., 1.) } else { 1. };
                v.push(Capa { opacidad, t: t.clone(), visible, imagen: imagen(t), esquinas });
            }
        }
        v
    }

    pub fn elementos(&self) -> Vec<AnyElement> {
        self.capas()
            .into_iter()
            .filter(|c| c.opacidad > 0.)
            .map(|c| {
                div()
                    .absolute()
                    .inset_0()
                    .opacity(c.opacidad)
                    .child(
                        canvas(|_, _, _| (), move |_, (), w, _| c.t.pintar(c.visible, c.imagen, c.esquinas, w))
                            .size_full(),
                    )
                    .into_any_element()
            })
            .collect()
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use gpui_kit::px;

    fn hueco() -> Option<Bounds<Pixels>> {
        Some(Bounds::new(point(px(10.), px(10.)), size(px(100.), px(150.))))
    }

    /// Avanza `n` cuadros de 8 ms sin depender del reloj.
    fn correr(v: &mut Vuelo, n: usize) -> Vec<f32> {
        (0..n)
            .map(|_| {
                v.ultimo = None;
                v.avanzar(false);
                v.s.position
            })
            .collect()
    }

    #[test]
    fn abre_en_menos_de_300_ms_y_sin_rebote() {
        let mut v = Vuelo::abrir(Origen { hueco: hueco(), portada: None, manga: false });
        let x = correr(&mut v, 37);
        assert!(x.windows(2).all(|w| w[1] >= w[0]) && x.iter().all(|x| *x <= 1.0));
        assert!(x[36] > 0.99, "a los 296 ms va por {}", x[36]);
    }

    #[test]
    fn se_puede_dar_la_vuelta_a_mitad_sin_saltos() {
        let mut v = Vuelo::abrir(Origen { hueco: hueco(), portada: None, manga: false });
        let ida = correr(&mut v, 10);
        let antes = *ida.last().unwrap();
        v.cerrar(None);
        let vuelta = correr(&mut v, 40);
        assert!((vuelta[0] - antes).abs() < 0.08, "sigue desde donde estaba: {antes} → {}", vuelta[0]);
        assert!(vuelta[39] < 0.01);
    }
}
