//! Interfaz de Solapa. Ver `docs/ARQUITECTURA.md` y `docs/DISENO.md`.
pub mod acciones;
pub mod ajustes;
pub mod asistente;
pub mod biblioteca;
pub mod componentes;
pub mod diseno;
pub mod iconos;
pub mod lector;
pub mod raiz;
pub mod sistema;
pub mod textos;
pub mod texturas;

use acciones as a;
use futures_util::StreamExt;
use gpui_kit::{
    App, AppContext, Bounds, Menu, MenuItem, Pixels, Size, TaskExt, TitlebarOptions, WindowBounds, WindowOptions,
    point, px, size,
};
use raiz::Raiz;
use solapa_nucleo::{
    ajustes::Ajustes,
    fallo::Fallo,
    motor::{Motor, Rutas},
};

pub const ID: &str = "app.solapa.Solapa";
const TAMANO: Size<Pixels> = size(px(1240.), px(840.));
const MINIMO: Size<Pixels> = size(px(640.), px(480.));

/// Menú de la aplicación en macOS.
pub fn menus(cx: &mut App) {
    use textos as t;
    cx.set_menus([
        Menu::new("Solapa").items([
            MenuItem::action(t::ajustes(), a::AbrirAjustes),
            MenuItem::separator(),
            MenuItem::action(t::ocultar(), a::Ocultar),
            MenuItem::action(t::salir(), a::Salir),
        ]),
        Menu::new(t::archivo()).items([
            MenuItem::action(t::buscar(), a::IrABuscar),
            MenuItem::action(t::buscar_cambios(), a::BuscarCambios),
        ]),
        Menu::new(t::ver()).items([MenuItem::action(t::pantalla_completa(), a::PantallaCompleta)]),
        Menu::new(t::ventana())
            .items([MenuItem::action(t::minimizar(), a::Minimizar), MenuItem::action(t::maximizar(), a::Ampliar)]),
    ]);
}

pub fn preparar(cx: &mut App) {
    gpui_kit::init(cx);
    acciones::instalar(cx);
}

fn opciones(aj: &Ajustes, cx: &App) -> WindowOptions {
    // Una ventana guardada en un monitor que ya no está no se recupera a ciegas.
    let guardada = aj.ventana.and_then(|[x, y, w, h]| {
        let b = Bounds::new(point(px(x), px(y)), size(px(w).max(MINIMO.width), px(h).max(MINIMO.height)));
        let d = cx.displays().into_iter().find(|d| d.bounds().contains(&b.center()))?;
        Some((b, d.id()))
    });
    let (limites, monitor) = guardada.map_or_else(|| (Bounds::centered(None, TAMANO, cx), None), |(b, d)| (b, Some(d)));
    let ventana = if aj.maximizada { WindowBounds::Maximized } else { WindowBounds::Windowed };
    WindowOptions {
        window_bounds: Some(ventana(limites)),
        display_id: monitor,
        titlebar: Some(TitlebarOptions {
            title: Some("Solapa".into()),
            appears_transparent: true,
            traffic_light_position: Some(point(px(diseno::SEMAFORO.0), px(diseno::SEMAFORO.1))),
        }),
        app_owns_titlebar_drag: true,
        window_min_size: Some(MINIMO),
        app_id: Some(ID.into()),
        ..Default::default()
    }
}

/// Abre la app con los datos en `rutas`.
pub fn abrir(rutas: Rutas) {
    gpui_kit::application().with_assets(iconos::Recursos).run(move |cx| {
        preparar(cx);
        cx.set_app_identity(ID, "Solapa");
        cx.on_action(|_: &a::Salir, cx| cx.quit());
        cx.on_action(|_: &a::Ocultar, cx| cx.hide());
        cx.on_window_closed(|cx, _| {
            if cx.windows().is_empty() {
                cx.quit();
            }
        })
        .detach();
        cx.activate(true);
        cx.spawn(async move |cx| {
            // La base de datos y la caché se abren fuera del hilo de interfaz; la ventana sale ya con contenido.
            let r = cx.background_executor().spawn(async move { Motor::iniciar(rutas) }).await;
            let (motor, eventos) = match r {
                Ok(x) => x,
                Err(f) => {
                    log::error!("no se pudo iniciar: {f}");
                    let texto = if f == Fallo::Disco("ya-abierta".into()) {
                        (textos::ya_abierta().to_owned(), String::new())
                    } else {
                        textos::explicar(&f)
                    };
                    return cx.update(|cx| avisar_y_salir(texto, cx));
                }
            };
            cx.update(|cx| {
                let aj = motor.ajustes();
                textos::elegir(aj.idioma);
                menus(cx);
                let m = motor.clone();
                cx.on_app_quit(move |_| {
                    let m = m.clone();
                    async move { m.cerrar() }
                })
                .detach();
                let op = opciones(&aj, cx);
                gpui_kit::open_window(op, cx, move |w, cx| {
                    cx.new(|cx| Raiz::nueva(motor, eventos.boxed(), true, w, cx))
                })
                .detach_and_log_err(cx);
            });
        })
        .detach();
    });
}

/// Ventana mínima para un fallo que impide abrir la biblioteca.
fn avisar_y_salir((titulo, detalle): (String, String), cx: &mut App) {
    use componentes::{Peso, boton, mensaje};
    use gpui_kit::{IntoElement, ParentElement, Render, Styled, base::Button, div};
    struct Aviso(String, String);
    impl Render for Aviso {
        fn render(&mut self, _: &mut gpui_kit::Window, cx: &mut gpui_kit::Context<Self>) -> impl IntoElement {
            let t = diseno::tema(cx);
            let b: Button = boton("salir", textos::cerrar(), Peso::Principal, cx).on_click(|_, _, cx| cx.quit());
            div().size_full().bg(t.fondo).flex().items_center().justify_center().child(mensaje(
                "aviso",
                self.0.clone(),
                self.1.clone(),
                vec![b.into_any_element()],
                t,
            ))
        }
    }
    let op = WindowOptions {
        window_bounds: Some(WindowBounds::centered(None, size(px(460.), px(260.)), cx)),
        ..Default::default()
    };
    gpui_kit::open_window(op, cx, move |w, cx| {
        diseno::Tema::aplicar(Default::default(), w.appearance(), cx);
        cx.new(|_| Aviso(titulo, detalle))
    })
    .detach_and_log_err(cx);
}
