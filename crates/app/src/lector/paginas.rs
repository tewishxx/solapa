//! Texturas de las páginas: qué pedir, con qué tamaño y qué soltar.
use super::{Lector, a_px};
use crate::{diseno, textos, texturas::Textura};
use gpui_kit::{App, Context, Corners, Pixels, Point, SharedString, Task, TextAlign, TextRun, Window, fill, point, px};
use solapa_nucleo::{
    fallo::Fallo,
    imagen::Pedido,
    lectura::{Ajuste, Modo, disposicion::Rect, precarga},
};

pub struct Ficha {
    pub t: Textura,
    pedido: Pedido,
    uso: u64,
}

pub enum Mini {
    Pidiendo(#[allow(dead_code, reason = "soltarla cancela la petición")] Task<()>),
    Lista(Textura, u64),
    Fallida,
}

/// Páginas decodificadas que se conservan además de las que se están usando.
const TOPE: usize = 110 << 20;
const MAX_MINIS: usize = 160;

#[derive(Clone)]
pub struct Pieza {
    pub i: usize,
    pub r: Rect,
    pub textura: Option<Textura>,
    rota: Option<Fallo>,
    opacidad: f32,
}

impl Pieza {
    pub fn pintar(&self, o: Point<Pixels>, claro: bool, provisional: Option<&Textura>, w: &mut Window, cx: &mut App) {
        let b = a_px(self.r, o);
        if let Some(t) = self.textura.as_ref().or(provisional.filter(|_| self.i == 0)) {
            return t.pintar(b, b, Corners::default(), w);
        }
        // El sitio de la página ya está reservado: al llegar no se mueve nada.
        let tinta = if claro { gpui_kit::black() } else { gpui_kit::white() };
        w.paint_quad(fill(b, tinta.opacity(0.05 * self.opacidad)));
        if self.rota.is_some() {
            let centro = b.center();
            for (n, (texto, op)) in
                [(textos::pagina_rota().to_owned(), 0.8), ((self.i + 1).to_string(), 0.5)].into_iter().enumerate()
            {
                let texto: SharedString = texto.into();
                let run = TextRun {
                    len: texto.len(),
                    font: w.text_style().font(),
                    color: tinta.opacity(op),
                    background_color: None,
                    underline: None,
                    strikethrough: None,
                };
                let l = w.text_system().shape_line(texto, diseno::CUERPO.0, &[run], None);
                let en = point(centro.x - l.width / 2., centro.y + px(20. * n as f32 - 18.));
                if let Err(e) = l.paint(en, diseno::CUERPO.1, TextAlign::Left, None, w, cx) {
                    log::debug!("texto sin pintar: {e}");
                }
            }
        }
    }
}

impl Lector {
    pub(super) fn pieza(&self, i: usize, r: Rect, opacidad: f32) -> Pieza {
        Pieza { i, r, textura: self.texturas.get(&i).map(|f| f.t.clone()), rota: self.rotas.get(&i).cloned(), opacidad }
    }

    /// Qué tamaño hace falta para que la página se vea nítida.
    fn pedido(&self, i: usize) -> Pedido {
        let d = self.densidad;
        let conocida =
            self.medidas.get(i).copied().flatten().is_some() && (!self.recortar || self.utiles.contains_key(&i));
        if self.modo == Modo::Tira {
            return Pedido { ancho: (self.ancho_tira() * d).round() as u32, alto: u32::MAX, recortar: self.recortar };
        }
        if conocida {
            let (pags, _) = self.colocar(super::pliegos::donde(&self.pliegos, i), self.zoom.max(1.));
            if let Some((_, r)) = pags.iter().find(|(p, _)| *p == i) {
                return Pedido {
                    ancho: (r.w * d).round() as u32,
                    alto: (r.h * d).round() as u32,
                    recortar: self.recortar,
                };
            }
        }
        // Sin medidas se pide lo que quepa: casi siempre acierta y no hay que repetirlo.
        let sola = !self.pliegos_dobles || i == 0;
        let ancho = self.caja.0 * d * if sola { 1. } else { 0.5 };
        let (ancho, alto) = match self.ajuste {
            Ajuste::Ancho => (ancho as u32, u32::MAX),
            Ajuste::Alto => (u32::MAX, (self.caja.1 * d) as u32),
            _ => (ancho as u32, (self.caja.1 * d) as u32),
        };
        Pedido { ancho, alto, recortar: self.recortar }
    }

    /// Pide lo visible y lo que viene, y cancela lo que ya no interesa.
    pub(super) fn planificar(&mut self, cx: &mut Context<Self>) {
        let Some(v) = self.abierto.clone() else { return };
        if self.caja.0 < 1. {
            return;
        }
        let visibles = self.visibles();
        // Al pellizcar no se vuelve a decodificar en cada cuadro, sino al terminar.
        let quieto = !self.gesto.pellizcando();
        let quiero = precarga(&visibles, v.total(), self.ultimo_paso);
        self.pedidas.retain(|i, _| quiero.contains(i));
        let turno = self.turno;
        for (n, i) in quiero.iter().copied().enumerate() {
            let visible = n < visibles.len();
            let p = self.pedido(i);
            if let Some(f) = self.texturas.get_mut(&i) {
                f.uso = turno;
                let cerca = |a: u32, b: u32| a == b || (a != u32::MAX && b != u32::MAX && a.abs_diff(b) <= 2);
                let igual =
                    f.pedido.recortar == p.recortar && cerca(f.pedido.ancho, p.ancho) && cerca(f.pedido.alto, p.alto);
                // Sirve si ya tiene los píxeles justos, aunque se pidiera de otra manera.
                let nitida = f.pedido.recortar == p.recortar && f.t.ancho.abs_diff(p.ancho) <= 2;
                if igual || nitida || !quieto {
                    continue;
                }
            }
            if self.rotas.contains_key(&i) || self.pedidas.get(&i).is_some_and(|(q, _)| *q == p) {
                continue;
            }
            let pedida = v.pagina(i, p, visible);
            let tarea = cx.spawn(async move |yo, cx| {
                let r = pedida.await;
                let _ = yo.update(cx, |yo: &mut Self, cx| {
                    yo.pedidas.remove(&i);
                    match r {
                        Ok(img) => {
                            if p.recortar {
                                yo.utiles.insert(i, img.util);
                                yo.reanclar();
                            }
                            let t = Textura::nueva(img);
                            yo.bytes += t.bytes;
                            let f = Ficha { t, pedido: p, uso: yo.turno };
                            if let Some(vieja) = yo.texturas.insert(i, f) {
                                yo.bytes -= vieja.t.bytes;
                                vieja.t.soltar(None, cx);
                            }
                        }
                        Err(Fallo::Cancelado) => {}
                        // Si se cayó la red, la siguiente vez que se mire se vuelve a pedir.
                        Err(f) if f.es_de_fuente() => yo.fallo_de_red(i, f, cx),
                        Err(f) => {
                            log::info!("página {i}: {f}");
                            yo.rotas.insert(i, f);
                        }
                    }
                    cx.notify();
                });
            });
            self.pedidas.insert(i, (p, tarea));
        }
    }

    fn fallo_de_red(&mut self, i: usize, f: Fallo, cx: &mut Context<Self>) {
        // Una precarga fallida no molesta; la página que se está mirando, sí.
        if self.visibles().contains(&i) && !self.texturas.contains_key(&i) {
            self.controles.aviso = Some(f);
        }
        // Un respiro antes de insistir, para no pedir en cada cuadro.
        let espera = cx.spawn(async move |yo, cx| {
            cx.background_executor().timer(std::time::Duration::from_secs(2)).await;
            let _ = yo.update(cx, |yo: &mut Self, cx| {
                yo.pedidas.remove(&i);
                cx.notify();
            });
        });
        let p = self.pedido(i);
        self.pedidas.insert(i, (p, espera));
    }

    pub(super) fn fin_de_cuadro(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let turno = self.turno;
        self.turno += 1;
        let mut viejas: Vec<_> =
            self.texturas.iter().filter(|(_, f)| f.uso != turno).map(|(i, f)| (f.uso, *i)).collect();
        let mut ociosos: usize = viejas.iter().filter_map(|(_, i)| self.texturas.get(i)).map(|f| f.t.bytes).sum();
        viejas.sort_unstable();
        for (_, i) in viejas {
            if ociosos <= TOPE.saturating_sub(self.bytes - ociosos) {
                break;
            }
            if let Some(f) = self.texturas.remove(&i) {
                ociosos -= f.t.bytes;
                self.bytes -= f.t.bytes;
                f.t.soltar(Some(w), cx);
            }
        }
    }

    pub fn bytes(&self) -> usize {
        self.bytes
    }

    // ----- miniaturas ----------------------------------------------------------------------------------------

    pub(super) fn mini(&mut self, i: usize, cx: &mut Context<Self>) -> Option<Textura> {
        let turno = self.turno;
        match self.minis.get_mut(&i) {
            Some(Mini::Lista(t, uso)) => {
                *uso = turno;
                return Some(t.clone());
            }
            Some(_) => return None,
            None => {}
        }
        let pedida = self.abierto.as_ref()?.miniatura(i, (super::controles::ALTO_MINI * self.densidad) as u32);
        let tarea = cx.spawn(async move |yo, cx| {
            let r = pedida.await;
            let _ = yo.update(cx, |yo: &mut Self, cx| {
                let m = r.map_or(Mini::Fallida, |img| Mini::Lista(Textura::nueva(img), yo.turno));
                yo.minis.insert(i, m);
                cx.notify();
            });
        });
        self.minis.insert(i, Mini::Pidiendo(tarea));
        None
    }

    /// Cancela las miniaturas que ya no se ven y descarta las más viejas.
    pub(super) fn podar_minis(&mut self, visibles: &std::ops::Range<usize>, cx: &mut Context<Self>) {
        self.minis.retain(|i, m| visibles.contains(i) || matches!(m, Mini::Lista(..)));
        if self.minis.len() > MAX_MINIS {
            let mut v: Vec<_> = self
                .minis
                .iter()
                .filter_map(|(i, m)| if let Mini::Lista(_, u) = m { Some((*u, *i)) } else { None })
                .collect();
            v.sort_unstable();
            for (_, i) in v.into_iter().take(MAX_MINIS / 4) {
                if let Some(Mini::Lista(t, _)) = self.minis.remove(&i) {
                    t.soltar(None, cx);
                }
            }
        }
    }
}
