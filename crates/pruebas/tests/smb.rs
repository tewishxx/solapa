//! Contra un Samba real. Necesita `SOLAPA_SMB_DIRECCION`, `_USUARIO`, `_CLAVE` y `_COMPARTIDA`,
//! y `SOLAPA_SMB_CARPETA` con la carpeta local que ese servidor comparte (para poder preparar los archivos).
//! Sin ellas, cada prueba lo dice y termina.
use solapa_nucleo::{
    cancelacion::Cancelacion,
    fallo::Fallo,
    formatos,
    fuente::{
        Fuente, Via,
        rango::Extremos,
        smb::{self, Acceso, FuenteSmb, Secreto},
    },
    imagen::{Pedido, decodificar},
    motor::{Motor, Rutas},
};
use solapa_pruebas::{biblioteca, empaquetar, red::Intermediario};
use std::{
    path::PathBuf,
    sync::Arc,
    time::{Duration, Instant},
};

struct Servidor {
    acceso: Acceso,
    compartida: String,
    carpeta: PathBuf,
}

fn servidor() -> Option<Servidor> {
    let v = |n: &str| std::env::var(format!("SOLAPA_SMB_{n}")).ok();
    let r = (|| {
        Some(Servidor {
            acceso: Acceso { direccion: v("DIRECCION")?, usuario: v("USUARIO")?, clave: Secreto::nuevo(v("CLAVE")?) },
            compartida: v("COMPARTIDA")?,
            carpeta: v("CARPETA")?.into(),
        })
    })();
    if r.is_none() {
        eprintln!("OMITIDA: faltan las variables SOLAPA_SMB_*");
    }
    r
}

/// Prepara un CBZ de tamaño realista en la carpeta compartida.
fn preparar(s: &Servidor, nombre: &str, paginas: u32) -> String {
    let destino = s.carpeta.join(nombre);
    if !destino.exists() {
        let d =
            empaquetar::cbz(&biblioteca::volumen("Prueba SMB", 1, paginas, 1400, 2100), zip::CompressionMethod::Stored);
        std::fs::write(destino, d).unwrap();
    }
    nombre.to_owned()
}

fn por(s: &Servidor, i: &Intermediario) -> FuenteSmb {
    let acceso = Acceso { direccion: i.direccion.to_string(), ..s.acceso.clone() };
    FuenteSmb::nueva(acceso, s.compartida.clone(), Arc::new(|_| {}))
}

#[test]
fn cada_fallo_se_distingue() {
    let Some(s) = servidor() else { return };
    let c = Cancelacion::nueva();
    let lista = smb::listar_compartidas(&s.acceso, &c).unwrap();
    assert!(lista.contains(&s.compartida) && !lista.iter().any(|x| x.ends_with('$')), "{lista:?}");
    let mala = Acceso { clave: Secreto::nuevo("no-es-esta"), ..s.acceso.clone() };
    assert_eq!(smb::listar_compartidas(&mala, &c), Err(Fallo::CredencialesMalas));
    let ver = |a: &Acceso, comp: &str, ruta: &str| {
        FuenteSmb::nueva(a.clone(), comp, Arc::new(|_| {})).listar(ruta, Via::Lectura, &c).map(|_| ())
    };
    assert_eq!(ver(&s.acceso, "no-hay-tal", ""), Err(Fallo::CompartidaNoExiste));
    assert_eq!(ver(&s.acceso, &s.compartida, "no/hay"), Err(Fallo::NoExiste));
    if lista.iter().any(|x| x == "privado") {
        let otro = Acceso { usuario: "sinpermiso".into(), ..s.acceso.clone() };
        assert_eq!(ver(&otro, "privado", ""), Err(Fallo::SinPermiso));
    }
    if lista.iter().any(|x| x == "cifrado") {
        assert_eq!(ver(&s.acceso, "cifrado", ""), Ok(()), "SMB 3 cifrado");
    }
}

#[test]
fn una_pagina_no_descarga_el_archivo() {
    let Some(s) = servidor() else { return };
    let nombre = preparar(&s, "grande-60.cbz", 60);
    let i = Intermediario::hacia(s.acceso.direccion.clone()).unwrap();
    // Wi-Fi doméstico: 4 ms de ida y vuelta y 60 MB/s.
    i.latencia(Duration::from_millis(4));
    i.ancho_de_banda(60_000_000);
    let f = por(&s, &i);
    let c = Cancelacion::nueva();
    let a = f.abrir(&nombre, Via::Lectura, &c).unwrap();
    let e = Arc::new(Extremos::leer(&*a, &c).unwrap());
    let tam = a.tam();
    let k = formatos::abrir(a, e, &c).unwrap();
    let antes = i.bajados();
    let t = Instant::now();
    let d = k.leer(37, &c).unwrap();
    let util = d.len() as u64;
    decodificar::pagina(d, Pedido { ancho: 1200, alto: 1800, recortar: false }).unwrap();
    println!("página sin precargar por SMB (4 ms, 60 MB/s): {:?}, {util} bytes de {tam}", t.elapsed());
    assert!(t.elapsed() < Duration::from_millis(400) || cfg!(debug_assertions));
    assert!(i.bajados() - antes < util + 40_000, "{} para {util}", i.bajados() - antes);
}

#[test]
fn se_recupera_de_un_corte_en_plena_lectura() {
    let Some(s) = servidor() else { return };
    let nombre = preparar(&s, "grande-60.cbz", 60);
    let i = Arc::new(Intermediario::hacia(s.acceso.direccion.clone()).unwrap());
    let f = por(&s, &i);
    let c = Cancelacion::nueva();
    let a = f.abrir(&nombre, Via::Lectura, &c).unwrap();
    let bueno = std::fs::read(s.carpeta.join(&nombre)).unwrap();
    // El NAS desaparece un segundo y vuelve mientras se lee.
    i.cortar();
    let i2 = i.clone();
    let h = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(1));
        i2.restaurar();
    });
    let t = Instant::now();
    let d = a.leer(1000, 3 << 20, &c).unwrap();
    assert!(d == bueno[1000..1000 + (3 << 20)], "los datos llegan íntegros tras reconectar");
    assert!(t.elapsed() < Duration::from_secs(8), "{:?}", t.elapsed());
    h.join().unwrap();
    // Discos dormidos: 3 s sin contestar y después sigue, sin cortar.
    i.enmudecer(true);
    let i2 = i.clone();
    let h = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(3));
        i2.enmudecer(false);
    });
    assert!(a.leer(9000, 1 << 20, &c).unwrap() == bueno[9000..9000 + (1 << 20)]);
    h.join().unwrap();
    // Cancelar con el NAS mudo responde al momento.
    i.enmudecer(true);
    let c2 = c.hija();
    let c3 = c2.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(100));
        c3.cancelar();
    });
    let t = Instant::now();
    assert_eq!(a.leer(0, 1 << 20, &c2).err(), Some(Fallo::Cancelado));
    assert!(t.elapsed() < Duration::from_millis(600));
    i.enmudecer(false);
}

#[test]
fn todos_los_formatos_por_smb() {
    let Some(s) = servidor() else { return };
    let base = s.carpeta.join("variada");
    if !base.exists() {
        biblioteca::variada(&base).unwrap();
    }
    let i = Intermediario::hacia(s.acceso.direccion.clone()).unwrap();
    i.latencia(Duration::from_millis(2));
    let c = Cancelacion::nueva();
    let f = por(&s, &i);
    for r in [
        "Faro del Norte/Volumen 01.cbz",
        "Marea Baja/Marea Baja v01.cbr",
        "Marea Baja/Marea Baja v02.cbr",
        "La Niebla 01.cb7",
        "Ciudad Cobre.pdf",
    ] {
        let a = f.abrir(&format!("variada/{r}"), Via::Fondo, &c).unwrap();
        let e = Arc::new(Extremos::leer(&*a, &c).unwrap());
        let k = formatos::abrir(a, e, &c).unwrap_or_else(|e| panic!("{r}: {e}"));
        let d = k.leer(4, &c).unwrap_or_else(|e| panic!("{r}: {e}"));
        assert_eq!(decodificar::dimensiones(&d), Some((600, 900)), "{r}");
    }
}

/// El recorrido de la primera vez, con la contraseña en memoria si el llavero no está disponible.
#[test]
fn del_asistente_a_la_primera_portada() {
    let Some(s) = servidor() else { return };
    if !s.carpeta.join("variada").exists() {
        biblioteca::variada(&s.carpeta.join("variada")).unwrap();
    }
    let t = tempfile::tempdir().unwrap();
    let (m, _ev) = Motor::iniciar(Rutas::en(t.path())).unwrap();
    let ini = Instant::now();
    let comp = m.probar_servidor(s.acceso.clone()).esperar().unwrap();
    assert!(comp.contains(&s.compartida));
    let carpetas = m.explorar(s.acceso.clone(), s.compartida.clone(), String::new()).esperar().unwrap();
    assert!(carpetas.contains(&"variada".to_owned()), "{carpetas:?}");
    let id = m.agregar_nas(s.acceso.clone(), s.compartida.clone(), vec!["variada".into()]).esperar().unwrap();
    while !m.catalogo().volumenes.values().any(|v| m.portada(v.clave, 300).esperar().is_ok()) {
        assert!(ini.elapsed() < Duration::from_secs(15));
        std::thread::sleep(Duration::from_millis(20));
    }
    println!("de escribir la dirección a la primera portada: {:?}", ini.elapsed());
    // La contraseña no puede aparecer en nada de lo que la app escribe.
    m.guardar();
    let clave = s.acceso.clave.exponer().as_bytes().to_vec();
    let mut dirs = vec![t.path().to_owned()];
    while let Some(d) = dirs.pop() {
        for e in std::fs::read_dir(d).unwrap().flatten() {
            if e.path().is_dir() {
                dirs.push(e.path());
            } else {
                let b = std::fs::read(e.path()).unwrap();
                assert!(!b.windows(clave.len()).any(|w| w == clave), "contraseña en {:?}", e.path());
            }
        }
    }
    m.quitar_biblioteca(id);
    std::thread::sleep(Duration::from_millis(500));
}
