//! Lo poco que hay que pedirle directamente a cada sistema operativo.

/// Esconde o devuelve los botones de ventana de macOS: sobre la página no queda nada más que la página.
/// Se sacan por arriba de la barra porque GPUI no permite ocultarlos.
#[cfg(target_os = "macos")]
pub fn semaforo(visible: bool, w: &gpui_kit::Window) {
    use gpui_kit::{point, px};
    let (x, y) = crate::diseno::SEMAFORO;
    w.set_traffic_light_position(point(px(x), px(if visible { y } else { crate::diseno::SEMAFORO_FUERA })));
}

#[cfg(not(target_os = "macos"))]
pub fn semaforo(_visible: bool, _w: &gpui_kit::Window) {}

/// Oculta el puntero hasta que se mueva el ratón. El propio sistema lo devuelve.
#[cfg(target_os = "macos")]
pub fn ocultar_puntero() {
    objc2_app_kit::NSCursor::setHiddenUntilMouseMoves(true);
}

/// En Windows el contador de `ShowCursor` tiene que quedar siempre como estaba.
#[cfg(windows)]
static OCULTO: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

#[cfg(windows)]
pub fn ocultar_puntero() {
    if !OCULTO.swap(true, std::sync::atomic::Ordering::Relaxed) {
        // SAFETY: función sin requisitos; se llama desde el hilo de la ventana.
        unsafe { windows_sys::Win32::UI::WindowsAndMessaging::ShowCursor(0) };
    }
}

/// Devuelve el puntero. En macOS lo hace el sistema al mover el ratón.
pub fn mostrar_puntero() {
    #[cfg(windows)]
    if OCULTO.swap(false, std::sync::atomic::Ordering::Relaxed) {
        // SAFETY: deshace exactamente una llamada anterior a `ShowCursor(0)`.
        unsafe { windows_sys::Win32::UI::WindowsAndMessaging::ShowCursor(1) };
    }
}

#[cfg(not(any(target_os = "macos", windows)))]
pub fn ocultar_puntero() {}
