//! Trackpad, ratón y rueda.
//!
//! Con el dedo puesto, la página es el dedo: 1:1, sin curvas. Al soltar, un resorte hereda la velocidad.
//! El cambio de página se decide al soltar y el resto del recorrido es solo el final del movimiento, así que se
//! puede volver a arrastrar, pasar con el teclado o cerrar en cualquier momento.
use super::{Lector, Vuelo};
use crate::{
    diseno::{LIMITE, PAGINA},
    sistema,
};
use gpui_kit::{
    Context, MouseDownEvent, MouseMoveEvent, MouseUpEvent, PinchEvent, Pixels, Point, ScrollDelta, ScrollEvent,
    SpringConfig, SpringState, TouchPhase, Window, px,
};
use solapa_nucleo::lectura::{
    Lado, Modo, Paso,
    disposicion::{self, exceso, goma, proyectar},
};
use std::time::{Duration, Instant};

const ZOOM_MAX: f32 = 6.;
pub const LUPA: f32 = 2.5;
/// Movimiento mínimo para que un clic pase a ser arrastre.
const HOLGURA: f32 = 4.;
const LINEA: f32 = 56.;
/// Un golpe rápido pasa página aunque sea corto (skill `gestures`: distancia **o** velocidad).
const VELOCIDAD_LANZAR: f32 = 600.;
/// Cuánto hay que tirar más allá del final para pasar a lo siguiente.
const TIRON: f32 = 110.;

#[derive(Clone, Copy, PartialEq)]
enum Eje {
    X,
    Y,
}

struct Muelle {
    s: SpringState,
    r: SpringConfig,
}

#[derive(Default)]
pub struct Gesto {
    /// Hay dedos sobre el trackpad.
    dedos: bool,
    /// Tras levantar los dedos, macOS sigue mandando inercia: en una página ya la ponemos nosotros.
    inercia: bool,
    eje: Option<Eje>,
    /// Lo recorrido por los dedos en horizontal, sin goma.
    x: f32,
    /// Lo que se ha pasado del límite vertical, sin goma.
    y: f32,
    con_vecino: bool,
    velocidad: f32,
    ultimo: Option<Instant>,
    muelle_x: Option<Muelle>,
    muelle_y: Option<Muelle>,
    reloj: Option<Instant>,
    caja: (f32, f32),
    pellizco: bool,
    rueda: f32,
    rueda_en: Option<Instant>,
    paso_en: Option<Instant>,
    sin_aviso: Option<bool>,
    raton: Option<Pulsado>,
}

struct Pulsado {
    inicio: Point<Pixels>,
    vista: (f32, f32),
    tira: f32,
    movido: bool,
}

impl Gesto {
    pub fn arrastre(&self) -> f32 {
        if self.muelle_x.is_some() || self.con_vecino { self.x } else { goma(self.x, self.caja.0) }
    }
    pub fn goma_y(&self) -> f32 {
        if self.muelle_y.is_some() { self.y } else { goma(self.y, self.caja.1) }
    }
    /// El sistema no dice cuándo se levantan los dedos (Windows).
    fn sin_aviso(&self) -> bool {
        self.sin_aviso.unwrap_or(cfg!(windows))
    }
    fn lanzada(&self) -> bool {
        self.velocidad.abs() > VELOCIDAD_LANZAR && self.x.abs() > 24. && self.velocidad.signum() == self.x.signum()
    }
    /// Para que las compensaciones de la tira no muevan lo que se está arrastrando con el ratón.
    pub fn compensar(&mut self, dy: f32) {
        if let Some(p) = &mut self.raton {
            p.tira += dy;
        }
    }
    pub fn pellizcando(&self) -> bool {
        self.pellizco
    }
    pub fn activo(&self) -> bool {
        self.dedos || self.raton.is_some()
    }
    /// Olvida cualquier movimiento a medias: el teclado y los clics son instantáneos.
    pub fn parar(&mut self) {
        self.x = 0.;
        self.y = 0.;
        self.muelle_x = None;
        self.muelle_y = None;
        self.eje = None;
    }

    fn paso_muelle(m: &mut Option<Muelle>, valor: &mut f32, dt: f32) {
        if let Some(k) = m {
            k.s = k.r.step(k.s, 0., dt);
            *valor = k.s.position;
            if k.s.position.abs() < 0.4 && k.s.velocity.abs() < 12. {
                *valor = 0.;
                *m = None;
            }
        }
    }
}

impl Lector {
    /// Avanza las animaciones. Devuelve `true` cuando el vuelo de vuelta ha terminado.
    pub(super) fn animar(&mut self, w: &mut Window, cx: &mut Context<Self>) -> bool {
        self.gesto.caja = self.caja;
        let mut sigue = false;
        let mut cerrado = false;
        if let Some(v) = &mut self.vuelo {
            match Vuelo::avanzar(v, cx.reduce_motion()) {
                Some(true) => self.vuelo = None,
                Some(false) => cerrado = true,
                None => sigue = true,
            }
        }
        let g = &mut self.gesto;
        if g.muelle_x.is_some() || g.muelle_y.is_some() {
            let ahora = Instant::now();
            let dt = g.reloj.map_or(0.008, |r| (ahora - r).as_secs_f32()).min(0.034);
            g.reloj = Some(ahora);
            if cx.reduce_motion() {
                g.parar();
            } else {
                Gesto::paso_muelle(&mut g.muelle_x, &mut g.x, dt);
                Gesto::paso_muelle(&mut g.muelle_y, &mut g.y, dt);
            }
            sigue = true;
        } else {
            g.reloj = None;
        }
        sigue |= self.controles.animar(cx.reduce_motion());
        if sigue {
            w.request_animation_frame();
        }
        cerrado
    }

    fn hay(&self, paso: Paso) -> bool {
        match paso {
            Paso::Siguiente => self.pliego() + 1 < self.pliegos.len(),
            Paso::Anterior => self.pliego() > 0,
        }
    }

    // ----- trackpad y rueda ----------------------------------------------------------------------------------

    pub(super) fn rueda(&mut self, e: &ScrollEvent, _: &mut Window, cx: &mut Context<Self>) {
        cx.stop_propagation();
        if self.vuelo.is_some() || self.total() == 0 {
            return;
        }
        let ahora = Instant::now();
        let (dx, dy, preciso) = match e.delta {
            ScrollDelta::Pixels(p) => (f32::from(p.x), f32::from(p.y), true),
            ScrollDelta::Lines(l) => (l.x * LINEA, l.y * LINEA, false),
        };
        if e.modifiers.secondary(cx) || e.modifiers.control {
            // Cada muesca, un paso fijo: Windows las multiplica por las líneas configuradas en el sistema.
            let f = if preciso { (dy / 240.).clamp(-0.5, 0.5).exp() } else { 1.15f32.powf(dy.signum()) };
            return self.acercar(f, Some(e.position), cx);
        }
        match e.touch_phase {
            TouchPhase::Started => {
                // Atrapar la página en pleno movimiento: se queda donde está y vuelve a seguir al dedo.
                let g = &mut self.gesto;
                (g.dedos, g.inercia, g.eje, g.velocidad) = (true, false, None, 0.);
                (g.muelle_x, g.muelle_y) = (None, None);
                g.ultimo = Some(ahora);
            }
            TouchPhase::Ended | TouchPhase::Cancelled => {
                return self.soltar_dedos(e.touch_phase == TouchPhase::Cancelled, cx);
            }
            TouchPhase::Moved => {}
        }
        if dx == 0. && dy == 0. {
            // macOS: apoyar los dedos y levantarlos sin mover llega como un movimiento nulo, no como un final.
            if e.touch_phase == TouchPhase::Moved && self.gesto.dedos && self.gesto.eje.is_none() {
                self.soltar_dedos(true, cx);
            }
            return;
        }
        // La inercia de un gesto que ya se resolvió no vuelve a pasar página.
        if self.gesto.inercia && !self.gesto.dedos {
            let fresca = self.gesto.ultimo.is_some_and(|u| ahora - u < Duration::from_millis(140));
            self.gesto.ultimo = Some(ahora);
            if fresca {
                if self.desborda_x() > 0. {
                    self.pasear(dx, dy, false, cx);
                } else if self.gesto.eje == Some(Eje::Y) {
                    self.desplazar_y(dy, false, cx);
                }
                return;
            }
            self.gesto.inercia = false;
        }
        if !preciso {
            return self.muesca(dx, dy, ahora, cx);
        }
        let eje = *self.gesto.eje.get_or_insert(if dx.abs() > dy.abs() * 1.2 { Eje::X } else { Eje::Y });
        if let Some(u) = self.gesto.ultimo {
            let dt = (ahora - u).as_secs_f32().max(0.004);
            // Solo cuenta el final del gesto: así un cambio de idea de última hora manda.
            self.gesto.velocidad = self.gesto.velocidad * 0.35 + dx / dt * 0.65;
        }
        self.gesto.ultimo = Some(ahora);
        if self.modo != Modo::Tira && self.desborda_x() > 0. {
            // Página ampliada: se pasea en todas direcciones, como un mapa.
            self.pasear(dx, dy, self.gesto.dedos, cx);
        } else if eje == Eje::Y || self.modo == Modo::Tira {
            return self.desplazar_y(dy, self.gesto.dedos, cx);
        } else if self.gesto.dedos {
            self.tirar_x(dx);
        }
        // Windows no avisa al levantar los dedos: la inercia llega pegada al gesto y «fin» llega cuando se para.
        // Se decide en cuanto el movimiento es claramente un golpe.
        if self.gesto.sin_aviso() && self.gesto.con_vecino && self.gesto.lanzada() {
            return self.soltar_dedos(false, cx);
        }
        cx.notify();
    }

    fn desborda_x(&self) -> f32 {
        exceso(self.colocar(self.pliego(), self.zoom).1.0, self.caja.0)
    }

    fn tirar_x(&mut self, dx: f32) {
        self.gesto.x += dx;
        let lado = if self.gesto.x > 0. { Lado::Izquierdo } else { Lado::Derecho };
        self.gesto.con_vecino = self.hay(self.direccion.paso(lado));
    }

    /// Mueve una página más grande que la ventana. Lo que se pase del borde lateral arrastra la página.
    fn pasear(&mut self, dx: f32, dy: f32, dedos: bool, cx: &mut Context<Self>) {
        let ex = self.desborda_x();
        // Al volver, primero se deshace lo que se había pasado.
        let mut dx = dx;
        if self.gesto.x != 0. && dedos {
            let queda = self.gesto.x + dx;
            if queda.signum() == self.gesto.x.signum() {
                self.tirar_x(dx);
                dx = 0.;
            } else {
                self.gesto.x = 0.;
                dx = queda;
            }
        }
        let nueva = self.vista.0 + dx;
        self.vista.0 = nueva.clamp(-ex, 0.);
        if dedos && nueva != self.vista.0 {
            self.tirar_x(nueva - self.vista.0);
        }
        self.desplazar_y(dy, dedos, cx);
        cx.notify();
    }

    fn soltar_dedos(&mut self, cancelado: bool, cx: &mut Context<Self>) {
        let g = &mut self.gesto;
        if !g.dedos {
            return;
        }
        g.dedos = false;
        g.inercia = true;
        let parado = g.ultimo.is_none_or(|u| u.elapsed() > Duration::from_millis(50));
        let v = if parado || cancelado { 0. } else { g.velocidad };
        g.ultimo = Some(Instant::now());
        // Tirar de más al final de una tira es pedir lo que viene.
        let pide_fin = self.modo == Modo::Tira && !cancelado && g.y < -TIRON;
        if g.y != 0. {
            g.y = goma(g.y, g.caja.1);
            g.muelle_y = Some(Muelle { s: SpringState { position: g.y, velocity: 0. }, r: LIMITE });
        }
        if g.x != 0. {
            let ancho = self.caja.0;
            let x = self.gesto.arrastre();
            // Cuenta dónde acabaría el gesto, no dónde se soltó; y volver atrás al final es arrepentirse.
            let final_ = x + proyectar(v);
            let mismo = v == 0. || v.signum() == x.signum();
            let mut queda = x;
            let lanzada = v.abs() > VELOCIDAD_LANZAR && x.abs() > 24.;
            if self.gesto.con_vecino && !cancelado && mismo && (final_.abs() > ancho * 0.4 || lanzada) {
                let lado = if x > 0. { Lado::Izquierdo } else { Lado::Derecho };
                let paso = self.direccion.paso(lado);
                self.paso(paso, cx);
                // La página nueva ya es la actual y llega desde donde la dejó el dedo.
                queda = x - ancho * x.signum();
                self.gesto.con_vecino = true;
            }
            // Lo mismo al empujar más allá de la última página.
            let lado = if x > 0. { Lado::Izquierdo } else { Lado::Derecho };
            let al_final = !self.gesto.con_vecino && self.direccion.paso(lado) == Paso::Siguiente;
            if al_final && !cancelado && mismo && (self.gesto.x.abs() > TIRON || lanzada) {
                self.terminar(cx);
            }
            self.gesto.x = queda;
            self.gesto.muelle_x = Some(Muelle { s: SpringState { position: queda, velocity: v }, r: PAGINA });
        }
        if pide_fin {
            self.terminar(cx);
        }
        cx.notify();
    }

    fn desplazar_y(&mut self, dy: f32, dedos: bool, cx: &mut Context<Self>) {
        let tira = self.modo == Modo::Tira;
        let max = if tira {
            (self.tira().alto() - self.caja.1).max(0.)
        } else {
            exceso(self.colocar(self.pliego(), self.zoom).1.1, self.caja.1)
        };
        if max <= 0. && !tira {
            return;
        }
        // Al volver desde el límite, primero se deshace lo estirado.
        let mut dy = dy;
        if self.gesto.y != 0. && dedos {
            let queda = self.gesto.y + dy;
            if queda.signum() == self.gesto.y.signum() {
                self.gesto.y = queda;
                return cx.notify();
            }
            self.gesto.y = 0.;
            dy = queda;
        }
        let ahora = if tira { self.tira_y } else { -self.vista.1 };
        let destino = ahora - dy;
        let dentro = destino.clamp(0., max);
        if dedos {
            self.gesto.y = dentro - destino;
        }
        if !tira {
            self.vista.1 = -dentro;
        } else if dentro != ahora {
            self.mover_tira(dentro - ahora, cx);
        }
        cx.notify();
    }

    /// Rueda de ratón con muescas: cada una pasa página, salvo que quede página por recorrer.
    fn muesca(&mut self, dx: f32, dy: f32, ahora: Instant, cx: &mut Context<Self>) {
        let lateral = dx.abs() > dy.abs();
        let d = if lateral { dx } else { dy };
        if self.modo == Modo::Tira {
            return self.mover_tira(-d * 1.6, cx);
        }
        let (_, total) = self.colocar(self.pliego(), self.zoom);
        let ex = exceso(total.1, self.caja.1);
        // Una rueda lateral señala un lado, y qué hay en ese lado depende del sentido de lectura.
        let paso = match (lateral, d < 0.) {
            (true, der) => self.direccion.paso(if der { Lado::Derecho } else { Lado::Izquierdo }),
            (false, true) => Paso::Siguiente,
            (false, false) => Paso::Anterior,
        };
        let queda = !lateral && if d < 0. { self.vista.1 > -ex + 1. } else { self.vista.1 < -1. };
        let g = &mut self.gesto;
        // Las ruedas finas mandan muchos pasos pequeños: se suman mientras no se pare de girar.
        if g.rueda_en.is_none_or(|u| ahora - u > Duration::from_millis(400)) || g.rueda.signum() != d.signum() {
            g.rueda = 0.;
        }
        g.rueda_en = Some(ahora);
        if ex > 0. && queda {
            self.vista.1 = (self.vista.1 + d * 1.6).clamp(-ex, 0.);
            // Al llegar al borde hace falta otro giro para pasar de página.
            self.gesto.rueda = 0.;
            self.gesto.paso_en = Some(ahora);
            return cx.notify();
        }
        g.rueda += d;
        // Un respiro entre páginas: un giro largo de rueda no salta diez de golpe.
        let libre = g.paso_en.is_none_or(|u| ahora - u > Duration::from_millis(110));
        if g.rueda.abs() >= LINEA * 0.9 && libre {
            g.rueda = 0.;
            g.paso_en = Some(ahora);
            self.desde_abajo = paso == Paso::Anterior && !lateral;
            self.paso(paso, cx);
        }
    }

    pub(super) fn escalon(&mut self, sentido: f32, cx: &mut Context<Self>) {
        if self.modo == Modo::Tira {
            return self.mover_tira(sentido * 140., cx);
        }
        let (_, total) = self.colocar(self.pliego(), self.zoom);
        let ex = exceso(total.1, self.caja.1);
        if ex > 0. {
            self.vista.1 = (self.vista.1 - sentido * 140.).clamp(-ex, 0.);
            cx.notify();
        }
    }

    // ----- zoom ----------------------------------------------------------------------------------------------

    pub(super) fn pellizco(&mut self, e: &PinchEvent, _: &mut Window, cx: &mut Context<Self>) {
        cx.stop_propagation();
        if self.vuelo.is_some() {
            return;
        }
        // Un movimiento nulo es como llega la cancelación en macOS.
        let acaba = matches!(e.phase, TouchPhase::Ended | TouchPhase::Cancelled)
            || (e.phase == TouchPhase::Moved && e.delta == 0.);
        self.gesto.pellizco = !acaba;
        if e.delta != 0. {
            self.acercar(1. + e.delta, Some(e.position), cx);
        }
        cx.notify();
    }

    pub(super) fn acercar(&mut self, factor: f32, centro: Option<Point<Pixels>>, cx: &mut Context<Self>) {
        self.zoom_a(self.zoom * factor, centro, cx);
    }

    /// El punto bajo el cursor se queda donde está.
    pub(super) fn zoom_a(&mut self, z: f32, centro: Option<Point<Pixels>>, cx: &mut Context<Self>) {
        let minimo = if self.modo == Modo::Tira { 0.4 } else { 1. };
        let z = z.clamp(minimo, ZOOM_MAX);
        if (z - self.zoom).abs() < 1e-4 {
            return;
        }
        let c = centro.map_or((self.caja.0 / 2., self.caja.1 / 2.), |p| (f32::from(p.x), f32::from(p.y)));
        let f = z / self.zoom;
        if self.modo == Modo::Tira {
            let y = (self.tira_y + c.1) * f - c.1;
            self.zoom = z;
            let ex = exceso(self.ancho_tira(), self.caja.0) / 2.;
            self.vista.0 = (disposicion::anclar(c.0 - self.caja.0 / 2., self.vista.0, (0., 0.), f)).clamp(-ex, ex);
            self.tira_y = y;
            self.acotar();
            self.ancla = self.tira().ancla(self.tira_y);
            return cx.notify();
        }
        let origen = |yo: &Self, z: f32| {
            let (_, t) = yo.colocar(yo.pliego(), z);
            (((yo.caja.0 - t.0) / 2.).max(0.), ((yo.caja.1 - t.1) / 2.).max(0.))
        };
        let (a, b) = (origen(self, self.zoom), origen(self, z));
        self.vista = (
            disposicion::anclar(c.0, self.vista.0, (a.0, b.0), f),
            disposicion::anclar(c.1, self.vista.1, (a.1, b.1), f),
        );
        self.zoom = z;
        self.acotar();
        cx.notify();
    }

    // ----- ratón ---------------------------------------------------------------------------------------------

    pub(super) fn pulsar(&mut self, e: &MouseDownEvent, w: &mut Window, cx: &mut Context<Self>) {
        if self.vuelo.is_some() {
            return;
        }
        self.foco.focus(w, cx);
        self.gesto.parar();
        self.gesto.raton = Some(Pulsado { inicio: e.position, vista: self.vista, tira: self.tira_y, movido: false });
    }

    pub(super) fn mover_raton(&mut self, e: &MouseMoveEvent, _: &mut Window, cx: &mut Context<Self>) {
        sistema::mostrar_puntero();
        if !e.dragging() {
            self.gesto.raton = None;
            return self.despertar_controles(e.position, cx);
        }
        let Some(p) = &mut self.gesto.raton else { return };
        let d = e.position - p.inicio;
        if !p.movido && f32::from(d.x).hypot(f32::from(d.y)) < HOLGURA {
            return;
        }
        p.movido = true;
        let (vista, tira) = (p.vista, p.tira);
        self.vista = (vista.0 + f32::from(d.x), vista.1 + f32::from(d.y));
        if self.modo == Modo::Tira {
            self.vista.1 = 0.;
            let ex = exceso(self.ancho_tira(), self.caja.0) / 2.;
            self.vista.0 = self.vista.0.clamp(-ex, ex);
            self.tira_y = tira - f32::from(d.y);
        }
        self.acotar();
        if self.modo == Modo::Tira {
            self.ancla = self.tira().ancla(self.tira_y);
        }
        cx.notify();
    }

    pub(super) fn soltar(&mut self, e: &MouseUpEvent, _: &mut Window, cx: &mut Context<Self>) {
        let Some(p) = self.gesto.raton.take() else { return };
        if self.controles.cerrar_panel() {
            return cx.notify();
        }
        if p.movido {
            if self.modo == Modo::Tira {
                self.pagina = self.tira().actual(self.tira_y, self.caja.1);
                self.anotar(cx);
            }
            return;
        }
        if e.click_count == 2 && (self.zoom > 1.01 || self.en_centro(e.position)) {
            // Deshace el primer clic del par, que ya había enseñado los controles.
            self.alternar_controles(cx);
            let z = if self.zoom > 1.01 { 1. } else { LUPA };
            return self.zoom_a(z, Some(e.position), cx);
        }
        if self.zoom > 1.01 || self.modo == Modo::Tira || self.en_centro(e.position) {
            return self.alternar_controles(cx);
        }
        let lado = if e.position.x < px(self.caja.0 / 2.) { Lado::Izquierdo } else { Lado::Derecho };
        self.paso(self.direccion.paso(lado), cx);
    }

    fn en_centro(&self, p: Point<Pixels>) -> bool {
        let f = f32::from(p.x) / self.caja.0.max(1.);
        (1. / 3.0..2. / 3.).contains(&f)
    }
}

impl Lector {
    /// Solo para pruebas: se comporta como si el sistema no avisara al levantar los dedos.
    pub fn simular_sin_aviso(&mut self, si: bool) {
        self.gesto.sin_aviso = Some(si);
    }
}
