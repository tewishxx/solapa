//! `ComicInfo.xml`: los metadatos que acompañan a muchos cómics.
use crate::nombres::Numero;
use quick_xml::{Reader, events::Event};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ComicInfo {
    pub serie: Option<String>,
    pub titulo: Option<String>,
    pub numero: Option<Numero>,
    pub volumen: Option<Numero>,
    /// `Some(true)` si se lee de derecha a izquierda.
    pub manga: Option<bool>,
}

pub fn es_comicinfo(ruta: &str) -> bool {
    super::fuente::nombre_de(ruta).eq_ignore_ascii_case("ComicInfo.xml")
}

/// Tolera XML incompleto: se queda con lo leído hasta el error.
pub fn leer(xml: &[u8]) -> ComicInfo {
    let mut r = ComicInfo::default();
    let xml = String::from_utf8_lossy(xml);
    let mut lector = Reader::from_str(&xml);
    let mut pila: Vec<String> = Vec::new();
    let mut texto = String::new();
    loop {
        match lector.read_event() {
            Ok(Event::Start(e)) => {
                pila.push(e.local_name().as_ref().to_owned());
                texto.clear();
                if pila.len() > 32 {
                    break;
                }
            }
            Ok(Event::Text(t)) if texto.len() < 4096 => {
                texto.push_str(&t);
            }
            Ok(Event::GeneralRef(e)) => texto.push(match e.as_ref() {
                "amp" => '&',
                "lt" => '<',
                "gt" => '>',
                "quot" => '"',
                "apos" => '\'',
                _ => e.resolve_char_ref().ok().flatten().unwrap_or(' '),
            }),
            Ok(Event::CData(t)) if texto.len() < 4096 => texto.push_str(&t),
            Ok(Event::End(_)) => {
                let campo = pila.pop().unwrap_or_default();
                let v = texto.trim();
                if pila.len() == 1 && !v.is_empty() {
                    match campo.as_str() {
                        "Series" => r.serie = Some(v.to_owned()),
                        "Title" => r.titulo = Some(v.to_owned()),
                        "Number" => r.numero = Numero::leer(v),
                        "Volume" => r.volumen = Numero::leer(v),
                        "Manga" => {
                            r.manga = match v {
                                "YesAndRightToLeft" | "Yes" => Some(true),
                                "No" => Some(false),
                                _ => None,
                            }
                        }
                        _ => {}
                    }
                }
                texto.clear();
            }
            Ok(Event::Eof) | Err(_) => break,
            Ok(_) => {}
        }
    }
    // Muchas herramientas guardan el año de la colección como volumen.
    r.volumen = r.volumen.filter(|v| v.0 > 0 && v.0 < 1800 * 100);
    r
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn lee_lo_que_importa() {
        let x = br#"<?xml version="1.0"?><ComicInfo xmlns:xsi="x"><Series>Faro &amp; mar</Series><Number>10.5</Number>
            <Volume>2016</Volume><Manga>YesAndRightToLeft</Manga><Pages><Page Image="0"><Title>no</Title></Page></Pages></ComicInfo>"#;
        let i = leer(x);
        assert_eq!(i.serie.as_deref(), Some("Faro & mar"));
        assert_eq!(i.numero, Some(Numero(1050)));
        assert_eq!((i.volumen, i.manga, i.titulo), (None, Some(true), None));
    }

    #[test]
    fn roto_no_es_un_error() {
        assert_eq!(leer(b"<ComicInfo><Series>Faro</Series><Num").serie.as_deref(), Some("Faro"));
        assert_eq!(leer(&[0xff; 100]), ComicInfo::default());
    }
}
