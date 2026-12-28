//! Acciones y atajos.
use gpui_kit::{App, KeyBinding, actions};

actions!(
    solapa,
    [
        Salir,
        Ocultar,
        Minimizar,
        Ampliar,
        AbrirAjustes,
        BuscarCambios,
        IrABuscar,
        PantallaCompleta,
        Atras,
        Atajos,
        // Cuadrículas
        Izquierda,
        Derecha,
        Arriba,
        Abajo,
        Inicio,
        Final,
        Abrir,
        Menu,
        // Lector
        Siguiente,
        Anterior,
        LadoIzquierdo,
        LadoDerecho,
        Primera,
        Ultima,
        CambiarModo,
        CambiarSentido,
        CambiarAjuste,
        Acercar,
        Alejar,
        TamanoNormal,
        Recortar,
        Desplazar,
        Miniaturas,
        Bajar,
        Subir,
    ]
);

/// La tecla de órdenes de cada sistema.
#[cfg(target_os = "macos")]
macro_rules! cmd {
    ($t:literal) => {
        concat!("cmd-", $t)
    };
}
#[cfg(not(target_os = "macos"))]
macro_rules! cmd {
    ($t:literal) => {
        concat!("ctrl-", $t)
    };
}

pub fn instalar(cx: &mut App) {
    // Solo la cuadrícula en sí: ni el buscador ni los botones de alrededor heredan estas teclas.
    let cuadricula = Some("Rejilla");
    let lector = Some("Lector");
    cx.bind_keys([
        KeyBinding::new(cmd!("q"), Salir, None),
        KeyBinding::new(cmd!(","), AbrirAjustes, None),
        KeyBinding::new(cmd!("r"), BuscarCambios, None),
        KeyBinding::new(cmd!("f"), IrABuscar, None),
        KeyBinding::new("escape", Atras, Some("Solapa")),
        KeyBinding::new("shift-/", Atajos, cuadricula),
        KeyBinding::new("?", Atajos, cuadricula),
        KeyBinding::new("left", Izquierda, cuadricula),
        KeyBinding::new("right", Derecha, cuadricula),
        KeyBinding::new("up", Arriba, cuadricula),
        KeyBinding::new("down", Abajo, cuadricula),
        KeyBinding::new("home", Inicio, cuadricula),
        KeyBinding::new("end", Final, cuadricula),
        KeyBinding::new("enter", Abrir, cuadricula),
        KeyBinding::new("space", Abrir, cuadricula),
        KeyBinding::new("shift-f10", Menu, cuadricula),
        KeyBinding::new("left", LadoIzquierdo, lector),
        KeyBinding::new("right", LadoDerecho, lector),
        KeyBinding::new("space", Siguiente, lector),
        KeyBinding::new("shift-space", Anterior, lector),
        KeyBinding::new("pagedown", Siguiente, lector),
        KeyBinding::new("pageup", Anterior, lector),
        KeyBinding::new("down", Bajar, lector),
        KeyBinding::new("up", Subir, lector),
        KeyBinding::new("home", Primera, lector),
        KeyBinding::new("end", Ultima, lector),
        KeyBinding::new("m", CambiarModo, lector),
        KeyBinding::new("d", CambiarSentido, lector),
        KeyBinding::new("a", CambiarAjuste, lector),
        KeyBinding::new("c", Recortar, lector),
        KeyBinding::new("o", Desplazar, lector),
        KeyBinding::new("t", Miniaturas, lector),
        KeyBinding::new("+", Acercar, lector),
        KeyBinding::new("=", Acercar, lector),
        KeyBinding::new("-", Alejar, lector),
        KeyBinding::new("0", TamanoNormal, lector),
        KeyBinding::new(cmd!("="), Acercar, lector),
        // En un teclado español, «+» no necesita mayúsculas y «=» sí.
        KeyBinding::new(cmd!("+"), Acercar, lector),
        KeyBinding::new(cmd!("-"), Alejar, lector),
        KeyBinding::new(cmd!("0"), TamanoNormal, lector),
        KeyBinding::new("f", PantallaCompleta, lector),
        KeyBinding::new("shift-/", Atajos, lector),
        KeyBinding::new("?", Atajos, lector),
    ]);
    #[cfg(target_os = "macos")]
    cx.bind_keys([
        KeyBinding::new("cmd-h", Ocultar, None),
        KeyBinding::new("cmd-m", Minimizar, None),
        KeyBinding::new("ctrl-cmd-f", PantallaCompleta, None),
    ]);
    #[cfg(not(target_os = "macos"))]
    cx.bind_keys([KeyBinding::new("f11", PantallaCompleta, None), KeyBinding::new("alt-left", Atras, None)]);
}
