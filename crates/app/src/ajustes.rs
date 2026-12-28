//! Panel de ajustes. Todo se aplica al momento: no hay botón de guardar.
use crate::{
    componentes::{ConLetra, Peso, boton, boton_icono, caja_texto, interruptor, segmentos},
    diseno::{self, ANCHO_PANEL, E1, E2, E3, E4, E6, RADIO_PANEL, tema},
    iconos::icono,
    textos,
};
use gpui_kit::{
    AnyElement, App, AppContext, Context, Entity, EventEmitter, FocusHandle, Focusable, InteractiveElement,
    IntoElement, ParentElement, Render, StatefulInteractiveElement, Styled, Task, Window, base::input::InputState, div,
    prelude::FluentBuilder, px,
};
use solapa_nucleo::{
    ajustes::{Idioma, Origen, Tema as Preferencia},
    fallo::Fallo,
    fuente::smb::Secreto,
    lectura::{Direccion, Modo},
    motor::Motor,
};
use std::sync::Arc;

pub enum Quiere {
    Cerrar,
    OtraBiblioteca,
    /// Cambió el tema o el idioma.
    Repintar,
}

pub struct Ajustes {
    motor: Arc<Motor>,
    foco: FocusHandle,
    /// Biblioteca de la que se está pidiendo confirmación para quitarla.
    quitando: Option<u32>,
    clave: Option<(u32, Entity<InputState>)>,
    trabajo: Option<Task<()>>,
    fallo: Option<Fallo>,
    pub fallos: std::collections::HashMap<u32, Fallo>,
}

impl EventEmitter<Quiere> for Ajustes {}
impl Focusable for Ajustes {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.foco.clone()
    }
}

impl Ajustes {
    pub fn nuevos(motor: Arc<Motor>, cx: &mut Context<Self>) -> Self {
        Self {
            motor,
            foco: cx.focus_handle(),
            quitando: None,
            clave: None,
            trabajo: None,
            fallo: None,
            fallos: Default::default(),
        }
    }

    fn cambiar(&self, f: impl FnOnce(&mut solapa_nucleo::ajustes::Ajustes), cx: &mut Context<Self>) {
        self.motor.cambiar_ajustes(f);
        cx.notify();
    }

    fn guardar_clave(&mut self, cx: &mut Context<Self>) {
        let Some((id, campo)) = &self.clave else { return };
        let pedido = self.motor.cambiar_clave(*id, Secreto::nuevo(campo.read(cx).value().to_string()));
        self.trabajo = Some(cx.spawn(async move |yo, cx| {
            let r = pedido.await;
            let _ = yo.update(cx, |yo: &mut Self, cx| {
                yo.trabajo = None;
                match r {
                    Ok(()) => {
                        if let Some((id, _)) = yo.clave.take() {
                            yo.fallos.remove(&id);
                        }
                        yo.fallo = None;
                    }
                    Err(f) => yo.fallo = Some(f),
                }
                cx.notify();
            });
        }));
    }

    fn bibliotecas(&mut self, w: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let t = tema(cx);
        let mut d = div().flex().flex_col().gap(E2);
        for b in self.motor.ajustes().bibliotecas {
            let id = b.id;
            let smb = matches!(b.origen, Origen::Smb { .. });
            let fallo = self.fallos.get(&id).map(textos::explicar);
            let mut caja =
                div().rounded(RADIO_PANEL).border_1().border_color(t.borde).p(E3).flex().flex_col().gap(E2).child(
                    div()
                        .flex()
                        .items_center()
                        .gap(E3)
                        .child(icono(if smb { "servidor" } else { "carpeta" }, px(18.)).text_color(t.texto_2))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .flex()
                                .flex_col()
                                .child(div().truncate().letra(diseno::CUERPO).semi().child(b.nombre()))
                                .child(
                                    div().truncate().letra(diseno::LEYENDA).text_color(t.texto_3).child(
                                        match &b.origen {
                                            Origen::Local { ruta } => ruta.clone(),
                                            Origen::Smb { .. } => b
                                                .carpetas
                                                .iter()
                                                .map(|c| {
                                                    if c.is_empty() {
                                                        textos::toda_carpeta().to_owned()
                                                    } else {
                                                        c.clone()
                                                    }
                                                })
                                                .collect::<Vec<_>>()
                                                .join(", "),
                                        },
                                    ),
                                ),
                        ),
                );
            if let Some((titulo, detalle)) = fallo {
                caja = caja.child(
                    div()
                        .letra(diseno::LEYENDA)
                        .text_color(t.error)
                        .child(titulo)
                        .child(div().text_color(t.texto_2).child(detalle)),
                );
            }
            caja = if self.quitando == Some(id) {
                caja.child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(E2)
                        .letra(diseno::CUERPO)
                        .child(div().semi().child(textos::quitar_biblio()))
                        .child(div().text_color(t.texto_2).child(textos::quitar_biblio_detalle()))
                        .child(
                            div()
                                .flex()
                                .justify_end()
                                .gap(E2)
                                .child(boton(("no", id as usize), textos::cancelar(), Peso::Discreto, cx).on_click(
                                    cx.listener(|yo, _, _, cx| {
                                        yo.quitando = None;
                                        cx.notify();
                                    }),
                                ))
                                .child(
                                    boton(("si", id as usize), textos::quitar(), Peso::Normal, cx)
                                        .text_color(t.error)
                                        .on_click(cx.listener(move |yo, _, _, cx| {
                                            yo.quitando = None;
                                            yo.motor.quitar_biblioteca(id);
                                            cx.notify();
                                        })),
                                ),
                        ),
                )
            } else if let Some((_, campo)) = self.clave.as_ref().filter(|(x, _)| *x == id) {
                let f = self.fallo.as_ref().map(textos::explicar);
                caja.child(caja_texto(campo, cx).border_color(t.acento_texto))
                    .children(f.map(|(titulo, _)| div().letra(diseno::LEYENDA).text_color(t.error).child(titulo)))
                    .child(
                        div()
                            .flex()
                            .justify_end()
                            .gap(E2)
                            .child(boton("clave-no", textos::cancelar(), Peso::Discreto, cx).on_click(cx.listener(
                                |yo, _, _, cx| {
                                    yo.clave = None;
                                    yo.fallo = None;
                                    cx.notify();
                                },
                            )))
                            .child(
                                boton(
                                    "clave-si",
                                    if self.trabajo.is_some() { textos::conectando() } else { textos::guardar() },
                                    Peso::Principal,
                                    cx,
                                )
                                .on_click(cx.listener(|yo, _, _, cx| yo.guardar_clave(cx))),
                            ),
                    )
            } else {
                caja.child(
                    div()
                        .flex()
                        .justify_end()
                        .gap(E1)
                        .when(smb, |x| {
                            x.child(boton(("clave", id as usize), textos::clave_nueva(), Peso::Discreto, cx).on_click(
                                cx.listener(move |yo, _, w, cx| {
                                    let campo =
                                        cx.new(|cx| InputState::new(w, cx).masked(true).placeholder(textos::clave()));
                                    campo.update(cx, |s, cx| s.focus(w, cx));
                                    yo.clave = Some((id, campo));
                                    yo.fallo = None;
                                    cx.notify();
                                }),
                            ))
                        })
                        .child(boton(("quitar", id as usize), textos::quitar(), Peso::Discreto, cx).on_click(
                            cx.listener(move |yo, _, _, cx| {
                                yo.quitando = Some(id);
                                cx.notify();
                            }),
                        )),
                )
            };
            d = d.child(caja);
        }
        let _ = w;
        d.child(
            div().flex().child(
                boton("anadir", textos::anadir(), Peso::Normal, cx)
                    .child(icono("mas-signo", px(14.)).text_color(t.texto_2))
                    .flex_row_reverse()
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(Quiere::OtraBiblioteca))),
            ),
        )
        .into_any_element()
    }
}

impl Render for Ajustes {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = tema(cx);
        let a = self.motor.ajustes();
        let yo = cx.entity();
        let seccion = |titulo: &'static str| {
            div()
                .flex()
                .flex_col()
                .gap(E3)
                .child(div().letra(diseno::DESTACADO).semi().text_color(t.texto).child(titulo))
        };
        let fila = |nombre: &'static str| {
            div().flex().flex_col().gap(px(6.)).child(div().letra(diseno::CUERPO).text_color(t.texto_2).child(nombre))
        };
        macro_rules! poner {
            ($($campo:ident).+ $(, $extra:expr)?) => {{
                let yo = yo.clone();
                move |v, _: &mut Window, cx: &mut App| {
                    yo.update(cx, |yo, cx| {
                        yo.cambiar(|a| a.$($campo).+ = v, cx);
                        $(cx.emit($extra);)?
                    })
                }
            }};
        }
        let bibliotecas = self.bibliotecas(w, cx);
        const GB: u64 = 1 << 30;
        div()
            .id("panel-ajustes")
            .track_focus(&self.foco)
            .occlude()
            .size_full()
            .w(ANCHO_PANEL)
            .bg(t.superficie)
            .border_l_1()
            .border_color(t.borde)
            .text_color(t.texto)
            .flex()
            .flex_col()
            .child(
                div()
                    .h(diseno::ALTO_BARRA)
                    .flex_none()
                    .pl(E6)
                    .pr(E3)
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(div().letra(diseno::DESTACADO).semi().child(textos::ajustes()))
                    .child(
                        boton_icono("cerrar-ajustes", "cerrar", textos::cerrar(), Some("Esc"), false, cx)
                            .on_click(cx.listener(|_, _, _, cx| cx.emit(Quiere::Cerrar))),
                    ),
            )
            .child(
                div().id("ajustes-rollo").flex_1().min_h_0().overflow_y_scroll().child(
                    div()
                        .px(E6)
                        .pt(E2)
                        .pb(diseno::E12)
                        .flex()
                        .flex_col()
                        .gap(diseno::E8)
                        .child(seccion(textos::servidores()).child(bibliotecas))
                        .child(
                            seccion(textos::lectura())
                                .child(fila(textos::modo_inicial()).child(div().flex().child(segmentos(
                                    "a-modo",
                                    &[
                                        (Modo::Unica, textos::modo_unica().into()),
                                        (Modo::Doble, textos::modo_doble().into()),
                                        (Modo::Tira, textos::modo_tira().into()),
                                    ],
                                    a.modo,
                                    cx,
                                    poner!(modo),
                                ))))
                                .child(fila(textos::sentido()).child(div().flex().child(segmentos(
                                    "a-sentido",
                                    &[
                                        (Direccion::IzquierdaADerecha, textos::corto_occidental().into()),
                                        (Direccion::DerechaAIzquierda, textos::corto_manga().into()),
                                    ],
                                    a.direccion,
                                    cx,
                                    poner!(direccion),
                                ))))
                                .child(interruptor("a-recortar", textos::recortar(), a.recortar, cx, poner!(recortar))),
                        )
                        .child(
                            seccion(textos::almacenamiento())
                                .child(fila(textos::tope()).child(div().flex().child(segmentos(
                                    "a-tope",
                                    &[1, 2, 4, 8, 16, 32].map(|g| (g * GB, textos::tamano(g * GB).into())),
                                    a.tope_cache,
                                    cx,
                                    poner!(tope_cache),
                                ))))
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .justify_between()
                                        .child(
                                            div()
                                                .letra(diseno::CUERPO)
                                                .font_features(diseno::cifras())
                                                .text_color(t.texto_2)
                                                .child(textos::cache_usada(self.motor.tamano_cache())),
                                        )
                                        .child(boton("vaciar", textos::vaciar(), Peso::Normal, cx).on_click(
                                            cx.listener(|yo, _, _, cx| {
                                                let p = yo.motor.vaciar_cache();
                                                yo.trabajo = Some(cx.spawn(async move |yo, cx| {
                                                    let _ = p.await;
                                                    let _ = yo.update(cx, |yo: &mut Self, cx| {
                                                        yo.trabajo = None;
                                                        cx.notify();
                                                    });
                                                }));
                                            }),
                                        )),
                                ),
                        )
                        .child(
                            seccion(textos::aspecto())
                                .child(div().flex().child(segmentos(
                                    "a-tema",
                                    &[
                                        (Preferencia::Sistema, textos::segun_sistema().into()),
                                        (Preferencia::Claro, textos::claro().into()),
                                        (Preferencia::Oscuro, textos::oscuro().into()),
                                    ],
                                    a.tema,
                                    cx,
                                    poner!(tema, Quiere::Repintar),
                                )))
                                .child(fila(textos::idioma()).child(div().flex().child(segmentos(
                                    "a-idioma",
                                    &[
                                        (Idioma::Sistema, textos::segun_sistema().into()),
                                        (Idioma::Espanol, "Español".into()),
                                        (Idioma::Ingles, "English".into()),
                                    ],
                                    a.idioma,
                                    cx,
                                    poner!(idioma, Quiere::Repintar),
                                )))),
                        )
                        .pb(E4),
                ),
            )
    }
}
