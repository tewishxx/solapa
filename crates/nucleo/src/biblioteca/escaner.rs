//! Recorre la fuente y dice qué hay de nuevo.
//!
//! La primera vez lista todas las carpetas. Después, una carpeta sin subcarpetas y con la misma fecha no se vuelve a
//! listar: su contenido no ha cambiado. Si la red falla a medias, no se da nada por borrado.
use super::almacen::FichaCarpeta;
use crate::{
    cancelacion::Cancelacion,
    fallo::{Fallo, Resultado},
    formatos::es_pagina,
    fuente::{Entrada, Fuente, Via, es_basura, unir},
    nombres::EXTENSIONES,
};
use std::collections::{HashMap, HashSet};

const PROFUNDIDAD: usize = 12;
/// Una carpeta tocada hace menos de esto puede estar copiándose todavía: se vuelve a mirar la próxima vez.
const RECIENTE: i64 = 600;
/// Con menos imágenes suele ser un cartel o un fondo, no un cómic.
const MINIMO_IMAGENES: usize = 3;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hallado {
    pub ruta: String,
    pub carpeta: bool,
    pub tam: u64,
    pub modificado: i64,
}

#[derive(Debug, Default)]
pub struct Resultados {
    pub carpetas: HashMap<String, FichaCarpeta>,
    /// Carpetas que no se listaron porque no habían cambiado: lo que contenían sigue ahí.
    pub intactas: HashSet<String>,
    /// Carpetas sin permiso. Su contenido anterior se conserva.
    pub ilegibles: Vec<String>,
    pub listadas: usize,
}

pub fn es_comic(nombre: &str) -> bool {
    nombre.rsplit_once('.').is_some_and(|(_, e)| EXTENSIONES.iter().any(|x| e.eq_ignore_ascii_case(x)))
}

pub fn escanear(
    fuente: &dyn Fuente,
    raices: &[String],
    antes: &HashMap<String, FichaCarpeta>,
    completo: bool,
    ahora: i64,
    c: &Cancelacion,
    hallado: &mut dyn FnMut(Hallado),
) -> Resultado<Resultados> {
    let mut r = Resultados::default();
    // Se recorre en anchura: las portadas empiezan a aparecer repartidas y no de una sola serie.
    let mut cola: std::collections::VecDeque<(String, i64, usize)> = raices.iter().map(|x| (x.clone(), 0, 0)).collect();
    let mut vistas = HashSet::new();
    while let Some((ruta, modificado, nivel)) = cola.pop_front() {
        c.comprobar()?;
        if !vistas.insert(ruta.clone()) {
            continue;
        }
        if !completo
            && modificado != 0
            && let Some(f) = antes.get(&ruta)
            && f.hoja
            && f.modificado == modificado
        {
            r.carpetas.insert(ruta.clone(), f.clone());
            r.intactas.insert(ruta);
            continue;
        }
        let lista = match fuente.listar(&ruta, Via::Fondo, c) {
            Ok(l) => l,
            // Una subcarpeta prohibida o recién borrada no detiene el resto. En la raíz sí es un error que contar.
            Err(Fallo::SinPermiso) if nivel > 0 => {
                r.ilegibles.push(ruta);
                continue;
            }
            Err(Fallo::NoExiste) if nivel > 0 => continue,
            Err(f) => return Err(f),
        };
        r.listadas += 1;
        let (carpetas, archivos): (Vec<Entrada>, Vec<Entrada>) =
            lista.into_iter().filter(|e| !es_basura(&e.nombre)).partition(|e| e.es_carpeta);
        let hoja = carpetas.is_empty();
        let mut comics = false;
        for a in archivos.iter().filter(|a| es_comic(&a.nombre)) {
            comics = true;
            hallado(Hallado { ruta: unir(&ruta, &a.nombre), carpeta: false, tam: a.tam, modificado: a.modificado });
        }
        if !comics && hoja && !ruta.is_empty() {
            let img: Vec<_> = archivos.iter().filter(|a| es_pagina(&a.nombre)).collect();
            if img.len() >= MINIMO_IMAGENES {
                hallado(Hallado {
                    ruta: ruta.clone(),
                    carpeta: true,
                    tam: img.iter().map(|a| a.tam).sum(),
                    modificado: img.iter().map(|a| a.modificado).max().unwrap_or(0),
                });
            }
        }
        if modificado != 0 && (ahora - modificado).abs() > RECIENTE {
            r.carpetas.insert(ruta.clone(), FichaCarpeta { modificado, hoja });
        }
        if nivel < PROFUNDIDAD {
            cola.extend(carpetas.into_iter().map(|e| (unir(&ruta, &e.nombre), e.modificado, nivel + 1)));
        }
    }
    Ok(r)
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use crate::fuente::Archivo;
    use parking_lot::Mutex;
    use std::sync::Arc;

    #[derive(Default)]
    struct Falsa {
        carpetas: Mutex<HashMap<String, Resultado<Vec<Entrada>>>>,
        listadas: Mutex<Vec<String>>,
    }
    impl Fuente for Falsa {
        fn listar(&self, r: &str, _: Via, _: &Cancelacion) -> Resultado<Vec<Entrada>> {
            self.listadas.lock().push(r.into());
            self.carpetas.lock().get(r).cloned().unwrap_or(Err(Fallo::NoExiste))
        }
        fn abrir(&self, _: &str, _: Via, _: &Cancelacion) -> Resultado<Arc<dyn Archivo>> {
            Err(Fallo::NoExiste)
        }
    }
    fn e(n: &str, es_carpeta: bool, modificado: i64) -> Entrada {
        Entrada { nombre: n.into(), es_carpeta, tam: 5, modificado }
    }

    fn correr(
        f: &Falsa,
        antes: &HashMap<String, FichaCarpeta>,
        completo: bool,
    ) -> (Resultado<Resultados>, Vec<String>) {
        f.listadas.lock().clear();
        let mut v = Vec::new();
        let r = escanear(f, &["c".into()], antes, completo, 1_000_000, &Cancelacion::nueva(), &mut |h| v.push(h.ruta));
        v.sort();
        (r, v)
    }

    #[test]
    fn solo_mira_lo_que_cambio() {
        let f = Falsa::default();
        f.carpetas.lock().extend([
            (
                "c".into(),
                Ok(vec![
                    e("A", true, 10),
                    e("B", true, 20),
                    e("@eaDir", true, 5),
                    e("x.CBZ", false, 1),
                    e("y.txt", false, 1),
                ]),
            ),
            ("c/A".into(), Ok(vec![e("1.cbz", false, 1), e("cartel.jpg", false, 1)])),
            ("c/B".into(), Ok(vec![e("1.jpg", false, 1), e("2.jpg", false, 1), e("3.png", false, 1)])),
        ]);
        let (r, v) = correr(&f, &HashMap::new(), false);
        assert_eq!(v, ["c/A/1.cbz", "c/B", "c/x.CBZ"]);
        let fichas = r.unwrap().carpetas;

        f.carpetas.lock().insert("c".into(), Ok(vec![e("A", true, 10), e("B", true, 21)]));
        let (r, _) = correr(&f, &fichas, false);
        assert_eq!(*f.listadas.lock(), ["c", "c/B"], "la carpeta A no cambió y no se lista");
        assert!(r.unwrap().intactas.contains("c/A"));
        assert!(correr(&f, &fichas, true).0.is_ok());
        assert_eq!(f.listadas.lock().len(), 3, "completo: se lista todo");
    }

    #[test]
    fn una_red_que_falla_no_borra_nada() {
        let f = Falsa::default();
        f.carpetas.lock().extend([
            ("c".into(), Ok(vec![e("A", true, 10), e("B", true, 20)])),
            ("c/A".into(), Err(Fallo::SinPermiso)),
            ("c/B".into(), Err(Fallo::SinConexion)),
        ]);
        assert_eq!(correr(&f, &HashMap::new(), false).0.err(), Some(Fallo::SinConexion));
        f.carpetas.lock().insert("c/B".into(), Ok(vec![]));
        assert_eq!(correr(&f, &HashMap::new(), false).0.unwrap().ilegibles, ["c/A"]);
    }
}
