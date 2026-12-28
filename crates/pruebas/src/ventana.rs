//! La app entera en una ventana sin pantalla, con el renderizador real de cada sistema cuando lo hay.
use futures_util::StreamExt;
use gpui_kit::{
    AnyWindowHandle, App, AppContext, HeadlessAppContext, InputEvent, Modifiers, MouseButton, MouseDownEvent,
    MouseMoveEvent, MouseUpEvent, Pixels, Point, ScrollDelta, ScrollEvent, TouchPhase, Window, WindowHandle,
    base::Root, platform, point, px, size, test::TestWindowExt,
};
use solapa_app::{iconos::Recursos, raiz::Raiz, textos};
use solapa_nucleo::{
    ajustes::{Idioma, Tema},
    motor::{Motor, Rutas},
};
use std::{
    path::Path,
    sync::Arc,
    time::{Duration, Instant},
};

pub struct Ventana {
    cx: HeadlessAppContext,
    pub raiz: gpui_kit::Entity<Raiz>,
    w: AnyWindowHandle,
    pub motor: Arc<Motor>,
}

pub struct Opciones {
    pub ancho: f32,
    pub alto: f32,
    pub densidad: f32,
    pub tema: Tema,
    pub idioma: Idioma,
}

impl Default for Opciones {
    fn default() -> Self {
        Self { ancho: 1240., alto: 840., densidad: 2., tema: Tema::Oscuro, idioma: Idioma::Espanol }
    }
}

impl Ventana {
    /// `pintar` usa la GPU. Sin ella se comprueba todo menos los píxeles.
    pub fn abrir(rutas: Rutas, o: &Opciones, pintar: bool) -> Self {
        let texto = platform::current_platform(true).text_system();
        let mut cx = if pintar {
            HeadlessAppContext::with_platform(texto, Arc::new(Recursos), platform::current_headless_renderer)
        } else {
            HeadlessAppContext::with_asset_source(texto, Arc::new(Recursos))
        };
        cx.allow_parking();
        let (motor, eventos) = Motor::iniciar(rutas).expect("motor de prueba");
        motor.cambiar_ajustes(|a| (a.tema, a.idioma) = (o.tema, o.idioma));
        textos::elegir(o.idioma);
        cx.update(solapa_app::preparar);
        let m = motor.clone();
        let mut raiz = None;
        let w: WindowHandle<Root> = cx
            .open_window(size(px(o.ancho), px(o.alto)), |w, cx| {
                let r = cx.new(|cx| Raiz::nueva(m, eventos.boxed(), false, w, cx));
                raiz = Some(r.clone());
                cx.new(|cx| Root::new(r, w, cx))
            })
            .expect("ventana de prueba");
        let w: AnyWindowHandle = w.into();
        cx.simulate_window_scale_factor_change(w, o.densidad);
        let mut yo = Self { cx, raiz: raiz.expect("raíz creada"), w, motor };
        yo.cuadro();
        yo
    }

    /// Procesa lo pendiente y dibuja un cuadro, como haría el sistema.
    pub fn cuadro(&mut self) {
        self.cx.run_until_parked();
        self.con(|w, cx| {
            w.simulate_next_frame(cx);
            w.render_frame(cx);
        });
    }

    /// Un fotograma de verdad: entra un desplazamiento, se atiende lo que haya llegado y se dibuja una vez.
    /// Devuelve lo que tarda cada parte.
    pub fn fotograma(&mut self, dy: f32) -> [Duration; 3] {
        let t0 = Instant::now();
        self.con(|w, cx| {
            let v = w.viewport_size();
            let e = ScrollEvent {
                position: point(v.width / 2., v.height / 2.),
                delta: ScrollDelta::Pixels(point(px(0.), px(dy))),
                touch_phase: TouchPhase::Moved,
                ..Default::default()
            };
            w.dispatch_event(e.to_platform_input(), cx);
        });
        let t1 = Instant::now();
        self.cx.run_until_parked();
        let t2 = Instant::now();
        self.con(|w, cx| {
            w.simulate_next_frame(cx);
            w.draw(cx).clear(cx);
        });
        [t1 - t0, t2 - t1, t2.elapsed()]
    }

    pub fn con<R>(&mut self, f: impl FnOnce(&mut Window, &mut App) -> R) -> R {
        self.cx.update_window(self.w, |_, w, cx| f(w, cx)).expect("la ventana sigue abierta")
    }

    pub fn leer<R>(&mut self, f: impl FnOnce(&Raiz, &App) -> R) -> R {
        let r = self.raiz.clone();
        self.cx.update(|cx| f(r.read(cx), cx))
    }

    /// Avanza el reloj de los temporizadores de la interfaz (las animaciones usan el reloj real).
    pub fn pasar(&mut self, d: Duration) {
        self.cx.advance_clock(d);
        self.cuadro();
    }

    pub fn hasta(&mut self, que: &str, mut f: impl FnMut(&Raiz, &App) -> bool) {
        let t = Instant::now();
        while !self.leer(&mut f) {
            assert!(t.elapsed() < Duration::from_secs(25), "no llegó: {que}");
            std::thread::sleep(Duration::from_millis(4));
            self.cuadro();
        }
    }

    /// Dibuja durante un rato real, para que terminen animaciones y cargas.
    pub fn durante(&mut self, d: Duration) {
        let t = Instant::now();
        while t.elapsed() < d {
            std::thread::sleep(Duration::from_millis(4));
            self.cuadro();
        }
    }

    pub fn capturar(&mut self, ruta: &Path) {
        self.cuadro();
        let img = self.cx.capture_screenshot(self.w).expect("captura");
        // Se guarda a un tercio menos: basta para revisarla y pesa mucho menos.
        let (w, h) = (img.width() * 2 / 3, img.height() * 2 / 3);
        let img = image::imageops::resize(&img, w, h, image::imageops::FilterType::Triangle);
        if let Some(d) = ruta.parent() {
            std::fs::create_dir_all(d).expect("carpeta de capturas");
        }
        image::DynamicImage::ImageRgba8(img).to_rgb8().save(ruta).expect("guardar captura");
    }

    pub fn tecla(&mut self, t: &str) {
        self.con(|w, cx| w.press(t, cx));
        self.cuadro();
    }

    pub fn escribir(&mut self, t: &str) {
        self.con(|w, cx| w.input(t, cx));
        self.cuadro();
    }

    pub fn raton(&mut self, x: f32, y: f32) {
        self.con(|w, cx| {
            let e = MouseMoveEvent { position: point(px(x), px(y)), ..Default::default() };
            w.dispatch_event(e.to_platform_input(), cx);
        });
        self.cuadro();
    }

    pub fn clic(&mut self, x: f32, y: f32) {
        self.clics(x, y, 1, MouseButton::Left);
    }

    pub fn clics(&mut self, x: f32, y: f32, n: usize, button: MouseButton) {
        self.raton(x, y);
        let position = point(px(x), px(y));
        for click_count in 1..=n {
            self.con(|w, cx| {
                let e = MouseDownEvent { button, position, click_count, ..Default::default() };
                w.dispatch_event(e.to_platform_input(), cx);
                w.render_frame(cx);
                let e = MouseUpEvent { button, position, click_count, ..Default::default() };
                w.dispatch_event(e.to_platform_input(), cx);
            });
            self.cuadro();
        }
    }

    pub fn pulsar(&mut self, id: &'static str) {
        self.con(|w, cx| w.click(id, cx));
        self.cuadro();
    }

    /// Un paso de gesto de trackpad.
    pub fn dedos(&mut self, dx: f32, dy: f32, touch_phase: TouchPhase) {
        self.desplazar(ScrollDelta::Pixels(point(px(dx), px(dy))), touch_phase, Modifiers::default());
    }

    /// Un gesto entero sin dibujar entre medias: su velocidad no depende de lo rápido que sea el equipo.
    pub fn gesto(&mut self, pasos: &[f32]) {
        self.con(|w, cx| {
            let v = w.viewport_size();
            let mut enviar = |dx: f32, touch_phase| {
                let e = ScrollEvent {
                    position: point(v.width / 2., v.height / 2.),
                    delta: ScrollDelta::Pixels(point(px(dx), px(0.))),
                    touch_phase,
                    ..Default::default()
                };
                w.dispatch_event(e.to_platform_input(), cx);
            };
            enviar(0., TouchPhase::Started);
            for dx in pasos {
                std::thread::sleep(Duration::from_millis(8));
                enviar(*dx, TouchPhase::Moved);
            }
            enviar(0., TouchPhase::Ended);
        });
        self.cuadro();
    }

    pub fn desplazar(&mut self, delta: ScrollDelta, touch_phase: TouchPhase, modifiers: Modifiers) {
        self.con(|w, cx| {
            let v = w.viewport_size();
            let position: Point<Pixels> = point(v.width / 2., v.height / 2.);
            let e = ScrollEvent { position, delta, touch_phase, modifiers, ..Default::default() };
            w.dispatch_event(e.to_platform_input(), cx);
        });
        self.cuadro();
    }
}
