//! La cuadrícula: todas las series, o los volúmenes de una.
//!
//! Solo existen los elementos que se ven. El sitio de cada portada se calcula, no se mide: por eso nada salta y da
//! igual que haya diez o cinco mil.
use crate::{
    acciones as a,
    componentes::{
        ConLetra, Peso, barra, boton, boton_icono, botones_ventana, caja_texto, en_barra, flotante, mensaje, opcion,
        pista, segmentos,
    },
    diseno::{
        self, ALTO_BARRA, E1, E2, E3, E6, FUNDIDO, HUECO_X, HUECO_Y, MARGEN, PIE_PORTADA, PORTADA_MAX, PORTADA_MIN,
        RADIO_PORTADA, Tema, tema,
    },
    iconos::icono,
    textos,
    texturas::{Portadas, Textura, cubrir},
};
use gpui_kit::{
    AnyElement, AppContext, Bounds, Context, Corners, Entity, EventEmitter, FocusHandle, Focusable, InteractiveElement,
    IntoElement, MouseButton, ParentElement, Pixels, Point, Render, ScrollHandle, SharedString,
    StatefulInteractiveElement, Styled, Subscription, TestSupportExt, Window, anchored,
    base::{
        Popover, Scrollbar,
        input::{InputEvent, InputState},
        slider::{Slider, SliderEvent, SliderIndicator, SliderState, SliderThumb, SliderTrack},
    },
    canvas, deferred, div, fill, outline, point,
    prelude::FluentBuilder,
    px,
};
use solapa_nucleo::{
    ajustes::Orden,
    biblioteca::{Catalogo, Clave, EstadoLectura, Portada, Progreso, Serie, Volumen},
    fallo::Fallo,
    lectura::Direccion,
    motor::Motor,
    orden::plegar,
};
use std::{
    cell::RefCell,
    collections::{HashMap, HashSet},
    rc::Rc,
    sync::Arc,
    time::{Duration, Instant},
};

/// Lo que la cuadrícula le pide a la ventana.
pub enum Pide {
    Leer { volumen: Clave, hueco: Option<Bounds<Pixels>> },
    Ajustes,
    OtraCarpeta,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Filtro {
    #[default]
    Todo,
    SinLeer,
    EnCurso,
    Leido,
    Favoritos,
}

/// Qué hay detrás de una portada.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Cosa {
    Serie(Clave),
    Volumen(Clave),
}

/// Medidas de la cuadrícula para un ancho dado.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rejilla {
    pub columnas: usize,
    pub ancho: f32,
}

impl Rejilla {
    pub fn nueva(total: f32, deseado: f32) -> Self {
        let util = (total - 2. * MARGEN).max(PORTADA_MIN);
        let columnas = (((util + HUECO_X) / (deseado + HUECO_X)).floor() as usize).max(1);
        // Las portadas crecen un poco para llegar justas a los dos márgenes.
        Self { columnas, ancho: (util - (columnas - 1) as f32 * HUECO_X) / columnas as f32 }
    }
    pub fn alto_portada(self) -> f32 {
        (self.ancho * 1.5).round()
    }
    pub fn alto_fila(self) -> f32 {
        self.alto_portada() + PIE_PORTADA + HUECO_Y
    }
    fn x(self, columna: usize) -> f32 {
        MARGEN + columna as f32 * (self.ancho + HUECO_X)
    }
}

const TITULO_SECCION: f32 = 20. + 16.;
const CABECERA_SERIE: f32 = 240. + 40.;
const TARDE: Duration = Duration::from_secs(2);

/// Dónde va cada parte dentro del desplazamiento.
struct Plano {
    rejilla: Rejilla,
    seguir: usize,
    y_seguir: f32,
    y_cuadricula: f32,
    n: usize,
    alto: f32,
}

impl Plano {
    fn filas(&self) -> usize {
        self.n.div_ceil(self.rejilla.columnas)
    }

    /// Posición de la celda `i`; las de «Seguir leyendo» van primero.
    fn celda(&self, i: usize) -> (f32, f32) {
        if i < self.seguir {
            return (self.rejilla.x(i), self.y_seguir);
        }
        let i = i - self.seguir;
        let c = self.rejilla.columnas;
        (self.rejilla.x(i % c), self.y_cuadricula + (i / c) as f32 * self.rejilla.alto_fila())
    }

    fn visibles(&self, y: f32, alto: f32) -> Vec<usize> {
        let f = self.rejilla.alto_fila();
        let mut v: Vec<usize> = Vec::new();
        if self.seguir > 0 && self.y_seguir + f > y {
            v.extend(0..self.seguir);
        }
        // Una fila de más por cada lado: al desplazarse deprisa ya está pintada.
        let a = (((y - self.y_cuadricula) / f).floor() - 1.).max(0.) as usize;
        let b = (((y + alto - self.y_cuadricula) / f).ceil() + 1.).max(0.) as usize;
        let c = self.rejilla.columnas;
        v.extend((a * c..(b.min(self.filas()) * c).min(self.n)).map(|i| i + self.seguir));
        v
    }

    /// Mueve el foco. Pasar de una sección a otra conserva la columna.
    fn mover(&self, i: usize, dx: isize, dy: isize) -> usize {
        let total = self.seguir + self.n;
        if total == 0 {
            return 0;
        }
        if dx != 0 {
            return i.saturating_add_signed(dx).min(total - 1);
        }
        let c = self.rejilla.columnas;
        let (col, en_seguir) = if i < self.seguir { (i, true) } else { ((i - self.seguir) % c, false) };
        match (en_seguir, dy > 0) {
            (true, true) if self.n > 0 => self.seguir + col.min(self.n - 1),
            (true, _) => i,
            (false, true) => {
                let j = i + c;
                // La última fila puede ser más corta.
                if j < total {
                    j
                } else if (i - self.seguir) / c + 1 < self.filas() {
                    total - 1
                } else {
                    i
                }
            }
            (false, false) if i - self.seguir >= c => i - c,
            (false, false) if self.seguir > 0 => col.min(self.seguir - 1),
            (false, false) => i,
        }
    }
}

pub struct Biblioteca {
    motor: Arc<Motor>,
    portadas: Entity<Portadas>,
    catalogo: Arc<Catalogo>,
    /// Serie abierta; `None` es la biblioteca entera.
    serie: Option<Clave>,
    filtro: Filtro,
    orden: Orden,
    busqueda: Entity<InputState>,
    consulta: String,
    tamano: Entity<SliderState>,
    ancho_deseado: f32,
    lista: Vec<Cosa>,
    seguir: Vec<Cosa>,
    rollo: ScrollHandle,
    rollo_serie: ScrollHandle,
    foco: FocusHandle,
    elegida: Option<usize>,
    /// El foco se pinta solo si se está usando el teclado.
    con_teclado: bool,
    pulsada: Option<Cosa>,
    menu: Option<(Point<Pixels>, Cosa, FocusHandle)>,
    huecos: Rc<RefCell<HashMap<Cosa, Bounds<Pixels>>>>,
    pub conexion: HashMap<u32, (Fallo, Instant)>,
    pub escaneando: HashSet<u32>,
    pub descargas: HashMap<Clave, u32>,
    pub atajos: bool,
    /// Volumen cuya portada está volando: su hueco se ve vacío.
    pub en_vuelo: Option<Clave>,
    _suscripciones: Vec<Subscription>,
}

impl EventEmitter<Pide> for Biblioteca {}

impl Focusable for Biblioteca {
    fn focus_handle(&self, _: &gpui_kit::App) -> FocusHandle {
        self.foco.clone()
    }
}

impl Biblioteca {
    pub fn nueva(motor: Arc<Motor>, portadas: Entity<Portadas>, w: &mut Window, cx: &mut Context<Self>) -> Self {
        let aj = motor.ajustes();
        let busqueda = cx.new(|cx| InputState::new(w, cx).placeholder(textos::buscar()).clean_on_escape());
        let ancho = aj.portada.clamp(PORTADA_MIN, PORTADA_MAX);
        let tamano = cx.new(|_| SliderState::new().min(PORTADA_MIN).max(PORTADA_MAX).step(4.).default_value(ancho));
        let suscripciones = vec![
            cx.subscribe(&busqueda, |yo, s, e: &InputEvent, cx| {
                if matches!(e, InputEvent::Change) {
                    yo.consulta = s.read(cx).value().to_string();
                    yo.elegida = None;
                    yo.rollo.set_offset(point(px(0.), px(0.)));
                    yo.rehacer();
                    cx.notify();
                }
            }),
            cx.subscribe(&tamano, |yo, _, e: &SliderEvent, cx| {
                match e {
                    SliderEvent::Change(v) => yo.ancho_deseado = v.start(),
                    SliderEvent::Release(v) => yo.motor.cambiar_ajustes(|a| a.portada = v.start()),
                }
                cx.notify();
            }),
            cx.observe(&portadas, |_, _, cx| cx.notify()),
        ];
        let mut yo = Self {
            catalogo: motor.catalogo(),
            portadas,
            serie: None,
            filtro: Filtro::Todo,
            orden: aj.orden,
            busqueda,
            consulta: String::new(),
            tamano,
            ancho_deseado: ancho,
            lista: Vec::new(),
            seguir: Vec::new(),
            rollo: ScrollHandle::new(),
            rollo_serie: ScrollHandle::new(),
            foco: cx.focus_handle(),
            elegida: None,
            con_teclado: false,
            pulsada: None,
            menu: None,
            huecos: Rc::default(),
            conexion: HashMap::new(),
            escaneando: HashSet::new(),
            descargas: HashMap::new(),
            atajos: false,
            en_vuelo: None,
            _suscripciones: suscripciones,
            motor,
        };
        yo.rehacer();
        yo
    }

    pub fn poner_catalogo(&mut self, c: Arc<Catalogo>, cx: &mut Context<Self>) {
        self.catalogo = c;
        // La serie abierta pudo desaparecer al buscar cambios.
        if self.serie.is_some_and(|s| self.catalogo.serie(s).is_none()) {
            self.serie = None;
        }
        self.descargas.retain(|k, _| self.catalogo.volumenes.get(k).is_some_and(|v| !v.descargado));
        self.rehacer();
        cx.notify();
    }

    fn rehacer(&mut self) {
        let c = &self.catalogo;
        if let Some(s) = self.serie.and_then(|s| c.serie(s)) {
            self.lista = s.volumenes.iter().map(|v| Cosa::Volumen(*v)).collect();
            self.seguir.clear();
            return;
        }
        let q = plegar(&self.consulta).into_owned();
        let palabras: Vec<&str> = q.split_whitespace().collect();
        let pasa = |s: &Serie| {
            let f = match self.filtro {
                Filtro::Todo => true,
                Filtro::SinLeer => s.estado() == EstadoLectura::SinLeer,
                Filtro::EnCurso => s.estado() == EstadoLectura::EnCurso,
                Filtro::Leido => s.estado() == EstadoLectura::Leido,
                Filtro::Favoritos => s.de.favorita,
            };
            f && palabras.iter().all(|p| s.busqueda.contains(p))
        };
        let mut series: Vec<&Arc<Serie>> = c.series.iter().filter(|s| pasa(s)).collect();
        match self.orden {
            Orden::Nombre => {}
            Orden::Incorporacion => series.sort_by_key(|s| std::cmp::Reverse(s.agregada)),
            Orden::UltimaLectura => series.sort_by_key(|s| std::cmp::Reverse(s.ultima_lectura)),
        }
        self.lista = series.into_iter().map(|s| Cosa::Serie(s.id)).collect();
        self.seguir = if self.filtro == Filtro::Todo && palabras.is_empty() {
            c.seguir_leyendo(24).into_iter().map(Cosa::Volumen).collect()
        } else {
            Vec::new()
        };
    }

    // ----- navegación ----------------------------------------------------------------------------------------

    pub fn abrir_serie(&mut self, s: Option<Clave>, cx: &mut Context<Self>) {
        self.elegida = None;
        if s.is_some() {
            self.rollo_serie = ScrollHandle::new();
        } else if let Some(de) = self.serie {
            self.serie = None;
            self.rehacer();
            self.elegida = self.lista.iter().position(|x| *x == Cosa::Serie(de)).map(|i| i + self.seguir.len());
        }
        self.serie = s;
        self.rehacer();
        self.huecos.borrow_mut().clear();
        cx.notify();
    }

    pub fn serie_abierta(&self) -> Option<Clave> {
        self.serie
    }

    pub fn consulta(&self) -> &str {
        &self.consulta
    }

    pub fn lista(&self) -> &[Cosa] {
        &self.lista
    }

    pub fn filtrar(&mut self, f: Filtro, cx: &mut Context<Self>) {
        self.filtro = f;
        self.elegida = None;
        self.rollo.set_offset(point(px(0.), px(0.)));
        self.rehacer();
        cx.notify();
    }

    pub fn buscar(&mut self, q: &str, w: &mut Window, cx: &mut Context<Self>) {
        let q: SharedString = q.to_owned().into();
        self.busqueda.update(cx, |s, cx| s.set_value(q.clone(), w, cx));
        self.consulta = q.to_string();
        self.rehacer();
        cx.notify();
    }

    fn activar(&mut self, cosa: Cosa, cx: &mut Context<Self>) {
        let volumen = match cosa {
            Cosa::Volumen(v) => v,
            Cosa::Serie(s) => match self.catalogo.serie(s) {
                // Una obra de un solo volumen no necesita una página intermedia.
                Some(s) if s.volumenes.len() == 1 => s.volumenes[0],
                Some(_) => return self.abrir_serie(Some(s), cx),
                None => return,
            },
        };
        let hueco = self.huecos.borrow().get(&cosa).copied();
        cx.emit(Pide::Leer { volumen, hueco });
    }

    /// Desplaza la lista, como una rueda. Lo usa la medida de fluidez.
    pub fn desplazar(&mut self, dy: f32, cx: &mut Context<Self>) {
        let r = self.rollo();
        let y = (f32::from(r.offset().y) - dy).max(-f32::from(r.max_offset().y));
        r.set_offset(point(px(0.), px(y)));
        cx.notify();
    }

    /// Dónde está ahora la portada de un volumen, si se ve entera o en parte.
    pub fn hueco_de(&self, v: Clave) -> Option<Bounds<Pixels>> {
        let h = self.huecos.borrow();
        let serie = self.catalogo.serie_del_volumen(v).map(|s| Cosa::Serie(s.id));
        h.get(&Cosa::Volumen(v)).or_else(|| h.get(&serie?)).copied()
    }

    /// Escape: cierra lo de encima, limpia la búsqueda o vuelve a la biblioteca.
    pub fn atras(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.menu.take().is_some() || std::mem::take(&mut self.atajos) {
        } else if self.serie.is_some() {
            self.abrir_serie(None, cx);
        } else if !self.consulta.is_empty() {
            self.buscar("", w, cx);
        } else if self.filtro != Filtro::Todo {
            self.filtrar(Filtro::Todo, cx);
        }
        self.foco.focus(w, cx);
        cx.notify();
    }

    fn plano(&self, ancho: f32) -> Plano {
        let rejilla = Rejilla::nueva(ancho, self.ancho_deseado);
        let n = self.lista.len();
        let mut y = if self.serie.is_some() { CABECERA_SERIE + 24. } else { 12. };
        let seguir = self.seguir.len().min(rejilla.columnas);
        let y_seguir = y + TITULO_SECCION;
        if seguir > 0 {
            y = y_seguir + rejilla.alto_fila() + 8. + TITULO_SECCION;
        } else if self.serie.is_none() {
            y += 4.;
        }
        let filas = n.div_ceil(rejilla.columnas) as f32;
        Plano { rejilla, seguir, y_seguir, y_cuadricula: y, n, alto: y + filas * rejilla.alto_fila() + 24. }
    }

    fn rollo(&self) -> &ScrollHandle {
        if self.serie.is_some() { &self.rollo_serie } else { &self.rollo }
    }

    fn cosa(&self, p: &Plano, i: usize) -> Option<Cosa> {
        if i < p.seguir { self.seguir.get(i) } else { self.lista.get(i - p.seguir) }.copied()
    }

    fn mover_foco(&mut self, dx: isize, dy: isize, w: &mut Window, cx: &mut Context<Self>) {
        let p = self.plano(f32::from(w.viewport_size().width));
        let i = match self.elegida {
            Some(i) => p.mover(i, dx, dy),
            None => 0,
        };
        self.enfocar(i, &p, cx);
    }

    fn enfocar(&mut self, i: usize, p: &Plano, cx: &mut Context<Self>) {
        self.elegida = Some(i);
        self.con_teclado = true;
        // Lo justo para que se vea entera. Sin animar: es teclado.
        let r = self.rollo();
        let (_, y) = p.celda(i);
        let alto = f32::from(r.bounds().size.height);
        let arriba = -f32::from(r.offset().y);
        let (a, b) = (y - TITULO_SECCION, y + p.rejilla.alto_fila());
        if a < arriba {
            r.set_offset(point(px(0.), px(-a.max(0.))));
        } else if b > arriba + alto && alto > 0. {
            r.set_offset(point(px(0.), px(alto - b)));
        }
        cx.notify();
    }

    fn abrir_menu(&mut self, en: Point<Pixels>, c: Cosa, w: &mut Window, cx: &mut Context<Self>) {
        let f = cx.focus_handle();
        f.focus(w, cx);
        self.menu = Some((en, c, f));
        cx.notify();
    }

    // ----- pintar --------------------------------------------------------------------------------------------

    fn datos(&self, cosa: Cosa, siguiente: Option<Clave>) -> Option<Datos> {
        let c = &self.catalogo;
        Some(match cosa {
            Cosa::Volumen(k) => {
                let v = c.volumenes.get(&k)?.clone();
                let p = c.progreso_de(&v);
                let et = textos::etiqueta(&v.etiqueta());
                let en_serie = self.serie.is_some();
                let serie = c.serie_del_volumen(k).map(|s| s.titulo.clone()).unwrap_or_default();
                let (titulo, pie) = if en_serie {
                    let pie = v.titulo().map(str::to_owned).unwrap_or_else(|| match (p.leido, p.en_curso()) {
                        (true, _) => textos::leido().to_owned(),
                        (_, true) => textos::pagina_de(p.pagina as usize + 1, None, p.total as usize),
                        _ => String::new(),
                    });
                    (et, pie)
                } else {
                    (serie, et)
                };
                Datos {
                    leido: p.leido,
                    progreso: p.en_curso().then(|| p.fraccion()),
                    favorita: false,
                    siguiente: en_serie && siguiente == Some(k),
                    titulo,
                    pie,
                    portada: v,
                }
            }
            Cosa::Serie(k) => {
                let s = c.serie(k)?;
                // La cara de la serie es su primer volumen legible.
                let v = s
                    .volumenes
                    .iter()
                    .filter_map(|v| c.volumenes.get(v))
                    .find(|v| !matches!(v.portada, Portada::Rota(_)))
                    .or_else(|| c.volumenes.get(s.volumenes.first()?))?
                    .clone();
                let uno = s.volumenes.len() == 1;
                let p: Progreso = c.progreso_de(&v);
                Datos {
                    leido: s.estado() == EstadoLectura::Leido,
                    progreso: if uno {
                        p.en_curso().then(|| p.fraccion())
                    } else {
                        (s.estado() == EstadoLectura::EnCurso)
                            .then(|| (s.leidos as f32 / s.volumenes.len() as f32).max(0.03))
                    },
                    favorita: s.de.favorita,
                    siguiente: false,
                    titulo: s.titulo.clone(),
                    pie: textos::leidos(if uno { 0 } else { s.leidos }, s.volumenes.len()),
                    portada: v,
                }
            }
        })
    }

    fn manga(&self, v: &Volumen) -> bool {
        self.catalogo.serie_del_volumen(v.clave).and_then(|s| s.de.direccion).map_or_else(
            || v.info.as_ref().and_then(|i| i.manga).unwrap_or(false),
            |d| d == Direccion::DerechaAIzquierda,
        )
    }

    fn celda(
        &mut self,
        i: usize,
        cosa: Cosa,
        p: &Plano,
        siguiente: Option<Clave>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let t = tema(cx);
        let d = self.datos(cosa, siguiente)?;
        let (x, y) = p.celda(i);
        let (ancho, alto) = (p.rejilla.ancho, p.rejilla.alto_portada());
        let v = &d.portada;
        let manga = self.manga(v);
        let rota = matches!(v.portada, Portada::Rota(_));
        let img = if rota {
            None
        } else {
            let px_ancho = (ancho * w.scale_factor()).ceil() as u32;
            self.portadas.update(cx, |p, cx| p.obtener(v.clave, px_ancho, cx))
        };
        let volando = self.en_vuelo == Some(v.clave) && img.is_some();
        let elegida = self.con_teclado && self.elegida == Some(i) && self.foco.is_focused(w);
        let color = match &v.portada {
            Portada::Lista { color: [r, g, b], .. } => gpui_kit::rgb(u32::from_be_bytes([0, *r, *g, *b])).into(),
            _ => t.sobre,
        };
        let cubierta = cubierta(
            Cubierta {
                img,
                color,
                manga,
                pulsada: self.pulsada == Some(cosa),
                aro: if elegida || d.siguiente { Some(t.acento_texto) } else { None },
                volando,
                guardar: Some((self.huecos.clone(), cosa)),
            },
            t,
            cx.reduce_motion(),
        );
        let grupo: SharedString = format!("celda-{i}").into();
        let largo = d.titulo.chars().count() as f32 * 6.6 > ancho;
        let nombre: SharedString = d.titulo.clone().into();
        Some(
            div()
                .id(("celda", i))
                .test_support()
                .role(gpui_kit::accesskit::Role::Button)
                .aria_label(SharedString::from(format!("{} · {}", d.titulo, d.pie)))
                .group(grupo.clone())
                .absolute()
                .left(px(x))
                .top(px(y))
                .w(px(ancho))
                .cursor_pointer()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |yo, _, _, cx| {
                        yo.pulsada = Some(cosa);
                        yo.con_teclado = false;
                        yo.elegida = Some(i);
                        cx.notify();
                    }),
                )
                .on_mouse_down(
                    MouseButton::Right,
                    cx.listener(move |yo, e: &gpui_kit::MouseDownEvent, w, cx| {
                        yo.abrir_menu(e.position, cosa, w, cx);
                    }),
                )
                .on_click(cx.listener(move |yo, _, _, cx| yo.activar(cosa, cx)))
                .child(
                    div()
                        .relative()
                        .h(px(alto))
                        .child(cubierta)
                        .child(
                            // Un velo de luz al pasar por encima: basta para saber qué se va a abrir.
                            div()
                                .absolute()
                                .inset_0()
                                .rounded(RADIO_PORTADA)
                                .group_hover(grupo, |s| s.bg(gpui_kit::white().opacity(0.07))),
                        )
                        .when(rota, |x| {
                            x.child(
                                div()
                                    .absolute()
                                    .inset_0()
                                    .p(E3)
                                    .flex()
                                    .flex_col()
                                    .items_center()
                                    .justify_center()
                                    .gap(E2)
                                    .text_center()
                                    .letra(diseno::LEYENDA)
                                    .text_color(t.texto_3)
                                    .child(icono("roto", px(24.)).text_color(t.texto_3))
                                    .child(textos::volumen_roto()),
                            )
                        })
                        .when_some(d.progreso.filter(|_| !volando), |x, f| {
                            x.child(
                                div()
                                    .absolute()
                                    .left(px(6.))
                                    .right(px(6.))
                                    .bottom(px(6.))
                                    .h(px(4.))
                                    .rounded_full()
                                    .bg(gpui_kit::black().opacity(0.55))
                                    .child(div().h_full().w(gpui_kit::relative(f)).rounded_full().bg(t.acento)),
                            )
                        }),
                )
                .child(
                    div().pt(px(10.)).letra(diseno::CUERPO).text_color(t.texto).flex().gap(E1).child(
                        div()
                            .id(("titulo", i))
                            .min_w_0()
                            .truncate()
                            .child(nombre.clone())
                            .when(largo, |x| x.tooltip(pista(nombre, None))),
                    ),
                )
                .child(
                    div()
                        .pt(px(2.))
                        .h(px(16.))
                        .flex()
                        .items_center()
                        .gap(E1)
                        .letra(diseno::LEYENDA)
                        .font_features(diseno::cifras())
                        .text_color(t.texto_3)
                        .when(d.leido, |x| x.child(icono("visto", px(12.)).text_color(t.texto_3)))
                        .when(d.favorita, |x| x.child(icono("corazon-lleno", px(12.)).text_color(t.acento_texto)))
                        .when(v.descargado, |x| x.child(icono("descarga", px(12.)).text_color(t.texto_3)))
                        .child(div().truncate().child(match self.descargas.get(&v.clave) {
                            Some(p) => textos::descargando(*p),
                            None => d.pie,
                        })),
                )
                .into_any_element(),
        )
    }

    fn cabecera(&self, w: &Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let t = tema(cx);
        let en_serie = self.serie.is_some();
        let orden = self.orden;
        let yo = cx.entity();
        barra("arriba", w)
            .when(en_serie, |b| {
                b.child(en_barra(
                    boton_icono("atras", "volver", textos::biblioteca(), Some("Esc"), false, cx)
                        .on_click(cx.listener(|yo, _, _, cx| yo.abrir_serie(None, cx))),
                ))
                .child(div().letra(diseno::CUERPO).text_color(t.texto_2).child(textos::biblioteca()))
            })
            .when(!en_serie, |b| {
                b.child(
                    caja_texto(&self.busqueda, cx)
                        .id("buscar")
                        .test_support()
                        .occlude()
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .w(px(260.))
                        .h(diseno::ALTO_CONTROL)
                        .pl(E2)
                        .gap(E2)
                        .child(icono("buscar", px(16.)).text_color(t.texto_3).ml(px(-2.)))
                        .flex_row_reverse(),
                )
            })
            .child(div().flex_1())
            .children(self.estado_red(cx))
            .child(en_barra(
                Slider::new(&self.tamano).accessibility_label(textos::tamano_portadas()).w(px(92.)).child(
                    SliderTrack::new(&self.tamano)
                        .w_full()
                        .h(px(24.))
                        .relative()
                        .flex()
                        .items_center()
                        .child(div().absolute().left_0().right_0().top(px(10.5)).h(px(3.)).rounded_full().bg(t.presion))
                        .child(SliderIndicator::new(&self.tamano).absolute().size_full())
                        .child(
                            SliderThumb::new(&self.tamano)
                                .absolute()
                                .top(px(6.))
                                .left(gpui_kit::relative(
                                    (self.ancho_deseado - PORTADA_MIN) / (PORTADA_MAX - PORTADA_MIN),
                                ))
                                .ml(px(-6.))
                                .size(px(12.))
                                .rounded_full()
                                .bg(t.texto_2),
                        ),
                ),
            ))
            .when(!en_serie, |b| {
                b.child(
                    Popover::new("orden")
                        .anchor(gpui_kit::Anchor::TopRight)
                        .offset(E2)
                        .trigger(
                            boton("ordenar", nombre_orden(orden), Peso::Discreto, cx)
                                .child(icono("abajo", px(14.)).text_color(t.texto_3)),
                        )
                        .content(move |_, _, cx| {
                            let t = tema(cx);
                            let mut m = flotante("menu-orden", t).w(px(200.)).child(
                                div()
                                    .px(E2)
                                    .py(E1)
                                    .letra(diseno::LEYENDA)
                                    .text_color(t.texto_3)
                                    .child(textos::ordenar_por()),
                            );
                            for o in [Orden::Nombre, Orden::Incorporacion, Orden::UltimaLectura] {
                                let yo = yo.clone();
                                m = m.child(
                                    opcion(("orden", o as usize), nombre_orden(o), None, o == orden, cx).on_click(
                                        cx.listener(move |menu, _, w, cx| {
                                            yo.update(cx, |yo: &mut Self, cx| {
                                                yo.orden = o;
                                                yo.motor.cambiar_ajustes(|a| a.orden = o);
                                                yo.rehacer();
                                                cx.notify();
                                            });
                                            menu.dismiss(w, cx);
                                        }),
                                    ),
                                );
                            }
                            m
                        }),
                )
            })
            .child(en_barra(
                boton_icono(
                    "ajustes",
                    "ajustes",
                    textos::ajustes(),
                    Some(if cfg!(target_os = "macos") { "⌘," } else { "Ctrl+," }),
                    false,
                    cx,
                )
                .on_click(cx.listener(|_, _, _, cx| cx.emit(Pide::Ajustes))),
            ))
            .children(botones_ventana(w, cx))
    }

    /// Una línea discreta, y solo si el problema dura.
    fn estado_red(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let t = tema(cx);
        let (f, desde) = self.conexion.values().min_by_key(|(_, d)| *d)?;
        if desde.elapsed() < TARDE {
            let falta = TARDE - desde.elapsed();
            cx.spawn(async move |yo, cx| {
                cx.background_executor().timer(falta).await;
                let _ = yo.update(cx, |_, cx| cx.notify());
            })
            .detach();
            return None;
        }
        let (titulo, detalle) = textos::explicar(f);
        Some(
            div()
                .id("estado-red")
                .flex()
                .items_center()
                .gap(px(6.))
                .letra(diseno::LEYENDA)
                .text_color(t.texto_2)
                .child(div().size(px(6.)).rounded_full().bg(t.error))
                .child(titulo)
                .tooltip(pista(detalle, None))
                .into_any_element(),
        )
    }

    fn cabecera_serie(&mut self, s: &Serie, ancho: f32, w: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let t = tema(cx);
        let cara = self.datos(Cosa::Serie(s.id), None);
        let img = cara.as_ref().and_then(|d| {
            let k = d.portada.clave;
            self.portadas.update(cx, |p, cx| p.obtener(k, (160. * w.scale_factor()) as u32, cx))
        });
        let color = match cara.as_ref().map(|d| &d.portada.portada) {
            Some(Portada::Lista { color: [r, g, b], .. }) => gpui_kit::rgb(u32::from_be_bytes([0, *r, *g, *b])).into(),
            _ => t.sobre,
        };
        let manga = cara.as_ref().is_some_and(|d| self.manga(&d.portada));
        let sig = s.siguiente.and_then(|k| self.catalogo.volumenes.get(&k).cloned());
        let empezada = s.estado() == EstadoLectura::EnCurso;
        let (id, fav) = (s.id, s.de.favorita);
        let primero = s.volumenes.first().copied();
        div()
            .absolute()
            .top(px(8.))
            .left(px(MARGEN))
            .w(px(ancho - 2. * MARGEN))
            .h(px(240.))
            .flex()
            .gap(E6)
            .child(div().w(px(160.)).h(px(240.)).flex_none().child(cubierta(
                Cubierta { img, color, manga, pulsada: false, aro: None, volando: false, guardar: None },
                t,
                cx.reduce_motion(),
            )))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .justify_end()
                    .gap(E2)
                    .pb(E1)
                    .child(div().letra(diseno::TITULO).semi().text_color(t.texto).line_clamp(3).child(s.titulo.clone()))
                    .child(
                        div()
                            .letra(diseno::CUERPO)
                            .font_features(diseno::cifras())
                            .text_color(t.texto_2)
                            .child(textos::leidos(s.leidos, s.volumenes.len())),
                    )
                    .child(
                        div()
                            .pt(E2)
                            .flex()
                            .items_center()
                            .gap(E2)
                            .child(match sig {
                                Some(v) => boton(
                                    "leer",
                                    textos::seguir_con(&recortado(&textos::etiqueta(&v.etiqueta())), empezada),
                                    Peso::Principal,
                                    cx,
                                )
                                .on_click(cx.listener(move |yo, _, _, cx| yo.activar(Cosa::Volumen(v.clave), cx))),
                                None => boton("leer", textos::releer(), Peso::Normal, cx).on_click(cx.listener(
                                    move |yo, _, _, cx| {
                                        if let Some(k) = primero {
                                            yo.activar(Cosa::Volumen(k), cx);
                                        }
                                    },
                                )),
                            })
                            .child(
                                boton_icono(
                                    "favorita",
                                    if fav { "corazon-lleno" } else { "corazon" },
                                    if fav { textos::de_favoritos() } else { textos::a_favoritos() },
                                    None,
                                    fav,
                                    cx,
                                )
                                .on_click(
                                    cx.listener(move |yo, _, _, _| yo.motor.cambiar_serie(id, |s| s.favorita = !fav)),
                                ),
                            )
                            .child(boton_icono("mas", "mas", textos::mas(), None, false, cx).on_click(cx.listener(
                                move |yo, e: &gpui_kit::ClickEvent, w, cx| {
                                    yo.abrir_menu(e.position(), Cosa::Serie(id), w, cx)
                                },
                            ))),
                    ),
            )
            .into_any_element()
    }

    fn pintar_menu(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let (en, cosa, foco) = self.menu.clone()?;
        let t = tema(cx);
        let c = &self.catalogo;
        let (vols, serie) = match cosa {
            Cosa::Volumen(v) => (vec![v], c.serie_del_volumen(v)?.clone()),
            Cosa::Serie(s) => (c.serie(s)?.volumenes.clone(), c.serie(s)?.clone()),
        };
        let todos: Vec<&Arc<Volumen>> = vols.iter().filter_map(|v| c.volumenes.get(v)).collect();
        let leidos = todos.iter().all(|v| c.progreso_de(v).leido);
        let algo = todos.iter().any(|v| c.progreso_de(v) != Progreso::default());
        let descargados = todos.iter().all(|v| v.descargado);
        let mut m = flotante("menu", t).w(px(270.)).track_focus(&foco).key_context("Menu");
        let mut poner =
            |id: &'static str, dibujo, texto: &'static str, f: Box<dyn Fn(&mut Self)>, cx: &mut Context<Self>| {
                m = std::mem::replace(&mut m, div().id("x")).child(
                    opcion(id, texto, Some(dibujo), false, cx).on_click(cx.listener(move |yo, _, w, cx| {
                        f(yo);
                        yo.menu = None;
                        yo.foco.focus(w, cx);
                        cx.notify();
                    })),
                );
            };
        let k = vols.clone();
        if !leidos {
            poner("m-leido", "visto", textos::marcar_leido(), Box::new(move |yo| yo.motor.marcar_leido(&k, true)), cx);
        }
        let k = vols.clone();
        if algo {
            poner(
                "m-no",
                "volver",
                textos::marcar_sin_leer(),
                Box::new(move |yo| yo.motor.marcar_leido(&k, false)),
                cx,
            );
        }
        let (id, fav) = (serie.id, serie.de.favorita);
        poner(
            "m-fav",
            if fav { "corazon-lleno" } else { "corazon" },
            if fav { textos::de_favoritos() } else { textos::a_favoritos() },
            Box::new(move |yo| yo.motor.cambiar_serie(id, |s| s.favorita = !fav)),
            cx,
        );
        let k: Vec<Clave> = todos.iter().filter(|v| v.descargado == descargados).map(|v| v.clave).collect();
        poner(
            "m-descarga",
            "descarga",
            if descargados { textos::quitar_descarga() } else { textos::descargar() },
            Box::new(move |yo| {
                for x in &k {
                    if descargados { yo.motor.quitar_descarga(*x) } else { yo.motor.descargar(*x) }
                }
            }),
            cx,
        );
        let m = m.on_key_down(cx.listener(|yo, e: &gpui_kit::KeyDownEvent, w, cx| match e.keystroke.key.as_str() {
            "down" => w.focus_next(cx),
            "up" => w.focus_prev(cx),
            "escape" => {
                yo.menu = None;
                yo.foco.focus(w, cx);
                cx.stop_propagation();
                cx.notify();
            }
            _ => {}
        }));
        Some(
            deferred(anchored().position(en).snap_to_window_with_margin(E2).child(m.on_mouse_down_out(cx.listener(
                |yo, _, _, cx| {
                    yo.menu = None;
                    cx.notify();
                },
            ))))
            .with_priority(2)
            .into_any_element(),
        )
    }

    fn vacio(&self, cx: &mut Context<Self>) -> AnyElement {
        let t = tema(cx);
        let hay = !self.catalogo.series.is_empty();
        let m = if hay {
            mensaje(
                "buscar",
                textos::nada_coincide(),
                if self.consulta.is_empty() {
                    textos::ninguna_con_filtro().to_owned()
                } else {
                    textos::sin_resultados(&recortado(&self.consulta))
                },
                vec![
                    boton("quitar-filtros", textos::quitar_filtros(), Peso::Normal, cx)
                        .on_click(cx.listener(|yo, _, w, cx| {
                            yo.filtro = Filtro::Todo;
                            yo.buscar("", w, cx);
                        }))
                        .into_any_element(),
                ],
                t,
            )
        } else if let Some((f, _)) = self.conexion.values().next().filter(|_| self.escaneando.is_empty()) {
            let (titulo, detalle) = textos::explicar(f);
            mensaje(
                "servidor",
                titulo,
                detalle,
                vec![
                    boton("abrir-ajustes", textos::ajustes(), Peso::Normal, cx)
                        .on_click(cx.listener(|_, _, _, cx| cx.emit(Pide::Ajustes)))
                        .into_any_element(),
                    boton("reintentar", textos::reintentar(), Peso::Principal, cx)
                        .on_click(cx.listener(|yo, _, _, _| yo.motor.escanear(None, true)))
                        .into_any_element(),
                ],
                t,
            )
        } else {
            mensaje(
                "carpeta",
                textos::vacia(),
                textos::vacia_detalle(),
                vec![
                    boton("otra-carpeta", textos::otra_carpeta(), Peso::Principal, cx)
                        .on_click(cx.listener(|_, _, _, cx| cx.emit(Pide::OtraCarpeta)))
                        .into_any_element(),
                ],
                t,
            )
        };
        div().size_full().flex().items_center().justify_center().pb(diseno::E12).child(m).into_any_element()
    }

    /// Primera vez, aún sin nada: los huecos ya tienen el tamaño de las portadas que vendrán.
    fn esperando(&self, p: &Plano, alto: f32, cx: &mut Context<Self>) -> AnyElement {
        let t = tema(cx);
        let r = p.rejilla;
        let filas = (alto / r.alto_fila()).ceil() as usize;
        div()
            .size_full()
            .relative()
            .overflow_hidden()
            .child(
                div()
                    .absolute()
                    .left(px(MARGEN))
                    .top(px(20.))
                    .letra(diseno::CUERPO)
                    .text_color(t.texto_2)
                    .child(textos::mirando()),
            )
            .children((0..filas * r.columnas).map(|i| {
                // A la misma altura que tendrán cuando lleguen, con los filtros ya puestos.
                let y = 60. + (i / r.columnas) as f32 * r.alto_fila();
                div()
                    .absolute()
                    .left(px(r.x(i % r.columnas)))
                    .top(px(y))
                    .w(px(r.ancho))
                    .h(px(r.alto_portada()))
                    .rounded(RADIO_PORTADA)
                    .bg(t.sobre)
            }))
            .into_any_element()
    }
}

struct Datos {
    portada: Arc<Volumen>,
    titulo: String,
    pie: String,
    leido: bool,
    progreso: Option<f32>,
    favorita: bool,
    siguiente: bool,
}

type Huecos = Rc<RefCell<HashMap<Cosa, Bounds<Pixels>>>>;

struct Cubierta {
    img: Option<(Textura, Option<Instant>)>,
    color: gpui_kit::Hsla,
    manga: bool,
    pulsada: bool,
    aro: Option<gpui_kit::Hsla>,
    volando: bool,
    guardar: Option<(Huecos, Cosa)>,
}

/// La portada en su hueco: color dominante, imagen y un borde fino.
fn cubierta(c: Cubierta, t: Tema, reducido: bool) -> impl IntoElement {
    let llegada = c
        .img
        .as_ref()
        .and_then(|(_, x)| *x)
        .map_or(1., |x| (x.elapsed().as_secs_f32() / FUNDIDO.as_secs_f32()).min(1.));
    let encoge = if c.pulsada && !reducido { 0.02 } else { 0. };
    let marco = move |b: Bounds<Pixels>| b.dilate(-(b.size.width * encoge / 2.));
    let esq = Corners::all(RADIO_PORTADA);
    let (color, volando, aro, manga) = (c.color, c.volando, c.aro, c.manga);
    let borde = t.borde;
    let guardar = c.guardar;
    let img = c.img.map(|x| x.0);
    div()
        .relative()
        .size_full()
        .child(
            canvas(
                move |b, _, _| {
                    if let Some((h, k)) = guardar {
                        h.borrow_mut().insert(k, b);
                    }
                },
                move |b, (), w, _| {
                    // Mientras la portada vuela, su sitio queda vacío: es la misma, no una copia.
                    let c = if volando { t.sobre } else { color };
                    w.paint_quad(fill(marco(b), c).corner_radii(esq));
                },
            )
            .absolute()
            .size_full(),
        )
        .when_some(img.filter(|_| !volando), |x, img| {
            x.child(
                div().absolute().inset_0().opacity(llegada).child(
                    canvas(
                        |_, _, _| (),
                        move |b, (), w, _| {
                            let b = marco(b);
                            img.pintar(b, cubrir(b, img.ancho, img.alto, manga), esq, w);
                            if llegada < 1. {
                                w.request_animation_frame();
                            }
                        },
                    )
                    .size_full(),
                ),
            )
        })
        .child(
            canvas(
                |_, _, _| (),
                move |b, (), w, _| {
                    let b = marco(b);
                    w.paint_quad(outline(b, borde, gpui_kit::BorderStyle::Solid).corner_radii(esq));
                    if let Some(a) = aro {
                        w.paint_quad(
                            outline(b.dilate(px(4.)), a, gpui_kit::BorderStyle::Solid)
                                .border_widths(px(2.))
                                .corner_radii(Corners::all(px(7.))),
                        );
                    }
                },
            )
            .absolute()
            .size_full(),
        )
}

fn nombre_orden(o: Orden) -> &'static str {
    match o {
        Orden::Nombre => textos::por_nombre(),
        Orden::Incorporacion => textos::por_incorporacion(),
        Orden::UltimaLectura => textos::por_lectura(),
    }
}

/// Para botones: los nombres de archivo pueden ser larguísimos.
fn recortado(s: &str) -> String {
    if s.chars().count() <= 40 {
        s.to_owned()
    } else {
        s.chars().take(38).collect::<String>().trim_end().to_owned() + "…"
    }
}

impl Render for Biblioteca {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = tema(cx);
        let vp = w.viewport_size();
        let (ancho, alto) = (f32::from(vp.width), f32::from(vp.height - ALTO_BARRA));
        let p = self.plano(ancho);
        let serie = self.serie.and_then(|s| self.catalogo.serie(s).cloned());
        let filtros = serie.is_none() && !self.catalogo.series.is_empty();
        let alto = alto - if filtros { 44. } else { 0. };

        let cuerpo = if p.n == 0 && serie.is_none() {
            if self.catalogo.series.is_empty() && !self.escaneando.is_empty() {
                self.esperando(&p, alto, cx)
            } else {
                self.vacio(cx)
            }
        } else {
            let rollo = self.rollo().clone();
            let y = -f32::from(rollo.offset().y);
            self.huecos.borrow_mut().clear();
            let sig = serie.as_ref().and_then(|s| s.siguiente);
            let mut hijos: Vec<AnyElement> = Vec::new();
            if let Some(s) = &serie
                && y < CABECERA_SERIE
            {
                hijos.push(self.cabecera_serie(s, ancho, w, cx));
            }
            let titulo = |texto: &'static str, y: f32| {
                div()
                    .absolute()
                    .left(px(MARGEN))
                    .top(px(y - TITULO_SECCION))
                    .letra(diseno::DESTACADO)
                    .semi()
                    .text_color(t.texto)
                    .child(texto)
                    .into_any_element()
            };
            if p.seguir > 0 {
                hijos.push(titulo(textos::seguir_leyendo(), p.y_seguir));
                hijos.push(titulo(textos::biblioteca(), p.y_cuadricula));
            }
            for i in p.visibles(y, alto) {
                if let Some(c) = self.cosa(&p, i) {
                    hijos.extend(self.celda(i, c, &p, sig, w, cx));
                }
            }
            div()
                .size_full()
                .relative()
                .child(
                    div()
                        .id(if serie.is_some() { "rollo-serie" } else { "rollo" })
                        .size_full()
                        .overflow_y_scroll()
                        .track_scroll(&rollo)
                        .child(div().relative().w_full().h(px(p.alto)).children(hijos)),
                )
                .child(div().absolute().top_0().right_0().bottom_0().w(px(12.)).child(Scrollbar::vertical(&rollo)))
                .into_any_element()
        };
        self.portadas.update(cx, |p, cx| p.fin_de_cuadro(w, cx));

        let filtro = self.filtro;
        let yo = cx.entity();
        let total = self.lista.len();
        div()
            .id("biblioteca")
            .size_full()
            .flex()
            .flex_col()
            .bg(t.fondo)
            .text_color(t.texto)
            .on_action(cx.listener(|yo, _: &a::Atajos, _, cx| {
                yo.atajos = !yo.atajos;
                cx.notify();
            }))
            .on_action(cx.listener(|yo, _: &a::IrABuscar, w, cx| {
                if yo.serie.is_some() {
                    yo.abrir_serie(None, cx);
                }
                yo.busqueda.update(cx, |s, cx| s.focus(w, cx));
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|yo, _, _, cx| {
                    if yo.pulsada.take().is_some() {
                        cx.notify();
                    }
                }),
            )
            .child(self.cabecera(w, cx))
            .when(filtros, |x| {
                x.child(
                    div()
                        .h(px(44.))
                        .flex_none()
                        .px(px(MARGEN - 2.))
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(segmentos(
                            "filtro",
                            &[
                                (Filtro::Todo, textos::todo().into()),
                                (Filtro::SinLeer, textos::sin_leer().into()),
                                (Filtro::EnCurso, textos::en_curso().into()),
                                (Filtro::Leido, textos::leido().into()),
                                (Filtro::Favoritos, textos::favoritos().into()),
                            ],
                            filtro,
                            cx,
                            move |f, _, cx| yo.update(cx, |yo, cx| yo.filtrar(f, cx)),
                        ))
                        .child(
                            div()
                                .letra(diseno::LEYENDA)
                                .font_features(diseno::cifras())
                                .text_color(t.texto_3)
                                .child(textos::series(total)),
                        ),
                )
            })
            .child(
                div()
                    .id("cuerpo")
                    .key_context("Rejilla")
                    .track_focus(&self.foco)
                    .flex_1()
                    .min_h_0()
                    .on_action(cx.listener(|yo, _: &a::Izquierda, w, cx| yo.mover_foco(-1, 0, w, cx)))
                    .on_action(cx.listener(|yo, _: &a::Derecha, w, cx| yo.mover_foco(1, 0, w, cx)))
                    .on_action(cx.listener(|yo, _: &a::Arriba, w, cx| yo.mover_foco(0, -1, w, cx)))
                    .on_action(cx.listener(|yo, _: &a::Abajo, w, cx| yo.mover_foco(0, 1, w, cx)))
                    .on_action(cx.listener(|yo, _: &a::Inicio, w, cx| {
                        let p = yo.plano(f32::from(w.viewport_size().width));
                        yo.enfocar(0, &p, cx);
                    }))
                    .on_action(cx.listener(|yo, _: &a::Final, w, cx| {
                        let p = yo.plano(f32::from(w.viewport_size().width));
                        yo.enfocar((p.seguir + p.n).saturating_sub(1), &p, cx);
                    }))
                    .on_action(cx.listener(|yo, _: &a::Abrir, w, cx| {
                        // Con el foco en un botón de dentro, Intro y Espacio son suyos.
                        if !yo.foco.is_focused(w) {
                            return cx.propagate();
                        }
                        let p = yo.plano(f32::from(w.viewport_size().width));
                        if let Some(c) = yo.elegida.and_then(|i| yo.cosa(&p, i)) {
                            yo.activar(c, cx);
                        }
                    }))
                    .on_action(cx.listener(|yo, _: &a::Menu, w, cx| {
                        let p = yo.plano(f32::from(w.viewport_size().width));
                        if let Some(c) = yo.elegida.and_then(|i| yo.cosa(&p, i)) {
                            let en = yo.huecos.borrow().get(&c).map_or_else(Point::default, |b| b.center());
                            yo.abrir_menu(en, c, w, cx);
                        }
                    }))
                    .child(cuerpo),
            )
            .children(self.pintar_menu(cx))
            .when(self.atajos, |x| {
                x.child(crate::lector::hoja_atajos(cx).on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|yo, _, _, cx| {
                        yo.atajos = false;
                        cx.notify();
                    }),
                ))
            })
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn plano(seguir: usize, n: usize) -> Plano {
        let rejilla = Rejilla { columnas: 5, ancho: 160. };
        Plano { rejilla, seguir, y_seguir: 40., y_cuadricula: 500., n, alto: 0. }
    }

    #[test]
    fn la_rejilla_llega_justa_a_los_margenes() {
        for total in [400., 700., 1280., 2560.] {
            for deseado in [PORTADA_MIN, 168., PORTADA_MAX] {
                let r = Rejilla::nueva(total, deseado);
                let fin = r.x(r.columnas - 1) + r.ancho;
                assert!((fin - (total - MARGEN)).abs() < 0.1, "{total} {deseado}: {fin}");
                assert!(r.ancho >= deseado.min(total - 2. * MARGEN) - 0.1);
            }
        }
    }

    #[test]
    fn el_foco_se_mueve_entre_secciones() {
        let p = plano(3, 12);
        assert_eq!(p.mover(0, 1, 0), 1);
        assert_eq!(p.mover(1, 0, 1), 3 + 1, "baja de «Seguir leyendo» a la misma columna");
        assert_eq!(p.mover(4, 0, -1), 1);
        assert_eq!(p.mover(3 + 4, 0, -1), 2, "la fila de arriba es más corta");
        assert_eq!(p.mover(3 + 9, 0, 1), 3 + 11, "la última fila está incompleta");
        assert_eq!(p.mover(3 + 11, 0, 1), 3 + 11);
        assert_eq!(p.mover(14, 1, 0), 14);
        assert_eq!(plano(0, 0).mover(0, 1, 0), 0);
    }

    #[test]
    fn solo_se_construye_lo_que_se_ve() {
        let p = plano(3, 5000);
        let v = p.visibles(100_000., 900.);
        assert!(v.len() <= 7 * 5, "{}", v.len());
        assert!(v.windows(2).all(|w| w[1] == w[0] + 1));
        let y = p.celda(v[5]).1;
        assert!((99_000. ..102_000.).contains(&y));
    }
}
