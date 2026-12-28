//! Piezas de interfaz. El comportamiento, el teclado y la accesibilidad son de `gpui-base`; el aspecto, de aquí.
use crate::{
    diseno::{
        ALTO_BARRA, ALTO_CONTROL, CUERPO, E1, E2, E3, E4, LEYENDA, Letra, RADIO_CONTROL, RADIO_PANEL, Tema, tema,
    },
    iconos::icono,
};
use gpui_kit::{
    AnyElement, AnyView, App, AppContext, BoxShadow, Context, Div, ElementId, Entity, Focusable, FontWeight,
    InteractiveElement, IntoElement, MouseButton, ParentElement, Render, SharedString, Stateful,
    StatefulInteractiveElement, Styled, Window, WindowControlArea,
    base::{Button, Input, Switch, SwitchThumb, SwitchTrack, input::InputState},
    div, hsla, point,
    prelude::FluentBuilder,
    px,
};

pub trait ConLetra: Styled + Sized {
    fn letra(self, l: Letra) -> Self {
        self.text_size(l.0).line_height(l.1)
    }
    fn semi(self) -> Self {
        self.font_weight(FontWeight::SEMIBOLD)
    }
}
impl<T: Styled> ConLetra for T {}

pub fn sombra() -> Vec<BoxShadow> {
    vec![BoxShadow {
        color: hsla(0., 0., 0., 0.28),
        offset: point(px(0.), px(8.)),
        blur_radius: px(24.),
        spread_radius: px(-4.),
        inset: false,
    }]
}

struct Pista(SharedString, Option<SharedString>);
impl Render for Pista {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = tema(cx);
        div().pt(px(6.)).child(
            div()
                .flex()
                .gap(E2)
                .px(E2)
                .py(E1)
                .rounded(RADIO_CONTROL)
                .bg(t.elevada)
                .border_1()
                .border_color(t.borde)
                .shadow(sombra())
                .letra(LEYENDA)
                .text_color(t.texto)
                .child(self.0.clone())
                .children(self.1.clone().map(|a| div().text_color(t.texto_3).child(a))),
        )
    }
}

/// Nombre del botón y, si lo tiene, su atajo.
pub fn pista(texto: impl Into<SharedString>, atajo: Option<&'static str>) -> impl Fn(&mut Window, &mut App) -> AnyView {
    let texto = texto.into();
    move |_, cx| cx.new(|_| Pista(texto.clone(), atajo.map(Into::into))).into()
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Peso {
    Principal,
    Normal,
    Discreto,
}

/// Botón con texto. Responde al presionar, no al soltar.
pub fn boton(id: impl Into<ElementId>, texto: impl Into<SharedString>, peso: Peso, cx: &App) -> Button {
    let t = tema(cx);
    let texto = texto.into();
    let b = Button::new(id)
        .accessibility_label(texto.clone())
        .h(ALTO_CONTROL)
        .px(E3)
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .gap(E2)
        .rounded(RADIO_CONTROL)
        .letra(CUERPO)
        .whitespace_nowrap()
        .focus_visible(move |s| s.border_color(t.acento_texto));
    match peso {
        Peso::Principal => b
            .bg(t.acento)
            .border_1()
            .border_color(t.acento)
            .text_color(t.sobre_acento)
            .semi()
            .hover(move |s| s.bg(t.acento.opacity(0.9)))
            .active(move |s| s.bg(t.acento.opacity(0.72)))
            .focus_visible(move |s| s.border_color(t.texto)),
        Peso::Normal => b
            .bg(t.sobre)
            .border_1()
            .border_color(t.borde)
            .text_color(t.texto)
            .hover(move |s| s.bg(t.presion))
            .active(move |s| s.bg(t.presion.opacity(t.presion.a * 1.8))),
        Peso::Discreto => b
            .border_1()
            .border_color(gpui_kit::transparent_black())
            .text_color(t.texto_2)
            .hover(move |s| s.bg(t.sobre).text_color(t.texto))
            .active(move |s| s.bg(t.presion)),
    }
    .child(texto)
}

/// Botón cuadrado con un icono. El nombre se ve al dejar el puntero encima y lo leen los lectores de pantalla.
pub fn boton_icono(
    id: impl Into<ElementId>,
    dibujo: &'static str,
    nombre: impl Into<SharedString>,
    atajo: Option<&'static str>,
    activo: bool,
    cx: &App,
) -> Button {
    let t = tema(cx);
    let nombre = nombre.into();
    let id = id.into();
    let grupo: SharedString = format!("g-{id}").into();
    Button::new(id)
        .accessibility_label(nombre.clone())
        .selected(activo)
        .group(grupo.clone())
        .size(ALTO_CONTROL)
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .rounded(RADIO_CONTROL)
        .border_1()
        .border_color(gpui_kit::transparent_black())
        .text_color(if activo { t.acento_texto } else { t.texto_2 })
        .when(activo, |b| b.bg(t.sobre))
        .hover(move |s| s.bg(t.sobre).text_color(if activo { t.acento_texto } else { t.texto }))
        .active(move |s| s.bg(t.presion))
        .focus_visible(move |s| s.border_color(t.acento_texto))
        .tooltip(pista(nombre, atajo))
        .child(icono(dibujo, px(18.)).text_color(if activo { t.acento_texto } else { t.texto_2 }))
}

/// Campo de texto con su nombre siempre visible.
pub fn campo(nombre: &'static str, estado: &Entity<InputState>, con_error: bool, w: &Window, cx: &App) -> Div {
    let t = tema(cx);
    let foco = estado.read(cx).focus_handle(cx).is_focused(w);
    let borde = if con_error {
        t.error
    } else if foco {
        t.acento_texto
    } else {
        t.borde
    };
    div()
        .flex()
        .flex_col()
        .gap(E1)
        .child(div().letra(CUERPO).text_color(t.texto_2).child(nombre))
        .child(caja_texto(estado, cx).border_color(borde))
}

pub fn caja_texto(estado: &Entity<InputState>, cx: &App) -> Div {
    let t = tema(cx);
    div()
        .h(px(34.))
        .px(E3)
        .flex()
        .items_center()
        .rounded(RADIO_CONTROL)
        .bg(t.superficie)
        .border_1()
        .border_color(t.borde)
        .letra(CUERPO)
        .text_color(t.texto)
        .child(div().flex_1().min_w_0().child(Input::new(estado)))
}

/// Elegir una entre pocas opciones, todas a la vista.
pub fn segmentos<V: Copy + PartialEq + 'static>(
    id: &'static str,
    opciones: &[(V, SharedString)],
    actual: V,
    cx: &App,
    elegir: impl Fn(V, &mut Window, &mut App) + 'static,
) -> Div {
    let t = tema(cx);
    let elegir = std::rc::Rc::new(elegir);
    div().flex().flex_wrap().gap(px(2.)).p(px(2.)).rounded(px(8.)).bg(t.sobre).children(
        opciones.iter().enumerate().map(|(i, (v, texto))| {
            let (v, elegir, si) = (*v, elegir.clone(), *v == actual);
            Button::new((id, i))
                .accessibility_label(texto.clone())
                .selected(si)
                .h(px(26.))
                .px(px(10.))
                .flex()
                .items_center()
                .rounded(RADIO_CONTROL)
                .border_1()
                .border_color(gpui_kit::transparent_black())
                .letra(CUERPO)
                .whitespace_nowrap()
                .text_color(if si { t.texto } else { t.texto_2 })
                .when(si, |b| b.bg(if t.oscuro { t.presion } else { t.superficie }).border_color(t.borde))
                .hover(move |s| s.text_color(t.texto))
                .active(move |s| s.bg(t.presion))
                .focus_visible(move |s| s.border_color(t.acento_texto))
                .on_click(move |_, w, cx| elegir(v, w, cx))
                .child(texto.clone())
        }),
    )
}

pub fn interruptor(
    id: &'static str,
    nombre: &'static str,
    si: bool,
    cx: &App,
    cambiar: impl Fn(bool, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    let t = tema(cx);
    let cambiar = std::rc::Rc::new(cambiar);
    let c2 = cambiar.clone();
    div()
        .id((id, 1usize))
        .flex()
        .items_center()
        .justify_between()
        .gap(E4)
        .min_h(ALTO_CONTROL)
        .letra(CUERPO)
        .text_color(t.texto)
        // Toda la fila sirve para pulsar.
        .on_click(move |_, w, cx| c2(!si, w, cx))
        .child(nombre)
        .child(
            Switch::new(id)
                .checked(si)
                .accessibility_label(nombre)
                .on_change(move |v, _, w, cx| {
                    cx.stop_propagation();
                    cambiar(v, w, cx);
                })
                .child(
                    SwitchTrack::new((id, 2usize))
                        .checked(si)
                        .w(px(34.))
                        .h(px(20.))
                        .p(px(2.))
                        .rounded_full()
                        .flex()
                        .when(si, |s| s.justify_end())
                        .bg(if si { t.acento } else { t.texto_3.opacity(0.35) })
                        .child(SwitchThumb::new(si).size(px(16.)).rounded_full().bg(if si {
                            t.sobre_acento
                        } else {
                            t.texto_2
                        })),
                ),
        )
}

/// Una línea de un menú.
pub fn opcion(
    id: impl Into<ElementId>,
    texto: impl Into<SharedString>,
    dibujo: Option<&'static str>,
    elegida: bool,
    cx: &App,
) -> Button {
    let t = tema(cx);
    let texto = texto.into();
    Button::new(id)
        .accessibility_label(texto.clone())
        .selected(elegida)
        .w_full()
        .h(px(30.))
        .px(E2)
        .flex()
        .items_center()
        .justify_start()
        .gap(E2)
        .rounded(RADIO_CONTROL)
        .letra(CUERPO)
        .text_color(t.texto)
        .whitespace_nowrap()
        .hover(move |s| s.bg(t.sobre))
        .active(move |s| s.bg(t.presion))
        .focus_visible(move |s| s.bg(t.sobre))
        .child(match dibujo {
            Some(d) => icono(d, px(16.)).text_color(t.texto_2).into_any_element(),
            None => icono("visto", px(16.))
                .text_color(if elegida { t.acento_texto } else { gpui_kit::transparent_black() })
                .into_any_element(),
        })
        .child(texto)
}

/// Superficie de menús y paneles flotantes.
pub fn flotante(id: impl Into<ElementId>, t: Tema) -> Stateful<Div> {
    div().id(id).occlude().p(E1).rounded(RADIO_PANEL).bg(t.elevada).border_1().border_color(t.borde).shadow(sombra())
}

pub fn separador(t: Tema) -> Div {
    div().h(px(1.)).my(E1).bg(t.borde)
}

/// Mensaje con su explicación y qué se puede hacer: estados vacíos y errores a pantalla completa.
pub fn mensaje(
    dibujo: &'static str,
    titulo: impl Into<SharedString>,
    detalle: impl Into<SharedString>,
    acciones: Vec<AnyElement>,
    t: Tema,
) -> Div {
    div()
        .flex()
        .flex_col()
        .items_center()
        .gap(E2)
        .max_w(px(420.))
        .text_center()
        .child(icono(dibujo, px(28.)).text_color(t.texto_3))
        .child(div().pt(E1).letra(crate::diseno::DESTACADO).semi().text_color(t.texto).child(titulo.into()))
        .child(div().letra(CUERPO).text_color(t.texto_2).child(detalle.into()))
        .when(!acciones.is_empty(), |d| d.child(div().pt(E3).flex().gap(E2).children(acciones)))
}

/// Barra superior integrada: mueve la ventana y deja sitio a los botones de cada sistema.
pub fn barra(id: &'static str, w: &Window) -> Stateful<Div> {
    let mac = cfg!(target_os = "macos");
    let semaforo = mac && !w.is_fullscreen();
    div()
        .id(id)
        .h(ALTO_BARRA)
        .w_full()
        .flex_none()
        .flex()
        .items_center()
        .gap(E2)
        .pl(if semaforo { px(88.) } else { E4 })
        .pr(if mac { E4 } else { px(0.) })
        .when(!mac, |d| d.window_control_area(WindowControlArea::Drag))
        .when(mac, |d| {
            d.on_mouse_down(MouseButton::Left, |e, w, _| {
                if e.click_count == 2 {
                    w.titlebar_double_click();
                } else {
                    w.start_window_move();
                }
            })
        })
}

/// Un control dentro de una [`barra`]: sin esto, pulsarlo arrastraría la ventana.
pub fn en_barra(e: impl IntoElement) -> Div {
    div().flex_none().occlude().child(e)
}

/// Minimizar, ampliar y cerrar de Windows. En macOS los pone el sistema.
pub fn botones_ventana(w: &Window, cx: &App) -> Option<Div> {
    if cfg!(target_os = "macos") || w.is_fullscreen() {
        return None;
    }
    let t = tema(cx);
    let b = |id: &'static str, dibujo, area, peligro: bool| {
        div()
            .id(id)
            .occlude()
            .window_control_area(area)
            .w(px(46.))
            .h(ALTO_BARRA)
            .flex()
            .items_center()
            .justify_center()
            .text_color(t.texto)
            .hover(move |s| if peligro { s.bg(gpui_kit::rgb(0xc42b1c)) } else { s.bg(t.sobre) })
            .active(move |s| if peligro { s.bg(gpui_kit::rgb(0x9f2418)) } else { s.bg(t.presion) })
            .child(icono(dibujo, px(20.)).text_color(t.texto))
    };
    Some(
        div()
            .flex()
            .flex_none()
            .child(b("win-min", "win-min", WindowControlArea::Min, false))
            .child(b("win-max", if w.is_maximized() { "win-rest" } else { "win-max" }, WindowControlArea::Max, false))
            .child(b("win-cerrar", "win-cerrar", WindowControlArea::Close, true)),
    )
}
