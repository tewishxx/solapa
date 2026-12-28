//! Todos los formatos, de los bytes a los píxeles, y todo lo que puede venir mal.
use rars::ArchiveVersion as V;
use solapa_nucleo::{
    cancelacion::Cancelacion,
    fallo::{Fallo, Resultado},
    formatos::{self, Acceso, Contenedor, Extraido},
    fuente::{Archivo, rango::Extremos},
    imagen::{self, Pedido, decodificar},
};
use solapa_pruebas::{
    dibujo::{self, codificar, jpeg, pagina},
    empaquetar::{self, Archivos},
};
use std::{
    ops::ControlFlow,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering::Relaxed},
    },
};
use zip::CompressionMethod as M;

/// Archivo en memoria que cuenta lo que se lee.
struct Mem(Vec<u8>, AtomicU64);
impl Archivo for Mem {
    fn tam(&self) -> u64 {
        self.0.len() as u64
    }
    fn leer(&self, d: u64, n: usize, c: &Cancelacion) -> Resultado<Vec<u8>> {
        c.comprobar()?;
        let a = (d as usize).min(self.0.len());
        let b = a.saturating_add(n).min(self.0.len());
        self.1.fetch_add((b - a) as u64, Relaxed);
        Ok(self.0[a..b].to_vec())
    }
}

fn abrir(datos: Vec<u8>) -> Resultado<(Arc<dyn Contenedor>, Arc<Mem>)> {
    let m = Arc::new(Mem(datos, AtomicU64::new(0)));
    let c = Cancelacion::nueva();
    let e = Arc::new(Extremos::leer(&*m, &c)?);
    Ok((formatos::abrir(m.clone(), e, &c)?, m))
}

fn paginas(n: u32) -> Archivos {
    // Nombres desordenados a propósito, con basura de por medio.
    let mut v: Archivos = (1..=n).rev().map(|i| (format!("vol/{i}.jpg"), jpeg(&pagina(i, n, 300, 450), 85))).collect();
    v.insert(1, ("__MACOSX/vol/._1.jpg".into(), vec![1; 50]));
    v.insert(2, ("vol/@eaDir/1.jpg/SYNOPHOTO.jpg".into(), vec![2; 50]));
    v.insert(3, ("vol/Thumbs.db".into(), vec![3; 50]));
    v.push((
        "ComicInfo.xml".into(),
        b"<ComicInfo><Series>Faro</Series><Manga>YesAndRightToLeft</Manga></ComicInfo>".to_vec(),
    ));
    v
}

const LIBRE: Pedido = Pedido { ancho: 300, alto: 450, recortar: false };

/// Cada página debe ser exactamente la que dice su número.
fn es_la_pagina(datos: Vec<u8>, n: u32, total: u32) {
    let i = decodificar::pagina(datos, LIBRE).unwrap();
    assert_eq!((i.ancho, i.alto), (300, 450));
    let esperada = pagina(n, total, 300, 450);
    let dif: u64 = i.tiras[0]
        .bgra
        .as_chunks::<4>()
        .0
        .iter()
        .zip(esperada.pixels())
        .map(|(a, b)| u64::from(a[2].abs_diff(b[0])) + u64::from(a[1].abs_diff(b[1])) + u64::from(a[0].abs_diff(b[2])))
        .sum::<u64>()
        / (300 * 450 * 3);
    assert!(dif < 6, "página {n}: diferencia media {dif}");
}

#[test]
fn aleatorios_leen_solo_lo_necesario() {
    let p = paginas(24);
    let casos = [
        ("zip guardado", empaquetar::cbz(&p, M::Stored)),
        ("zip deflate", empaquetar::cbz(&p, M::Deflated)),
        ("zip bzip2", empaquetar::cbz(&p, M::Bzip2)),
        ("rar5 guardado", empaquetar::cbr(&p, V::Rar50, false, true, None)),
        ("rar5 normal", empaquetar::cbr(&p, V::Rar50, false, false, None)),
        ("rar4", empaquetar::cbr(&p, V::Rar29, false, false, None)),
    ];
    for (nombre, datos) in casos {
        let (a, m) = abrir(datos).unwrap_or_else(|e| panic!("{nombre}: {e}"));
        assert_eq!(a.acceso(), Acceso::Aleatorio, "{nombre}");
        assert_eq!(a.paginas().len(), 24, "{nombre}: {:?}", a.paginas());
        assert_eq!(a.paginas()[1], "vol/2.jpg", "{nombre}");
        let c = Cancelacion::nueva();
        let info = a.info(&c).unwrap_or_else(|| panic!("{nombre}: sin ComicInfo"));
        assert_eq!((info.serie.as_deref(), info.manga), (Some("Faro"), Some(true)), "{nombre}");
        m.1.store(0, Relaxed);
        for n in [13, 1, 24] {
            es_la_pagina(a.leer(n - 1, &c).unwrap_or_else(|e| panic!("{nombre} {n}: {e}")), n as u32, 24);
        }
        if nombre != "zip bzip2" {
            let peso: usize =
                [13, 1, 24].iter().map(|i| p.iter().find(|x| x.0 == format!("vol/{i}.jpg")).unwrap().1.len()).sum();
            assert!(m.1.load(Relaxed) < peso as u64 + 6000, "{nombre}: leyó {} para {peso} útiles", m.1.load(Relaxed));
        }
    }
}

#[test]
fn secuenciales_entregan_cada_pagina_una_vez() {
    let p = paginas(12);
    for (nombre, datos) in [
        ("rar5 sólido", empaquetar::cbr(&p, V::Rar50, true, false, None)),
        ("rar4 sólido", empaquetar::cbr(&p, V::Rar29, true, false, None)),
        ("7z", empaquetar::cb7(&p)),
    ] {
        let (a, _) = abrir(datos).unwrap_or_else(|e| panic!("{nombre}: {e}"));
        assert_eq!(a.acceso(), Acceso::Secuencial, "{nombre}");
        let (mut vistas, mut info) = (vec![0; 12], None);
        a.extraer(&Cancelacion::nueva(), &mut |e| {
            match e {
                Extraido::Pagina(i, d) => {
                    vistas[i] += 1;
                    es_la_pagina(d.unwrap(), i as u32 + 1, 12);
                }
                Extraido::Info(i) => info = Some(i),
            }
            ControlFlow::Continue(())
        })
        .unwrap_or_else(|e| panic!("{nombre}: {e}"));
        assert_eq!(vistas, vec![1; 12], "{nombre}");
        assert_eq!(info.and_then(|i| i.serie).as_deref(), Some("Faro"), "{nombre}");
        // Parar a la primera y cancelar a mitad.
        let mut n = 0;
        a.extraer(&Cancelacion::nueva(), &mut |_| {
            n += 1;
            ControlFlow::Break(())
        })
        .unwrap();
        assert_eq!(n, 1, "{nombre}");
        let c = Cancelacion::nueva();
        let r = a.extraer(&c, &mut |_| {
            c.cancelar();
            ControlFlow::Continue(())
        });
        assert_eq!(r, Err(Fallo::Cancelado), "{nombre}");
    }
}

#[test]
fn pdf_por_partes() {
    // Imágenes pesadas para que se note si se descarga de más.
    let ps: Vec<_> = (1..=30).map(|i| (jpeg(&pagina(i, 30, 300, 450), 98), 300, 450)).collect();
    for moderno in [false, true] {
        let datos = empaquetar::pdf(&ps, moderno);
        let total = datos.len() as u64;
        let (a, m) = abrir(datos).unwrap();
        assert_eq!(a.paginas().len(), 30);
        let c = Cancelacion::nueva();
        for n in [1, 17, 30] {
            m.1.store(0, Relaxed);
            let d = a.leer(n - 1, &c).unwrap();
            assert!(d.starts_with(b"%PDF"), "debe ser un PDF de una página, no el plan B (moderno={moderno})");
            assert!(m.1.load(Relaxed) < total / 8, "leyó {} de {total} (moderno={moderno})", m.1.load(Relaxed));
            assert_eq!(decodificar::dimensiones(&d), Some((300, 450)));
            es_la_pagina(d, n as u32, 30);
        }
    }
}

#[test]
fn pdf_sin_tabla_usa_el_plan_b() {
    let ps: Vec<_> = (1..=3).map(|i| (jpeg(&pagina(i, 3, 300, 450), 90), 300, 450)).collect();
    let mut datos = empaquetar::pdf(&ps, false);
    let i = datos.windows(9).rposition(|v| v == b"startxref").unwrap();
    datos.truncate(i);
    let (a, _) = abrir(datos).unwrap();
    assert_eq!(a.paginas().len(), 3);
    let img = decodificar::pagina(a.leer(1, &Cancelacion::nueva()).unwrap(), LIBRE).unwrap();
    assert_eq!((img.ancho, img.alto), (300, 450));
}

#[test]
fn formatos_de_imagen() {
    let i = pagina(3, 9, 256, 384);
    for ext in ["jpg", "png", "webp", "gif", "avif", "jxl"] {
        let d = codificar(&i, ext);
        assert_eq!(decodificar::dimensiones(&d), Some((256, 384)), "{ext}");
        let c = decodificar::imagen(&d).unwrap_or_else(|e| panic!("{ext}: {e}"));
        assert_eq!((c.ancho, c.alto), (256, 384), "{ext}");
        let dif: u64 =
            c.rgb.iter().zip(i.as_raw()).map(|(a, b)| u64::from(a.abs_diff(*b))).sum::<u64>() / c.rgb.len() as u64;
        assert!(dif < 8, "{ext}: diferencia media {dif}");
    }
}

#[test]
fn archivos_hostiles_dan_error_y_nada_mas() {
    let p = paginas(6);
    let c = Cancelacion::nueva();
    let error = |d: Vec<u8>| abrir(d).map(|(a, _)| a.paginas().len()).unwrap_err();
    assert!(matches!(error(vec![]), Fallo::Danado(_)));
    assert!(matches!(error(b"hola, soy un texto".to_vec()), Fallo::NoCompatible(_)));
    assert_eq!(error(empaquetar::cbz(&[("leeme.txt".into(), vec![1])], M::Stored)), Fallo::SinPaginas);
    // Con los nombres a la vista, se abre, pero cada página pide contraseña.
    let (a, _) = abrir(empaquetar::cbr(&p, V::Rar50, false, false, Some("x"))).unwrap();
    assert_eq!(a.leer(0, &c), Err(Fallo::Cifrado));
    let (a, _) = abrir(empaquetar::cbz_cifrado(&p, "x")).unwrap();
    assert_eq!(a.leer(0, &c), Err(Fallo::Cifrado));

    // Extensión equivocada: manda el contenido, y eso ya lo hace `abrir`.
    // Rutas maliciosas: el nombre es solo un texto; nunca se escribe en disco con él.
    let malo = vec![("../../../etc/x.jpg".to_owned(), jpeg(&pagina(1, 1, 50, 80), 80))];
    assert_eq!(abrir(empaquetar::cbz(&malo, M::Stored)).unwrap().0.paginas().len(), 1);

    // Bomba: 300 MB de ceros en una «página».
    let bomba = empaquetar::cbz(&[("1.png".into(), vec![0; 300 << 20])], M::Deflated);
    assert!(bomba.len() < 1 << 20);
    let (a, _) = abrir(bomba.clone()).unwrap();
    assert!(matches!(a.leer(0, &c), Err(Fallo::Excesivo(_))));
    // La misma bomba mintiendo sobre su tamaño en el índice y en la cabecera.
    let mut mentira = bomba;
    let real = (300u32 << 20).to_le_bytes();
    for i in 0..mentira.len() - 4 {
        if mentira[i..i + 4] == real {
            mentira[i..i + 4].copy_from_slice(&1000u32.to_le_bytes());
        }
    }
    let (a, _) = abrir(mentira).unwrap();
    assert!(matches!(a.leer(0, &c), Err(Fallo::Excesivo(_) | Fallo::Danado(_))));

    // Imagen que dice medir 60.000 × 60.000.
    let mut png = codificar(&pagina(1, 1, 20, 30), "png");
    png[16..24].copy_from_slice(&[0, 0, 0xea, 0x60, 0, 0, 0xea, 0x60]);
    assert!(matches!(decodificar::imagen(&png), Err(Fallo::Excesivo(_))));
    assert!(decodificar::imagen(b"").is_err());
    assert!(decodificar::imagen(&[0xff, 0xd8, 0xff]).is_err());
}

/// Corta y corrompe cada formato en muchos puntos: puede fallar, pero nunca entrar en pánico ni colgarse.
#[test]
fn truncar_y_corromper_no_revienta() {
    let p = paginas(4);
    let ps: Vec<_> = (1..=4).map(|i| (jpeg(&pagina(i, 4, 120, 180), 60), 120, 180)).collect();
    let originales = [
        empaquetar::cbz(&p, M::Deflated),
        empaquetar::cbr(&p, V::Rar50, false, false, None),
        empaquetar::cbr(&p, V::Rar29, true, false, None),
        empaquetar::cb7(&p),
        empaquetar::pdf(&ps, false),
        empaquetar::pdf(&ps, true),
    ];
    std::thread::scope(|s| {
        for (k, o) in originales.into_iter().enumerate() {
            s.spawn(move || {
                let mut a = dibujo::Azar::nuevo(k as u64 + 1);
                for vuelta in 0..60 {
                    let mut d = o.clone();
                    if vuelta % 3 == 0 {
                        d.truncate(a.hasta(o.len() as u32) as usize);
                    } else {
                        // En los extremos están los índices: ahí duele más.
                        for _ in 0..1 + a.hasta(12) {
                            let n = d.len() as u32;
                            let i = if a.hasta(2) == 0 { n - 1 - a.hasta(1200.min(n)) } else { a.hasta(n) };
                            d[i as usize] = a.sig() as u8;
                        }
                    }
                    let c = Cancelacion::nueva();
                    let Ok((cont, _)) = abrir(d) else { continue };
                    for i in 0..cont.paginas().len().min(4) {
                        if let Ok(b) = cont.leer(i, &c) {
                            let _ = decodificar::pagina(b, Pedido { ancho: 100, alto: 100, recortar: true });
                        }
                    }
                }
            });
        }
    });
}

#[test]
fn imagen_cortada_se_ve_hasta_donde_llega() {
    let mut d = jpeg(&pagina(1, 1, 400, 600), 90);
    d.truncate(d.len() / 2);
    let i = decodificar::imagen(&d).unwrap();
    assert_eq!((i.ancho, i.alto), (400, 600));
    assert!(imagen::preparar(&i, LIBRE).is_ok());
}

/// PDF que revientan a un visor ingenuo: `hayro` descomprime sin límite, así que hay que pararlos antes.
#[test]
fn bombas_en_pdf() {
    use std::io::Write;
    let zlib = |d: &[u8]| {
        let mut z = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::best());
        z.write_all(d).unwrap();
        z.finish().unwrap()
    };
    let con = |contenido: Vec<u8>, filtros: &str, imagen: &str| {
        let mut s = b"%PDF-1.5\n".to_vec();
        let mut pos = vec![0];
        let objetos: Vec<Vec<u8>> = vec![
            b"<</Type/Catalog/Pages 2 0 R>>".to_vec(),
            b"<</Type/Pages/Count 1/Kids[3 0 R]>>".to_vec(),
            b"<</Type/Page/Parent 2 0 R/MediaBox[0 0 10 10]/Contents 4 0 R/Resources<</XObject<</I 5 0 R>>>>>>"
                .to_vec(),
            [format!("<</Length {}{filtros}>>stream\n", contenido.len()).as_bytes(), &contenido, b"\nendstream"]
                .concat(),
            format!("<</Type/XObject/Subtype/Image{imagen}/ColorSpace/DeviceGray/Length 1>>stream\nx\nendstream")
                .into_bytes(),
        ];
        for (i, o) in objetos.iter().enumerate() {
            pos.push(s.len());
            s.extend(format!("{} 0 obj\n", i + 1).bytes());
            s.extend_from_slice(o);
            s.extend_from_slice(b"\nendobj\n");
        }
        let x = s.len();
        s.extend(b"xref\n0 6\n0000000000 65535 f \n");
        pos[1..].iter().for_each(|p| s.extend(format!("{p:010} 00000 n \n").bytes()));
        s.extend(format!("trailer\n<</Size 6/Root 1 0 R>>\nstartxref\n{x}\n%%EOF").bytes());
        s
    };
    let normal = "/Width 1/Height 1/BitsPerComponent 8";
    let ceros = vec![b' '; 200 << 20];
    let casos = [
        ("flate enorme", con(zlib(&ceros), "/Filter/FlateDecode", normal)),
        ("flate doble", con(zlib(&zlib(&ceros)), "/Filter[/FlateDecode/FlateDecode]", normal)),
        ("imagen imposible", con(b"/I Do".to_vec(), "", "/Width 200000/Height 200000/BitsPerComponent 1")),
        ("imagen en línea imposible", con(b"BI /W 200000 /H 200000 /BPC 1 /CS /G ID x EI".to_vec(), "", normal)),
    ];
    let c = Cancelacion::nueva();
    for (nombre, d) in casos {
        let t = std::time::Instant::now();
        let r = abrir(d).and_then(|(a, _)| a.leer(0, &c));
        assert!(matches!(r, Err(Fallo::Excesivo(_))), "{nombre}: {:?}", r.map(|b| b.len()));
        assert!(t.elapsed().as_secs() < 5, "{nombre}: {:?}", t.elapsed());
    }
    assert!(abrir(con(b"/I Do".to_vec(), "", normal)).unwrap().0.leer(0, &c).is_ok(), "el normal se abre");
}
