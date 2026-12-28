#![cfg_attr(windows, windows_subsystem = "windows")]
use solapa_nucleo::motor::Rutas;

fn main() {
    registro::iniciar();
    // `SOLAPA_DATOS` usa otra carpeta: útil para probar sin tocar la biblioteca de verdad.
    let rutas = match std::env::var_os("SOLAPA_DATOS") {
        Some(d) => Rutas::en(d),
        None => match Rutas::del_sistema() {
            Ok(r) => r,
            Err(f) => {
                log::error!("{f}");
                return;
            }
        },
    };
    solapa_app::abrir(rutas);
}

/// Registro mínimo por la salida de error. Los mensajes no llevan rutas ni credenciales.
mod registro {
    struct Salida;
    impl log::Log for Salida {
        fn enabled(&self, m: &log::Metadata<'_>) -> bool {
            m.target().starts_with("solapa") || m.level() <= log::Level::Warn
        }
        fn log(&self, r: &log::Record<'_>) {
            if self.enabled(r.metadata()) {
                eprintln!("[{}] {}", r.level(), r.args());
            }
        }
        fn flush(&self) {}
    }
    pub fn iniciar() {
        let nivel = if std::env::var_os("SOLAPA_REGISTRO").is_some() {
            log::LevelFilter::Debug
        } else {
            log::LevelFilter::Warn
        };
        if log::set_logger(&Salida).is_ok() {
            log::set_max_level(nivel);
        }
    }
}
