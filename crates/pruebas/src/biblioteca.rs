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
