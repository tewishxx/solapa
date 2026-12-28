//! Imágenes listas para la GPU, con tope de memoria.
//!
//! GPUI no libera sola una `RenderImage`: quien la retira de aquí llama a `drop_image`.
use crate::diseno::PACIENCIA;
use gpui_kit::{App, Bounds, Context, Corners, Pixels, RenderImage, Task, Window, point, px, size};
use image::{Frame, RgbaImage};
use solapa_nucleo::{biblioteca::Clave, fallo::Fallo, imagen::ImagenLista, motor::Motor};
use std::{collections::HashMap, sync::Arc, time::Instant};

/// Una página o portada en texturas. Las muy altas van en varias tiras.
#[derive(Clone)]
pub struct Textura {
    pub ancho: u32,
    pub alto: u32,
    pub util: (u32, u32),
    tiras: Vec<(Arc<RenderImage>, u32, u32)>,
    pub bytes: usize,
}

impl Textura {
    /// Los píxeles ya vienen en el orden de la GPU: se mueven, no se copian.
    pub fn nueva(i: ImagenLista) -> Self {
        let bytes = i.bytes();
        let tiras = i
            .tiras
            .into_iter()
            .filter_map(|t| {
                let b = RgbaImage::from_raw(i.ancho, t.alto, t.bgra)?;
                Some((Arc::new(RenderImage::new(smallvec::smallvec![Frame::new(b)])), t.y, t.alto))
            })
            .collect();
        Self { ancho: i.ancho, alto: i.alto, util: i.util, tiras, bytes }
    }

    pub fn copiada(i: &ImagenLista) -> Self {
        let tiras = i
            .tiras
            .iter()
            .map(|t| solapa_nucleo::imagen::Tira { y: t.y, alto: t.alto, bgra: t.bgra.clone() })
            .collect();
        Self::nueva(ImagenLista { ancho: i.ancho, alto: i.alto, original: i.original, util: i.util, tiras })
    }

    /// Pinta la imagen ocupando `destino`; lo que se salga de `visible` se recorta con sus esquinas.
    pub fn pintar(&self, visible: Bounds<Pixels>, destino: Bounds<Pixels>, esquinas: Corners<Pixels>, w: &mut Window) {
        let e = destino.size.height / self.alto as f32;
        for (img, y, alto) in &self.tiras {
            let r = Bounds::new(
                point(destino.origin.x, destino.origin.y + e * *y as f32),
                size(destino.size.width, e * *alto as f32),
            );
            let sola = self.tiras.len() == 1;
            let zona = if sola { visible } else { visible.intersect(&r) };
            let esq = if sola { esquinas } else { Corners::default() };
            if let Err(err) = w.paint_image(zona, r, esq, img.clone(), 0, false) {
                log::warn!("no se pudo pintar una textura: {err}");
            }
        }
    }

    pub fn soltar(self, w: Option<&mut Window>, cx: &mut App) {
        match w {
            Some(w) => {
                for (i, _, _) in self.tiras {
                    cx.drop_image(i, Some(w));
                }
            }
            None => {
                for (i, _, _) in self.tiras {
                    cx.drop_image(i, None);
                }
            }
        }
    }
}

/// `object-fit: cover` en un hueco 2:3. De una portada apaisada se ve la mitad que es la cubierta de verdad:
/// la derecha si se lee de izquierda a derecha; la izquierda en manga.
pub fn cubrir(hueco: Bounds<Pixels>, ancho: u32, alto: u32, manga: bool) -> Bounds<Pixels> {
    let (w, h) = (ancho.max(1) as f32, alto.max(1) as f32);
    let e = (hueco.size.width / px(w)).max(hueco.size.height / px(h));
    let t = size(px(w * e), px(h * e));
    let sobra = t.width - hueco.size.width;
    let x = if w > h * 1.15 { if manga { px(0.) } else { sobra } } else { sobra / 2. };
    Bounds::new(point(hueco.origin.x - x, hueco.origin.y - (t.height - hueco.size.height) / 2.), t)
}

enum Estado {
    /// Soltar la tarea cancela la petición.
    Pidiendo {
        _tarea: Task<()>,
        desde: Instant,
        previa: Option<Textura>,
    },
    Lista {
        t: Textura,
        llegada: Option<Instant>,
    },
    Fallida,
}

struct Ficha {
    estado: Estado,
    ancho: u32,
    uso: u64,
}

/// Portadas visibles y las usadas hace poco.
pub struct Portadas {
    motor: Arc<Motor>,
    fichas: HashMap<Clave, Ficha>,
    turno: u64,
    bytes: usize,
}

const TOPE: usize = 96 << 20;

impl Portadas {
    pub fn nuevas(motor: Arc<Motor>) -> Self {
        Self { motor, fichas: HashMap::new(), turno: 0, bytes: 0 }
    }

    /// La textura si está, y cuánto lleva apareciendo (0..1) para fundirla solo si tardó en llegar.
    pub fn obtener(&mut self, k: Clave, ancho: u32, cx: &mut Context<Self>) -> Option<(Textura, Option<Instant>)> {
        // Cambiar el tamaño de la cuadrícula no recarga todo a cada paso.
        let ancho = ancho.div_ceil(80) * 80;
        let turno = self.turno;
        if let Some(f) = self.fichas.get_mut(&k) {
            f.uso = turno;
            match &f.estado {
                Estado::Lista { t, llegada } if f.ancho >= ancho => return Some((t.clone(), *llegada)),
                Estado::Lista { .. } => {}
                Estado::Pidiendo { previa, .. } => return previa.clone().map(|t| (t, None)),
                Estado::Fallida => return None,
            }
        }
        // Al agrandar se sigue viendo la pequeña hasta que llega la buena.
        let previa = self.fichas.remove(&k).and_then(|f| match f.estado {
            Estado::Lista { t, .. } => Some(t),
            _ => None,
        });
        let pedida = self.motor.portada(k, ancho);
        let tarea = cx.spawn(async move |yo, cx| {
            let r = pedida.await;
            let _ = yo.update(cx, |yo: &mut Self, cx| yo.llegar(k, r, cx));
        });
        let estado = Estado::Pidiendo { _tarea: tarea, desde: Instant::now(), previa: previa.clone() };
        self.fichas.insert(k, Ficha { estado, ancho, uso: turno });
        previa.map(|t| (t, None))
    }

    fn llegar(&mut self, k: Clave, r: Result<Arc<ImagenLista>, Fallo>, cx: &mut Context<Self>) {
        let Some(f) = self.fichas.get_mut(&k) else { return };
        let Estado::Pidiendo { desde, previa, .. } = std::mem::replace(&mut f.estado, Estado::Fallida) else { return };
        let tardo = previa.is_none() && desde.elapsed() > PACIENCIA / 4;
        match r {
            Ok(i) => {
                let t = Arc::try_unwrap(i).map_or_else(|i| Textura::copiada(&i), Textura::nueva);
                self.bytes += t.bytes;
                f.estado = Estado::Lista { t, llegada: tardo.then(Instant::now) };
            }
            // Una pequeña es mejor que ninguna.
            Err(_) if previa.is_some() => {
                if let Some(t) = previa {
                    f.estado = Estado::Lista { t, llegada: None };
                }
                return cx.notify();
            }
            Err(_) => {}
        }
        if let Some(t) = previa {
            self.bytes -= t.bytes;
            t.soltar(None, cx);
        }
        cx.notify();
    }

    /// Una portada que falló o cambió se puede volver a pedir.
    pub fn olvidar_fallidas(&mut self) {
        self.fichas.retain(|_, f| !matches!(f.estado, Estado::Fallida));
    }

    pub fn olvidar_fallida(&mut self, k: Clave) {
        if self.fichas.get(&k).is_some_and(|f| matches!(f.estado, Estado::Fallida)) {
            self.fichas.remove(&k);
        }
    }

    /// Se llama tras pintar: cancela lo que ya no se ve y libera lo que sobra.
    pub fn fin_de_cuadro(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let turno = self.turno;
        self.turno += 1;
        let idas: Vec<_> = self
            .fichas
            .iter()
            .filter(|(_, f)| f.uso != turno && matches!(f.estado, Estado::Pidiendo { .. }))
            .map(|(k, _)| *k)
            .collect();
        for k in idas {
            if let Some(Ficha { estado: Estado::Pidiendo { previa: Some(t), .. }, .. }) = self.fichas.remove(&k) {
                self.bytes -= t.bytes;
                t.soltar(Some(w), cx);
            }
        }
        if self.bytes <= TOPE {
            return;
        }
        let mut viejas: Vec<_> = self
            .fichas
            .iter()
            .filter(|(_, f)| f.uso != turno && matches!(f.estado, Estado::Lista { .. }))
            .map(|(k, f)| (f.uso, *k))
            .collect();
        viejas.sort_unstable();
        for (_, k) in viejas {
            if self.bytes <= TOPE / 4 * 3 {
                break;
            }
            if let Some(Ficha { estado: Estado::Lista { t, .. }, .. }) = self.fichas.remove(&k) {
                self.bytes -= t.bytes;
                t.soltar(Some(w), cx);
            }
        }
    }

    pub fn bytes(&self) -> usize {
        self.bytes
    }
}
