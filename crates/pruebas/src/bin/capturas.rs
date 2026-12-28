//! Recorre la app y guarda una captura de cada pantalla: `capturas <carpeta de trabajo> <salida> [filtro]`.
use gpui_kit::{MouseButton, TouchPhase};
use solapa_app::biblioteca::Filtro;
use solapa_nucleo::{
    ajustes::{Idioma, Tema},
    biblioteca::Portada,
    fuente::busqueda::Equipo,
    lectura::Modo,
    motor::Rutas,
};
use solapa_pruebas::{
    biblioteca,
    ventana::{Opciones, Ventana},
};
use std::{
    path::{Path, PathBuf},
    time::Duration,
};

const MS: fn(u64) -> Duration = Duration::from_millis;

fn listo(v: &mut Ventana) {
    let m = v.motor.clone();
    v.hasta("portadas", |_, _| {
        let c = m.catalogo();
        !c.volumenes.is_empty() && c.volumenes.values().filter(|v| v.portada == Portada::Pendiente).count() == 0
    });
    v.durante(MS(400));
}

fn lector_listo(v: &mut Ventana) {
    v.hasta("páginas", |r, cx| r.lector().is_some_and(|l| l.read(cx).todo_listo() && !l.read(cx).volando()));
    v.durante(MS(120));
}

fn clave(v: &Ventana, fin: &str) -> solapa_nucleo::biblioteca::Clave {
    v.motor.catalogo().volumenes.values().find(|x| x.ruta.ends_with(fin)).unwrap_or_else(|| panic!("falta {fin}")).clave
}

fn leer(v: &mut Ventana, fin: &str) {
    let k = clave(v, fin);
    let r = v.raiz.clone();
    v.con(|w, cx| r.update(cx, |r, cx| r.leer(k, None, w, cx)));
    lector_listo(v);
}

fn cerrar_lector(v: &mut Ventana) {
    v.tecla("escape");
    v.hasta("biblioteca", |r, _| r.lector().is_none());
}

fn normal(base: &Path, sal: &Path, tema: Tema, idioma: Idioma, sufijo: &str) {
    let nas = base.join("escaparate");
    let rutas = Rutas::en(base.join(format!("app{sufijo}")));
    let o = Opciones { tema, idioma, ..Default::default() };
    let mut v = Ventana::abrir(rutas, &o, true);
    let s = |n: &str| sal.join(format!("{n}{sufijo}.png"));

    // Asistente.
    if v.motor.ajustes().bibliotecas.is_empty() {
        let a = v.leer(|r, _| r.asistente().cloned()).expect("asistente");
        v.capturar(&s("01-bienvenida-vacia"));
        v.con(|_, cx| {
            a.update(cx, |a, cx| {
                a.hallado(Equipo { nombre: "DiskStation".into(), direccion: "192.168.1.20".into() }, cx);
                a.hallado(Equipo { nombre: "Estudio".into(), direccion: "192.168.1.34".into() }, cx);
            });
        });
        v.con(|w, cx| {
            let puerto = std::env::var("SOLAPA_SMB_DIRECCION").unwrap_or_else(|_| "127.0.0.1:1".into());
            a.update(cx, |a, cx| a.rellenar(&puerto, "lector", "incorrecta", w, cx));
            a.update(cx, |a, cx| a.conectar(cx));
        });
        let a2 = a.clone();
        v.hasta("fallo de acceso", |_, cx| a2.read(cx).fallo().is_some());
        v.capturar(&s("02-bienvenida-error"));
        if let (Ok(d), Ok(u), Ok(c)) = (
            std::env::var("SOLAPA_SMB_DIRECCION"),
            std::env::var("SOLAPA_SMB_USUARIO"),
            std::env::var("SOLAPA_SMB_CLAVE"),
        ) {
            v.con(|w, cx| {
                a.update(cx, |a, cx| {
                    a.rellenar(&d, &u, &c, w, cx);
                    a.conectar(cx)
                })
            });
            let a2 = a.clone();
            v.hasta("carpetas", |_, cx| a2.read(cx).eligiendo());
            v.capturar(&s("03-elegir-carpeta"));
        }
        let m = v.motor.clone();
        m.agregar_carpeta(nas).esperar().expect("biblioteca local");
        v.con(|w, cx| w.dispatch_action(Box::new(solapa_app::acciones::Atras), cx));
        let r = v.raiz.clone();
        v.con(|_, cx| a.update(cx, |_, cx| cx.emit(solapa_app::asistente::Fin::Listo)));
        v.con(|_, cx| r.update(cx, |_, cx| cx.notify()));
        v.cuadro();
        v.capturar(&s("04-primera-carga"));
    }
    listo(&mut v);
    // Algo de historia para que «Seguir leyendo» tenga sentido.
    for (f, p, t) in [
        ("Faro del Norte v01.cbz", 7, 24),
        ("La Niebla v01.cbz", 15, 24),
        ("Órbita Nueve v02.cbz", 1, 3),
        ("Trenes de Noche v01.cbz", 1, 3),
    ] {
        v.motor.anotar_pagina(clave(&v, f), p, t, false);
    }
    v.motor.marcar_leido(
        &[clave(&v, "Órbita Nueve v01.cbz"), clave(&v, "Ciudad Cobre v01.cbz"), clave(&v, "Papel y Tinta v01.cbz")],
        true,
    );
    v.durante(MS(600));
    v.capturar(&s("05-biblioteca"));
    v.tecla("right");
    v.tecla("down");
    v.tecla("right");
    v.capturar(&s("06-foco-teclado"));
    v.clics(500., 520., 1, MouseButton::Right);
    v.capturar(&s("07-menu"));
    v.tecla("escape");
    let b = v.leer(|r, _| r.biblioteca().clone());
    v.con(|w, cx| b.update(cx, |b, cx| b.buscar("canción", w, cx)));
    v.durante(MS(200));
    v.capturar(&s("08-busqueda"));
    v.con(|w, cx| b.update(cx, |b, cx| b.buscar("zzz", w, cx)));
    v.capturar(&s("09-sin-resultados"));
    v.con(|w, cx| {
        b.update(cx, |b, cx| {
            b.buscar("", w, cx);
            b.filtrar(Filtro::Todo, cx)
        })
    });

    let serie = v.motor.catalogo().serie_del_volumen(clave(&v, "Órbita Nueve v01.cbz")).expect("serie").id;
    v.con(|_, cx| b.update(cx, |b, cx| b.abrir_serie(Some(serie), cx)));
    v.durante(MS(300));
    v.capturar(&s("10-serie"));
    v.con(|_, cx| b.update(cx, |b, cx| b.abrir_serie(None, cx)));

    let r = v.raiz.clone();
    v.con(|w, cx| r.update(cx, |r, cx| r.abrir_ajustes(w, cx)));
    v.durante(MS(300));
    v.capturar(&s("11-ajustes"));
    v.tecla("escape");
    v.durante(MS(250));

    // Lector.
    leer(&mut v, "Faro del Norte v01.cbz");
    let l = v.leer(|r, _| r.lector().cloned()).expect("lector");
    let ir = |v: &mut Ventana, p: usize| {
        v.con(|_, cx| l.update(cx, |l, cx| l.ir_a(p, cx)));
        lector_listo(v);
    };
    // Dos páginas de verdad, y luego la 8, que va sola delante de una apaisada.
    ir(&mut v, 3);
    v.capturar(&s("12-lector-manga-doble"));
    ir(&mut v, 7);
    v.con(|_, cx| l.update(cx, |l, cx| l.mostrar_controles(true, cx)));
    v.durante(MS(500));
    v.capturar(&s("13-lector-controles"));
    v.pulsar("lector-opciones");
    v.durante(MS(150));
    v.capturar(&s("14-lector-opciones"));
    v.tecla("escape");
    v.con(|_, cx| l.update(cx, |l, cx| l.poner_modo(Modo::Unica, cx)));
    lector_listo(&mut v);
    v.capturar(&s("15-lector-unica"));
    v.tecla("?");
    v.capturar(&s("16-atajos"));
    v.tecla("escape");
    v.con(|_, cx| l.update(cx, |l, cx| l.poner_modo(Modo::Doble, cx)));
    v.tecla("end");
    lector_listo(&mut v);
    v.tecla("space");
    v.durante(MS(300));
    v.capturar(&s("17-fin"));
    v.tecla("escape");
    cerrar_lector(&mut v);
    leer(&mut v, "Astronautas v02.cbz");
    v.tecla("end");
    v.tecla("space");
    v.durante(MS(300));
    v.capturar(&s("17b-fin-siguiente"));
    v.tecla("escape");
    cerrar_lector(&mut v);
    leer(&mut v, "Azotea cap 1.cbz");
    v.dedos(0., 0., TouchPhase::Started);
    v.dedos(0., -900., TouchPhase::Moved);
    v.dedos(0., 0., TouchPhase::Ended);
    lector_listo(&mut v);
    v.capturar(&s("18-tira"));
    cerrar_lector(&mut v);
}

fn vuelo(base: &Path, sal: &Path) {
    let mut v = Ventana::abrir(Rutas::en(base.join("app")), &Opciones::default(), true);
    listo(&mut v);
    v.clic(150., 300.);
    let mut n = 0;
    while v.leer(|r, cx| r.lector().is_some_and(|l| l.read(cx).volando())) && n < 12 {
        v.capturar(&sal.join(format!("vuelo-{n:02}.png")));
        n += 1;
    }
    lector_listo(&mut v);
    v.tecla("escape");
    for m in 0..8 {
        v.capturar(&sal.join(format!("vuelta-{m:02}.png")));
    }
}

fn dificil(base: &Path, sal: &Path) {
    let nas = base.join("dificil");
    biblioteca::dificil(&nas).expect("biblioteca difícil");
    let mut v = Ventana::abrir(Rutas::en(base.join("app-dificil")), &Opciones::default(), true);
    if v.motor.ajustes().bibliotecas.is_empty() {
        v.motor.agregar_carpeta(nas).esperar().expect("biblioteca");
        let a = v.leer(|r, _| r.asistente().cloned()).expect("asistente");
        v.con(|_, cx| a.update(cx, |_, cx| cx.emit(solapa_app::asistente::Fin::Listo)));
    }
    listo(&mut v);
    v.capturar(&sal.join("d1-biblioteca.png"));
    let b = v.leer(|r, _| r.biblioteca().clone());
    for (n, f) in [("d2-serie-1200", "Interminable 0001.cbz"), ("d3-serie-larga", "Segunda parte.cbz")] {
        let s = v.motor.catalogo().serie_del_volumen(clave(&v, f)).expect("serie").id;
        v.con(|_, cx| b.update(cx, |b, cx| b.abrir_serie(Some(s), cx)));
        v.durante(MS(400));
        v.capturar(&sal.join(format!("{n}.png")));
    }
    v.con(|_, cx| b.update(cx, |b, cx| b.abrir_serie(None, cx)));
    let k = clave(&v, "Rota 1.cbz");
    let r = v.raiz.clone();
    v.con(|w, cx| r.update(cx, |r, cx| r.leer(k, None, w, cx)));
    v.durante(MS(500));
    v.capturar(&sal.join("d4-volumen-roto.png"));
    cerrar_lector(&mut v);
    drop(v);
    // Ventana mínima y biblioteca vacía.
    let o = Opciones { ancho: 640., alto: 480., ..Default::default() };
    let mut v = Ventana::abrir(Rutas::en(base.join("app-dificil")), &o, true);
    listo(&mut v);
    v.capturar(&sal.join("d5-minima.png"));
    leer(&mut v, "Interminable 0003.cbz");
    let l = v.leer(|r, _| r.lector().cloned()).expect("lector");
    v.con(|_, cx| l.update(cx, |l, cx| l.mostrar_controles(false, cx)));
    v.durante(MS(200));
    v.capturar(&sal.join("d6-lector-minimo.png"));
    drop(v);
    let vacia = base.join("vacia");
    std::fs::create_dir_all(&vacia).expect("carpeta vacía");
    let mut v = Ventana::abrir(Rutas::en(base.join("app-vacia")), &Opciones::default(), true);
    v.motor.agregar_carpeta(vacia).esperar().expect("biblioteca");
    if let Some(a) = v.leer(|r, _| r.asistente().cloned()) {
        v.con(|_, cx| a.update(cx, |_, cx| cx.emit(solapa_app::asistente::Fin::Listo)));
    }
    v.durante(MS(700));
    v.capturar(&sal.join("d7-vacia.png"));
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let (base, sal) = (PathBuf::from(&a[1]), PathBuf::from(&a[2]));
    let que = a.get(3).map_or("oscuro", String::as_str);
    biblioteca::escaparate(&base.join("escaparate")).expect("escaparate");
    match que {
        "oscuro" => normal(&base, &sal, Tema::Oscuro, Idioma::Espanol, ""),
        "claro" => normal(&base, &sal, Tema::Claro, Idioma::Ingles, "-claro"),
        "vuelo" => vuelo(&base, &sal),
        "dificil" => dificil(&base, &sal),
        _ => eprintln!("oscuro | claro | vuelo | dificil"),
    }
}
