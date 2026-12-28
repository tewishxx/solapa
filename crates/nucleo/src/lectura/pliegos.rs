//! Emparejado de doble página.
//!
//! - La portada va sola.
//! - Una imagen apaisada ya es una doble página: va sola y las siguientes vuelven a emparejarse desde ahí.
//! - `desplazar` mueve el emparejado una página, para volúmenes con una hoja de más o de menos al principio.

/// Una o dos páginas que se ven a la vez, en orden de lectura.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Pliego {
    pub primera: usize,
    pub segunda: Option<usize>,
}

impl Pliego {
    pub fn paginas(self) -> impl Iterator<Item = usize> {
        std::iter::once(self.primera).chain(self.segunda)
    }
}

/// `medidas[i]` es `None` mientras no se conoce; se supone vertical.
pub fn emparejar(medidas: &[Option<(u32, u32)>], doble: bool, desplazar: bool) -> Vec<Pliego> {
    let n = medidas.len();
    let ancha = |i: usize| medidas[i].is_some_and(|(w, h)| w > h);
    let mut v = Vec::with_capacity(n);
    let mut i = 0;
    // Sin desplazar, la portada (0) va sola. Desplazado, la 0 se empareja con la 1.
    let mut solas = usize::from(!desplazar);
    while i < n {
        let junto = doble && solas == 0 && !ancha(i) && i + 1 < n && !ancha(i + 1);
        v.push(Pliego { primera: i, segunda: junto.then_some(i + 1) });
        solas = solas.saturating_sub(1);
        i += if junto { 2 } else { 1 };
    }
    v
}

/// Pliego en el que está una página.
pub fn donde(pliegos: &[Pliego], pagina: usize) -> usize {
    pliegos.partition_point(|p| p.primera <= pagina).saturating_sub(1)
}

#[cfg(test)]
mod pruebas {
    use super::*;

    const V: Option<(u32, u32)> = Some((1000, 1500));
    const A: Option<(u32, u32)> = Some((2000, 1500));

    fn ver(m: &[Option<(u32, u32)>], desplazar: bool) -> Vec<Vec<usize>> {
        emparejar(m, true, desplazar).into_iter().map(|p| p.paginas().collect()).collect()
    }

    #[test]
    fn portada_sola_y_resto_de_dos_en_dos() {
        assert_eq!(ver(&[V; 6], false), [vec![0], vec![1, 2], vec![3, 4], vec![5]]);
        assert_eq!(ver(&[V; 6], true), [vec![0, 1], vec![2, 3], vec![4, 5]]);
        assert_eq!(ver(&[None; 4], false), [vec![0], vec![1, 2], vec![3]]);
        assert_eq!(ver(&[V], false), [vec![0]]);
        assert!(ver(&[], false).is_empty());
    }

    #[test]
    fn las_apaisadas_no_se_emparejan() {
        assert_eq!(ver(&[V, V, V, A, V, V, V], false), [vec![0], vec![1, 2], vec![3], vec![4, 5], vec![6]]);
        // La que se queda sin pareja delante de una doble va sola.
        assert_eq!(ver(&[V, V, A, V, V], false), [vec![0], vec![1], vec![2], vec![3, 4]]);
        assert_eq!(ver(&[A, V, V], false), [vec![0], vec![1, 2]]);
        assert_eq!(ver(&[A, V, V], true), [vec![0], vec![1, 2]]);
    }

    #[test]
    fn ninguna_pagina_se_pierde_ni_se_repite() {
        for mascara in 0u32..1 << 9 {
            let m: Vec<_> = (0..9).map(|i| if mascara >> i & 1 == 1 { A } else { V }).collect();
            for d in [false, true] {
                for doble in [false, true] {
                    let p = emparejar(&m, doble, d);
                    let todas: Vec<_> = p.iter().flat_map(|p| p.paginas()).collect();
                    assert_eq!(todas, (0..9).collect::<Vec<_>>());
                    for i in 0..9 {
                        assert!(p[donde(&p, i)].paginas().any(|x| x == i));
                    }
                }
            }
        }
    }
}
