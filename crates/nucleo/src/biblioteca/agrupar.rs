//! De una lista de archivos a series con sus volúmenes en orden.
//!
//! La carpeta manda: `Serie/Volumen 01.cbz` es la serie «Serie». Si una carpeta mezcla obras distintas,
//! se separan por el nombre del archivo.
use super::{Catalogo, Clave, DeSerie, Progreso, Serie, Volumen};
use crate::{
    fuente::{carpeta_de, nombre_de},
    nombres::interpretar,
    orden::{natural, plegar},
};
use std::{cmp::Ordering, collections::HashMap, sync::Arc};

/// Si el nombre más repetido no llega a esta parte de los archivos, la carpeta es un cajón de sastre.
const MAYORIA: f32 = 0.7;

/// `Tomo 2`, `Season 1`… son partes de la serie de arriba, no series.
fn es_subdivision(carpeta: &str) -> bool {
    let n = interpretar(carpeta);
    n.serie.is_none() && (n.volumen.is_some() || n.capitulo.is_some() || n.numero.is_some())
}

/// Carpeta que da nombre a la serie. `raices` son las carpetas elegidas como biblioteca.
fn carpeta_de_serie<'a>(ruta: &'a str, raices: &[String]) -> Option<&'a str> {
    let mut c = carpeta_de(ruta);
    loop {
        if c.is_empty() || raices.iter().any(|r| r == c) {
            return None;
        }
        if !es_subdivision(nombre_de(c)) {
            return Some(c);
        }
        c = carpeta_de(c);
    }
}

struct Grupo {
    id: Clave,
    titulo: String,
    volumenes: Vec<Arc<Volumen>>,
}

fn grupos(volumenes: &HashMap<Clave, Arc<Volumen>>, raices: &HashMap<u32, Vec<String>>) -> Vec<Grupo> {
    let vacio = Vec::new();
    let mut por_carpeta: HashMap<(u32, Option<&str>), Vec<&Arc<Volumen>>> = HashMap::new();
    for v in volumenes.values() {
        let r = raices.get(&v.biblioteca).unwrap_or(&vacio);
        por_carpeta.entry((v.biblioteca, carpeta_de_serie(&v.ruta, r))).or_default().push(v);
    }
    let mut salida = Vec::new();
    for ((biblioteca, carpeta), vols) in por_carpeta {
        let bib = biblioteca.to_le_bytes();
        let nombre_propio =
            |v: &Volumen| v.info.as_ref().and_then(|i| i.serie.clone()).or_else(|| v.nombre.serie.clone());
        if let Some(c) = carpeta {
            let mut cuenta: HashMap<String, usize> = HashMap::new();
            // «Volumen 01» no dice de qué obra es: pertenece a la carpeta y no cuenta como distinto.
            // «Faro - Segunda parte» dentro de «Faro», tampoco.
            let madre = plegar(nombre_de(c)).into_owned();
            for n in vols.iter().filter_map(|v| nombre_propio(v)) {
                let n = plegar(&n).into_owned();
                *cuenta.entry(if n.starts_with(&madre) { madre.clone() } else { n }).or_default() += 1;
            }
            let con_nombre: usize = cuenta.values().sum();
            let mayor = cuenta.values().max().copied().unwrap_or(0) as f32;
            // Varias obras de un solo archivo cada una dentro de la carpeta de un autor.
            let mezcla = con_nombre > 1 && mayor / (con_nombre as f32) < MAYORIA;
            if !mezcla {
                // Si todos los `ComicInfo` coinciden, su título es mejor que el de la carpeta.
                let primero = vols[0].info.as_ref().and_then(|i| i.serie.clone());
                let unanime =
                    primero.filter(|p| vols.iter().all(|v| v.info.as_ref().and_then(|i| i.serie.as_ref()) == Some(p)));
                salida.push(Grupo {
                    id: Clave::de(&[&bib, b"carpeta", c.as_bytes()]),
                    titulo: unanime.unwrap_or_else(|| nombre_de(c).to_owned()),
                    volumenes: vols.into_iter().cloned().collect(),
                });
                continue;
            }
        }
        let mut por_nombre: HashMap<String, Grupo> = HashMap::new();
        for v in vols {
            let titulo =
                nombre_propio(v).unwrap_or_else(|| crate::nombres::sin_extension(nombre_de(&v.ruta)).to_owned());
            let clave = plegar(&titulo).into_owned();
            por_nombre
                .entry(clave.clone())
                .or_insert_with(|| Grupo {
                    id: Clave::de(&[&bib, b"nombre", carpeta.unwrap_or("").as_bytes(), clave.as_bytes()]),
                    titulo,
                    volumenes: Vec::new(),
                })
                .volumenes
                .push(v.clone());
        }
        salida.extend(por_nombre.into_values());
    }
    salida
}

/// Por número si todos lo tienen; si falta alguno, el orden natural del nombre es más fiel.
fn ordenar(v: &mut [Arc<Volumen>]) {
    let n = |v: &Volumen| v.volumen().or(v.capitulo()).or(v.numero());
    let todos = v.iter().all(|v| n(v).is_some());
    v.sort_by(|a, b| {
        let por_numero = if todos {
            // Los que tienen volumen van antes que los capítulos sueltos que aún no se han recopilado.
            match (a.volumen(), b.volumen()) {
                (Some(x), Some(y)) => x.cmp(&y).then_with(|| a.capitulo().cmp(&b.capitulo())),
                (Some(_), None) => Ordering::Less,
                (None, Some(_)) => Ordering::Greater,
                (None, None) => n(a).cmp(&n(b)),
            }
        } else {
            Ordering::Equal
        };
        por_numero.then_with(|| natural(&a.ruta, &b.ruta))
    });
}

pub fn catalogo(
    volumenes: HashMap<Clave, Arc<Volumen>>,
    progreso: HashMap<Clave, Progreso>,
    de_serie: &HashMap<Clave, DeSerie>,
    raices: &HashMap<u32, Vec<String>>,
) -> Catalogo {
    let mut c = Catalogo { volumenes, progreso, ..Default::default() };
    let mut series: Vec<Serie> = grupos(&c.volumenes, raices)
        .into_iter()
        .map(|mut g| {
            ordenar(&mut g.volumenes);
            let prog: Vec<Progreso> = g.volumenes.iter().map(|v| c.progreso_de(v)).collect();
            // Sigue el último empezado; si no hay, el primero sin leer después del último leído.
            let empezado = (0..prog.len()).filter(|i| prog[*i].en_curso()).max_by_key(|i| prog[*i].ultima);
            let tras_leido = prog.iter().rposition(|p| p.leido).map_or(0, |i| i + 1);
            let siguiente = empezado
                .or_else(|| (tras_leido..prog.len()).find(|i| !prog[*i].leido))
                .or_else(|| prog.iter().position(|p| !p.leido));
            Serie {
                id: g.id,
                busqueda: plegar(&g.titulo).into_owned(),
                titulo: g.titulo,
                agregada: g.volumenes.iter().map(|v| v.agregado).max().unwrap_or(0),
                ultima_lectura: prog.iter().map(|p| p.ultima).max().unwrap_or(0),
                leidos: prog.iter().filter(|p| p.leido).count(),
                en_curso: empezado.is_some(),
                siguiente: siguiente.map(|i| g.volumenes[i].clave),
                volumenes: g.volumenes.iter().map(|v| v.clave).collect(),
                de: de_serie.get(&g.id).copied().unwrap_or_default(),
            }
        })
        .collect();
    series.sort_by(|a, b| natural(&a.titulo, &b.titulo).then_with(|| a.id.cmp(&b.id)));
    for (i, s) in series.iter().enumerate() {
        for v in &s.volumenes {
            c.serie_de.insert(*v, i);
        }
    }
    c.series = series.into_iter().map(Arc::new).collect();
    c
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use crate::comicinfo::ComicInfo;

    fn vol(ruta: &str) -> Volumen {
        Volumen {
            clave: Clave::de(&[ruta.as_bytes()]),
            biblioteca: 1,
            ruta: ruta.into(),
            carpeta: false,
            tam: 1,
            modificado: 1,
            agregado: 1,
            huella: None,
            nombre: interpretar(nombre_de(ruta)),
            info: None,
            paginas: None,
            portada: Default::default(),
            descargado: false,
        }
    }

    fn hacer(v: Vec<Volumen>, p: HashMap<Clave, Progreso>) -> Catalogo {
        let v = v.into_iter().map(|v| (v.clave, Arc::new(v))).collect();
        catalogo(v, p, &HashMap::new(), &HashMap::from([(1, vec!["comics".into()])]))
    }

    fn ver(c: &Catalogo) -> Vec<(String, Vec<String>)> {
        c.series
            .iter()
            .map(|s| {
                (s.titulo.clone(), s.volumenes.iter().map(|v| nombre_de(&c.volumenes[v].ruta).to_owned()).collect())
            })
            .collect()
    }

    #[test]
    fn carpetas_mezclas_y_sueltos() {
        let c = hacer(
            [
                "comics/Faro/Volumen 10.cbz",
                "comics/Faro/Volumen 2.cbz",
                "comics/Faro/Tomo 1/Capítulo 3.cbz",
                "comics/Eco/Eco - Primera parte.cbz",
                "comics/Eco/Eco - Segunda parte.cbz",
                "comics/Autores/Niebla 01.cbz",
                "comics/Autores/Marea 01.cbz",
                "comics/Autores/Marea 02.cbz",
                "comics/Suelto 02.cbz",
                "comics/suelto 01.cbr",
            ]
            .map(vol)
            .into(),
            HashMap::new(),
        );
        assert_eq!(
            ver(&c),
            [
                ("Eco".into(), vec!["Eco - Primera parte.cbz".to_owned(), "Eco - Segunda parte.cbz".into()]),
                ("Faro".into(), vec!["Volumen 2.cbz".into(), "Volumen 10.cbz".into(), "Capítulo 3.cbz".into()]),
                ("Marea".into(), vec!["Marea 01.cbz".to_owned(), "Marea 02.cbz".into()]),
                ("Niebla".into(), vec!["Niebla 01.cbz".to_owned()]),
                (c.series[4].titulo.clone(), vec!["suelto 01.cbr".to_owned(), "Suelto 02.cbz".into()]),
            ]
        );
    }

    #[test]
    fn comicinfo_unanime_da_el_titulo() {
        let con = |r: &str| Volumen {
            info: Some(ComicInfo { serie: Some("El Faro".into()), ..Default::default() }),
            ..vol(r)
        };
        assert_eq!(
            hacer(vec![con("comics/faro_es/1.cbz"), con("comics/faro_es/2.cbz")], HashMap::new()).series[0].titulo,
            "El Faro"
        );
        assert_eq!(
            hacer(vec![con("comics/faro_es/1.cbz"), vol("comics/faro_es/2.cbz")], HashMap::new()).series[0].titulo,
            "faro_es"
        );
    }

    #[test]
    fn el_siguiente_por_leer() {
        let v: Vec<_> = (1..=4).map(|i| vol(&format!("comics/Faro/{i}.cbz"))).collect();
        let k: Vec<_> = v.iter().map(|v| v.clave).collect();
        let leido = |t| Progreso { leido: true, ultima: t, ..Default::default() };
        let curso = |t| Progreso { pagina: 3, total: 9, ultima: t, leido: false };
        let sig = |p: &[(usize, Progreso)]| {
            hacer(v.clone(), p.iter().map(|(i, p)| (k[*i], *p)).collect()).series[0].siguiente
        };
        assert_eq!(sig(&[]), Some(k[0]));
        assert_eq!(sig(&[(0, leido(5)), (1, leido(6))]), Some(k[2]));
        assert_eq!(sig(&[(0, leido(5)), (2, curso(6))]), Some(k[2]));
        assert_eq!(sig(&[(3, leido(5))]), Some(k[0]), "vuelve a los que se saltó");
        assert_eq!(sig(&[(0, leido(1)), (1, leido(1)), (2, leido(1)), (3, leido(1))]), None);
        let c = hacer(v.clone(), HashMap::from([(k[0], leido(5))]));
        assert_eq!((c.seguir_leyendo(5), c.despues_de(k[1]), c.despues_de(k[3])), (vec![k[1]], Some(k[2]), None));
    }
}
