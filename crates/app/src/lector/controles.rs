//! Lo que rodea a la página: barras, menús, miniaturas, final de volumen y hoja de atajos.
//! Aparece al mover el ratón y se va solo.
use super::{Lector, Salida, paginas::Mini};
use crate::{
    componentes::{
        ConLetra, Peso, barra, boton, boton_icono, botones_ventana, en_barra, flotante, interruptor, opcion, segmentos,
        separador, sombra,
    },
    diseno::{self, CALMA, E1, E2, E3, E4, E6, E8, ENTRAR, SALIR, curva_salida, tema},
    iconos::icono,
    sistema, textos,
    texturas::cubrir,
};
use gpui_kit::{
    AnyElement, App, AppContext, Bounds, Context, Corners, Div, InteractiveElement, IntoElement, MouseButton,
    ParentElement, Pixels, Point, ScrollDelta, StatefulInteractiveElement, Styled, Task, Window,
    base::{
        Button, Popover,
        slider::{Slider, SliderIndicator, SliderThumb, SliderTrack},
    },
    canvas, div, fill, point,
    prelude::FluentBuilder,
    px, size,
};
use solapa_nucleo::{
    ajustes::FondoLector,
    fallo::Fallo,
    lectura::{Ajuste, Direccion, Modo},
};
use std::time::Instant;

pub const ALTO_MINI: f32 = 96.;
const PASO_MINI: f32 = 72.;

#[derive(Default)]
pub struct Controles {
    visible: bool,
    opacidad: f32,
    /// Desde dónde y cuándo empezó el fundido actual.
    fundido: Option<(f32, Instant)>,
    calma: Option<Task<()>>,
    raton: Option<Point<Pixels>>,
    /// No se esconden solos (pruebas y capturas).
    fijos: bool,
    /// Hay un menú abierto: la barra no puede irse y llevárselo.
    menu: bool,
    atajos: bool,
    minis: bool,
    /// Miniatura en el centro de la tira; se mueve con la rueda.
    centro: Option<f32>,
    pub aviso: Option<Fallo>,
}

impl Controles {
    pub fn a_la_vista(&self) -> bool {
        self.visible || self.opacidad > 0.
    }

    fn poner(&mut self, si: bool) {
        if self.visible != si {
            self.visible = si;
            self.fundido = Some((self.opacidad, Instant::now()));
        }
    }

    pub fn animar(&mut self, reducido: bool) -> bool {
        let Some((desde, cuando)) = self.fundido else { return false };
        let dura = if self.visible { ENTRAR } else { SALIR };
        let t = cuando.elapsed().as_secs_f32() / dura.as_secs_f32();
        let hasta = if self.visible { 1. } else { 0. };
        self.opacidad = desde + (hasta - desde) * if reducido { t.min(1.) } else { curva_salida(t) };
        if t >= 1. {
            self.opacidad = hasta;
            self.fundido = None;
        }
        self.fundido.is_some()
    }

    /// Cierra lo que haya encima de la página. `false` si no había nada.
    pub fn cerrar_panel(&mut self) -> bool {
        std::mem::take(&mut self.atajos)
    }
}

impl Lector {
    pub(super) fn despertar_controles(&mut self, p: Point<Pixels>, cx: &mut Context<Self>) {
        // Al abrir, el ratón está quieto encima de la portada: eso no cuenta como moverlo.
        let antes = self.controles.raton;
        if self.vuelo.is_some() || antes.is_none() {
            self.controles.raton = Some(p);
            return;
        }
        // La referencia solo cambia al superar el umbral: moverlo muy despacio también cuenta.
        if antes.is_some_and(|a| (a.x - p.x).abs() + (a.y - p.y).abs() < px(3.)) {
            return;
        }
        self.controles.raton = Some(p);
        self.mostrar_un_rato(cx);
    }

    fn mostrar_un_rato(&mut self, cx: &mut Context<Self>) {
        self.controles.poner(true);
        let ventana = self.ventana;
        self.controles.calma = Some(cx.spawn(async move |yo, cx| {
            loop {
                cx.background_executor().timer(CALMA).await;
                // Con el puntero sobre una barra se sigue esperando: se va a pulsar algo.
                let raton = cx.update_window(ventana, |_, w, _| w.mouse_position()).ok();
                let seguir = yo.update(cx, |yo: &mut Self, cx| {
                    let encima = raton.is_some_and(|p| yo.sobre_barras(p));
                    if encima || yo.controles.fijos || yo.controles.menu || yo.controles.atajos || yo.fin {
                        return true;
                    }
                    yo.esconder_controles(cx);
                    false
                });
                if !matches!(seguir, Ok(true)) {
                    break;
                }
            }
        }));
        cx.notify();
    }

    fn sobre_barras(&self, p: Point<Pixels>) -> bool {
        let abajo = 48. + if self.controles.minis { ALTO_MINI + 34. } else { 0. };
        // Si el puntero salió de la ventana, no va a pulsar nada en ella.
        let dentro = p.x >= px(0.) && p.x <= px(self.caja.0) && p.y >= px(0.) && p.y <= px(self.caja.1);
        dentro && (p.y < diseno::ALTO_BARRA || p.y > px(self.caja.1 - abajo))
    }

    fn esconder_controles(&mut self, cx: &mut Context<Self>) {
        self.controles.poner(false);
        self.controles.calma = None;
        self.controles.centro = None;
        if self.vuelo.is_none() {
            sistema::ocultar_puntero();
        }
        cx.notify();
    }

    pub(super) fn alternar_controles(&mut self, cx: &mut Context<Self>) {
        if self.controles.visible { self.esconder_controles(cx) } else { self.mostrar_un_rato(cx) }
    }

    pub(super) fn alternar_miniaturas(&mut self, cx: &mut Context<Self>) {
        // Con la barra escondida, pedir las miniaturas es enseñarlas.
        self.controles.minis = !self.controles.minis || !self.controles.visible;
        self.controles.centro = None;
        self.mostrar_un_rato(cx);
    }

    pub(super) fn alternar_atajos(&mut self, cx: &mut Context<Self>) {
        self.controles.atajos = !self.controles.atajos;
        cx.notify();
    }

    pub fn atajos_abiertos(&self) -> bool {
        self.controles.atajos
    }

    /// Para las pruebas y las capturas.
    pub fn mostrar_controles(&mut self, miniaturas: bool, cx: &mut Context<Self>) {
        self.controles.minis = miniaturas;
        self.controles.visible = true;
        self.controles.opacidad = 1.;
        self.controles.fijos = true;
        cx.notify();
    }

    pub(super) fn pintar_controles(&mut self, w: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let mut v = Vec::new();
        let op = self.controles.opacidad;
        if op > 0. {
            v.push(self.arriba(w, cx).opacity(op).into_any_element());
            if self.total() > 0 {
                v.push(self.abajo(w, cx).opacity(op).into_any_element());
            }
        } else if !self.minis.is_empty() {
            self.podar_minis(&(0..0), cx);
        }
        if let Some(f) = self.controles.aviso.clone() {
            if self.todo_listo() {
                self.controles.aviso = None;
            } else {
                v.push(self.aviso(&f, cx));
            }
        }
        if self.controles.atajos {
            v.push(self.hoja_atajos(cx));
        }
        v
    }

    fn arriba(&mut self, w: &mut Window, cx: &mut Context<Self>) -> Div {
        let t = tema(cx);
        let modo = self.modo;
        let b_modo = |id, dibujo, nombre: &'static str, m: Modo, cx: &mut Context<Self>| {
            boton_icono(id, dibujo, nombre, Some("M"), modo == m, cx)
                .on_click(cx.listener(move |yo, _, _, cx| yo.poner_modo(m, cx)))
        };
        div().absolute().top_0().left_0().right_0().child(
            barra("lector-arriba", w)
                .occlude()
                .bg(t.superficie)
                .border_b_1()
                .border_color(t.borde)
                .child(en_barra(
                    boton_icono("lector-atras", "volver", textos::volver(), Some("Esc"), false, cx)
                        .on_click(cx.listener(|yo, _, _, cx| yo.cerrar(cx))),
                ))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .gap(E2)
                        .letra(diseno::CUERPO)
                        .child(div().truncate().semi().text_color(t.texto).child(self.titulo.clone()))
                        .child(div().min_w_0().truncate().text_color(t.texto_2).child(self.subtitulo.clone())),
                )
                .child(en_barra(b_modo("modo-unica", "unica", textos::modo_unica(), Modo::Unica, cx)))
                .child(en_barra(b_modo("modo-doble", "doble", textos::modo_doble(), Modo::Doble, cx)))
                .child(en_barra(b_modo("modo-tira", "tira", textos::modo_tira(), Modo::Tira, cx)))
                .child(div().w(px(1.)).h(px(18.)).mx(E1).bg(t.borde))
                .child(en_barra(self.menu_ajuste(cx)))
                .child(en_barra(self.menu_opciones(cx)))
                .child(en_barra(
                    boton_icono(
                        "lector-completa",
                        "completa",
                        textos::pantalla_completa(),
                        Some("F"),
                        w.is_fullscreen(),
                        cx,
                    )
                    .on_click(|_, w, _| w.toggle_fullscreen()),
                ))
                .children(botones_ventana(w, cx)),
        )
    }

    fn menu_ajuste(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let actual = self.ajuste;
        let yo = cx.entity();
        let dibujo = match actual {
            Ajuste::Pantalla => "pantalla",
            Ajuste::Ancho => "ancho",
            Ajuste::Alto => "alto",
            Ajuste::Original => "original",
        };
        Popover::new("menu-ajuste")
            .on_open_change(al_abrir(cx.entity()))
            .anchor(gpui_kit::Anchor::TopRight)
            .offset(E2)
            .trigger(boton_icono("lector-ajuste", dibujo, nombre_ajuste(actual), Some("A"), false, cx))
            .content(move |_, _, cx| {
                let t = tema(cx);
                let mut m = flotante("ajuste", t).w(px(230.));
                for a in [Ajuste::Pantalla, Ajuste::Ancho, Ajuste::Alto, Ajuste::Original] {
                    let yo = yo.clone();
                    m = m.child(opcion(("ajuste", a as usize), nombre_ajuste(a), None, a == actual, cx).on_click(
                        cx.listener(move |menu, _, w, cx| {
                            yo.update(cx, |yo, cx| yo.poner_ajuste(a, cx));
                            menu.dismiss(w, cx);
                        }),
                    ));
                }
                m
            })
    }

    fn menu_opciones(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let yo = cx.entity();
        let (dir, desplazar, recortar, fondo, brillo, doble) =
            (self.direccion, self.desplazar, self.recortar, self.fondo, self.brillo, self.modo == Modo::Doble);
        Popover::new("menu-opciones")
            .on_open_change(al_abrir(cx.entity()))
            .anchor(gpui_kit::Anchor::TopRight)
            .offset(E2)
            .trigger(boton_icono("lector-opciones", "opciones", textos::opciones(), None, false, cx))
            .content(move |_, _, cx| {
                let t = tema(cx);
                let titulo = |s: &'static str| div().letra(diseno::LEYENDA).semi().text_color(t.texto_3).child(s);
                let (y1, y2, y3, y4, y5) = (yo.clone(), yo.clone(), yo.clone(), yo.clone(), yo.clone());
                let mut fondos = div().flex().gap(E2);
                for (f, c, n) in [
                    (FondoLector::Oscuro, 0x121110, textos::f_oscuro()),
                    (FondoLector::Negro, 0x000000, textos::f_negro()),
                    (FondoLector::Gris, 0x4a4845, textos::f_gris()),
                    (FondoLector::Papel, 0xe9e4d8, textos::f_papel()),
                    (FondoLector::Blanco, 0xffffff, textos::f_blanco()),
                ] {
                    let y = y4.clone();
                    fondos = fondos.child(
                        Button::new(("fondo", f as usize))
                            .accessibility_label(n)
                            .selected(f == fondo)
                            .tooltip(crate::componentes::pista(n, None))
                            .size(px(28.))
                            .rounded_full()
                            .bg(gpui_kit::rgb(c))
                            .border_2()
                            .border_color(if f == fondo { t.acento_texto } else { t.borde })
                            .active(|s| s.opacity(0.7))
                            .on_click(move |_, _, cx| {
                                y.update(cx, |yo, cx| {
                                    yo.fondo = f;
                                    yo.motor.cambiar_ajustes(|a| a.fondo = f);
                                    cx.notify();
                                });
                            }),
                    );
                }
                flotante("opciones", t)
                    .w(px(330.))
                    .p(E4)
                    .flex()
                    .flex_col()
                    .gap(E2)
                    .child(titulo(textos::sentido()))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .child(opcion("sentido-id", textos::izq_der(), None, !dir.invertida(), cx).on_click(
                                move |_, _, cx| {
                                    y1.update(cx, |yo, cx| yo.poner_direccion(Direccion::IzquierdaADerecha, cx))
                                },
                            ))
                            .child(opcion("sentido-di", textos::der_izq(), None, dir.invertida(), cx).on_click(
                                move |_, _, cx| {
                                    y2.update(cx, |yo, cx| yo.poner_direccion(Direccion::DerechaAIzquierda, cx))
                                },
                            )),
                    )
                    .child(separador(t))
                    .when(doble, |d| {
                        d.child(interruptor("desplazar", textos::desplazar(), desplazar, cx, move |si, _, cx| {
                            y3.update(cx, |yo, cx| yo.poner_desplazar(si, cx));
                        }))
                    })
                    .child(interruptor("recortar", textos::recortar(), recortar, cx, move |si, _, cx| {
                        y5.update(cx, |yo, cx| yo.poner_recortar(si, cx));
                    }))
                    .child(separador(t))
                    .child(titulo(textos::fondo()))
                    .child(fondos)
                    .child(div().pt(E1).child(titulo(textos::brillo())))
                    .child({
                        let y = yo.clone();
                        let v = |p: u32| (p, format!("{p} %").into());
                        segmentos(
                            "brillo",
                            &[v(100), v(85), v(70), v(55), v(40)],
                            (brillo * 100.).round() as u32,
                            cx,
                            move |p, _, cx| {
                                y.update(cx, |yo, cx| {
                                    yo.brillo = p as f32 / 100.;
                                    yo.motor.cambiar_ajustes(|a| a.brillo = p as f32 / 100.);
                                    cx.notify();
                                });
                            },
                        )
                    })
            })
    }

    fn abajo(&mut self, w: &mut Window, cx: &mut Context<Self>) -> Div {
        let t = tema(cx);
        let total = self.total();
        let manga = self.direccion.invertida();
        let visibles = self.visibles();
        let (a, b) = (visibles.first().copied().unwrap_or(0), visibles.last().copied().unwrap_or(0));
        // La barra refleja la página; solo cambia por debajo si la persona la mueve.
        let max = total.saturating_sub(1).max(1) as f32;
        let valor = if manga { max - self.pagina as f32 } else { self.pagina as f32 };
        if self.barra.read(cx).max_value() != max || self.barra.read(cx).value().start() != valor {
            self.barra.update(cx, |s, cx| {
                s.set_max(max, w, cx);
                s.set_value(valor, w, cx);
            });
        }
        let ver = self.controles.minis;
        let texto = textos::pagina_de(a + 1, (b > a && self.modo != Modo::Tira).then_some(b + 1), total);
        let recorrido = self.direccion.en_barra(if total > 1 { self.pagina as f32 / max } else { 1. });
        div().absolute().bottom_0().left_0().right_0().child(
            div()
                .id("lector-abajo")
                .occlude()
                .bg(t.superficie)
                .border_t_1()
                .border_color(t.borde)
                .when(ver, |d| d.child(self.miniaturas(cx)))
                .child(
                    div()
                        .h(px(48.))
                        .px(E4)
                        .flex()
                        .items_center()
                        .gap(E4)
                        .when(manga, |d| d.flex_row_reverse())
                        .child(
                            div()
                                .w(px(112.))
                                .flex_none()
                                .letra(diseno::CUERPO)
                                .font_features(diseno::cifras())
                                .text_color(t.texto_2)
                                .when(manga, |d| d.text_right())
                                .child(texto),
                        )
                        .child(
                            Slider::new(&self.barra).accessibility_label(textos::progreso()).flex_1().child(
                                SliderTrack::new(&self.barra)
                                    .w_full()
                                    .h(px(24.))
                                    .relative()
                                    .flex()
                                    .items_center()
                                    .cursor_pointer()
                                    .child(
                                        // El tramo leído crece desde el lado por el que se empieza a leer.
                                        canvas(
                                            |_, _, _| (),
                                            move |b, (), w, _| {
                                                let r = |x: Pixels, an: Pixels| {
                                                    Bounds::new(point(x, b.center().y - px(1.5)), size(an, px(3.)))
                                                };
                                                let redondo = Corners::all(px(1.5));
                                                w.paint_quad(
                                                    fill(r(b.left(), b.size.width), t.presion).corner_radii(redondo),
                                                );
                                                let x = b.left() + b.size.width * recorrido;
                                                let leido =
                                                    if manga { r(x, b.right() - x) } else { r(b.left(), x - b.left()) };
                                                w.paint_quad(fill(leido, t.acento).corner_radii(redondo));
                                            },
                                        )
                                        .absolute()
                                        .size_full(),
                                    )
                                    .child(SliderIndicator::new(&self.barra).absolute().size_full())
                                    .child(
                                        SliderThumb::new(&self.barra)
                                            .absolute()
                                            .top(px(6.))
                                            .left(gpui_kit::relative(self.direccion.en_barra(self.pagina as f32 / max)))
                                            .ml(px(-6.))
                                            .size(px(12.))
                                            .rounded_full()
                                            .bg(t.acento)
                                            .border_2()
                                            .border_color(t.superficie),
                                    ),
                            ),
                        )
                        .child(
                            boton_icono("lector-minis", "minis", textos::miniaturas(), Some("T"), ver, cx)
                                .on_click(cx.listener(|yo, _, _, cx| yo.alternar_miniaturas(cx))),
                        ),
                ),
        )
    }

    fn miniaturas(&mut self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let t = tema(cx);
        let (total, manga) = (self.total(), self.direccion.invertida());
        let caben = (self.caja.0 / PASO_MINI).ceil();
        // Centradas en la página actual, sin dejar hueco en los extremos.
        let c = self.controles.centro.unwrap_or(self.pagina as f32);
        let borde = (caben / 2. - 0.5).max(0.);
        let c =
            if total as f32 <= caben { (total as f32 - 1.) / 2. } else { c.clamp(borde, total as f32 - 1. - borde) };
        let rango =
            ((c - caben / 2. - 1.).floor().max(0.) as usize)..((c + caben / 2. + 2.).ceil() as usize).min(total);
        self.podar_minis(&rango, cx);
        let visibles = self.visibles();
        let ancho = self.caja.0;
        let mut fila = div().id("miniaturas").h(px(ALTO_MINI + 34.)).relative().overflow_hidden().on_scroll(
            cx.listener(move |yo, e: &gpui_kit::ScrollEvent, _, cx| {
                cx.stop_propagation();
                let d = match e.delta {
                    ScrollDelta::Pixels(p) => f32::from(if p.x.abs() > p.y.abs() { p.x } else { p.y }) / PASO_MINI,
                    ScrollDelta::Lines(l) => (l.x + l.y) * 2.,
                };
                let d = if manga { -d } else { d };
                let ahora = yo.controles.centro.unwrap_or(yo.pagina as f32);
                yo.controles.centro = Some((ahora - d).clamp(0., total.saturating_sub(1) as f32));
                cx.notify();
            }),
        );
        for i in rango {
            let img = self.mini(i, cx);
            let rota = matches!(self.minis.get(&i), Some(Mini::Fallida));
            let x = ancho / 2. + (i as f32 - c) * if manga { -PASO_MINI } else { PASO_MINI } - (PASO_MINI - 8.) / 2.;
            let actual = visibles.contains(&i);
            let (tapa, aro) = (t.presion, if actual { t.acento_texto } else { t.borde });
            fila = fila.child(
                Button::new(("mini", i))
                    .accessibility_label(textos::pagina_de(i + 1, None, total))
                    .absolute()
                    .left(px(x))
                    .top(px(10.))
                    .w(px(PASO_MINI - 8.))
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(E1)
                    .active(|s| s.opacity(0.7))
                    .on_click(cx.listener(move |yo, _, _, cx| yo.ir_a(i, cx)))
                    .child(
                        canvas(
                            |_, _, _| (),
                            move |b, (), w, _| {
                                let esq = Corners::all(px(2.));
                                w.paint_quad(fill(b, tapa).corner_radii(esq));
                                if let Some(m) = &img {
                                    m.pintar(b, cubrir(b, m.ancho, m.alto, manga), esq, w);
                                }
                                let grosor = if actual { px(2.) } else { px(1.) };
                                w.paint_quad(
                                    gpui_kit::outline(b, aro, gpui_kit::BorderStyle::Solid)
                                        .border_widths(grosor)
                                        .corner_radii(esq),
                                );
                            },
                        )
                        .w_full()
                        .h(px(ALTO_MINI)),
                    )
                    .child(
                        div()
                            .letra(diseno::LEYENDA)
                            .font_features(diseno::cifras())
                            .text_color(if rota {
                                t.error
                            } else if actual {
                                t.acento_texto
                            } else {
                                t.texto_3
                            })
                            .child((i + 1).to_string()),
                    ),
            );
        }
        fila
    }

    pub(super) fn espera(&self, cx: &App) -> AnyElement {
        let t = tema(cx);
        let detalle = self
            .abierto
            .as_ref()
            .filter(|v| v.secuencial && v.disponibles() < v.total())
            .map(|v| format!("{} · {}", textos::preparando(), textos::pagina_de(v.disponibles(), None, v.total())));
        div()
            .absolute()
            .bottom(px(28.))
            .left_0()
            .right_0()
            .flex()
            .justify_center()
            .child(
                div()
                    .px(E3)
                    .py(px(6.))
                    .rounded_full()
                    .bg(t.superficie)
                    .border_1()
                    .border_color(t.borde)
                    .letra(diseno::LEYENDA)
                    .font_features(diseno::cifras())
                    .text_color(t.texto_2)
                    .child(detalle.unwrap_or_else(|| textos::preparando().to_owned())),
            )
            .into_any_element()
    }

    fn aviso(&self, f: &Fallo, cx: &App) -> AnyElement {
        let t = tema(cx);
        div()
            .absolute()
            .top(px(68.))
            .left_0()
            .right_0()
            .flex()
            .justify_center()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(E2)
                    .px(E3)
                    .py(E2)
                    .rounded(diseno::RADIO_PANEL)
                    .bg(t.elevada)
                    .border_1()
                    .border_color(t.borde)
                    .shadow(sombra())
                    .letra(diseno::CUERPO)
                    .child(icono("aviso", px(16.)).text_color(t.error))
                    .child(textos::explicar(f).0),
            )
            .into_any_element()
    }

    pub(super) fn pintar_fin(&mut self, w: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let t = tema(cx);
        let cat = self.motor.catalogo();
        let sig = self.siguiente_volumen().and_then(|k| cat.volumenes.get(&k).cloned());
        let manga = self.direccion.invertida();
        if std::mem::take(&mut self.enfocar_fin) {
            // Una sola vez: después, Tab es de la persona.
            let foco = self.foco_fin.clone();
            w.on_next_frame(move |w, cx| foco.focus(w, cx));
        }
        let mut tarjeta = div()
            .occlude()
            .w(px(420.))
            .p(E6)
            .rounded(px(14.))
            .bg(t.superficie)
            .border_1()
            .border_color(t.borde)
            .shadow(sombra())
            .flex()
            .gap(E6);
        if let Some(v) = sig {
            let img = self.portadas.update(cx, |p, cx| p.obtener(v.clave, (120. * self.densidad) as u32, cx));
            let k = v.clave;
            tarjeta = tarjeta
                .child(
                    canvas(
                        |_, _, _| (),
                        move |b, (), w, _| {
                            let esq = Corners::all(diseno::RADIO_PORTADA);
                            w.paint_quad(fill(b, t.presion).corner_radii(esq));
                            if let Some((x, _)) = &img {
                                x.pintar(b, cubrir(b, x.ancho, x.alto, manga), esq, w);
                            }
                        },
                    )
                    .w(px(120.))
                    .h(px(180.))
                    .flex_none(),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap(E1)
                        .child(
                            div().letra(diseno::LEYENDA).semi().text_color(t.texto_3).child(textos::a_continuacion()),
                        )
                        .child(
                            div().letra(diseno::DESTACADO).semi().line_clamp(3).child(textos::etiqueta(&v.etiqueta())),
                        )
                        .child(div().letra(diseno::CUERPO).text_color(t.texto_2).truncate().child(self.titulo.clone()))
                        .child(div().flex_1())
                        .child(
                            boton("leer-siguiente", textos::leer_siguiente(), Peso::Principal, cx)
                                .track_focus(&self.foco_fin)
                                .on_click(cx.listener(move |_, _, _, cx| cx.emit(Salida::Otro(k)))),
                        )
                        .child(
                            boton("fin-volver", textos::a_la_biblioteca(), Peso::Discreto, cx)
                                .on_click(cx.listener(|yo, _, _, cx| yo.cerrar(cx))),
                        ),
                );
        } else {
            tarjeta = tarjeta.child(
                div()
                    .flex_1()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(E2)
                    .child(div().letra(diseno::TITULO).semi().child(textos::fin()))
                    .child(div().letra(diseno::CUERPO).text_color(t.texto_2).child(textos::fin_serie()))
                    .child(
                        div().pt(E3).child(
                            boton("fin-volver", textos::a_la_biblioteca(), Peso::Principal, cx)
                                .track_focus(&self.foco_fin)
                                .on_click(cx.listener(|yo, _, _, cx| yo.cerrar(cx))),
                        ),
                    ),
            );
        }
        div()
            .id("fin")
            .absolute()
            .inset_0()
            .bg(t.velo)
            .flex()
            .items_center()
            .justify_center()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|yo, _, w, cx| {
                    cx.stop_propagation();
                    yo.atras(w, cx);
                }),
            )
            .child(tarjeta.on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation()))
            .into_any_element()
    }

    fn hoja_atajos(&self, cx: &mut Context<Self>) -> AnyElement {
        hoja_atajos(cx)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|yo, _, _, cx| {
                    cx.stop_propagation();
                    yo.controles.atajos = false;
                    cx.notify();
                }),
            )
            .into_any_element()
    }
}

/// Mientras haya un menú abierto los controles no se esconden.
fn al_abrir(yo: gpui_kit::Entity<Lector>) -> impl Fn(&bool, &mut Window, &mut App) {
    move |abierto, _, cx| {
        yo.update(cx, |yo, cx| {
            yo.controles.menu = *abierto;
            if !abierto {
                yo.mostrar_un_rato(cx);
            }
        });
    }
}

fn nombre_ajuste(a: Ajuste) -> &'static str {
    match a {
        Ajuste::Pantalla => textos::ajuste_pantalla(),
        Ajuste::Ancho => textos::ajuste_ancho(),
        Ajuste::Alto => textos::ajuste_alto(),
        Ajuste::Original => textos::ajuste_original(),
    }
}

/// La misma hoja sirve para la biblioteca y para el lector.
pub fn hoja_atajos(cx: &App) -> gpui_kit::Stateful<Div> {
    let t = tema(cx);
    let cmd = if cfg!(target_os = "macos") { "⌘" } else { "Ctrl " };
    let filas: [(&str, String); 14] = [
        (textos::at_lados(), "← →".into()),
        (textos::at_siguiente(), if crate::textos::en_ingles() { "Space" } else { "Espacio" }.into()),
        (textos::at_anterior(), if crate::textos::en_ingles() { "⇧ Space" } else { "⇧ Espacio" }.into()),
        (textos::at_extremos(), if crate::textos::en_ingles() { "Home End" } else { "Inicio Fin" }.into()),
        (textos::at_modo(), "M".into()),
        (textos::at_sentido(), "D".into()),
        (textos::at_ajuste(), "A".into()),
        (textos::recortar(), "C".into()),
        (textos::desplazar(), "O".into()),
        (textos::miniaturas(), "T".into()),
        (textos::at_zoom(), "+  −  0".into()),
        (textos::pantalla_completa(), "F".into()),
        (textos::buscar(), format!("{cmd}F")),
        (textos::at_volver(), "Esc".into()),
    ];
    div().id("atajos").absolute().inset_0().occlude().bg(t.velo).flex().items_center().justify_center().child(
        div()
            .w(px(440.))
            .p(E8)
            .rounded(px(14.))
            .bg(t.superficie)
            .border_1()
            .border_color(t.borde)
            .shadow(sombra())
            .flex()
            .flex_col()
            .gap(E2)
            .child(div().pb(E2).letra(diseno::DESTACADO).semi().text_color(t.texto).child(textos::atajos()))
            .children(filas.into_iter().map(|(que, tecla)| {
                div()
                    .flex()
                    .justify_between()
                    .letra(diseno::CUERPO)
                    .text_color(t.texto_2)
                    .child(que.to_owned())
                    .child(div().text_color(t.texto).font_features(diseno::cifras()).child(tecla))
            })),
    )
}
