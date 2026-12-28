//! El lector.
mod controles;
mod gestos;
mod paginas;
mod vuelo;

pub use controles::hoja_atajos;
pub use vuelo::Origen;

use crate::{
    acciones as a,
    componentes::{Peso, boton, mensaje},
    diseno::{self, PACIENCIA, tema},
    sistema, textos,
    texturas::{Portadas, Textura},
};
use gpui_kit::{
    AnyWindowHandle, App, AppContext, Bounds, Context, Entity, EventEmitter, FocusHandle, Focusable,
    InteractiveElement, IntoElement, ParentElement, Pixels, Point, Render, Styled, Subscription, Task, Window,
    base::slider::{SliderEvent, SliderState},
    canvas, div, fill, point,
    prelude::FluentBuilder,
    px, rgb, size,
};
use solapa_nucleo::{
    ajustes::FondoLector,
    biblioteca::Clave,
    fallo::Fallo,
    imagen::Pedido,
    lectura::{
        Ajuste, Direccion, Lado, Modo, Paso,
        disposicion::{self, Rect},
        pliegos::{self, Pliego},
        tira::{Ancla, Tira, parece_tira},
    },
    motor::{Motor, VolumenAbierto},
};
use std::{collections::HashMap, sync::Arc, time::Instant};
use vuelo::Vuelo;

/// Lo que el lector le pide a la ventana.
pub enum Salida {
    /// Ya no queda nada que enseñar.
    Cerrado,
    /// Empieza a cerrarse: hace falta el hueco de la portada, si está a la vista.
    Cerrando(Clave),
    Otro(Clave),
}

pub struct Lector {
    motor: Arc<Motor>,
    portadas: Entity<Portadas>,
    pub clave: Clave,
    serie: Option<Clave>,
    titulo: String,
    subtitulo: String,
    abierto: Option<Arc<VolumenAbierto>>,
    fallo: Option<Fallo>,
    _abriendo: Option<Task<()>>,

    modo: Modo,
    /// La persona eligió el modo; si no, se decide al conocer las páginas.
    modo_elegido: bool,
    direccion: Direccion,
    ajuste: Ajuste,
    desplazar: bool,
    recortar: bool,
    fondo: FondoLector,
    brillo: f32,

    /// Primera página visible.
    pagina: usize,
    ultimo_paso: Paso,
    medidas: Vec<Option<(u32, u32)>>,
    utiles: HashMap<usize, (u32, u32)>,
    pliegos: Vec<Pliego>,
    pliegos_dobles: bool,
    /// Hay medidas nuevas que cambian el emparejado; se aplican al pasar de página.
    repasar: bool,
    /// La persona ya se ha movido: no se le cambia la página al terminar de abrir.
    movido: bool,

    caja: (f32, f32),
    densidad: f32,
    zoom: f32,
    /// Desplazamiento del contenido cuando no cabe.
    vista: (f32, f32),
    /// Al llegar a la página, empezar por abajo en vez de por arriba.
    desde_abajo: bool,
    tira_y: f32,
    ancla: Ancla,

    texturas: HashMap<usize, paginas::Ficha>,
    pedidas: HashMap<usize, (Pedido, Task<()>)>,
    rotas: HashMap<usize, Fallo>,
    minis: HashMap<usize, paginas::Mini>,
    turno: u64,
    bytes: usize,
    esperando_desde: Option<Instant>,

    gesto: gestos::Gesto,
    controles: controles::Controles,
    barra: Entity<SliderState>,
    fin: bool,
    fin_desde: Option<Instant>,
    enfocar_fin: bool,
    vuelo: Option<Vuelo>,
    /// La portada, mientras no llega la página de verdad.
    provisional: Option<Textura>,
    ventana: AnyWindowHandle,
    semaforo: bool,
    foco: FocusHandle,
    foco_fin: FocusHandle,
    _suscripciones: Vec<Subscription>,
}

impl EventEmitter<Salida> for Lector {}

impl Focusable for Lector {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.foco.clone()
    }
}

impl Lector {
    pub fn nuevo(
        motor: Arc<Motor>,
        portadas: Entity<Portadas>,
        clave: Clave,
        origen: Option<Origen>,
        provisional: Option<Textura>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let cat = motor.catalogo();
        let aj = motor.ajustes();
        let vol = cat.volumenes.get(&clave).cloned();
        let serie = cat.serie_del_volumen(clave).cloned();
        let de = serie.as_ref().map(|s| s.de).unwrap_or_default();
        let progreso = vol.as_ref().map(|v| cat.progreso_de(v)).unwrap_or_default();
        // Un volumen terminado se abre por el principio.
        let pagina = if progreso.leido { 0 } else { progreso.pagina as usize };
        let direccion = de.direccion.unwrap_or_else(|| {
            let manga = vol.as_ref().and_then(|v| v.info.as_ref()).and_then(|i| i.manga).unwrap_or_else(|| {
                vol.as_ref().is_some_and(|v| solapa_nucleo::orden::plegar(&v.ruta).contains("manga"))
            });
            if manga { Direccion::DerechaAIzquierda } else { aj.direccion }
        });
        let foco = cx.focus_handle();
        foco.focus(w, cx);
        let barra = cx.new(|_| SliderState::new().min(0.).max(1.).step(1.));
        let suscripciones = vec![
            cx.subscribe(&barra, |yo, _, e: &SliderEvent, cx| {
                let (SliderEvent::Change(v) | SliderEvent::Release(v)) = e;
                let total = yo.total();
                if total > 0 {
                    let v = v.start().round().max(0.) as usize;
                    let p = if yo.direccion.invertida() { (total - 1).saturating_sub(v) } else { v };
                    yo.ir_a(p.min(total - 1), cx);
                }
            }),
            cx.on_release(|yo, cx| yo.soltar_todo(cx)),
        ];
        let mut yo = Self {
            portadas,
            clave,
            titulo: serie.as_ref().map(|s| s.titulo.clone()).unwrap_or_default(),
            subtitulo: vol.as_ref().map(|v| textos::etiqueta(&v.etiqueta())).unwrap_or_default(),
            serie: serie.map(|s| s.id),
            abierto: None,
            fallo: None,
            _abriendo: None,
            modo: de.modo.unwrap_or(aj.modo),
            modo_elegido: de.modo.is_some(),
            direccion,
            ajuste: de.ajuste.unwrap_or_default(),
            desplazar: de.desplazar,
            recortar: de.recortar.unwrap_or(aj.recortar),
            fondo: aj.fondo,
            brillo: aj.brillo,
            pagina,
            ultimo_paso: Paso::Siguiente,
            medidas: Vec::new(),
            utiles: HashMap::new(),
            pliegos: Vec::new(),
            pliegos_dobles: false,
            repasar: false,
            movido: false,
            caja: (0., 0.),
            densidad: 1.,
            zoom: 1.,
            vista: (0., 0.),
            desde_abajo: false,
            tira_y: 0.,
            ancla: Ancla { pagina, fraccion: 0. },
            texturas: HashMap::new(),
            pedidas: HashMap::new(),
            rotas: HashMap::new(),
            minis: HashMap::new(),
            turno: 0,
            bytes: 0,
            esperando_desde: None,
            gesto: Default::default(),
            controles: Default::default(),
            barra,
            fin: false,
            fin_desde: None,
            enfocar_fin: false,
            provisional: provisional.or_else(|| origen.as_ref().and_then(|o| o.portada.clone())),
            vuelo: origen.map(Vuelo::abrir),
            ventana: w.window_handle(),
            semaforo: true,
            foco,
            foco_fin: cx.focus_handle(),
            _suscripciones: suscripciones,
            motor,
        };
        yo.abrir(cx);
        yo
    }

    fn abrir(&mut self, cx: &mut Context<Self>) {
        self.fallo = None;
        let pedido = self.motor.abrir(self.clave);
        self._abriendo = Some(cx.spawn(async move |yo, cx| {
            let r = pedido.await;
            let _ = yo.update(cx, |yo: &mut Self, cx| {
                match r {
                    Ok(v) => {
                        yo.medidas = v.medidas();
                        // El archivo pudo moverse o renombrarse: su progreso se conoce al ver su contenido.
                        if !yo.movido && yo.pagina == 0 && v.progreso.en_curso() {
                            yo.pagina = v.progreso.pagina as usize;
                        }
                        yo.pagina = yo.pagina.min(v.total().saturating_sub(1));
                        yo.ancla = Ancla { pagina: yo.pagina, fraccion: 0. };
                        yo.abierto = Some(v);
                        yo.elegir_modo();
                        yo.emparejar();
                    }
                    Err(f) => yo.fallo = Some(f),
                }
                cx.notify();
            });
        }));
    }

    pub fn total(&self) -> usize {
        self.abierto.as_ref().map_or(0, |v| v.total())
    }

    /// Llegaron medidas o páginas nuevas del volumen abierto.
    pub fn actualizar(&mut self, cx: &mut Context<Self>) {
        let Some(v) = &self.abierto else { return };
        let m = v.medidas();
        if m != self.medidas {
            // Si lo que cambia es de otras páginas, lo que se está viendo no se recoloca hasta pasar de página.
            let a_la_vista = self.visibles();
            let mias = a_la_vista.iter().any(|i| m.get(*i) != self.medidas.get(*i));
            self.medidas = m;
            self.elegir_modo();
            if mias || a_la_vista.is_empty() || self.modo == Modo::Tira {
                self.emparejar();
            } else {
                self.repasar = true;
            }
            self.reanclar();
        }
        cx.notify();
    }

    /// En la tira, conocer el tamaño de una página no puede mover lo que se está leyendo, tampoco a mitad de un gesto.
    fn reanclar(&mut self) {
        if self.modo == Modo::Tira {
            let y = self.tira().posicion(self.ancla);
            self.gesto.compensar(y - self.tira_y);
            self.tira_y = y;
            self.acotar();
        }
    }

    fn elegir_modo(&mut self) {
        if !self.modo_elegido && self.modo != Modo::Tira && parece_tira(&self.medidas) {
            self.modo = Modo::Tira;
            self.ancla = Ancla { pagina: self.pagina, fraccion: 0. };
        }
    }

    // ----- disposición ---------------------------------------------------------------------------------------

    /// En una ventana vertical, dos páginas quedarían diminutas.
    fn a_dobles(&self) -> bool {
        self.modo == Modo::Doble && self.caja.0 > self.caja.1 * 1.05
    }

    fn emparejar(&mut self) {
        self.repasar = false;
        self.pliegos_dobles = self.a_dobles();
        self.pliegos = pliegos::emparejar(&self.medidas, self.pliegos_dobles, self.desplazar);
    }

    fn pliego(&self) -> usize {
        pliegos::donde(&self.pliegos, self.pagina)
    }

    fn medida(&self, i: usize) -> (u32, u32) {
        let util = if self.recortar { self.utiles.get(&i).copied() } else { None };
        util.or_else(|| self.medidas.get(i).copied().flatten())
            .or_else(|| {
                // La portada tiene la proporción de la primera página: al llegar no se mueve nada.
                self.provisional.as_ref().filter(|_| i == self.pagina && i == 0).map(|t| (t.ancho, t.alto))
            })
            .unwrap_or(disposicion::SUPUESTA)
    }

    /// Páginas de un pliego con su sitio, sin contar el desplazamiento.
    fn colocar(&self, pliego: usize, zoom: f32) -> (Vec<(usize, Rect)>, (f32, f32)) {
        let pags: Vec<usize> = match self.pliegos.get(pliego) {
            Some(p) => p.paginas().collect(),
            None => vec![self.pagina],
        };
        let m: Vec<_> = pags.iter().map(|i| self.medida(*i)).collect();
        let (r, total) = disposicion::colocar(&m, self.ajuste, self.caja, self.densidad, zoom, self.direccion);
        (pags.into_iter().zip(r).collect(), total)
    }

    fn ancho_tira(&self) -> f32 {
        // Una tira a todo lo ancho de un monitor sería ilegible: se limita a una columna cómoda.
        let base = match self.ajuste {
            Ajuste::Ancho => self.caja.0,
            _ => self.caja.0.min((self.caja.1 * 0.9).max(560.)),
        };
        (base * self.zoom).max(80.)
    }

    fn tira(&self) -> Tira {
        let m: Vec<_> = if self.recortar {
            (0..self.medidas.len()).map(|i| self.utiles.get(&i).copied().or(self.medidas[i])).collect()
        } else {
            self.medidas.clone()
        };
        Tira::nueva(&m, self.ancho_tira())
    }

    fn acotar(&mut self) {
        if self.modo == Modo::Tira {
            let t = self.tira();
            self.tira_y = self.tira_y.clamp(0., (t.alto() - self.caja.1).max(0.));
            return;
        }
        let (_, total) = self.colocar(self.pliego(), self.zoom);
        let ex = (disposicion::exceso(total.0, self.caja.0), disposicion::exceso(total.1, self.caja.1));
        self.vista = (self.vista.0.clamp(-ex.0, 0.), self.vista.1.clamp(-ex.1, 0.));
    }

    /// Coloca la vista donde se empieza a leer: arriba, y a la derecha en manga.
    fn al_principio(&mut self) {
        let (_, total) = self.colocar(self.pliego(), self.zoom);
        let ex = (disposicion::exceso(total.0, self.caja.0), disposicion::exceso(total.1, self.caja.1));
        let inicio = self.direccion.invertida() != self.desde_abajo;
        self.vista = (if inicio { -ex.0 } else { 0. }, if self.desde_abajo { -ex.1 } else { 0. });
        self.desde_abajo = false;
    }

    // ----- moverse -------------------------------------------------------------------------------------------

    pub fn ir_a(&mut self, pagina: usize, cx: &mut Context<Self>) {
        let total = self.total();
        if total == 0 {
            return;
        }
        let p = pagina.min(total - 1);
        self.fin = false;
        self.movido = true;
        if self.repasar {
            self.emparejar();
        }
        if self.modo == Modo::Tira {
            self.ancla = Ancla { pagina: p, fraccion: 0. };
            self.tira_y = self.tira().posicion(self.ancla);
            self.acotar();
            self.pagina = p;
        } else {
            let destino = self.pliegos.get(pliegos::donde(&self.pliegos, p)).map_or(p, |x| x.primera);
            self.ultimo_paso = if destino >= self.pagina { Paso::Siguiente } else { Paso::Anterior };
            self.pagina = destino;
            // Una lupa momentánea no se arrastra a la página siguiente; un ajuste fino, sí.
            if self.zoom > 2. {
                self.zoom = 1.;
            }
            self.al_principio();
        }
        self.gesto.parar();
        self.anotar(cx);
        cx.notify();
    }

    fn paso(&mut self, paso: Paso, cx: &mut Context<Self>) {
        if self.total() == 0 {
            return;
        }
        if self.fin {
            match paso {
                Paso::Anterior => {
                    self.fin = false;
                    cx.notify();
                }
                // Seguir avanzando en el final pasa al siguiente volumen; mantener la tecla pulsada, no:
                // cada repetición vuelve a empezar la espera.
                Paso::Siguiente => {
                    let antes = self.fin_desde.replace(Instant::now());
                    if antes.is_some_and(|t| t.elapsed().as_millis() > 600)
                        && let Some(k) = self.siguiente_volumen()
                    {
                        cx.emit(Salida::Otro(k));
                    }
                }
            }
            return;
        }
        if self.modo == Modo::Tira {
            let y = self.caja.1 * 0.88;
            return self.mover_tira(if paso == Paso::Siguiente { y } else { -y }, cx);
        }
        // Por páginas y no por posición: el emparejado puede cambiar justo ahora.
        let vistas = self.visibles();
        let (primera, ultima) = (vistas.first().copied().unwrap_or(0), vistas.last().copied().unwrap_or(0));
        let destino = match paso {
            Paso::Siguiente => Some(ultima + 1).filter(|p| *p < self.total()),
            Paso::Anterior => primera.checked_sub(1),
        };
        if self.repasar {
            self.emparejar();
        }
        match (destino, paso) {
            (Some(p), _) => self.ir_a(p, cx),
            (None, Paso::Siguiente) => self.terminar(cx),
            // Nada antes de la primera: tampoco se recuerda que se iba hacia atrás.
            (None, Paso::Anterior) => self.desde_abajo = false,
        }
        self.ultimo_paso = paso;
    }

    /// Espacio y rueda: primero recorren lo que no cabe; al llegar al borde, pasan página.
    fn avanzar(&mut self, paso: Paso, cx: &mut Context<Self>) {
        if self.modo != Modo::Tira && !self.fin {
            let (_, total) = self.colocar(self.pliego(), self.zoom);
            let ex = disposicion::exceso(total.1, self.caja.1);
            let salto = self.caja.1 * 0.85;
            let queda = if paso == Paso::Siguiente { self.vista.1 > -ex + 2. } else { self.vista.1 < -2. };
            if ex > 2. && queda {
                self.vista.1 += if paso == Paso::Siguiente { -salto } else { salto };
                self.acotar();
                return cx.notify();
            }
            // Hacia atrás se llega por el final de la página anterior.
            self.desde_abajo = paso == Paso::Anterior;
        }
        self.paso(paso, cx);
    }

    fn mover_tira(&mut self, dy: f32, cx: &mut Context<Self>) {
        let t = self.tira();
        let max = (t.alto() - self.caja.1).max(0.);
        let antes = self.tira_y;
        self.tira_y = (self.tira_y + dy).clamp(0., max);
        self.ancla = t.ancla(self.tira_y);
        let p = t.actual(self.tira_y, self.caja.1);
        if dy > 0. && antes >= max - 1. {
            return self.terminar(cx);
        }
        self.ultimo_paso = if dy >= 0. { Paso::Siguiente } else { Paso::Anterior };
        self.fin = false;
        if p != self.pagina || self.tira_y >= max - 1. {
            self.pagina = p;
            self.anotar(cx);
        }
        cx.notify();
    }

    fn terminar(&mut self, cx: &mut Context<Self>) {
        if !self.fin {
            self.fin = true;
            self.fin_desde = Some(Instant::now());
            self.motor.anotar_pagina(self.clave, self.pagina, self.total(), true);
            self.enfocar_fin = true;
            cx.notify();
        }
    }

    fn anotar(&mut self, _: &mut Context<Self>) {
        let total = self.total();
        let ultima = if self.modo == Modo::Tira {
            self.tira_y >= (self.tira().alto() - self.caja.1) - 1.
        } else {
            self.pliego() + 1 >= self.pliegos.len()
        };
        self.motor.anotar_pagina(self.clave, self.pagina, total, ultima && total > 1);
    }

    fn siguiente_volumen(&self) -> Option<Clave> {
        self.motor.catalogo().despues_de(self.clave)
    }

    // ----- preferencias --------------------------------------------------------------------------------------

    fn recordar(&self, f: impl FnOnce(&mut solapa_nucleo::biblioteca::DeSerie)) {
        if let Some(s) = self.serie {
            self.motor.cambiar_serie(s, f);
        }
    }

    pub fn poner_modo(&mut self, m: Modo, cx: &mut Context<Self>) {
        self.modo = m;
        self.modo_elegido = true;
        self.zoom = 1.;
        self.recordar(|s| s.modo = Some(m));
        self.emparejar();
        self.ir_a(self.pagina, cx);
    }

    pub fn poner_direccion(&mut self, d: Direccion, cx: &mut Context<Self>) {
        self.direccion = d;
        self.recordar(|s| s.direccion = Some(d));
        self.al_principio();
        cx.notify();
    }

    pub fn poner_ajuste(&mut self, a: Ajuste, cx: &mut Context<Self>) {
        self.ajuste = a;
        self.zoom = 1.;
        self.recordar(|s| s.ajuste = Some(a));
        if self.modo == Modo::Tira {
            self.tira_y = self.tira().posicion(self.ancla);
        } else {
            self.al_principio();
        }
        cx.notify();
    }

    pub fn poner_desplazar(&mut self, si: bool, cx: &mut Context<Self>) {
        self.desplazar = si;
        self.recordar(|s| s.desplazar = si);
        self.emparejar();
        self.ir_a(self.pagina, cx);
    }

    pub fn poner_recortar(&mut self, si: bool, cx: &mut Context<Self>) {
        self.recortar = si;
        self.recordar(|s| s.recortar = Some(si));
        self.al_principio();
        cx.notify();
    }

    pub fn modo(&self) -> Modo {
        self.modo
    }
    pub fn direccion(&self) -> Direccion {
        self.direccion
    }
    pub fn pagina(&self) -> usize {
        self.pagina
    }
    pub fn zoom(&self) -> f32 {
        self.zoom
    }
    pub fn en_el_final(&self) -> bool {
        self.fin
    }
    /// Páginas a la vista, en orden de lectura.
    pub fn visibles(&self) -> Vec<usize> {
        if self.total() == 0 {
            Vec::new()
        } else if self.modo == Modo::Tira {
            self.tira().visibles(self.tira_y, self.caja.1).collect()
        } else {
            self.pliegos.get(self.pliego()).map(|p| p.paginas().collect()).unwrap_or_default()
        }
    }

    /// Lo visible ya tiene algo que enseñar, aunque llegue una versión más nítida.
    pub fn pagina_en_pantalla(&self) -> bool {
        self.visibles().iter().all(|i| self.texturas.contains_key(i))
    }

    /// Todo lo visible está ya en pantalla con su nitidez definitiva.
    pub fn todo_listo(&self) -> bool {
        let v = self.visibles();
        !v.is_empty() && self.pedidas.is_empty() && v.iter().all(|i| self.texturas.contains_key(i))
    }

    fn color_fondo(&self) -> gpui_kit::Hsla {
        match self.fondo {
            FondoLector::Oscuro => rgb(0x121110).into(),
            FondoLector::Negro => rgb(0x000000).into(),
            FondoLector::Gris => rgb(0x4a4845).into(),
            FondoLector::Papel => rgb(0xe9e4d8).into(),
            FondoLector::Blanco => rgb(0xffffff).into(),
        }
    }

    // ----- cerrar --------------------------------------------------------------------------------------------

    /// Escape: primero cierra lo que haya encima; después, el lector.
    pub fn atras(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.controles.cerrar_panel() {
            self.foco.focus(w, cx);
        } else if self.fin {
            self.fin = false;
            self.foco.focus(w, cx);
        } else {
            return self.cerrar(cx);
        }
        cx.notify();
    }

    pub fn cerrar(&mut self, cx: &mut Context<Self>) {
        cx.emit(Salida::Cerrando(self.clave));
    }

    /// Llamado por la ventana con el hueco de la portada, si se ve.
    pub fn volar_de_vuelta(&mut self, hueco: Option<Bounds<Pixels>>, cx: &mut Context<Self>) {
        self.fin = false;
        match &mut self.vuelo {
            // A mitad de camino: da la vuelta desde donde esté, con la velocidad que llevara.
            Some(v) => v.cerrar(hueco),
            None => {
                // La página actual se funde con la portada por el camino: es lo que hay en la cuadrícula.
                self.vuelo = Some(Vuelo::de_vuelta(hueco, self.provisional.clone()));
            }
        }
        cx.notify();
    }

    pub fn volando(&self) -> bool {
        self.vuelo.is_some()
    }

    fn soltar_todo(&mut self, cx: &mut App) {
        if let Some(v) = &self.abierto {
            v.cerrar();
        }
        self.pedidas.clear();
        for (_, f) in self.texturas.drain() {
            f.t.soltar(None, cx);
        }
        for (_, m) in self.minis.drain() {
            if let paginas::Mini::Lista(t, _) = m {
                t.soltar(None, cx);
            }
        }
    }

    // ----- pintar --------------------------------------------------------------------------------------------

    /// Lo que hay que pintar, ya con el arrastre, la vista y el vuelo aplicados.
    fn escena(&self, progreso: f32) -> Vec<paginas::Pieza> {
        let mut v = Vec::new();
        if self.modo == Modo::Tira && self.total() > 0 {
            let t = self.tira();
            let (ancho, y0) = (self.ancho_tira(), self.tira_y - self.gesto.goma_y());
            let x = (self.caja.0 - ancho) / 2. + if ancho > self.caja.0 { self.vista.0 } else { 0. };
            for i in t.visibles(y0.max(0.), self.caja.1) {
                let (y, h) = t.pagina(i);
                v.push(self.pieza(i, Rect { x, y: y - y0, w: ancho, h }, progreso));
            }
            return v;
        }
        let i = self.pliego();
        let dx = self.gesto.arrastre();
        let (actual, _) = self.colocar(i, self.zoom);
        for (p, r) in actual {
            let r = Rect { x: r.x + self.vista.0 + dx, y: r.y + self.vista.1 + self.gesto.goma_y(), ..r };
            v.push(self.pieza(p, r, progreso));
        }
        if dx != 0. {
            // Al arrastrar asoma el pliego de ese lado, pegado al borde.
            let lado = if dx > 0. { Lado::Izquierdo } else { Lado::Derecho };
            let vecino = match self.direccion.paso(lado) {
                Paso::Siguiente => Some(i + 1).filter(|j| *j < self.pliegos.len()),
                Paso::Anterior => i.checked_sub(1),
            };
            if let Some(j) = vecino {
                let salto = if dx > 0. { -self.caja.0 } else { self.caja.0 };
                // Con el zoom y la esquina con los que se verá al llegar: así no cambia al soltar.
                let (pags, total) = self.colocar(j, if self.zoom > 2. { 1. } else { self.zoom });
                let x0 = if self.direccion.invertida() { -disposicion::exceso(total.0, self.caja.0) } else { 0. };
                let vecinas = pags.into_iter().map(|(p, r)| self.pieza(p, Rect { x: r.x + x0 + dx + salto, ..r }, 1.));
                v.splice(0..0, vecinas.collect::<Vec<_>>());
            }
        }
        v
    }
}

impl Render for Lector {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = tema(cx);
        let (vp, d) = (w.viewport_size(), w.scale_factor());
        let caja = (f32::from(vp.width), f32::from(vp.height));
        if caja != self.caja || d != self.densidad {
            // Al cambiar de tamaño, lo que se leía sigue en su sitio: se conserva la parte de la página, no los puntos.
            let antes = self.colocar(self.pliego(), self.zoom).1;
            let parte = (self.vista.0 / antes.0.max(1.), self.vista.1 / antes.1.max(1.));
            let primera = self.caja == (0., 0.);
            self.caja = caja;
            self.densidad = d;
            if self.a_dobles() != self.pliegos_dobles {
                self.emparejar();
            }
            self.tira_y = self.tira().posicion(self.ancla);
            if primera {
                self.al_principio();
            } else {
                let ahora = self.colocar(self.pliego(), self.zoom).1;
                self.vista = (parte.0 * ahora.0, parte.1 * ahora.1);
                self.acotar();
            }
        }
        if self.modo == Modo::Tira && !self.gesto.activo() {
            self.tira_y = self.tira().posicion(self.ancla);
            self.acotar();
        }
        if self.animar(w, cx) {
            // El vuelo de vuelta terminó.
            cx.emit(Salida::Cerrado);
        }
        let semaforo = self.vuelo.is_some() || self.controles.a_la_vista() || self.fallo.is_some();
        if semaforo != self.semaforo {
            self.semaforo = semaforo;
            sistema::semaforo(semaforo, w);
        }
        let progreso = self.vuelo.as_ref().map_or(1., Vuelo::progreso);
        self.planificar(cx);
        let piezas = if self.fallo.is_some() { Vec::new() } else { self.escena(progreso) };
        self.fin_de_cuadro(w, cx);

        let vuelo =
            self.vuelo.as_ref().map(|v| v.escena(&piezas, self.provisional.as_ref(), cx.reduce_motion()).elementos());
        let quieto = self.vuelo.is_none();
        let falta = quieto
            && self.fallo.is_none()
            && (self.abierto.is_none()
                || self.visibles().iter().any(|i| !self.texturas.contains_key(i) && !self.rotas.contains_key(i)));
        self.esperando_desde = if falta { self.esperando_desde.or_else(|| Some(Instant::now())) } else { None };
        let impaciente = self.esperando_desde.is_some_and(|x| x.elapsed() > PACIENCIA);
        if falta && !impaciente {
            w.request_animation_frame();
        }
        let provisional =
            if self.abierto.is_none() || self.visibles().first().is_some_and(|i| !self.texturas.contains_key(i)) {
                self.provisional.clone().filter(|_| quieto && self.pagina == 0)
            } else {
                None
            };
        let (color, brillo) = (self.color_fondo(), 1. - self.brillo.clamp(0.3, 1.));
        let claro = matches!(self.fondo, FondoLector::Papel | FondoLector::Blanco | FondoLector::Gris);
        let lienzo = canvas(
            |_, _, _| (),
            move |b, (), w, cx| {
                let opacidad = progreso.clamp(0., 1.);
                w.paint_quad(fill(b, color.opacity(opacidad)));
                if quieto {
                    piezas.iter().for_each(|p| p.pintar(b.origin, claro, provisional.as_ref(), w, cx));
                }
            },
        )
        .absolute()
        .size_full();

        div()
            .id("lector")
            .key_context("Lector")
            .track_focus(&self.foco)
            .absolute()
            .inset_0()
            .overflow_hidden()
            .occlude()
            .text_color(t.texto)
            .on_action(cx.listener(|yo, _: &a::Siguiente, _, cx| yo.avanzar(Paso::Siguiente, cx)))
            .on_action(cx.listener(|yo, _: &a::Anterior, _, cx| yo.avanzar(Paso::Anterior, cx)))
            .on_action(cx.listener(|yo, _: &a::LadoIzquierdo, _, cx| yo.paso(yo.direccion.paso(Lado::Izquierdo), cx)))
            .on_action(cx.listener(|yo, _: &a::LadoDerecho, _, cx| yo.paso(yo.direccion.paso(Lado::Derecho), cx)))
            .on_action(cx.listener(|yo, _: &a::Bajar, _, cx| yo.escalon(1., cx)))
            .on_action(cx.listener(|yo, _: &a::Subir, _, cx| yo.escalon(-1., cx)))
            .on_action(cx.listener(|yo, _: &a::Primera, _, cx| yo.ir_a(0, cx)))
            .on_action(cx.listener(|yo, _: &a::Ultima, _, cx| yo.ir_a(yo.total().saturating_sub(1), cx)))
            .on_action(cx.listener(|yo, _: &a::CambiarModo, _, cx| {
                let m = match yo.modo {
                    Modo::Unica => Modo::Doble,
                    Modo::Doble => Modo::Tira,
                    Modo::Tira => Modo::Unica,
                };
                yo.poner_modo(m, cx);
            }))
            .on_action(cx.listener(|yo, _: &a::CambiarSentido, _, cx| {
                let d =
                    if yo.direccion.invertida() { Direccion::IzquierdaADerecha } else { Direccion::DerechaAIzquierda };
                yo.poner_direccion(d, cx);
            }))
            .on_action(cx.listener(|yo, _: &a::CambiarAjuste, _, cx| {
                let s = match yo.ajuste {
                    Ajuste::Pantalla => Ajuste::Ancho,
                    Ajuste::Ancho => Ajuste::Alto,
                    Ajuste::Alto => Ajuste::Original,
                    Ajuste::Original => Ajuste::Pantalla,
                };
                yo.poner_ajuste(s, cx);
            }))
            .on_action(cx.listener(|yo, _: &a::Recortar, _, cx| yo.poner_recortar(!yo.recortar, cx)))
            .on_action(cx.listener(|yo, _: &a::Desplazar, _, cx| yo.poner_desplazar(!yo.desplazar, cx)))
            .on_action(cx.listener(|yo, _: &a::Miniaturas, _, cx| yo.alternar_miniaturas(cx)))
            .on_action(cx.listener(|yo, _: &a::Atajos, _, cx| yo.alternar_atajos(cx)))
            .on_action(cx.listener(|yo, _: &a::Acercar, _, cx| yo.acercar(1.25, None, cx)))
            .on_action(cx.listener(|yo, _: &a::Alejar, _, cx| yo.acercar(0.8, None, cx)))
            .on_action(cx.listener(|yo, _: &a::TamanoNormal, _, cx| yo.zoom_a(1., None, cx)))
            .on_scroll(cx.listener(Self::rueda))
            .on_pinch(cx.listener(Self::pellizco))
            .on_mouse_down(gpui_kit::MouseButton::Left, cx.listener(Self::pulsar))
            .on_mouse_move(cx.listener(Self::mover_raton))
            .on_mouse_up(gpui_kit::MouseButton::Left, cx.listener(Self::soltar))
            .child(lienzo)
            .children(vuelo.into_iter().flatten())
            .when(brillo > 0., |x| x.child(div().absolute().inset_0().bg(gpui_kit::black().opacity(brillo * progreso))))
            .when_some(self.fallo.clone(), |x, f| {
                let (titulo, detalle) = textos::explicar(&f);
                x.child(div().absolute().inset_0().flex().items_center().justify_center().child(
                    div().p(diseno::E8).rounded(diseno::RADIO_PANEL).bg(t.superficie).child(mensaje(
                        "roto",
                        titulo,
                        detalle,
                        vec![
                                boton("lector-volver", textos::a_la_biblioteca(), Peso::Normal, cx)
                                    .on_click(cx.listener(|yo, _, _, cx| yo.cerrar(cx)))
                                    .into_any_element(),
                                boton("lector-reintentar", textos::reintentar(), Peso::Principal, cx)
                                    .on_click(cx.listener(|yo, _, _, cx| {
                                        yo.abrir(cx);
                                        cx.notify();
                                    }))
                                    .into_any_element(),
                            ],
                        t,
                    )),
                ))
            })
            .when(impaciente, |x| x.child(self.espera(cx)))
            .when(quieto, |x| x.children(self.pintar_controles(w, cx)))
            .when(self.fin && quieto, |x| x.child(self.pintar_fin(w, cx)))
    }
}

/// `Rect` del núcleo a coordenadas de ventana.
fn a_px(r: Rect, o: Point<Pixels>) -> Bounds<Pixels> {
    Bounds::new(point(o.x + px(r.x), o.y + px(r.y)), size(px(r.w), px(r.h)))
}
