//! Orden natural: `2.jpg` va antes que `10.jpg`.
use std::{borrow::Cow, cmp::Ordering};
use unicode_normalization::{UnicodeNormalization, char::is_combining_mark};

/// Minúsculas y sin tildes, para buscar y comparar. La `ñ` se trata como `n` al buscar.
pub fn plegar(s: &str) -> Cow<'_, str> {
    if s.bytes().all(|b| b.is_ascii() && !b.is_ascii_uppercase()) {
        return Cow::Borrowed(s);
    }
    Cow::Owned(s.nfd().filter(|c| !is_combining_mark(*c)).flat_map(char::to_lowercase).collect())
}

/// Compara por tramos: los números por su valor, el resto por letras plegadas.
/// Es un orden total: los empates se deshacen con el texto original.
pub fn natural(a: &str, b: &str) -> Ordering {
    let (pa, pb) = (plegar(a), plegar(b));
    let (mut x, mut y) = (pa.as_ref(), pb.as_ref());
    loop {
        match (x.chars().next(), y.chars().next()) {
            (None, None) => return a.cmp(b),
            (None, _) => return Ordering::Less,
            (_, None) => return Ordering::Greater,
            (Some(cx), Some(cy)) if cx.is_ascii_digit() && cy.is_ascii_digit() => {
                let (nx, rx) = numero(x);
                let (ny, ry) = numero(y);
                // Sin ceros a la izquierda, más cifras es mayor: así no hay desbordamiento.
                match nx.len().cmp(&ny.len()).then_with(|| nx.cmp(ny)) {
                    Ordering::Equal => (x, y) = (rx, ry),
                    o => return o,
                }
            }
            (Some(cx), Some(cy)) => match peso(cx).cmp(&peso(cy)) {
                Ordering::Equal => (x, y) = (&x[cx.len_utf8()..], &y[cy.len_utf8()..]),
                o => return o,
            },
        }
    }
}

/// Los separadores van antes que cualquier letra o número: `a/2` antes que `a1/1`.
fn peso(c: char) -> (u8, char) {
    match c {
        '/' => (0, c),
        ' ' | '_' | '-' | '.' => (1, ' '),
        _ => (2, c),
    }
}

fn numero(s: &str) -> (&str, &str) {
    let fin = s.bytes().position(|b| !b.is_ascii_digit()).unwrap_or(s.len());
    let (n, resto) = s.split_at(fin);
    let limpio = n.trim_start_matches('0');
    (limpio, resto)
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn ordenar(mut v: Vec<&str>) -> Vec<&str> {
        v.sort_by(|a, b| natural(a, b));
        v
    }

    #[test]
    fn numeros_por_valor() {
        assert_eq!(ordenar(vec!["10.jpg", "2.jpg", "1.jpg", "02.jpg"]), ["1.jpg", "02.jpg", "2.jpg", "10.jpg"]);
        assert_eq!(ordenar(vec!["p100", "p99999999999999999999999", "p9"]), ["p9", "p100", "p99999999999999999999999"]);
    }

    #[test]
    fn tildes_mayusculas_y_carpetas() {
        assert_eq!(ordenar(vec!["Zeta", "Álbum", "alba", "Eco"]), ["alba", "Álbum", "Eco", "Zeta"]);
        assert_eq!(
            ordenar(vec!["cap 10/1.jpg", "cap 2/11.jpg", "cap 2/3.jpg"]),
            ["cap 2/3.jpg", "cap 2/11.jpg", "cap 10/1.jpg"]
        );
        assert_eq!(
            ordenar(vec!["cover.jpg", "001.jpg", "p_001.jpg", "p-002.jpg"]),
            ["001.jpg", "cover.jpg", "p_001.jpg", "p-002.jpg"]
        );
    }

    #[test]
    fn es_un_orden_total() {
        let v = ["a1", "a01", "A1", "á1", "a", "", "1", "01", "a b", "a_b", "漫画2", "漫画10"];
        for a in v {
            for b in v {
                assert_eq!(natural(a, b), natural(b, a).reverse(), "{a:?} {b:?}");
                for c in v {
                    if natural(a, b).is_le() && natural(b, c).is_le() {
                        assert!(natural(a, c).is_le(), "{a:?} {b:?} {c:?}");
                    }
                }
            }
        }
    }
}
