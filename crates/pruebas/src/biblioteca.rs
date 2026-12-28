//! Escribe una biblioteca de prueba completa en una carpeta local.
use crate::{
    dibujo::{jpeg, pagina, portada},
    empaquetar::{self, Archivos},
};
use rars::ArchiveVersion;
use std::{fs, path::Path};
use zip::CompressionMethod;

pub const TITULOS: &[&str] = &[
    "Faro del Norte",
    "Marea Baja",
    "La Niebla",
    "Ciudad Cobre",
    "Órbita Nueve",
    "El Jardín Rojo",
    "Papel y Tinta",
    "Trenes de Noche",
    "Valle Sumergido",
    "Los Relojeros",
    "Isla Cero",
    "Canción de Sal",
    "Mil Tejados",
    "Astronautas",
    "Frontera Sur",
    "Tormenta Lenta",
    "Azul Cobalto",
    "El Cartógrafo",
    "Hojas Sueltas",
    "Zona Franca",
    "Luz de Gas",
    "Cuervos",
    "Desierto Verde",
    "Motel Aurora",
    "Invierno",
    "Rascacielos",
    "Polvo Lunar",
    "Ñandú",
    "Kilómetro 0",
    "Eco",
];

/// Páginas con su portada en la primera.
pub fn volumen(titulo: &str, n: u32, paginas: u32, ancho: u32, alto: u32) -> Archivos {
    (0..paginas)
        .map(|i| {
            let img = if i == 0 { portada(titulo, n, ancho, alto) } else { pagina(i + 1, paginas, ancho, alto) };
            (format!("{:03}.jpg", i + 1), jpeg(&img, 88))
        })
        .collect()
}

/// Todos los formatos y casos difíciles, con páginas pequeñas para que sea rápido.
pub fn variada(raiz: &Path) -> std::io::Result<()> {
    let escribir = |r: &str, d: Vec<u8>| {
        let p = raiz.join(r);
        fs::create_dir_all(p.parent().unwrap_or(raiz))?;
        fs::write(p, d)
    };
    let v = |t: &str, n, p| volumen(t, n, p, 600, 900);
    for n in 1..=3 {
        let mut a = v("Faro del Norte", n, 12);
        a.push(("ComicInfo.xml".into(), format!("<ComicInfo><Series>Faro del Norte</Series><Volume>{n}</Volume><Manga>YesAndRightToLeft</Manga></ComicInfo>").into_bytes()));
        escribir(&format!("Faro del Norte/Volumen {n:02}.cbz"), empaquetar::cbz(&a, CompressionMethod::Stored))?;
    }
    escribir(
        "Marea Baja/Marea Baja v01.cbr",
        empaquetar::cbr(&v("Marea Baja", 1, 10), ArchiveVersion::Rar50, false, false, None),
    )?;
    escribir(
        "Marea Baja/Marea Baja v02.cbr",
        empaquetar::cbr(&v("Marea Baja", 2, 10), ArchiveVersion::Rar50, true, false, None),
    )?;
    escribir("La Niebla 01.cb7", empaquetar::cb7(&v("La Niebla", 1, 10)))?;
    let pdf: Vec<_> = v("Ciudad Cobre", 1, 10).into_iter().map(|(_, d)| (d, 600, 900)).collect();
    escribir("Ciudad Cobre.pdf", empaquetar::pdf(&pdf, true))?;
    for (n, d) in v("Órbita Nueve", 1, 8) {
        escribir(&format!("Órbita Nueve/Tomo 1/{n}"), d)?;
    }
    escribir("Rotos/cortado.cbz", {
        let mut d = empaquetar::cbz(&v("Cortado", 1, 5), CompressionMethod::Stored);
        d.truncate(d.len() / 2);
        d
    })?;
    escribir("Rotos/con clave.cbz", empaquetar::cbz_cifrado(&v("Clave", 1, 3), "x"))?;
    escribir("Rotos/no es un comic.cbz", b"solo texto".to_vec())?;
    escribir("Faro del Norte/@eaDir/Volumen 01.cbz/basura.cbz", b"PK".to_vec())?;
    escribir("#recycle/borrado.cbz", b"PK".to_vec())
}

/// Una biblioteca que se parece a una de verdad, para capturas y bancos. Páginas a tamaño de escaneo.
pub fn escaparate(raiz: &Path) -> std::io::Result<()> {
    if raiz.exists() {
        return Ok(());
    }
    for (i, t) in TITULOS.iter().enumerate() {
        let tomos = [1, 3, 5, 2, 8, 1, 4][i % 7];
        for n in 1..=tomos {
            let paginas = if i < 3 && n == 1 { 24 } else { 3 };
            let mut a = volumen(t, n, paginas, 1000, 1500);
            if i == 0 && n == 1 {
                // Una doble página escaneada de una pieza.
                a[8].1 = jpeg(&pagina(9, 24, 2000, 1500), 88);
            }
            if i % 4 == 0 {
                a.push(("ComicInfo.xml".into(), b"<ComicInfo><Manga>YesAndRightToLeft</Manga></ComicInfo>".to_vec()));
            }
            let d = empaquetar::cbz(&a, CompressionMethod::Stored);
            let p = raiz.join(t).join(format!("{t} v{n:02}.cbz"));
            fs::create_dir_all(p.parent().unwrap_or(raiz))?;
            fs::write(p, d)?;
        }
    }
    // Webtoon.
    let tiras: Archivos = (1..=6).map(|i| (format!("{i}.jpg"), jpeg(&pagina(i, 6, 800, 4200), 80))).collect();
    fs::create_dir_all(raiz.join("Azotea"))?;
    fs::write(raiz.join("Azotea/Azotea cap 1.cbz"), empaquetar::cbz(&tiras, CompressionMethod::Stored))
}

/// Lo que rompe interfaces: nombres imposibles, series enormes, portadas apaisadas, archivos dañados.
pub fn dificil(raiz: &Path) -> std::io::Result<()> {
    if raiz.exists() {
        return Ok(());
    }
    let esc = |r: String, d: &[u8]| {
        let p = raiz.join(r);
        fs::create_dir_all(p.parent().unwrap_or(raiz))?;
        fs::write(p, d)
    };
    let largo = "La extraordinariamente larga y a ratos inverosímil historia del farero que quiso contar todas las olas del norte";
    let sin_espacios = "Donaudampfschifffahrtsgesellschaftskapitaenswitwenrentenauszahlungsstelle";
    let cbz = |t: &str, n, w, h| empaquetar::cbz(&volumen(t, n, 2, w, h), CompressionMethod::Stored);
    esc(
        format!("{largo}/{largo} - Edición integral definitiva remasterizada en color.cbz"),
        &cbz("Largo", 1, 300, 450),
    )?;
    esc(format!("{largo}/{largo} - Segunda parte.cbz"), &cbz("Largo", 2, 300, 450))?;
    esc(format!("{sin_espacios}.cbz"), &cbz("Uno", 1, 300, 450))?;
    esc("A/A.cbz".into(), &cbz("A", 0, 300, 450))?;
    esc("灯台の猫/灯台の猫 第1巻.cbz".into(), &cbz("Faro", 1, 300, 450))?;
    esc("Apaisada/Apaisada 1.cbz".into(), &cbz("Apaisada", 1, 900, 450))?;
    esc("Tira fina/Tira fina 1.cbz".into(), &cbz("Fina", 1, 200, 2400))?;
    esc("Cuadrada/Cuadrada 1.cbz".into(), &cbz("Cuadrada", 1, 400, 400))?;
    esc("Rota/Rota 1.cbz".into(), b"no soy un zip")?;
    esc("Vacía/Vacía 1.cbz".into(), &empaquetar::cbz(&[("nota.txt".into(), vec![1])], CompressionMethod::Stored))?;
    let muchas: Vec<_> = (0..12).map(|n| cbz("Interminable", n, 200, 300)).collect();
    for n in 1..=1200 {
        // Un comentario distinto en cada archivo: huellas distintas.
        let mut d = muchas[n % 12].clone();
        let c = format!("{n:06}");
        let i = d.len() - 2;
        d[i..].copy_from_slice(&(c.len() as u16).to_le_bytes());
        d.extend_from_slice(c.as_bytes());
        esc(format!("Interminable/Interminable {n:04}.cbz"), &d)?;
    }
    Ok(())
}
