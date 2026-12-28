//! Lo poco que hay que pedirle directamente a cada sistema operativo.

/// Oculta el puntero hasta que se mueva el ratón. El propio sistema lo devuelve.
#[cfg(target_os = "macos")]
pub fn ocultar_puntero() {
    objc2_app_kit::NSCursor::setHiddenUntilMouseMoves(true);
}

#[cfg(windows)]
pub fn ocultar_puntero() {
    // SAFETY: `SetCursor` admite un puntero nulo para ocultarlo; Windows lo repone en el siguiente movimiento.
    unsafe {
        windows_sys::Win32::UI::WindowsAndMessaging::SetCursor(std::ptr::null_mut());
    }
}

#[cfg(not(any(target_os = "macos", windows)))]
pub fn ocultar_puntero() {}
