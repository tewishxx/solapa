//! Fluidez en una ventana de verdad: `cargo run --release -p solapa --example fluidez -- <carpeta de datos>`.
//! Desplaza la biblioteca durante 12 s y mide el intervalo entre fotogramas presentados.
use futures_util::StreamExt;
use gpui_kit::{App, AppContext, Bounds, Entity, Window, WindowBounds, WindowOptions, px, size};
use solapa_app::{iconos::Recursos, raiz::Raiz};
use solapa_nucleo::motor::{Motor, Rutas};
use std::{
    cell::RefCell,
    rc::Rc,
    time::{Duration, Instant},
};

struct Medida {
    empezo: Instant,
    ultimo: Instant,
    intervalos: Vec<f64>,
    trabajo: Vec<f64>,
}

fn cuadro(raiz: Entity<Raiz>, m: Rc<RefCell<Medida>>, w: &mut Window, cx: &mut App) {
    let ahora = Instant::now();
    let pasado = {
        let mut m = m.borrow_mut();
        let i = (ahora - m.ultimo).as_secs_f64() * 1e3;
        m.ultimo = ahora;
        if ahora - m.empezo > Duration::from_secs(1) {
            m.intervalos.push(i);
        }
        ahora - m.empezo
    };
    if pasado > Duration::from_secs(12) {
        let mut m = m.borrow_mut();
        for (que, v) in [
            ("intervalo entre fotogramas", m.intervalos.clone()),
            ("trabajo por fotograma en el hilo de interfaz", m.trabajo.clone()),
        ] {
            let mut v = v;
            v.sort_by(f64::total_cmp);
            let p = |q: f64| v[((v.len() - 1) as f64 * q) as usize];
            println!(
                "{que}: n={} · mediana {:.2} · p95 {:.2} · p99 {:.2} · máx {:.2} ms",
                v.len(),
                p(0.5),
                p(0.95),
                p(0.99),
                p(1.)
            );
        }
        let mediana = {
            m.intervalos.sort_by(f64::total_cmp);
            m.intervalos[m.intervalos.len() / 2]
        };
        println!(
            "fotogramas perdidos: {} de {}",
            m.intervalos.iter().filter(|i| **i > mediana * 1.5).count(),
            m.intervalos.len()
        );
        return cx.quit();
    }
    let b = raiz.read(cx).biblioteca().clone();
    b.update(cx, |b, cx| b.desplazar(84., cx));
    // El dibujo ocurre al acabar estas llamadas; la siguiente tarea en la cola ya es posterior a él.
    let m2 = m.clone();
    cx.spawn(async move |_| m2.borrow_mut().trabajo.push(ahora.elapsed().as_secs_f64() * 1e3)).detach();
    w.on_next_frame(move |w, cx| cuadro(raiz, m, w, cx));
}

fn main() {
    let datos = std::env::args().nth(1).expect("carpeta de datos");
    gpui_kit::application().with_assets(Recursos).run(move |cx| {
        solapa_app::preparar(cx);
        let (motor, ev) = Motor::iniciar(Rutas::en(datos)).expect("motor");
        let o = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(Bounds::centered(None, size(px(1240.), px(840.)), cx))),
            ..Default::default()
        };
        let t = gpui_kit::open_window(o, cx, move |w, cx| {
            let r = cx.new(|cx| Raiz::nueva(motor, ev.boxed(), false, w, cx));
            let ahora = Instant::now();
            let m = Medida { empezo: ahora, ultimo: ahora, intervalos: vec![], trabajo: vec![] };
            let (r2, m) = (r.clone(), Rc::new(RefCell::new(m)));
            w.on_next_frame(move |w, cx| cuadro(r2, m, w, cx));
            r
        });
        t.detach();
        cx.activate(true);
    });
}
