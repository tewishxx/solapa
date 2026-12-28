//! La app entera manejada con teclado, ratón y gestos, en ventanas sin pantalla.
use gpui_kit::{Modifiers, MouseButton, ScrollDelta, TouchPhase, point};
use solapa_app::{asistente::Fin, biblioteca::{Cosa, Filtro}};
use solapa_nucleo::{
    biblioteca::{Clave, Portada},
    fallo::Fallo,
    lectura::{Direccion, Modo},
    motor::Rutas,
};
use solapa_pruebas::{biblioteca, ventana::{Opciones, Ventana}};
use std::{sync::LazyLock, time::Duration};

const MS: fn(u64) -> Duration = Duration::from_millis;

/// La biblioteca se genera una vez; cada prueba tiene sus propios datos de app.
static NAS: LazyLock<tempfile::TempDir> = LazyLock::new(|| {
    let t = tempfile::tempdir().unwrap();
    biblioteca::variada(t.path()).unwrap();
    t
});

fn abrir() -> (Ventana, tempfile::TempDir) {
    let t = tempfile::tempdir().unwrap();
    let mut v = Ventana::abrir(Rutas::en(t.path()), &Opciones { densidad: 1., ..Default::default() }, false);
    v.motor.agregar_carpeta(NAS.path().to_owned()).esperar().unwrap();
    let a = v.leer(|r, _| r.asistente().cloned()).unwrap();
    v.con(|_, cx| a.update(cx, |_, cx| cx.emit(Fin::Listo)));
    let m = v.motor.clone();
    v.hasta("portadas", |_, _| {
        let c = m.catalogo();
        c.volumenes.len() == 11 && c.volumenes.values().all(|v| v.portada != Portada::Pendiente)
    });
    v.durante(MS(60));
    (v, t)
}

fn clave(v: &Ventana, fin: &str) -> Clave {
    v.motor.catalogo().volumenes.values().find(|x| x.ruta.ends_with(fin)).unwrap().clave
}

fn leer(v: &mut Ventana, fin: &str) {
    let (k, r) = (clave(v, fin), v.raiz.clone());
    v.con(|w, cx| r.update(cx, |r, cx| r.leer(k, None, w, cx)));
    v.hasta("lector", |r, cx| r.lector().is_some_and(|l| l.read(cx).todo_listo() && !l.read(cx).volando()));
}

fn pagina(v: &mut Ventana) -> usize {
    v.leer(|r, cx| r.lector().unwrap().read(cx).pagina())
}

fn visibles(v: &mut Ventana) -> Vec<usize> {
    v.leer(|r, cx| r.lector().unwrap().read(cx).visibles())
}

fn en_manga_se_invierten_flechas_clics_y_gestos() {
    let (mut v, _t) = abrir();
    // ComicInfo dice que es manga.
    leer(&mut v, "Volumen 01.cbz");
    assert_eq!(v.leer(|r, cx| r.lector().unwrap().read(cx).direccion()), Direccion::DerechaAIzquierda);
    assert_eq!(visibles(&mut v), [0], "la portada va sola");
    v.tecla("left");
    assert_eq!(visibles(&mut v), [1, 2]);
    v.tecla("right");
    assert_eq!(visibles(&mut v), [0]);
    v.clic(100., 400.);
    assert_eq!(visibles(&mut v), [1, 2], "el lado izquierdo avanza");
    v.clic(1140., 400.);
    assert_eq!(visibles(&mut v), [0]);
    v.tecla("space");
    v.tecla("shift-space");
    assert_eq!(visibles(&mut v), [0], "espacio avanza siempre, en cualquier dirección");
    // Arrastrar hacia la derecha descubre la página de la izquierda: la siguiente en manga.
    arrastrar(&mut v, 90., 10);
    assert_eq!(visibles(&mut v), [1, 2]);
    // Al pulsar D cambia el sentido y se recuerda en la serie.
    v.tecla("d");
    v.tecla("right");
    assert_eq!(visibles(&mut v), [3, 4]);
    let k = clave(&v, "Volumen 01.cbz");
    let de = v.motor.de_serie(v.motor.catalogo().serie_del_volumen(k).unwrap().id);
    assert_eq!(de.direccion, Some(Direccion::IzquierdaADerecha));
}

fn arrastrar(v: &mut Ventana, paso: f32, n: usize) {
    v.dedos(0., 0., TouchPhase::Started);
    for _ in 0..n {
        std::thread::sleep(MS(8));
        v.dedos(paso, 0., TouchPhase::Moved);
    }
    v.dedos(0., 0., TouchPhase::Ended);
}

fn el_gesto_decide_por_distancia_y_velocidad() {
    let (mut v, _t) = abrir();
    leer(&mut v, "v01.cbr");
    // Un empujón corto y parado vuelve a su sitio.
    v.dedos(0., 0., TouchPhase::Started);
    v.dedos(-120., 0., TouchPhase::Moved);
    std::thread::sleep(MS(80));
    v.dedos(0., 0., TouchPhase::Ended);
    assert_eq!(pagina(&mut v), 0);
    // Uno rápido basta aunque sea corto.
    arrastrar(&mut v, -60., 4);
    assert_eq!(pagina(&mut v), 1);
    // La inercia que manda el sistema después no pasa más páginas.
    for _ in 0..30 {
        v.dedos(-40., 0., TouchPhase::Moved);
    }
    assert_eq!(pagina(&mut v), 1);
    // Ir y volver en el mismo gesto es arrepentirse.
    v.dedos(0., 0., TouchPhase::Started);
    for d in [-200., -300., -200., 60., 60., 60.] {
        std::thread::sleep(MS(8));
        v.dedos(d, 0., TouchPhase::Moved);
    }
    v.dedos(0., 0., TouchPhase::Ended);
    assert_eq!(pagina(&mut v), 1);
    // En el primer pliego hacia atrás no hay nada: goma y vuelta.
    v.tecla("home");
    arrastrar(&mut v, 90., 10);
    assert_eq!(pagina(&mut v), 0);
}

fn rueda_zoom_y_doble_clic() {
    let (mut v, _t) = abrir();
    leer(&mut v, "v01.cbr");
    let zoom = |v: &mut Ventana| v.leer(|r, cx| r.lector().unwrap().read(cx).zoom());
    v.desplazar(ScrollDelta::Lines(point(0., -1.)), TouchPhase::Moved, Modifiers::default());
    assert_eq!(pagina(&mut v), 1, "una muesca, una página");
    v.clics(620., 420., 2, MouseButton::Left);
    assert!(zoom(&mut v) > 2.);
    v.clic(100., 400.);
    assert_eq!(pagina(&mut v), 1, "con la lupa puesta un clic no pasa página");
    v.clics(620., 420., 2, MouseButton::Left);
    assert_eq!(zoom(&mut v), 1.);
    v.tecla("+");
    assert!(zoom(&mut v) > 1.2);
    v.tecla("0");
    assert_eq!(zoom(&mut v), 1.);
    v.desplazar(ScrollDelta::Lines(point(0., 1.)), TouchPhase::Moved, Modifiers { control: true, ..Default::default() });
    assert!(zoom(&mut v) > 1.05);
}

fn modos_final_y_siguiente_volumen() {
    let (mut v, _t) = abrir();
    leer(&mut v, "Volumen 01.cbz");
    v.tecla("m");
    assert_eq!(v.leer(|r, cx| r.lector().unwrap().read(cx).modo()), Modo::Tira);
    v.tecla("m");
    assert_eq!(visibles(&mut v).len(), 1);
    v.tecla("m");
    v.tecla("o");
    assert_eq!(visibles(&mut v), [0, 1], "emparejado desplazado");
    v.tecla("o");
    v.tecla("end");
    let k = clave(&v, "Volumen 01.cbz");
    assert_eq!(visibles(&mut v), [11]);
    v.tecla("space");
    assert!(v.leer(|r, cx| r.lector().unwrap().read(cx).en_el_final()));
    let c = v.motor.clone();
    v.hasta("leído", |_, _| {
        let c = c.catalogo();
        c.progreso_de(&c.volumenes[&k]).leido
    });
    v.cuadro();
    v.tecla("enter");
    v.hasta("siguiente volumen", |r, cx| r.lector().is_some_and(|l| l.read(cx).clave != k && l.read(cx).todo_listo()));
    assert_eq!(v.leer(|r, cx| r.lector().unwrap().read(cx).clave), clave(&v, "Volumen 02.cbz"));
    // Volver a abrir el primero, ya leído, empieza por el principio.
    v.tecla("escape");
    v.hasta("cerrado", |r, _| r.lector().is_none());
    leer(&mut v, "Volumen 01.cbz");
    assert_eq!(pagina(&mut v), 0);
}

fn se_sigue_donde_se_dejo_y_abrir_se_puede_interrumpir() {
    let (mut v, _t) = abrir();
    leer(&mut v, "Cobre.pdf");
    v.tecla("right");
    v.tecla("right");
    v.tecla("escape");
    v.hasta("cerrado", |r, _| r.lector().is_none());
    leer(&mut v, "Cobre.pdf");
    assert_eq!(visibles(&mut v), [3, 4]);
    v.tecla("escape");
    v.hasta("cerrado", |r, _| r.lector().is_none());
    // Escape a mitad de la apertura: vuelve sin quedarse a medias.
    let (k, r) = (clave(&v, "Volumen 03.cbz"), v.raiz.clone());
    v.con(|w, cx| r.update(cx, |r, cx| r.leer(k, None, w, cx)));
    v.durante(MS(40));
    assert!(v.leer(|r, cx| r.lector().unwrap().read(cx).volando()));
    v.tecla("escape");
    v.hasta("cerrado", |r, _| r.lector().is_none());
    // El teclado vuelve a la cuadrícula.
    v.tecla("right");
    v.tecla("enter");
}

fn lo_roto_se_explica_y_no_cierra_nada() {
    let (mut v, _t) = abrir();
    for f in ["cortado.cbz", "con clave.cbz", "no es un comic.cbz"] {
        let (k, r) = (clave(&v, f), v.raiz.clone());
        v.con(|w, cx| r.update(cx, |r, cx| r.leer(k, None, w, cx)));
        v.durante(MS(300));
        assert!(v.leer(|r, _| r.lector().is_some()));
        v.tecla("escape");
        v.hasta("cerrado", |r, _| r.lector().is_none());
    }
}

fn buscar_filtrar_y_moverse_con_el_teclado() {
    let (mut v, _t) = abrir();
    let b = v.leer(|r, _| r.biblioteca().clone());
    let n = |v: &mut Ventana| v.leer(|r, cx| r.biblioteca().read(cx).lista().len());
    let todas = n(&mut v);
    v.tecla(if cfg!(target_os = "macos") { "cmd-f" } else { "ctrl-f" });
    v.escribir("ORBITA");
    assert_eq!(n(&mut v), 1, "sin tilde y en mayúsculas encuentra «Órbita»");
    v.con(|w, cx| b.update(cx, |b, cx| b.buscar("", w, cx)));
    assert_eq!(n(&mut v), todas);
    let k = clave(&v, "v01.cbr");
    v.motor.marcar_leido(&[k], true);
    v.durante(MS(400));
    v.con(|_, cx| b.update(cx, |b, cx| b.filtrar(Filtro::EnCurso, cx)));
    let serie = v.motor.catalogo().serie_del_volumen(k).unwrap().id;
    assert_eq!(v.leer(|r, cx| r.biblioteca().read(cx).lista().to_vec()), [Cosa::Serie(serie)]);
    // Abrir la serie y volver.
    v.con(|w, cx| b.update(cx, |b, cx| gpui_kit::Focusable::focus_handle(b, cx).focus(w, cx)));
    v.tecla("right");
    v.tecla("enter");
    assert_eq!(v.leer(|r, cx| r.biblioteca().read(cx).serie_abierta()), Some(serie));
    v.tecla("escape");
    assert_eq!(v.leer(|r, cx| r.biblioteca().read(cx).serie_abierta()), None);
}

fn el_asistente_distingue_los_fallos() {
    let t = tempfile::tempdir().unwrap();
    let mut v = Ventana::abrir(Rutas::en(t.path()), &Opciones { densidad: 1., ..Default::default() }, false);
    let a = v.leer(|r, _| r.asistente().cloned()).unwrap();
    for (dir, esperado) in [("127.0.0.1:1", Fallo::SmbDesactivado), ("no-existe.invalid", Fallo::NasNoEncontrado)] {
        v.con(|w, cx| a.update(cx, |a, cx| a.rellenar(dir, "u", "c", w, cx)));
        v.pulsar("conectar");
        let a2 = a.clone();
        v.hasta("fallo", |_, cx| !a2.read(cx).conectando() && a2.read(cx).fallo() == Some(&esperado));
    }
}

/// macOS solo deja crear su plataforma en el hilo principal, así que cada prueba corre en su propio proceso.
const PRUEBAS: &[(&str, fn())] = &[
    ("en_manga_se_invierten_flechas_clics_y_gestos", en_manga_se_invierten_flechas_clics_y_gestos),
    ("el_gesto_decide_por_distancia_y_velocidad", el_gesto_decide_por_distancia_y_velocidad),
    ("rueda_zoom_y_doble_clic", rueda_zoom_y_doble_clic),
    ("modos_final_y_siguiente_volumen", modos_final_y_siguiente_volumen),
    ("se_sigue_donde_se_dejo_y_abrir_se_puede_interrumpir", se_sigue_donde_se_dejo_y_abrir_se_puede_interrumpir),
    ("lo_roto_se_explica_y_no_cierra_nada", lo_roto_se_explica_y_no_cierra_nada),
    ("buscar_filtrar_y_moverse_con_el_teclado", buscar_filtrar_y_moverse_con_el_teclado),
    ("el_asistente_distingue_los_fallos", el_asistente_distingue_los_fallos),
];

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if let [marca, nombre] = args.as_slice()
        && marca == "--solo"
    {
        let (_, f) = PRUEBAS.iter().find(|(n, _)| n == nombre).expect("prueba conocida");
        return f();
    }
    let filtro = args.iter().find(|a| !a.starts_with('-')).cloned().unwrap_or_default();
    let elegidas: Vec<_> = PRUEBAS.iter().filter(|(n, _)| n.contains(&filtro)).collect();
    let yo = std::env::current_exe().expect("ruta propia");
    let turno = std::sync::atomic::AtomicUsize::new(0);
    let fallos = std::sync::atomic::AtomicUsize::new(0);
    std::thread::scope(|s| {
        for _ in 0..4 {
            s.spawn(|| {
                while let Some((n, _)) = elegidas.get(turno.fetch_add(1, std::sync::atomic::Ordering::Relaxed)) {
                    let r = std::process::Command::new(&yo).args(["--solo", n]).output().expect("lanzar la prueba");
                    println!("test {n} ... {}", if r.status.success() { "ok" } else { "FAILED" });
                    if !r.status.success() {
                        fallos.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                        eprintln!("---- {n}\n{}", String::from_utf8_lossy(&r.stderr));
                    }
                }
            });
        }
    });
    if fallos.into_inner() > 0 {
        std::process::exit(1);
    }
}
