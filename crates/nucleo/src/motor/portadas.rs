//! Portadas: primero la que ya está en disco; si no, se saca del volumen leyendo lo mínimo.
use super::{Evento, Motor, Receptor, dato};
use crate::{
    biblioteca::{Clave, Portada},
    cache::Clase,
    cancelacion::{AlSoltar, Cancelacion},
    fallo::{Fallo, Resultado},
    formatos::{Acceso, Contenedor, Extraido},
    fuente::Via,
    imagen::{self, ImagenLista, Pedido, decodificar},
    planificador::Turno,
};
use futures_channel::oneshot;
use parking_lot::Mutex;
use std::{collections::HashMap, ops::ControlFlow, sync::Arc};

/// Tamaño guardado: cubre la portada más grande de la cuadrícula en una pantalla Retina.
const ANCHO: u32 = 560;
const ALTO: u32 = 840;

type Espera = (u32, oneshot::Sender<Resultado<Arc<ImagenLista>>>);

/// Portadas que se están sacando ahora y quién las espera: la misma no se saca dos veces.
#[derive(Default)]
pub struct EnCurso(Mutex<HashMap<Clave, Vec<Espera>>>);

impl Motor {
    /// Portada lista para pintar, de `ancho` píxeles físicos.
    pub fn portada(&self, k: Clave, ancho: u32) -> Receptor<Arc<ImagenLista>> {
        let (tx, rx) = oneshot::channel();
        let c = self.vida.hija();
        let debil = self.yo.clone();
        let c2 = c.clone();
        self.plan.encolar(Turno::Miniatura, &c, move || {
            let Some(m) = debil.upgrade() else { return };
            if let Some(d) = m.disco.leer(Clase::Portada, &k.to_string(), "p") {
                let _ = tx.send(preparar(&d, ancho));
                return;
            }
            // Ya se sabe que no se puede abrir: no se insiste en cada pasada.
            if m.volumen(k).is_ok_and(|v| matches!(v.portada, Portada::Rota(_))) {
                let _ = tx.send(Err(Fallo::Danado("sin portada".into())));
                return;
            }
            let debil = m.yo.clone();
            m.plan.encolar(Turno::Portada, &c2, move || {
                if let Some(m) = debil.upgrade() {
                    m.sacar_portada(k, Some((ancho, tx)));
                }
            });
        });
        Receptor { rx, _c: AlSoltar(c) }
    }

    fn sacar_portada(&self, k: Clave, espera: Option<Espera>) {
        {
            let mut e = self.portadas.0.lock();
            if let Some(cola) = e.get_mut(&k) {
                cola.extend(espera);
                return;
            }
            e.insert(k, espera.into_iter().collect());
        }
        // Pase lo que pase, incluso un pánico, la portada deja de estar «en curso».
        struct Fin<'a>(&'a EnCurso, Option<Clave>);
        impl Fin<'_> {
            fn terminar(&mut self) -> Vec<Espera> {
                self.1.take().and_then(|k| self.0.0.lock().remove(&k)).unwrap_or_default()
            }
        }
        impl Drop for Fin<'_> {
            fn drop(&mut self) {
                self.terminar();
            }
        }
        let mut fin = Fin(&self.portadas, Some(k));
        let r = self.generar_portada(k, &self.vida.hija());
        let quienes = fin.terminar();
        for (ancho, tx) in quienes {
            let _ = tx.send(r.as_ref().map_err(Clone::clone).and_then(|d| preparar(d, ancho)));
        }
        match r {
            Ok(_) => self.avisar(Evento::PortadaLista(k)),
            Err(f) if f.es_de_fuente() || matches!(f, Fallo::Cancelado | Fallo::Disco(_) | Fallo::Llavero(_)) => {}
            Err(f) => {
                log::info!("sin portada: {f}");
                self.cambiar_volumen(k, |v| v.portada = Portada::Rota(f.to_string()));
            }
        }
    }

    fn generar_portada(&self, k: Clave, c: &Cancelacion) -> Resultado<Vec<u8>> {
        if let Some(d) = self.disco.leer(Clase::Portada, &k.to_string(), "p") {
            return Ok(d);
        }
        let v = self.volumen(k)?;
        let (cont, huella) = self.contenedor(&v, Via::Fondo, c)?;
        let total = cont.paginas().len() as u32;
        let info = cont.info(c);
        let datos = primera_legible(&*cont, c)?;
        let cruda = decodificar::imagen(&datos)?;
        let medida = (cruda.ancho, cruda.alto);
        let mini = imagen::miniatura(&cruda, if medida.0 > medida.1 { ANCHO * 2 } else { ANCHO }, ALTO)?;
        let jpeg = imagen::a_jpeg(&mini)?;
        let color = imagen::color_dominante(&mini);
        self.disco.guardar(Clase::Portada, &k.to_string(), "p", &jpeg)?;
        self.anotar_huella(k, huella);
        self.cambiar_volumen(k, |v| {
            v.portada = Portada::Lista { color, medida };
            v.paginas = Some(total);
            if info.is_some() {
                v.info = info;
            }
        });
        Ok(jpeg)
    }

    /// Tras escanear, completa las portadas que falten para que la próxima vez estén todas.
    pub(super) fn rellenar_portadas(&self, biblioteca: u32, c: &Cancelacion) {
        let mut faltan: Vec<_> = dato(&self.datos)
            .volumenes
            .values()
            .filter(|v| v.biblioteca == biblioteca && v.portada == Portada::Pendiente)
            .cloned()
            .collect();
        faltan.sort_by(|a, b| crate::orden::natural(&a.ruta, &b.ruta));
        let mut seguidos = 0;
        for v in faltan {
            if c.cancelada() || seguidos >= 3 {
                return;
            }
            self.sacar_portada(v.clave, None);
            // Si la red se cayó no tiene sentido recorrer miles de volúmenes fallando uno a uno.
            let sigue = self.volumen(v.clave).is_ok_and(|v| v.portada == Portada::Pendiente);
            seguidos = if sigue { seguidos + 1 } else { 0 };
        }
    }
}

/// La primera página, o la siguiente si esa está dañada.
fn primera_legible(cont: &dyn Contenedor, c: &Cancelacion) -> Resultado<Vec<u8>> {
    if cont.acceso() == Acceso::Secuencial {
        // La primera en orden de lectura puede no ser la primera del archivo: se para en cuanto sale.
        let mut hallada = Err(Fallo::SinPaginas);
        cont.extraer(c, &mut |e| match e {
            Extraido::Pagina(0, d) => {
                hallada = d;
                ControlFlow::Break(())
            }
            _ => ControlFlow::Continue(()),
        })?;
        return hallada;
    }
    let mut ultimo = Fallo::SinPaginas;
    for i in 0..cont.paginas().len().min(3) {
        match cont.leer(i, c) {
            Ok(d) if decodificar::dimensiones(&d).is_some() => return Ok(d),
            Ok(_) => ultimo = Fallo::Danado("la primera página no es una imagen".into()),
            Err(f @ Fallo::Danado(_)) => ultimo = f,
            Err(f) => return Err(f),
        }
    }
    Err(ultimo)
}

fn preparar(jpeg: &[u8], ancho: u32) -> Resultado<Arc<ImagenLista>> {
    let c = decodificar::imagen(jpeg)?;
    // Las apaisadas se recortan al pintarlas, así que lo que manda es la altura del hueco 2:3.
    let alto = ancho.saturating_mul(3) / 2;
    let p = if c.ancho * 3 > c.alto * 2 {
        Pedido { ancho: u32::MAX, alto: alto.min(c.alto), recortar: false }
    } else {
        Pedido { ancho: ancho.min(c.ancho), alto: u32::MAX, recortar: false }
    };
    imagen::preparar(&c, p).map(Arc::new)
}
