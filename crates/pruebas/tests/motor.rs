//! El motor entero sobre una carpeta local: de encontrar los archivos a leer sus páginas.
use futures_util::StreamExt;
use solapa_nucleo::{
    biblioteca::{Catalogo, Clave, EstadoLectura, Portada, Volumen},
    fallo::Fallo,
    imagen::Pedido,
    motor::{Evento, Motor, Rutas},
};
use solapa_pruebas::biblioteca;
use std::{
    sync::Arc,
    time::{Duration, Instant},
};

const P: Pedido = Pedido { ancho: 300, alto: 450, recortar: false };

fn hasta(que: &str, mut f: impl FnMut() -> bool) {
    let t = Instant::now();
    while !f() {
        assert!(t.elapsed() < Duration::from_secs(20), "no llegó: {que}");
        std::thread::sleep(Duration::from_millis(15));
    }
}

fn vol(c: &Catalogo, fin: &str) -> Arc<Volumen> {
    c.volumenes.values().find(|v| v.ruta.ends_with(fin)).unwrap_or_else(|| panic!("falta {fin}")).clone()
}

fn listo(m: &Motor, n: usize) -> bool {
    let c = m.catalogo();
    c.volumenes.len() == n && c.volumenes.values().all(|v| v.portada != Portada::Pendiente)
}

#[test]
fn de_la_carpeta_a_la_pagina() {
    let t = tempfile::tempdir().unwrap();
    let nas = t.path().join("nas");
    biblioteca::variada(&nas).unwrap();
    let rutas = Rutas::en(t.path().join("app"));
    let (m, _ev) = Motor::iniciar(rutas.clone()).unwrap();
    m.agregar_carpeta(nas.clone()).esperar().unwrap();
    hasta("escaneo y portadas", || listo(&m, 11));

    let c = m.catalogo();
    let series: Vec<_> = c.series.iter().map(|s| (s.titulo.as_str(), s.volumenes.len())).collect();
    assert!(series.contains(&("Faro del Norte", 3)) && series.contains(&("Marea Baja", 2)), "{series:?}");
    assert!(series.contains(&("La Niebla", 1)) && series.contains(&("Órbita Nueve", 1)), "{series:?}");
    for (f, rota) in [
        ("Volumen 01.cbz", false),
        ("v02.cbr", false),
        ("01.cb7", false),
        ("Cobre.pdf", false),
        ("Tomo 1", false),
        ("cortado.cbz", true),
        ("con clave.cbz", true),
        ("no es un comic.cbz", true),
    ] {
        let v = vol(&c, f);
        assert_eq!(matches!(v.portada, Portada::Rota(_)), rota, "{f}: {:?}", v.portada);
        assert_eq!(m.portada(v.clave, 200).esperar().is_err(), rota, "{f}");
    }

    // Leer todas las páginas de cada formato.
    for f in ["Volumen 01.cbz", "v01.cbr", "v02.cbr", "01.cb7", "Cobre.pdf", "Tomo 1"] {
        let a = m.abrir(vol(&c, f).clave).esperar().unwrap_or_else(|e| panic!("{f}: {e}"));
        let todas: Vec<_> = (0..a.total()).map(|i| a.pagina(i, P, i == 0)).collect();
        for (i, r) in todas.into_iter().enumerate() {
            let img = r.esperar().unwrap_or_else(|e| panic!("{f} página {i}: {e}"));
            assert_eq!((img.ancho, img.alto), (300, 450), "{f} {i}");
        }
        assert!(a.medidas().iter().all(|x| *x == Some((600, 900))), "{f}");
    }
    assert_eq!(
        m.abrir(vol(&c, "no es un comic.cbz").clave).esperar().err().map(|f| matches!(f, Fallo::NoCompatible(_))),
        Some(true)
    );

    // Progreso, cierre y vuelta con la fuente apagada: todo sigue ahí y lo leído se puede leer.
    let faro = vol(&c, "Volumen 01.cbz");
    m.anotar_pagina(faro.clave, 5, 12, false);
    m.marcar_leido(&[vol(&c, "v01.cbr").clave], true);
    drop(m);
    std::thread::sleep(Duration::from_millis(300));
    let lejos = t.path().join("apagado");
    std::fs::rename(&nas, &lejos).unwrap();
    let ini = Instant::now();
    let (m, _ev) = Motor::iniciar(rutas.clone()).unwrap();
    let c = m.catalogo();
    assert!(ini.elapsed() < Duration::from_secs(1));
    assert_eq!(c.volumenes.len(), 11);
    assert_eq!(c.progreso_de(&vol(&c, "Volumen 01.cbz")).pagina, 5);
    let marea = c.serie_del_volumen(vol(&c, "v01.cbr").clave).unwrap();
    assert_eq!((marea.estado(), marea.siguiente), (EstadoLectura::EnCurso, Some(vol(&c, "v02.cbr").clave)));
    let a = m.abrir(faro.clave).esperar().unwrap();
    assert!(a.pagina(5, P, true).esperar().is_ok(), "la página estaba en la caché");
    m.escanear(None, true);
    std::thread::sleep(Duration::from_millis(400));
    assert_eq!(m.catalogo().volumenes.len(), 11, "un disco ausente no vacía la biblioteca");

    // Mover un archivo conserva el progreso: la identidad es el contenido.
    std::fs::rename(&lejos, &nas).unwrap();
    std::fs::create_dir(nas.join("Otra")).unwrap();
    std::fs::rename(nas.join("Faro del Norte/Volumen 01.cbz"), nas.join("Otra/Faro uno.cbz")).unwrap();
    m.escanear(None, true);
    hasta("archivo movido", || {
        let c = m.catalogo();
        c.volumenes.values().any(|v| v.ruta.ends_with("Faro uno.cbz") && c.progreso_de(v).pagina == 5)
            && !c.volumenes.values().any(|v| v.ruta.ends_with("Volumen 01.cbz"))
    });
}

#[test]
fn descargar_para_leer_sin_conexion() {
    let t = tempfile::tempdir().unwrap();
    let nas = t.path().join("nas");
    biblioteca::variada(&nas).unwrap();
    let (m, mut ev) = Motor::iniciar(Rutas::en(t.path().join("app"))).unwrap();
    m.agregar_carpeta(nas.clone()).esperar().unwrap();
    hasta("portadas", || listo(&m, 11));
    let c = m.catalogo();
    let elegidos: Vec<Clave> = ["Volumen 02.cbz", "Tomo 1"].iter().map(|f| vol(&c, f).clave).collect();
    elegidos.iter().for_each(|k| m.descargar(*k));
    hasta("descargas", || elegidos.iter().all(|k| m.catalogo().volumenes[k].descargado));
    let mut avances = 0;
    while let Ok(Some(e)) = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        use futures_util::FutureExt;
        ev.next().now_or_never().flatten()
    })) {
        avances += usize::from(matches!(e, Evento::Descarga { hecho, .. } if hecho > 0));
    }
    assert!(avances >= 2);
    std::fs::remove_dir_all(&nas).unwrap();
    m.vaciar_cache().esperar().unwrap();
    for k in &elegidos {
        let a = m.abrir(*k).esperar().unwrap();
        for i in 0..a.total() {
            a.pagina(i, P, true).esperar().unwrap();
        }
    }
    m.escanear(None, true);
    m.quitar_descarga(elegidos[0]);
    hasta("descarga retirada", || !m.catalogo().volumenes[&elegidos[0]].descargado);
}

#[test]
fn soltar_una_peticion_la_cancela() {
    let t = tempfile::tempdir().unwrap();
    let nas = t.path().join("nas");
    biblioteca::variada(&nas).unwrap();
    let (m, _ev) = Motor::iniciar(Rutas::en(t.path().join("app"))).unwrap();
    m.agregar_carpeta(nas).esperar().unwrap();
    hasta("portadas", || listo(&m, 11));
    let a = m.abrir(vol(&m.catalogo(), "Volumen 03.cbz").clave).esperar().unwrap();
    for _ in 0..200 {
        for i in 0..12 {
            drop(a.pagina(i, Pedido { ancho: 2000, alto: 3000, recortar: true }, false));
        }
    }
    // Si las 2.400 se decodificaran, esto tardaría minutos.
    let t = Instant::now();
    a.pagina(7, P, true).esperar().unwrap();
    assert!(t.elapsed() < Duration::from_millis(1500), "{:?}", t.elapsed());
}
