//! Deduce serie, volumen y capítulo del nombre del archivo cuando no hay `ComicInfo.xml`.
use serde::{Deserialize, Serialize};

/// Número en centésimas: `10.5` es `1050`. Así se ordena y se compara sin coma flotante.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Numero(pub u32);

impl Numero {
    pub fn leer(s: &str) -> Option<Self> {
        let s = s.trim();
        let (e, d) = s.split_once(['.', ',']).unwrap_or((s, ""));
        if e.is_empty() || e.len() > 6 || d.len() > 2 || !(e.bytes().chain(d.bytes())).all(|b| b.is_ascii_digit()) {
            return None;
        }
        let dec: u32 = if d.is_empty() { 0 } else { format!("{d:0<2}").parse().ok()? };
        Some(Self(e.parse::<u32>().ok()? * 100 + dec))
    }
}

impl std::fmt::Display for Numero {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match (self.0 / 100, self.0 % 100) {
            (e, 0) => write!(f, "{e}"),
            (e, d) if d % 10 == 0 => write!(f, "{e}.{}", d / 10),
            (e, d) => write!(f, "{e}.{d:02}"),
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Nombre {
    pub serie: Option<String>,
    pub volumen: Option<Numero>,
    pub capitulo: Option<Numero>,
    /// Un número suelto: puede ser volumen o entrega, no se sabe.
    pub numero: Option<Numero>,
    pub titulo: Option<String>,
}

const VOLUMEN: &[&str] = &["volumen", "volume", "vol", "tomo", "libro", "book", "v", "t"];
const CAPITULO: &[&str] = &[
    "capitulo",
    "capítulo",
    "chapter",
    "chap",
    "cap",
    "ch",
    "c",
    "episodio",
    "episode",
    "ep",
    "issue",
    "numero",
    "número",
    "num",
    "nº",
    "n°",
    "no",
    "#",
];

enum Marca {
    Volumen(Numero),
    Capitulo(Numero),
}

/// `v01`, `Vol.3`, `#12`, `cap012`: marca y número pegados.
fn marca_pegada(t: &str) -> Option<Marca> {
    let t = t.to_lowercase();
    let corte = t.find(|c: char| c.is_ascii_digit())?;
    let (pre, num) = t.split_at(corte);
    let pre = pre.trim_end_matches('.');
    // `v01-03` es un recopilatorio: cuenta el primero.
    let num = num.split(['-', '–']).next().unwrap_or(num);
    let n = Numero::leer(num)?;
    if pre.is_empty() {
        None
    } else if VOLUMEN.contains(&pre) {
        Some(Marca::Volumen(n))
    } else if CAPITULO.contains(&pre) {
        Some(Marca::Capitulo(n))
    } else {
        None
    }
}

fn marca_suelta(t: &str, sig: Option<&&str>) -> Option<Marca> {
    let t = t.to_lowercase();
    let t = t.trim_end_matches('.');
    // «v» o «t» sueltas son letras corrientes; sus formas pegadas ya se trataron.
    if t.chars().count() < 2 && t != "#" {
        return None;
    }
    let n = Numero::leer(sig?.split(['-', '–']).next()?)?;
    if VOLUMEN.contains(&t) {
        Some(Marca::Volumen(n))
    } else if CAPITULO.contains(&t) {
        Some(Marca::Capitulo(n))
    } else {
        None
    }
}

/// `第12巻`, `3巻`, `第5話`.
fn marca_japonesa(s: &str) -> Option<(usize, usize, Marca)> {
    for (i, c) in s.char_indices() {
        let volumen = matches!(c, '巻' | '卷' | '권');
        if !volumen && !matches!(c, '話' | '话' | '화' | '章') {
            continue;
        }
        let ini = s[..i].char_indices().rev().take_while(|(_, c)| c.is_ascii_digit() || *c == '.').last().map(|x| x.0);
        if let Some((ini, n)) = ini.and_then(|p| Some((p, Numero::leer(&s[p..i])?))) {
            let desde = s[..ini].strip_suffix('第').map_or(ini, str::len);
            let marca = if volumen { Marca::Volumen(n) } else { Marca::Capitulo(n) };
            return Some((desde, i + c.len_utf8(), marca));
        }
    }
    None
}

/// Quita `[grupo]`, `(2019)`, `{etiqueta}`. Si no queda nada, conserva lo de dentro.
fn sin_parentesis(s: &str) -> String {
    let mut nivel = 0u32;
    let limpio: String = s
        .chars()
        .filter(|c| match c {
            '[' | '(' | '{' | '【' => {
                nivel += 1;
                false
            }
            ']' | ')' | '}' | '】' => {
                nivel = nivel.saturating_sub(1);
                false
            }
            _ => nivel == 0,
        })
        .collect();
    if limpio.trim().is_empty() { s.replace(['[', ']', '(', ')', '{', '}', '【', '】'], " ") } else { limpio }
}

fn limpiar(p: &[&str]) -> Option<String> {
    let s = p.join(" ");
    let s = s.trim_matches(|c: char| c.is_whitespace() || matches!(c, '-' | '–' | '—' | ',' | ':' | '~'));
    (!s.is_empty()).then(|| s.to_owned())
}

pub const EXTENSIONES: &[&str] = &["cbz", "zip", "cbr", "rar", "cb7", "7z", "pdf"];

pub fn sin_extension(n: &str) -> &str {
    match n.rsplit_once('.') {
        Some((a, e)) if !a.is_empty() && EXTENSIONES.iter().any(|x| e.eq_ignore_ascii_case(x)) => a,
        _ => n,
    }
}

pub fn interpretar(archivo: &str) -> Nombre {
    let base = sin_parentesis(sin_extension(archivo)).replace('_', " ");
    // `Serie.Con.Puntos.v01`: los puntos son espacios solo si no hay espacios y no son decimales.
    let base = if base.trim().contains(' ') { base } else { puntos_a_espacios(&base) };
    let mut r = Nombre::default();

    let mut texto = base.clone();
    while let Some((a, b, m)) = marca_japonesa(&texto) {
        match m {
            Marca::Volumen(n) => r.volumen = r.volumen.or(Some(n)),
            Marca::Capitulo(n) => r.capitulo = r.capitulo.or(Some(n)),
        }
        texto.replace_range(a..b, " \u{1} ");
    }
    let palabras: Vec<&str> = texto.split_whitespace().collect();
    // Dónde empieza la primera marca y dónde acaba la última: antes va la serie y después el título.
    let (mut primera, mut ultima) = (None, 0);
    let mut i = 0;
    while i < palabras.len() {
        let p = palabras[i].trim_matches([',', ';', ':']);
        let (m, largo) = if p == "\u{1}" {
            (None, 1)
        } else if let Some(m) = marca_pegada(p) {
            (Some(m), 1)
        } else if let Some(m) = marca_suelta(p, palabras.get(i + 1)) {
            (Some(m), 2)
        } else {
            i += 1;
            continue;
        };
        match m {
            Some(Marca::Volumen(n)) => r.volumen = r.volumen.or(Some(n)),
            Some(Marca::Capitulo(n)) => r.capitulo = r.capitulo.or(Some(n)),
            None => {}
        }
        primera.get_or_insert(i);
        i += largo;
        ultima = i;
    }
    if let Some(p) = primera {
        r.serie = limpiar(&palabras[..p]);
        r.titulo = limpiar(&palabras[ultima..]);
        return r;
    }

    // Sin marcas: un número entre guiones, al final o al principio seguido de guion.
    let num = |i: usize| Numero::leer(palabras.get(i)?);
    let guion = |i: usize| palabras.get(i).is_some_and(|p| matches!(*p, "-" | "–" | "—"));
    let n = palabras.len();
    for i in 0..n {
        let Some(v) = num(i) else { continue };
        let es_final = i + 1 == n;
        // `Serie - 01 - Título`, `Serie 01 - Título`, `01 - Título`, `Serie 01`, `01`.
        if (es_final && n > 0) || guion(i + 1) {
            r.numero = Some(v);
            r.serie = limpiar(&palabras[..i]);
            r.titulo = limpiar(&palabras[i + 1..]);
            return r;
        }
    }
    r.serie = limpiar(&palabras);
    r
}

fn puntos_a_espacios(s: &str) -> String {
    let b: Vec<char> = s.chars().collect();
    b.iter()
        .enumerate()
        .map(|(i, c)| {
            let digito = |j: Option<usize>| j.and_then(|j| b.get(j)).is_some_and(char::is_ascii_digit);
            if *c == '.' && !(digito(i.checked_sub(1)) && digito(Some(i + 1))) { ' ' } else { *c }
        })
        .collect()
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn ver(s: &str) -> (String, String, String, String, String) {
        let n = interpretar(s);
        let x = |n: Option<Numero>| n.map(|n| n.to_string()).unwrap_or_default();
        (n.serie.unwrap_or_default(), x(n.volumen), x(n.capitulo), x(n.numero), n.titulo.unwrap_or_default())
    }

    #[test]
    fn nombres_reales() {
        for (dado, serie, vol, cap, num, tit) in [
            ("Volumen 01.cbz", "", "1", "", "", ""),
            ("Serie Larga v03 (2019) [Grupo].cbz", "Serie Larga", "3", "", "", ""),
            ("Serie_Larga_Vol.12_Cap.105.5.cbr", "Serie Larga", "12", "105.5", "", ""),
            ("Mi Serie - c012 (v02) [x].cbz", "Mi Serie", "", "12", "", ""),
            ("Ciudad 51 07.cbz", "Ciudad 51", "", "", "7", ""),
            ("Los 100 pasos.cbz", "Los 100 pasos", "", "", "", ""),
            ("Faro - 01 - La niebla.cbz", "Faro", "", "", "1", "La niebla"),
            ("01 - La niebla.pdf", "", "", "", "1", "La niebla"),
            ("007.cb7", "", "", "", "7", ""),
            ("Faro #12 (2016).cbz", "Faro", "", "12", "", ""),
            ("Faro Tomo 2 - El mar.cbz", "Faro", "2", "", "", "El mar"),
            ("Faro.T04.cbz", "Faro", "4", "", "", ""),
            ("灯台 第3巻.zip", "灯台", "3", "", "", ""),
            ("灯台 第12話.zip", "灯台", "", "12", "", ""),
            ("[2019].cbz", "", "", "", "2019", ""),
            ("Faro v01-03.cbz", "Faro", "1", "", "", ""),
            ("Área Niña capítulo 7.cbz", "Área Niña", "", "7", "", ""),
        ] {
            let e = (serie.into(), vol.into(), cap.into(), num.into(), tit.into());
            assert_eq!(ver(dado), e, "{dado}");
        }
    }

    #[test]
    fn nunca_revienta() {
        for s in
            ["", ".", ".cbz", "(((", ")))", "v", "#", "第巻", "9999999999999", "v99999999", "\u{1}", "－－", "1.2.3.4"]
        {
            interpretar(s);
        }
    }
}
