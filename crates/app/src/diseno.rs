//! Todas las constantes visuales. Explicadas en `docs/DISENO.md`.
use gpui_kit::{App, FontFeatures, Global, Hsla, Pixels, SpringConfig, WindowAppearance, px, rgb, rgba};
use solapa_nucleo::ajustes;
use std::{sync::Arc, time::Duration};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tema {
    pub oscuro: bool,
    pub fondo: Hsla,
    pub superficie: Hsla,
    pub elevada: Hsla,
    pub sobre: Hsla,
    pub presion: Hsla,
    pub borde: Hsla,
    pub texto: Hsla,
    pub texto_2: Hsla,
    pub texto_3: Hsla,
    pub acento: Hsla,
    pub acento_texto: Hsla,
    pub sobre_acento: Hsla,
    pub error: Hsla,
    pub velo: Hsla,
}

impl Global for Tema {}

impl Tema {
    pub fn oscuro() -> Self {
        Self {
            oscuro: true,
            fondo: rgb(0x171614).into(),
            superficie: rgb(0x201f1d).into(),
            elevada: rgb(0x2b2927).into(),
            sobre: rgba(0xffffff0f).into(),
            presion: rgba(0xffffff1a).into(),
            borde: rgba(0xffffff17).into(),
            texto: rgb(0xefece6).into(),
            texto_2: rgb(0xa8a39a).into(),
            texto_3: rgb(0x8a857c).into(),
            acento: rgb(0xf5b82e).into(),
            acento_texto: rgb(0xf5b82e).into(),
            sobre_acento: rgb(0x211f1c).into(),
            error: rgb(0xf0857a).into(),
            velo: rgba(0x00000080).into(),
        }
    }

    pub fn claro() -> Self {
        Self {
            oscuro: false,
            fondo: rgb(0xf6f6f5).into(),
            superficie: rgb(0xffffff).into(),
            elevada: rgb(0xffffff).into(),
            sobre: rgba(0x0000000d).into(),
            presion: rgba(0x00000014).into(),
            borde: rgba(0x0000001c).into(),
            texto: rgb(0x1c1b19).into(),
            texto_2: rgb(0x5f5b54).into(),
            texto_3: rgb(0x726e66).into(),
            acento: rgb(0xf5b82e).into(),
            acento_texto: rgb(0x875800).into(),
            sobre_acento: rgb(0x211f1c).into(),
            error: rgb(0xb3261e).into(),
            velo: rgba(0x00000040).into(),
        }
    }

    pub fn aplicar(preferencia: ajustes::Tema, sistema: WindowAppearance, cx: &mut App) {
        let oscuro = match preferencia {
            ajustes::Tema::Oscuro => true,
            ajustes::Tema::Claro => false,
            ajustes::Tema::Sistema => {
                matches!(sistema, WindowAppearance::Dark | WindowAppearance::VibrantDark)
            }
        };
        let t = if oscuro { Self::oscuro() } else { Self::claro() };
        if cx.try_global::<Self>() != Some(&t) {
            cx.set_global(t);
            // El cursor, la selección y el foco de los campos son de `gpui-base`.
            use gpui_kit::base::{Theme, theme_tokens::ColorTokens};
            let base = Theme::global_mut(cx);
            let mut c = if oscuro { ColorTokens::dark() } else { ColorTokens::light() };
            c.background = t.fondo;
            c.foreground = t.texto;
            c.muted_foreground = t.texto_3;
            c.primary = t.acento_texto;
            c.ring = t.acento_texto;
            c.border = t.borde;
            c.selection = t.acento.opacity(0.35);
            base.tokens.colors = c;
            cx.refresh_windows();
        }
    }
}

pub fn tema(cx: &App) -> Tema {
    cx.try_global::<Tema>().copied().unwrap_or_else(Tema::oscuro)
}

/// Tamaño y altura de línea.
pub struct Letra(pub Pixels, pub Pixels);
pub const LEYENDA: Letra = Letra(px(11.), px(14.));
pub const CUERPO: Letra = Letra(px(13.), px(18.));
pub const DESTACADO: Letra = Letra(px(15.), px(20.));
pub const TITULO: Letra = Letra(px(22.), px(28.));
pub const GRANDE: Letra = Letra(px(30.), px(36.));

/// Cifras del mismo ancho, para que los contadores no bailen.
pub fn cifras() -> FontFeatures {
    FontFeatures(Arc::new(vec![("tnum".into(), 1)]))
}

pub const E1: Pixels = px(4.);
pub const E2: Pixels = px(8.);
pub const E3: Pixels = px(12.);
pub const E4: Pixels = px(16.);
pub const E6: Pixels = px(24.);
pub const E8: Pixels = px(32.);
pub const E12: Pixels = px(48.);

pub const MARGEN: f32 = 32.;
pub const HUECO_X: f32 = 24.;
pub const HUECO_Y: f32 = 28.;
/// Título y subtítulo bajo la portada, con el aire de encima.
pub const PIE_PORTADA: f32 = 10. + 18. + 2. + 14.;
pub const PORTADA_MIN: f32 = 112.;
pub const PORTADA_MAX: f32 = 280.;

pub const RADIO_PORTADA: Pixels = px(4.);
pub const RADIO_CONTROL: Pixels = px(6.);
pub const RADIO_PANEL: Pixels = px(10.);
pub const ALTO_CONTROL: Pixels = px(30.);
pub const ALTO_BARRA: Pixels = px(52.);
/// Dónde van los botones de ventana de macOS dentro de la barra.
pub const SEMAFORO: (f32, f32) = (18., 18.);
/// Altura a la que quedan fuera de la ventana mientras se lee.
#[cfg(target_os = "macos")]
pub const SEMAFORO_FUERA: f32 = -60.;
pub const ANCHO_PANEL: Pixels = px(420.);

pub const ENTRAR: Duration = Duration::from_millis(180);
pub const SALIR: Duration = Duration::from_millis(140);
pub const FUNDIDO: Duration = Duration::from_millis(160);
/// Sin mover el ratón durante este tiempo, los controles del lector se van.
pub const CALMA: Duration = Duration::from_millis(2200);
/// Antes de esto no se enseña que algo está cargando: casi siempre llega antes.
pub const PACIENCIA: Duration = Duration::from_millis(350);

/// Resorte a partir de amortiguación y respuesta, como los describe la skill `apple-design`.
const fn resorte(amortiguacion: f32, respuesta: f32) -> SpringConfig {
    let w = 2.0 * std::f32::consts::PI / respuesta;
    SpringConfig::new(w * w, 2.0 * amortiguacion * w, 1.0)
}
/// Portada → página. Sin rebote; a los 280 ms ya no se aprecia movimiento.
pub const ABRIR: SpringConfig = resorte(1.0, 0.26);
/// Salir es algo más rápido que entrar.
pub const CERRAR: SpringConfig = resorte(1.0, 0.21);
pub const PAGINA: SpringConfig = resorte(1.0, 0.3);
pub const LIMITE: SpringConfig = resorte(1.0, 0.35);

/// `cubic-bezier(0.23, 1, 0.32, 1)`: salida fuerte para lo que entra y sale.
pub fn curva_salida(t: f32) -> f32 {
    bezier(t, 0.23, 1.0, 0.32, 1.0)
}

fn bezier(x: f32, x1: f32, y1: f32, x2: f32, y2: f32) -> f32 {
    if x <= 0.0 || x >= 1.0 {
        return x.clamp(0.0, 1.0);
    }
    let en = |t: f32, a: f32, b: f32| {
        let u = 1.0 - t;
        3.0 * u * u * t * a + 3.0 * u * t * t * b + t * t * t
    };
    // Bisección: 20 pasos bastan para una animación y nunca diverge.
    let (mut ini, mut fin) = (0.0, 1.0);
    for _ in 0..20 {
        let m = (ini + fin) / 2.0;
        if en(m, x1, x2) < x { ini = m } else { fin = m }
    }
    en((ini + fin) / 2.0, y1, y2)
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn la_curva_sale_fuerte() {
        assert_eq!((curva_salida(0.0), curva_salida(1.0)), (0.0, 1.0));
        assert!(curva_salida(0.2) > 0.6, "a un quinto del tiempo ya va por más de la mitad");
        let v: Vec<_> = (0..=20).map(|i| curva_salida(i as f32 / 20.0)).collect();
        assert!(v.windows(2).all(|w| w[1] >= w[0]));
    }

    fn contraste(a: Hsla, b: Hsla) -> f32 {
        let l = |c: Hsla| {
            let c = c.to_rgb();
            let f = |v: f32| if v <= 0.03928 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) };
            0.2126 * f(c.r) + 0.7152 * f(c.g) + 0.0722 * f(c.b)
        };
        let (a, b) = (l(a), l(b));
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }

    #[test]
    fn todo_el_texto_se_lee() {
        for t in [Tema::oscuro(), Tema::claro()] {
            for f in [t.fondo, t.superficie, t.elevada] {
                for x in [t.texto, t.texto_2, t.acento_texto, t.error] {
                    assert!(contraste(x, f) >= 4.5, "{x:?} sobre {f:?}: {}", contraste(x, f));
                }
            }
            assert!(contraste(t.texto_3, t.fondo) >= 4.5, "{}", contraste(t.texto_3, t.fondo));
            assert!(contraste(t.sobre_acento, t.acento) >= 4.5);
        }
    }
}
