//! Primera vez: encontrar el NAS, entrar y elegir carpetas. En menos de un minuto se ven portadas.
use crate::{
    acciones as a,
    componentes::{ConLetra, Peso, barra, boton, boton_icono, botones_ventana, campo, en_barra},
    diseno::{self, E1, E2, E3, E4, E6, E8, RADIO_CONTROL, RADIO_PANEL, tema},
    iconos::icono,
    textos,
};
use futures_util::StreamExt;
use gpui_kit::{
    AnyElement, App, AppContext, Context, Entity, EventEmitter, FocusHandle, Focusable, InteractiveElement,
    IntoElement, ParentElement, PathPromptOptions, Render, SharedString, StatefulInteractiveElement, Styled,
    Subscription, Task, Window,
    base::{
        Button, Checkbox, CheckboxIndicator, CheckboxState,
        input::{InputEvent, InputState},
    },
    div, img,
    prelude::FluentBuilder,
    px,
};
use solapa_nucleo::{
    cancelacion::AlSoltar,
    fallo::Fallo,
    fuente::{
        busqueda::Equipo,
        smb::{Acceso, Secreto},
        unir,
    },
    motor::Motor,
    orden::plegar,
};
use std::{collections::BTreeSet, sync::Arc};

/// Ya hay biblioteca, o se quiso volver.
pub enum Fin {
    Listo,
    Volver,
}

/// Una carpeta dentro de una carpeta compartida.
type Sitio = (String, String);

struct Carpetas {
    acceso: Acceso,
    compartidas: Vec<String>,
    /// `None`: se ven las carpetas compartidas.
    en: Option<Sitio>,
    lista: Vec<String>,
    marcadas: BTreeSet<Sitio>,
}

pub struct Asistente {
    motor: Arc<Motor>,
    /// Se abrió desde Ajustes: se puede cancelar.
    con_vuelta: bool,
    equipos: Vec<Equipo>,
    buscando: bool,
    _busqueda: Option<(Task<()>, AlSoltar)>,
    direccion: Entity<InputState>,
    usuario: Entity<InputState>,
    clave: Entity<InputState>,
    trabajo: Option<Task<()>>,
    fallo: Option<Fallo>,
    carpetas: Option<Carpetas>,
    foco: FocusHandle,
    _suscripciones: Vec<Subscription>,
}

impl EventEmitter<Fin> for Asistente {}
impl Focusable for Asistente {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.foco.clone()
    }
}

impl Asistente {
    pub fn nuevo(motor: Arc<Motor>, con_vuelta: bool, buscar: bool, w: &mut Window, cx: &mut Context<Self>) -> Self {
        let direccion = cx.new(|cx| InputState::new(w, cx).placeholder(textos::direccion_ejemplo()));
        let usuario = cx.new(|cx| InputState::new(w, cx));
        let clave = cx.new(|cx| InputState::new(w, cx).masked(true));
        let suscripciones = [&direccion, &usuario, &clave]
            .map(|c| {
                cx.subscribe(c, |yo, _, e: &InputEvent, cx| match e {
                    InputEvent::PressEnter { .. } => yo.conectar(cx),
                    // El error se va en cuanto se empieza a corregir.
                    InputEvent::Change if yo.fallo.take().is_some() => cx.notify(),
                    _ => {}
                })
            })
            .into();
        let mut yo = Self {
            motor,
            con_vuelta,
            equipos: Vec::new(),
            buscando: false,
            _busqueda: None,
            direccion,
            usuario,
            clave,
            trabajo: None,
            fallo: None,
            carpetas: None,
            foco: cx.focus_handle(),
            _suscripciones: suscripciones,
        };
        if buscar {
            yo.buscar(cx);
        }
        yo.direccion.update(cx, |s, cx| s.focus(w, cx));
        yo
    }

    fn buscar(&mut self, cx: &mut Context<Self>) {
        let (mut rx, c) = self.motor.buscar_equipos();
        self.buscando = true;
        let tarea = cx.spawn(async move |yo, cx| {
            while let Some(e) = rx.next().await {
                let _ = yo.update(cx, |yo: &mut Self, cx| yo.hallado(e, cx));
            }
            let _ = yo.update(cx, |yo: &mut Self, cx| {
                yo.buscando = false;
                cx.notify();
            });
        });
        self._busqueda = Some((tarea, c));
    }

    pub fn hallado(&mut self, e: Equipo, cx: &mut Context<Self>) {
        self.equipos.push(e);
        cx.notify();
    }

    /// Rellena el formulario (también lo usan las pruebas).
    pub fn rellenar(&mut self, d: &str, u: &str, c: &str, w: &mut Window, cx: &mut Context<Self>) {
        for (campo, v) in [(&self.direccion, d), (&self.usuario, u), (&self.clave, c)] {
            let v: SharedString = v.to_owned().into();
            campo.update(cx, |s, cx| s.set_value(v, w, cx));
        }
    }

    fn acceso(&self, cx: &App) -> Acceso {
        let v = |c: &Entity<InputState>| c.read(cx).value().to_string();
        Acceso { direccion: v(&self.direccion), usuario: v(&self.usuario), clave: Secreto::nuevo(v(&self.clave)) }
    }

    pub fn conectar(&mut self, cx: &mut Context<Self>) {
        let acceso = self.acceso(cx);
        if self.trabajo.is_some() {
            return;
        }
        if Acceso::normalizar(&acceso.direccion).is_empty() {
            self.fallo = Some(Fallo::NasNoEncontrado);
            return cx.notify();
        }
        self.fallo = None;
        let pedido = self.motor.probar_servidor(acceso.clone());
        self.trabajo = Some(cx.spawn(async move |yo, cx| {
            let r = pedido.await;
            let _ = yo.update(cx, |yo: &mut Self, cx| {
                yo.trabajo = None;
                match r {
                    Ok(compartidas) => {
                        // Si una se llama como lo que buscamos, ya va marcada.
                        let marcadas = compartidas
                            .iter()
                            .filter(|c| {
                                let c = plegar(c);
                                ["comic", "manga", "tebeo", "bd"].iter().any(|p| c.contains(p))
                            })
                            .map(|c| (c.clone(), String::new()))
                            .collect();
                        yo.carpetas =
                            Some(Carpetas { acceso, lista: compartidas.clone(), compartidas, en: None, marcadas });
                    }
                    Err(f) => yo.fallo = Some(f),
                }
                cx.notify();
            });
        }));
        cx.notify();
    }

    pub fn conectando(&self) -> bool {
        self.trabajo.is_some()
    }
    pub fn fallo(&self) -> Option<&Fallo> {
        self.fallo.as_ref()
    }
    pub fn eligiendo(&self) -> bool {
        self.carpetas.is_some()
    }

    fn entrar(&mut self, s: Option<Sitio>, cx: &mut Context<Self>) {
        let Some(c) = &mut self.carpetas else { return };
        self.fallo = None;
        let Some((comp, ruta)) = s.clone() else {
            c.en = None;
            c.lista = c.compartidas.clone();
            return cx.notify();
        };
        let pedido = self.motor.explorar(c.acceso.clone(), comp, ruta);
        self.trabajo = Some(cx.spawn(async move |yo, cx| {
            let r = pedido.await;
            let _ = yo.update(cx, |yo: &mut Self, cx| {
                yo.trabajo = None;
                match (r, &mut yo.carpetas) {
                    (Ok(l), Some(c)) => {
                        c.en = s;
                        c.lista = l;
                    }
                    (Err(f), _) => yo.fallo = Some(f),
                    _ => {}
                }
                cx.notify();
            });
        }));
        cx.notify();
    }

    fn marcar(&mut self, s: Sitio, cx: &mut Context<Self>) {
        let Some(c) = &mut self.carpetas else { return };
        if !c.marcadas.remove(&s) {
            // Marcar una carpeta incluye lo de dentro: las de debajo sobran.
            let pre = if s.1.is_empty() { String::new() } else { format!("{}/", s.1) };
            c.marcadas.retain(|(x, r)| *x != s.0 || !r.starts_with(&pre));
            c.marcadas.insert(s);
        }
        cx.notify();
    }

    pub fn terminar(&mut self, cx: &mut Context<Self>) {
        let Some(c) = &self.carpetas else { return };
        let mut por_compartida: std::collections::BTreeMap<String, Vec<String>> = Default::default();
        for (comp, ruta) in &c.marcadas {
            por_compartida.entry(comp.clone()).or_default().push(ruta.clone());
        }
        if por_compartida.is_empty() {
            return;
        }
        let pedidos: Vec<_> =
            por_compartida.into_iter().map(|(comp, r)| self.motor.agregar_nas(c.acceso.clone(), comp, r)).collect();
        self.trabajo = Some(cx.spawn(async move |yo, cx| {
            for p in pedidos {
                let _ = p.await;
            }
            let _ = yo.update(cx, |_, cx| cx.emit(Fin::Listo));
        }));
    }

    pub fn elegir_local(&mut self, cx: &mut Context<Self>) {
        let elegida = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some(textos::elegir_carpeta().into()),
        });
        let motor = self.motor.clone();
        self.trabajo = Some(cx.spawn(async move |yo, cx| {
            let ruta = elegida.await.ok().and_then(Result::ok).flatten().and_then(|v| v.into_iter().next());
            let r = match ruta {
                Some(r) => Some(motor.agregar_carpeta(r).await),
                None => None,
            };
            let _ = yo.update(cx, |yo: &mut Self, cx| {
                yo.trabajo = None;
                match r {
                    Some(Ok(_)) => cx.emit(Fin::Listo),
                    Some(Err(f)) => yo.fallo = Some(f),
                    None => {}
                }
                cx.notify();
            });
        }));
    }

    // ----- pintar --------------------------------------------------------------------------------------------

    fn pintar_fallo(&self, cx: &App) -> Option<AnyElement> {
        let t = tema(cx);
        let (titulo, detalle) = textos::explicar(self.fallo.as_ref()?);
        Some(
            div()
                .id("fallo")
                .p(E3)
                .rounded(RADIO_CONTROL)
                .bg(t.error.opacity(0.1))
                .flex()
                .gap(E2)
                .letra(diseno::CUERPO)
                .child(icono("aviso", px(18.)).text_color(t.error))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap(px(2.))
                        .child(div().semi().text_color(t.texto).child(titulo))
                        .child(div().text_color(t.texto_2).child(detalle)),
                )
                .into_any_element(),
        )
    }

    fn servidor(&mut self, w: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let t = tema(cx);
        let malas = matches!(self.fallo, Some(Fallo::CredencialesMalas));
        let sin_sitio = matches!(self.fallo, Some(Fallo::NasNoEncontrado | Fallo::SmbDesactivado));
        let ocupado = self.trabajo.is_some();
        let lista = div()
            .rounded(RADIO_PANEL)
            .bg(t.superficie)
            .border_1()
            .border_color(t.borde)
            .p(E1)
            .flex()
            .flex_col()
            .when(self.equipos.is_empty(), |d| {
                d.child(
                    div()
                        .h(px(40.))
                        .px(E3)
                        .flex()
                        .items_center()
                        .letra(diseno::CUERPO)
                        .text_color(t.texto_3)
                        .child(if self.buscando { textos::buscando() } else { textos::nadie() }),
                )
            })
            .children(self.equipos.iter().take(5).enumerate().map(|(i, e)| {
                let dir = e.direccion.clone();
                Button::new(("equipo", i))
                    .accessibility_label(e.nombre.clone())
                    .h(px(40.))
                    .px(E3)
                    .flex()
                    .items_center()
                    .justify_start()
                    .gap(E3)
                    .rounded(RADIO_CONTROL)
                    .letra(diseno::CUERPO)
                    .hover(move |s| s.bg(t.sobre))
                    .active(move |s| s.bg(t.presion))
                    .focus_visible(move |s| s.bg(t.sobre))
                    .child(icono("servidor", px(18.)).text_color(t.texto_2))
                    .child(div().flex_1().truncate().child(e.nombre.clone()))
                    .child(div().text_color(t.texto_3).font_features(diseno::cifras()).child(e.direccion.clone()))
                    .on_click(cx.listener(move |yo, _, w, cx| {
                        let v: SharedString = dir.clone().into();
                        yo.direccion.update(cx, |s, cx| s.set_value(v, w, cx));
                        yo.usuario.update(cx, |s, cx| s.focus(w, cx));
                    }))
            }));
        div()
            .flex()
            .flex_col()
            .gap(E6)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .items_center()
                    .text_center()
                    .gap(E2)
                    .child(img("marca.svg").size(px(88.)))
                    .child(div().pt(E1).letra(diseno::GRANDE).semi().child(textos::lema()))
                    .child(div().letra(diseno::CUERPO).text_color(t.texto_2).child(textos::promesa())),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(E2)
                    .child(div().letra(diseno::CUERPO).text_color(t.texto_2).child(textos::en_tu_red()))
                    .child(lista),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(E3)
                    .child(campo(textos::direccion(), &self.direccion, sin_sitio, w, cx))
                    .child(
                        div()
                            .flex()
                            .gap(E3)
                            .child(campo(textos::usuario(), &self.usuario, malas, w, cx).flex_1())
                            .child(campo(textos::clave(), &self.clave, malas, w, cx).flex_1()),
                    )
                    .children(self.pintar_fallo(cx)),
            )
            .child(
                div()
                    .flex()
                    .justify_between()
                    .child(
                        boton("local", textos::usar_carpeta(), Peso::Discreto, cx)
                            .on_click(cx.listener(|yo, _, _, cx| yo.elegir_local(cx))),
                    )
                    .child(
                        boton(
                            "conectar",
                            if ocupado { textos::conectando() } else { textos::conectar() },
                            Peso::Principal,
                            cx,
                        )
                        .min_w(px(124.))
                        .on_click(cx.listener(|yo, _, _, cx| yo.conectar(cx))),
                    ),
            )
            .into_any_element()
    }

    fn elegir(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let t = tema(cx);
        let Some(c) = &self.carpetas else { return div().into_any_element() };
        let sitio_de = |n: &str| match &c.en {
            None => (n.to_owned(), String::new()),
            Some((comp, r)) => (comp.clone(), unir(r, n)),
        };
        let arriba = c.en.clone().map(|(comp, r)| {
            if r.is_empty() { None } else { Some((comp, solapa_nucleo::fuente::carpeta_de(&r).to_owned())) }
        });
        let camino = c.en.as_ref().map(|(comp, r)| if r.is_empty() { comp.clone() } else { format!("{comp}/{r}") });
        let cubierta = |s: &Sitio| {
            c.marcadas
                .iter()
                .any(|(x, r)| *x == s.0 && *r != s.1 && (r.is_empty() || s.1.starts_with(&format!("{r}/"))))
        };
        let ocupado = self.trabajo.is_some();
        let mut lista = div()
            .id("carpetas")
            .h(px(300.))
            .overflow_y_scroll()
            .rounded(RADIO_PANEL)
            .bg(t.superficie)
            .border_1()
            .border_color(t.borde)
            .p(E1)
            .when(ocupado, |d| d.opacity(0.6));
        if c.lista.is_empty() {
            lista = lista.child(
                div()
                    .h(px(40.))
                    .px(E3)
                    .flex()
                    .items_center()
                    .letra(diseno::CUERPO)
                    .text_color(t.texto_3)
                    .child(textos::sin_subcarpetas()),
            );
        }
        for (i, n) in c.lista.iter().enumerate() {
            let s = sitio_de(n);
            let dentro = cubierta(&s);
            let si = dentro || c.marcadas.contains(&s);
            let (s1, s2) = (s.clone(), s.clone());
            lista = lista.child(
                div()
                    .id(("carpeta", i))
                    .h(px(38.))
                    .px(E3)
                    .flex()
                    .items_center()
                    .gap(E3)
                    .rounded(RADIO_CONTROL)
                    .letra(diseno::CUERPO)
                    .hover(move |x| x.bg(t.sobre))
                    .active(move |x| x.bg(t.presion))
                    .on_click(cx.listener(move |yo, _, _, cx| {
                        if !dentro {
                            yo.marcar(s1.clone(), cx);
                        }
                    }))
                    .child(
                        Checkbox::new(("marca", i))
                            .state(if si { CheckboxState::Checked } else { CheckboxState::Unchecked })
                            .disabled(dentro)
                            .accessibility_label(n.clone())
                            .size(px(18.))
                            .rounded(px(5.))
                            .border_1()
                            .border_color(if si { t.acento } else { t.texto_3 })
                            .when(si, |x| x.bg(t.acento))
                            .when(dentro, |x| x.opacity(0.5))
                            .flex()
                            .items_center()
                            .justify_center()
                            .on_change({
                                let yo = cx.entity();
                                move |_, _, _, cx| {
                                    cx.stop_propagation();
                                    yo.update(cx, |yo, cx| yo.marcar(s.clone(), cx));
                                }
                            })
                            .child(
                                CheckboxIndicator::new()
                                    .when(si, |x| x.child(icono("visto", px(14.)).text_color(t.sobre_acento))),
                            ),
                    )
                    .child(icono("carpeta", px(18.)).text_color(t.texto_2))
                    .child(div().flex_1().truncate().child(n.clone()))
                    .child(boton_icono(("entrar", i), "adelante", textos::entrar(), None, false, cx).on_click(
                        cx.listener(move |yo, _, _, cx| {
                            cx.stop_propagation();
                            yo.entrar(Some(s2.clone()), cx);
                        }),
                    )),
            );
        }
        let ninguna = c.marcadas.is_empty();
        div()
            .flex()
            .flex_col()
            .gap(E4)
            .child(div().letra(diseno::TITULO).semi().child(textos::que_compartida()))
            .child(
                div()
                    .h(px(30.))
                    .flex()
                    .items_center()
                    .gap(E1)
                    .letra(diseno::CUERPO)
                    .text_color(t.texto_2)
                    .when_some(arriba, |d, a| {
                        d.child(
                            boton_icono("subir", "volver", textos::volver(), None, false, cx)
                                .on_click(cx.listener(move |yo, _, _, cx| yo.entrar(a.clone(), cx))),
                        )
                    })
                    .child(
                        div().truncate().child(camino.unwrap_or_else(|| textos::que_compartida_detalle().to_owned())),
                    ),
            )
            .child(lista)
            .children(self.pintar_fallo(cx))
            .child(
                div()
                    .flex()
                    .justify_between()
                    .child(boton("otro-servidor", textos::volver(), Peso::Discreto, cx).on_click(cx.listener(
                        |yo, _, _, cx| {
                            yo.carpetas = None;
                            yo.fallo = None;
                            cx.notify();
                        },
                    )))
                    .child(
                        boton("terminar", textos::ver_biblioteca(), Peso::Principal, cx)
                            .disabled(ninguna)
                            .when(ninguna, |b| b.opacity(0.45))
                            .on_click(cx.listener(|yo, _, _, cx| yo.terminar(cx))),
                    ),
            )
            .into_any_element()
    }
}

impl Render for Asistente {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = tema(cx);
        let paso = if self.carpetas.is_some() { self.elegir(cx) } else { self.servidor(w, cx) };
        div()
            .id("asistente")
            .track_focus(&self.foco)
            .absolute()
            .inset_0()
            .occlude()
            .bg(t.fondo)
            .text_color(t.texto)
            .flex()
            .flex_col()
            .on_action(cx.listener(|yo, _: &a::Atras, _, cx| {
                if yo.carpetas.take().is_some() {
                    cx.notify();
                } else if yo.con_vuelta {
                    cx.emit(Fin::Volver);
                }
            }))
            .child(
                barra("asistente-barra", w)
                    .when(self.con_vuelta, |b| {
                        b.child(en_barra(
                            boton_icono("asistente-volver", "volver", textos::volver(), Some("Esc"), false, cx)
                                .on_click(cx.listener(|_, _, _, cx| cx.emit(Fin::Volver))),
                        ))
                    })
                    .child(div().flex_1())
                    .children(botones_ventana(w, cx)),
            )
            .child(
                div().id("asistente-rollo").flex_1().min_h_0().overflow_y_scroll().child(
                    div()
                        .min_h_full()
                        .flex()
                        .flex_col()
                        .items_center()
                        .justify_center()
                        .p(E8)
                        .pb(px(72.))
                        .child(div().w(px(440.)).max_w_full().child(paso)),
                ),
            )
    }
}
