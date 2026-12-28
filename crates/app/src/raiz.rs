//! La ventana: decide qué pantalla se ve y reparte lo que cuenta el motor.
use crate::{
    acciones as a,
    ajustes::{Ajustes, Quiere},
    asistente::{Asistente, Fin},
    biblioteca::{Biblioteca, Pide},
    diseno::{ANCHO_PANEL, ENTRAR, SALIR, Tema, curva_salida, tema},
    lector::{Lector, Origen, Salida},
    textos,
    texturas::Portadas,
};
use futures_util::{StreamExt, stream::BoxStream};
use gpui_kit::{
    AppContext, Bounds, Context, Entity, FocusHandle, Focusable, InteractiveElement, IntoElement, MouseButton,
    ParentElement, Pixels, Render, Styled, Subscription, Window, WindowBounds, div, prelude::FluentBuilder, px,
};
use solapa_nucleo::{
    biblioteca::Clave,
    fallo::Fallo,
    motor::{Evento, Motor},
};
use std::{
    sync::Arc,
    time::{Duration, Instant},
};

/// En Windows, los botones de la ventana son nuestros y tienen que seguir a mano con el panel abierto.
const BAJO_BARRA: Pixels = if cfg!(target_os = "macos") { px(0.) } else { crate::diseno::ALTO_BARRA };

/// Al volver a la app después de este rato, se buscan cambios.
const RANCIO: Duration = Duration::from_secs(10 * 60);

pub struct Raiz {
    motor: Arc<Motor>,
    portadas: Entity<Portadas>,
    biblioteca: Entity<Biblioteca>,
    asistente: Option<(Entity<Asistente>, Subscription)>,
    ajustes: Option<Panel>,
    lector: Option<(Entity<Lector>, Subscription)>,
    /// El lector va a cerrarse: la biblioteca ya se pinta debajo.
    descubrir: bool,
    foco: FocusHandle,
    ultimo_escaneo: Instant,
    _suscripciones: Vec<Subscription>,
}

struct Panel {
    vista: Entity<Ajustes>,
    _s: Subscription,
    abierto: bool,
    desde: f32,
    cuando: Instant,
}

impl Panel {
    fn progreso(&self, reducido: bool) -> f32 {
        let dura = if self.abierto { ENTRAR } else { SALIR };
        let t = self.cuando.elapsed().as_secs_f32() / dura.as_secs_f32();
        let hasta = if self.abierto { 1. } else { 0. };
        self.desde + (hasta - self.desde) * if reducido { t.min(1.) } else { curva_salida(t) }
    }
}

impl Focusable for Raiz {
    fn focus_handle(&self, _: &gpui_kit::App) -> FocusHandle {
        self.foco.clone()
    }
}

impl Raiz {
    pub fn nueva(
        motor: Arc<Motor>,
        eventos: BoxStream<'static, Evento>,
        buscar_equipos: bool,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let aj = motor.ajustes();
        textos::elegir(aj.idioma);
        Tema::aplicar(aj.tema, w.appearance(), cx);
        let portadas = cx.new(|_| Portadas::nuevas(motor.clone()));
        let biblioteca = cx.new(|cx| Biblioteca::nueva(motor.clone(), portadas.clone(), w, cx));
        let suscripciones = vec![
            cx.subscribe_in(&biblioteca, w, Self::pide),
            // Al desaparecer lo que tenía el foco (un botón de una barra que se esconde), el teclado no se pierde.
            cx.on_focus_lost(w, |yo, w, cx| yo.enfocar(w, cx)),
            cx.observe_window_appearance(w, |yo, w, cx| {
                Tema::aplicar(yo.motor.ajustes().tema, w.appearance(), cx);
            }),
            cx.observe_window_activation(w, |yo, w, _| {
                if w.is_window_active() && yo.ultimo_escaneo.elapsed() > RANCIO {
                    yo.buscar_cambios(false);
                }
            }),
            cx.observe_window_bounds(w, |yo, w, _| {
                let (b, maximizada) = match w.window_bounds() {
                    WindowBounds::Windowed(b) => (b, false),
                    WindowBounds::Maximized(b) => (b, true),
                    WindowBounds::Fullscreen(_) => return,
                };
                let v = [b.origin.x, b.origin.y, b.size.width, b.size.height].map(f32::from);
                yo.motor.cambiar_ajustes(|a| (a.ventana, a.maximizada) = (Some(v), maximizada));
            }),
        ];
        cx.spawn_in(w, async move |yo, cx| {
            let mut eventos = eventos;
            while let Some(e) = eventos.next().await {
                if yo.update_in(cx, |yo, w, cx| yo.evento(e, w, cx)).is_err() {
                    break;
                }
            }
        })
        .detach();
        let mut yo = Self {
            portadas,
            asistente: None,
            ajustes: None,
            lector: None,
            descubrir: false,
            foco: cx.focus_handle(),
            ultimo_escaneo: Instant::now(),
            _suscripciones: suscripciones,
            biblioteca,
            motor,
        };
        if aj.bibliotecas.is_empty() {
            yo.abrir_asistente(false, buscar_equipos, w, cx);
        } else {
            yo.biblioteca.focus_handle(cx).focus(w, cx);
            yo.buscar_cambios(false);
        }
        yo
    }

    /// Devuelve el foco a la pantalla que esté delante.
    fn enfocar(&self, w: &mut Window, cx: &mut Context<Self>) {
        let foco = if let Some((a, _)) = &self.asistente {
            a.focus_handle(cx)
        } else if let Some((l, _)) = &self.lector {
            l.focus_handle(cx)
        } else if let Some(p) = self.ajustes.as_ref().filter(|p| p.abierto) {
            p.vista.focus_handle(cx)
        } else {
            self.biblioteca.focus_handle(cx)
        };
        foco.focus(w, cx);
    }

    fn buscar_cambios(&mut self, completo: bool) {
        self.ultimo_escaneo = Instant::now();
        self.motor.escanear(None, completo);
    }

    fn evento(&mut self, e: Evento, _: &mut Window, cx: &mut Context<Self>) {
        match e {
            Evento::Catalogo(c) => self.biblioteca.update(cx, |b, cx| b.poner_catalogo(c, cx)),
            Evento::Conexion { biblioteca, fallo } => self.conexion(biblioteca, fallo, cx),
            Evento::Escaneo { biblioteca, activo: false, fallo } => {
                self.biblioteca.update(cx, |b, _| b.escaneando.remove(&biblioteca));
                self.conexion(biblioteca, fallo, cx);
            }
            Evento::Escaneo { biblioteca, activo: true, .. } => self.biblioteca.update(cx, |b, cx| {
                b.escaneando.insert(biblioteca);
                cx.notify();
            }),
            Evento::PortadaLista(k) => self.portadas.update(cx, |p, cx| {
                p.olvidar_fallida(k);
                cx.notify();
            }),
            Evento::Paginas(k) => {
                if let Some((l, _)) = &self.lector {
                    l.update(cx, |l, cx| {
                        if l.clave == k {
                            l.actualizar(cx);
                        }
                    });
                }
            }
            Evento::Descarga { volumen, hecho, total, fallo } => self.biblioteca.update(cx, |b, cx| {
                match fallo {
                    Some(f) => {
                        log::warn!("descarga: {f}");
                        b.descargas.remove(&volumen);
                    }
                    None => {
                        b.descargas.insert(volumen, (hecho * 100 / total.max(1)) as u32);
                    }
                }
                cx.notify();
            }),
        }
    }

    fn conexion(&mut self, id: u32, fallo: Option<Fallo>, cx: &mut Context<Self>) {
        if let Some(p) = &self.ajustes {
            p.vista.update(cx, |a, cx| {
                match &fallo {
                    Some(f) => a.fallos.insert(id, f.clone()),
                    None => a.fallos.remove(&id),
                };
                cx.notify();
            });
        }
        let volvio = self.biblioteca.update(cx, |b, cx| {
            cx.notify();
            match fallo {
                Some(f) => {
                    let desde = b.conexion.get(&id).map_or_else(Instant::now, |x| x.1);
                    b.conexion.insert(id, (f, desde));
                    false
                }
                None => b.conexion.remove(&id).is_some(),
            }
        });
        if volvio {
            // Lo que falló por la red se vuelve a pedir solo.
            self.portadas.update(cx, |p, cx| {
                p.olvidar_fallidas();
                cx.notify();
            });
        }
    }

    // ----- pantallas -----------------------------------------------------------------------------------------

    fn pide(&mut self, _: &Entity<Biblioteca>, p: &Pide, w: &mut Window, cx: &mut Context<Self>) {
        match p {
            Pide::Leer { volumen, hueco } => self.leer(*volumen, *hueco, w, cx),
            Pide::Ajustes => self.abrir_ajustes(w, cx),
            Pide::OtraCarpeta => self.abrir_asistente(true, true, w, cx),
        }
    }

    pub fn leer(&mut self, k: Clave, hueco: Option<Bounds<Pixels>>, w: &mut Window, cx: &mut Context<Self>) {
        let cat = self.motor.catalogo();
        let manga = cat.volumenes.get(&k).and_then(|v| v.info.as_ref()).and_then(|i| i.manga).unwrap_or(false);
        let ancho = (hueco.map_or(160., |b| f32::from(b.size.width)) * w.scale_factor()).ceil() as u32;
        let portada = self.portadas.update(cx, |p, cx| p.obtener(k, ancho, cx)).map(|x| x.0);
        self.biblioteca.update(cx, |b, cx| {
            b.en_vuelo = Some(k);
            cx.notify();
        });
        let (m, p) = (self.motor.clone(), self.portadas.clone());
        let l = cx.new(|cx| Lector::nuevo(m, p, k, Some(Origen { hueco, portada, manga }), None, w, cx));
        let s = cx.subscribe_in(&l, w, Self::salida);
        self.lector = Some((l, s));
        cx.notify();
    }

    fn salida(&mut self, l: &Entity<Lector>, s: &Salida, w: &mut Window, cx: &mut Context<Self>) {
        match s {
            Salida::Cerrando(k) => {
                // Primero se pinta la biblioteca debajo; con ella a la vista se sabe adónde vuelve la portada.
                self.descubrir = true;
                let (k, l, b) = (*k, l.clone(), self.biblioteca.clone());
                b.update(cx, |b, cx| {
                    b.en_vuelo = Some(k);
                    cx.notify();
                });
                w.on_next_frame(move |w, _| {
                    w.on_next_frame(move |_, cx| {
                        let hueco = b.read(cx).hueco_de(k);
                        l.update(cx, |l, cx| l.volar_de_vuelta(hueco, cx));
                    });
                });
                cx.notify();
            }
            Salida::Cerrado => {
                self.lector = None;
                self.descubrir = false;
                crate::sistema::mostrar_puntero();
                crate::sistema::semaforo(true, w);
                self.biblioteca.update(cx, |b, cx| {
                    b.en_vuelo = None;
                    cx.notify();
                });
                self.biblioteca.focus_handle(cx).focus(w, cx);
                cx.notify();
            }
            Salida::Otro(k) => {
                // El lector nuevo empieza dando por visibles los botones de ventana.
                crate::sistema::semaforo(true, w);
                let k = *k;
                let portada = self.portadas.update(cx, |p, cx| p.obtener(k, 480, cx)).map(|x| x.0);
                let (m, p) = (self.motor.clone(), self.portadas.clone());
                let l = cx.new(|cx| Lector::nuevo(m, p, k, None, portada, w, cx));
                let s = cx.subscribe_in(&l, w, Self::salida);
                self.lector = Some((l, s));
                cx.notify();
            }
        }
    }

    pub fn abrir_asistente(&mut self, con_vuelta: bool, buscar: bool, w: &mut Window, cx: &mut Context<Self>) {
        let v = cx.new(|cx| Asistente::nuevo(self.motor.clone(), con_vuelta, buscar, w, cx));
        let s = cx.subscribe_in(&v, w, |yo, _, f: &Fin, w, cx| {
            yo.asistente = None;
            if matches!(f, Fin::Listo) {
                // El aviso del motor llega un instante después: que no se vea «vacía» entremedias.
                let ids: Vec<u32> = yo.motor.ajustes().bibliotecas.iter().map(|b| b.id).collect();
                yo.biblioteca.update(cx, |b, _| b.escaneando.extend(ids));
            }
            yo.biblioteca.focus_handle(cx).focus(w, cx);
            cx.notify();
        });
        self.asistente = Some((v, s));
        cx.notify();
    }

    pub fn abrir_ajustes(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.lector.is_some() || self.asistente.is_some() {
            return;
        }
        if self.ajustes.as_ref().is_some_and(|p| p.abierto) {
            return self.cerrar_ajustes(w, cx);
        }
        let v = cx.new(|cx| Ajustes::nuevos(self.motor.clone(), cx));
        let fallos = self.biblioteca.read(cx).conexion.iter().map(|(k, (f, _))| (*k, f.clone())).collect();
        v.update(cx, |v, _| v.fallos = fallos);
        v.focus_handle(cx).focus(w, cx);
        let s = cx.subscribe_in(&v, w, |yo, _, q: &Quiere, w, cx| match q {
            Quiere::Cerrar => yo.cerrar_ajustes(w, cx),
            Quiere::OtraBiblioteca => {
                yo.ajustes = None;
                yo.abrir_asistente(true, true, w, cx);
            }
            Quiere::Repintar => {
                let a = yo.motor.ajustes();
                textos::elegir(a.idioma);
                Tema::aplicar(a.tema, w.appearance(), cx);
                crate::menus(cx);
                cx.refresh_windows();
            }
        });
        self.ajustes = Some(Panel { vista: v, _s: s, abierto: true, desde: 0., cuando: Instant::now() });
        cx.notify();
    }

    fn cerrar_ajustes(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let r = cx.reduce_motion();
        if let Some(p) = &mut self.ajustes {
            (p.desde, p.abierto, p.cuando) = (p.progreso(r), false, Instant::now());
        }
        self.biblioteca.focus_handle(cx).focus(w, cx);
        cx.notify();
    }

    fn atras(&mut self, _: &a::Atras, w: &mut Window, cx: &mut Context<Self>) {
        if let Some((l, _)) = &self.lector {
            if w.is_fullscreen() && !l.read(cx).en_el_final() && !l.read(cx).atajos_abiertos() {
                return w.toggle_fullscreen();
            }
            return l.update(cx, |l, cx| l.atras(w, cx));
        }
        if self.ajustes.as_ref().is_some_and(|p| p.abierto) {
            return self.cerrar_ajustes(w, cx);
        }
        self.biblioteca.update(cx, |b, cx| b.atras(w, cx));
    }

    pub fn lector(&self) -> Option<&Entity<Lector>> {
        self.lector.as_ref().map(|x| &x.0)
    }
    pub fn asistente(&self) -> Option<&Entity<Asistente>> {
        self.asistente.as_ref().map(|x| &x.0)
    }
    pub fn biblioteca(&self) -> &Entity<Biblioteca> {
        &self.biblioteca
    }
    pub fn portadas(&self) -> &Entity<Portadas> {
        &self.portadas
    }
}

impl Render for Raiz {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = tema(cx);
        let reducido = cx.reduce_motion();
        let mut panel = None;
        if let Some(p) = &self.ajustes {
            let x = p.progreso(reducido);
            if !p.abierto && x <= 0.001 {
                self.ajustes = None;
            } else {
                if x < 0.999 || !p.abierto {
                    w.request_animation_frame();
                }
                panel = Some((p.vista.clone(), x, p.abierto));
            }
        }
        // Con el lector tapándolo todo, la biblioteca no se pinta.
        let tapada = !self.descubrir && self.lector.as_ref().is_some_and(|(l, _)| !l.read(cx).volando());
        div()
            .key_context("Solapa")
            .track_focus(&self.foco)
            .size_full()
            .relative()
            .bg(t.fondo)
            .font_family(".SystemUIFont")
            .on_action(cx.listener(Self::atras))
            .on_action(cx.listener(|yo, _: &a::AbrirAjustes, w, cx| yo.abrir_ajustes(w, cx)))
            .on_action(cx.listener(|yo, _: &a::BuscarCambios, _, _| yo.buscar_cambios(true)))
            .on_action(|_: &a::PantallaCompleta, w, _| w.toggle_fullscreen())
            .on_action(|_: &a::Minimizar, w, _| w.minimize_window())
            .on_action(|_: &a::Ampliar, w, _| w.zoom_window())
            .when(!tapada && self.asistente.is_none(), |x| x.child(self.biblioteca.clone()))
            .when_some(panel, |x, (vista, p, abierto)| {
                x.child(
                    div()
                        .id("velo")
                        .absolute()
                        .inset_0()
                        .top(BAJO_BARRA)
                        .bg(t.velo.opacity(t.velo.a * p))
                        // Al cerrarse deja de estorbar aunque todavía se vea.
                        .when(abierto, |v| {
                            v.occlude()
                                .on_mouse_down(MouseButton::Left, cx.listener(|yo, _, w, cx| yo.cerrar_ajustes(w, cx)))
                        }),
                )
                .child(
                    div()
                        .absolute()
                        .top(BAJO_BARRA)
                        .bottom_0()
                        .right(if reducido { px(0.) } else { -ANCHO_PANEL * (1. - p) })
                        .when(reducido, |v| v.opacity(p))
                        .child(vista),
                )
            })
            .children(self.lector.as_ref().map(|x| x.0.clone()))
            .children(self.asistente.as_ref().map(|x| x.0.clone()))
    }
}
