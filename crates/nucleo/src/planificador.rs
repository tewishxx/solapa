//! Reparte el trabajo pesado entre hilos con prioridades.
//!
//! Cada hilo solo acepta ciertos turnos, así que un NAS colgado puede bloquear a los de las portadas sin que la
//! página visible se quede sin hilo. Un pánico en un trabajo se contiene: quien espera recibe un error.
use crate::cancelacion::Cancelacion;
use parking_lot::{Condvar, Mutex};
use std::{
    collections::VecDeque,
    panic::{AssertUnwindSafe, catch_unwind},
    sync::Arc,
    thread,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(usize)]
pub enum Turno {
    /// La página que se está mirando.
    Visible,
    /// Las que vienen después.
    Precarga,
    /// Portadas que ya están en disco: rápidas y sin red.
    Miniatura,
    /// Portadas que hay que sacar del NAS.
    Portada,
    /// Escaneo y relleno de portadas.
    Escaneo,
    /// Recorrer un archivo sólido entero.
    Extraccion,
    /// Descargas para leer sin conexión.
    Descarga,
}
const TURNOS: usize = 7;

/// Qué atiende cada hilo, por orden de preferencia.
const HILOS: &[&[Turno]] = &[
    &[Turno::Visible],
    &[Turno::Visible, Turno::Precarga],
    &[Turno::Visible, Turno::Miniatura, Turno::Precarga],
    &[Turno::Miniatura, Turno::Precarga],
    &[Turno::Portada],
    &[Turno::Portada],
    &[Turno::Escaneo],
    &[Turno::Extraccion],
    &[Turno::Descarga],
];

type Trabajo = Box<dyn FnOnce() + Send>;

#[derive(Default)]
struct Colas {
    colas: [VecDeque<(Cancelacion, Trabajo)>; TURNOS],
    cerrado: bool,
}

pub struct Planificador {
    estado: Arc<(Mutex<Colas>, Condvar)>,
}

impl Default for Planificador {
    fn default() -> Self {
        Self::nuevo()
    }
}

impl Planificador {
    pub fn nuevo() -> Self {
        let estado = Arc::new((Mutex::new(Colas::default()), Condvar::new()));
        for (i, turnos) in HILOS.iter().enumerate() {
            let e = estado.clone();
            let r = thread::Builder::new()
                .name(format!("solapa-{i}"))
                // Los decodificadores recursivos reciben archivos hostiles: pila de sobra.
                .stack_size(16 << 20)
                .spawn(move || trabajar(&e, turnos));
            if let Err(e) = r {
                log::error!("no se pudo crear el hilo {i}: {e}");
            }
        }
        Self { estado }
    }

    pub fn encolar(&self, t: Turno, c: &Cancelacion, f: impl FnOnce() + Send + 'static) {
        let (m, aviso) = &*self.estado;
        m.lock().colas[t as usize].push_back((c.clone(), Box::new(f)));
        aviso.notify_all();
    }
}

impl Drop for Planificador {
    fn drop(&mut self) {
        let (m, aviso) = &*self.estado;
        let mut c = m.lock();
        c.cerrado = true;
        let pendientes = std::mem::take(&mut c.colas);
        drop(c);
        drop(pendientes);
        aviso.notify_all();
    }
}

fn trabajar(estado: &(Mutex<Colas>, Condvar), turnos: &[Turno]) {
    let (m, aviso) = estado;
    loop {
        let siguiente = {
            let mut c = m.lock();
            loop {
                if c.cerrado {
                    return;
                }
                let t = turnos.iter().find_map(|t| {
                    let cola = &mut c.colas[*t as usize];
                    match t {
                        // Al desplazarse deprisa, lo último pedido es lo que se está viendo.
                        Turno::Miniatura | Turno::Portada => cola.pop_back(),
                        _ => cola.pop_front(),
                    }
                });
                match t {
                    Some(t) => break t,
                    None => aviso.wait(&mut c),
                }
            }
        };
        let (c, f) = siguiente;
        if c.cancelada() {
            continue;
        }
        if catch_unwind(AssertUnwindSafe(f)).is_err() {
            log::error!("un trabajo falló de forma inesperada; se descarta y se sigue");
        }
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use std::{sync::mpsc::channel, time::Duration};

    const T: Duration = Duration::from_secs(5);

    #[test]
    fn la_pagina_visible_no_espera_a_un_nas_colgado() {
        let p = Planificador::nuevo();
        let c = Cancelacion::nueva();
        let (abrir, puerta) = std::sync::mpsc::sync_channel::<()>(0);
        let puerta = Arc::new(Mutex::new(puerta));
        for t in [Turno::Portada, Turno::Precarga, Turno::Escaneo, Turno::Miniatura].repeat(10) {
            let puerta = puerta.clone();
            p.encolar(t, &c, move || {
                let _ = puerta.lock().recv();
            });
        }
        let (tx, rx) = channel();
        p.encolar(Turno::Visible, &c, move || tx.send(1).unwrap());
        assert_eq!(rx.recv_timeout(T), Ok(1));
        drop(abrir);
    }

    #[test]
    fn lo_cancelado_no_se_ejecuta_y_un_panico_no_mata_el_hilo() {
        let p = Planificador::nuevo();
        let (c, viva) = (Cancelacion::nueva(), Cancelacion::nueva());
        c.cancelar();
        let (tx, rx) = channel();
        let t2 = tx.clone();
        p.encolar(Turno::Escaneo, &c, move || t2.send("cancelado").unwrap());
        p.encolar(Turno::Escaneo, &viva, || panic!("archivo hostil (esperado en la prueba)"));
        p.encolar(Turno::Escaneo, &viva, move || tx.send("sigue").unwrap());
        assert_eq!(rx.recv_timeout(T), Ok("sigue"));
    }
}
