//! PDF sin descargar el archivo entero.
//!
//! `hayro` necesita todos los bytes en memoria. Un cómic escaneado en PDF pesa cientos de MB, así que aquí se lee la
//! tabla de referencias y, por cada página, se fabrica un PDF de una sola página con los objetos que usa.
//! Si el archivo es raro (tabla rota, cifrado con objetos comprimidos), se cae al plan B: leerlo entero.
use super::{Contenedor, MAX_PAGINA, MAX_PAGINAS};
use crate::{
    cancelacion::Cancelacion,
    fallo::{Fallo, Resultado},
    fuente::{Archivo, rango::Extremos},
};
use parking_lot::Mutex;
use std::{
    collections::{BTreeMap, BTreeSet, HashMap, HashSet, VecDeque},
    io::Read,
    sync::Arc,
};

/// Tope del plan B, que carga el archivo en memoria.
const MAX_ENTERO: u64 = 400 << 20;
const MAX_OBJETOS: usize = 2_000_000;
const MAX_POR_PAGINA: usize = 20_000;
/// Elementos que se interpretan en un solo objeto. Un catálogo enorme de verdad ronda los cientos de miles.
const MAX_ELEMENTOS: usize = 1_000_000;
/// Un flujo estructural (índice, objetos comprimidos) no pasa de aquí ya descomprimido.
const MAX_ESTRUCTURA: u64 = 64 << 20;
/// Objetos que se recuerdan entre páginas.
const MAX_MEMORIA_OBJETOS: usize = 96 << 20;

pub struct Pdf {
    archivo: Arc<dyn Archivo>,
    extremos: Arc<Extremos>,
    paginas: Vec<String>,
    disperso: Option<Disperso>,
    entero: Mutex<Option<Arc<Vec<u8>>>>,
}

impl Pdf {
    pub fn abrir(archivo: Arc<dyn Archivo>, extremos: Arc<Extremos>, c: &Cancelacion) -> Resultado<Self> {
        let mut yo = Self { archivo, extremos, paginas: Vec::new(), disperso: None, entero: Mutex::new(None) };
        let total = match Disperso::abrir(&yo, c) {
            Ok(d) => {
                let n = d.total;
                yo.disperso = Some(d);
                n
            }
            Err(f) if f.es_de_fuente() || f == Fallo::Cancelado => return Err(f),
            Err(f) => {
                log::info!("PDF poco habitual ({f}); se lee entero");
                yo.con_entero(c, |pdf| Ok(pdf.pages().len()))?
            }
        };
        if total > MAX_PAGINAS {
            return Err(Fallo::Excesivo(format!("{total} páginas")));
        }
        yo.paginas = (1..=total).map(|n| format!("{n}.pdf")).collect();
        Ok(yo)
    }

    fn con_entero<T>(
        &self,
        c: &Cancelacion,
        f: impl FnOnce(&hayro::hayro_syntax::Pdf) -> Resultado<T>,
    ) -> Resultado<T> {
        if self.archivo.tam() > MAX_ENTERO {
            return Err(Fallo::Excesivo(format!("PDF de {} MB con estructura irregular", self.archivo.tam() >> 20)));
        }
        let datos = {
            // El cerrojo se mantiene mientras se carga: dos páginas a la vez no traen dos copias de 400 MB.
            let mut hueco = self.entero.lock();
            match &*hueco {
                Some(d) => d.clone(),
                None => {
                    let d = Arc::new(self.archivo.leer(0, self.archivo.tam() as usize, c)?);
                    vigilar_todo(&d, c)?;
                    *hueco = Some(d.clone());
                    d
                }
            }
        };
        f(&abrir_pdf(datos)?)
    }

    fn bytes(&self, desde: u64, largo: usize, c: &Cancelacion) -> Resultado<Vec<u8>> {
        let (tam, cola) = (self.archivo.tam(), &self.extremos.cola);
        let ini_cola = tam - cola.len() as u64;
        let desde = desde.min(tam);
        let fin = desde.saturating_add(largo as u64).min(tam);
        for (b, ini) in [(&self.extremos.cabeza, 0), (cola, ini_cola)] {
            if desde >= ini && fin <= ini + b.len() as u64 && desde <= fin {
                return Ok(b[(desde - ini) as usize..(fin - ini) as usize].to_vec());
            }
        }
        self.archivo.leer(desde, largo, c)
    }
}

pub(crate) fn abrir_pdf(datos: Arc<Vec<u8>>) -> Resultado<hayro::hayro_syntax::Pdf> {
    use hayro::hayro_syntax::LoadPdfError;
    hayro::hayro_syntax::Pdf::new(datos).map_err(|e| match e {
        LoadPdfError::Decryption(_) => Fallo::Cifrado,
        _ => Fallo::Danado("el PDF no se puede leer".into()),
    })
}

impl Contenedor for Pdf {
    fn paginas(&self) -> &[String] {
        &self.paginas
    }

    fn leer(&self, pagina: usize, c: &Cancelacion) -> Resultado<Vec<u8>> {
        if pagina >= self.paginas.len() {
            return Err(Fallo::NoExiste);
        }
        if let Some(d) = &self.disperso {
            match d.pagina(self, pagina, c) {
                Ok(mini) => {
                    let mini = Arc::new(mini);
                    if abrir_pdf(mini.clone()).is_ok_and(|p| p.pages().len() == 1) {
                        return Ok(Arc::try_unwrap(mini).unwrap_or_else(|a| a.to_vec()));
                    }
                }
                Err(f) if f.es_de_fuente() || matches!(f, Fallo::Cancelado | Fallo::Excesivo(_)) => return Err(f),
                Err(f) => log::info!("página {pagina} del PDF por partes: {f}"),
            }
        }
        // Plan B: se entrega la página ya dibujada, para que el resto de la app no tenga que saberlo.
        self.con_entero(c, |pdf| {
            let p = pdf.pages().get(pagina).ok_or(Fallo::NoExiste)?;
            crate::imagen::decodificar::pdf_a_png(p, 2400)
        })
    }
}

// ---------------------------------------------------------------------------------------------------------------
// Lectura mínima de la sintaxis PDF: lo justo para seguir referencias.

#[derive(Debug, Clone, PartialEq)]
enum V {
    Num(i64),
    Nombre(Vec<u8>),
    Lista(Vec<V>),
    Dic(BTreeMap<Vec<u8>, V>),
    Ref(u32, u16),
    /// Lo demás se copia, no se interpreta: textos, reales, booleanos, null.
    Otro(Vec<u8>),
}

struct Lexico<'a> {
    b: &'a [u8],
    i: usize,
    quedan: usize,
}

fn es_blanco(c: u8) -> bool {
    matches!(c, 0 | 9 | 10 | 12 | 13 | 32)
}
fn es_delim(c: u8) -> bool {
    matches!(c, b'(' | b')' | b'<' | b'>' | b'[' | b']' | b'{' | b'}' | b'/' | b'%')
}

impl<'a> Lexico<'a> {
    fn nuevo(b: &'a [u8]) -> Self {
        Self { b, i: 0, quedan: MAX_ELEMENTOS }
    }

    fn blancos(&mut self) {
        while let Some(&c) = self.b.get(self.i) {
            if c == b'%' {
                while self.b.get(self.i).is_some_and(|c| !matches!(c, 10 | 13)) {
                    self.i += 1;
                }
            } else if es_blanco(c) {
                self.i += 1;
            } else {
                break;
            }
        }
    }

    fn palabra(&mut self) -> &'a [u8] {
        self.blancos();
        let ini = self.i;
        while self.b.get(self.i).is_some_and(|c| !es_blanco(*c) && !es_delim(*c)) {
            self.i += 1;
        }
        &self.b[ini..self.i]
    }

    fn consumir(&mut self, s: &[u8]) -> bool {
        self.blancos();
        let si = self.b[self.i..].starts_with(s);
        if si {
            self.i += s.len();
        }
        si
    }

    fn entero(&mut self) -> Option<i64> {
        let antes = self.i;
        let r = std::str::from_utf8(self.palabra()).ok().and_then(|s| s.parse().ok());
        if r.is_none() {
            self.i = antes;
        }
        r
    }

    fn valor(&mut self, fondo: u32) -> Option<V> {
        if fondo > 64 || self.quedan == 0 {
            return None;
        }
        self.quedan -= 1;
        self.blancos();
        let ini = self.i;
        match *self.b.get(self.i)? {
            b'<' if self.b.get(self.i + 1) == Some(&b'<') => {
                self.i += 2;
                let mut d = BTreeMap::new();
                loop {
                    if self.consumir(b">>") {
                        return Some(V::Dic(d));
                    }
                    let V::Nombre(k) = self.valor(fondo + 1)? else { return None };
                    d.insert(k, self.valor(fondo + 1)?);
                }
            }
            b'<' => {
                self.i += self.b[self.i..].iter().position(|c| *c == b'>')? + 1;
                Some(V::Otro(self.b[ini..self.i].to_vec()))
            }
            b'(' => {
                let mut nivel = 0;
                loop {
                    match *self.b.get(self.i)? {
                        b'\\' => self.i += 1,
                        b'(' => nivel += 1,
                        b')' => nivel -= 1,
                        _ => {}
                    }
                    self.i += 1;
                    if nivel == 0 {
                        return Some(V::Otro(self.b.get(ini..self.i)?.to_vec()));
                    }
                }
            }
            b'[' => {
                self.i += 1;
                let mut l = Vec::new();
                while !self.consumir(b"]") {
                    l.push(self.valor(fondo + 1)?);
                }
                Some(V::Lista(l))
            }
            b'/' => {
                self.i += 1;
                let p0 = self.i;
                while self.b.get(self.i).is_some_and(|c| !es_blanco(*c) && !es_delim(*c)) {
                    self.i += 1;
                }
                Some(V::Nombre(self.b[p0..self.i].to_vec()))
            }
            _ => {
                let p = self.palabra();
                if p.is_empty() {
                    return None;
                }
                let Some(n) = std::str::from_utf8(p).ok().and_then(|s| s.parse::<i64>().ok()) else {
                    return Some(V::Otro(p.to_vec()));
                };
                // `12 0 R`
                let vuelta = self.i;
                if let (Ok(num), Some(g)) = (u32::try_from(n), self.entero())
                    && let Ok(g) = u16::try_from(g)
                    && self.palabra() == b"R"
                {
                    return Some(V::Ref(num, g));
                }
                self.i = vuelta;
                Some(V::Num(n))
            }
        }
    }
}

impl V {
    fn dic(&self) -> Option<&BTreeMap<Vec<u8>, V>> {
        if let V::Dic(d) = self { Some(d) } else { None }
    }
    fn get(&self, k: &str) -> Option<&V> {
        self.dic()?.get(k.as_bytes())
    }
    fn num(&self) -> Option<i64> {
        if let V::Num(n) = self { Some(*n) } else { None }
    }
    fn es(&self, n: &str) -> bool {
        matches!(self, V::Nombre(x) if x == n.as_bytes())
    }

    fn escribir(&self, s: &mut Vec<u8>) {
        match self {
            V::Num(n) => s.extend(n.to_string().bytes()),
            V::Nombre(n) => {
                s.push(b'/');
                s.extend(n);
            }
            V::Lista(l) => {
                s.push(b'[');
                for v in l {
                    v.escribir(s);
                    s.push(b' ');
                }
                s.push(b']');
            }
            V::Dic(d) => {
                s.extend(b"<<");
                for (k, v) in d {
                    s.push(b'/');
                    s.extend(k);
                    s.push(b' ');
                    v.escribir(s);
                    s.push(b' ');
                }
                s.extend(b">>");
            }
            V::Ref(n, g) => s.extend(format!("{n} {g} R").bytes()),
            V::Otro(b) => s.extend(b),
        }
    }

    /// Referencias que hacen falta para dibujar. Las que apuntan a otras páginas arrastrarían el documento entero.
    fn referencias(&self, salida: &mut Vec<u32>) {
        const AJENAS: &[&[u8]] = &[
            b"Parent",
            b"Annots",
            b"B",
            b"Thumb",
            b"Metadata",
            b"PieceInfo",
            b"StructParents",
            b"Dest",
            b"A",
            b"AA",
            b"P",
        ];
        match self {
            V::Ref(n, _) => salida.push(*n),
            V::Lista(l) => l.iter().for_each(|v| v.referencias(salida)),
            V::Dic(d) => {
                d.iter().filter(|(k, _)| !AJENAS.contains(&k.as_slice())).for_each(|(_, v)| v.referencias(salida));
            }
            _ => {}
        }
    }
}

#[derive(Debug, Clone, Copy)]
enum Lugar {
    Libre,
    En { desde: u64, gen_: u16 },
    Dentro { de: u32, indice: usize },
}

/// Un objeto tal como está en el archivo y su diccionario ya leído.
#[derive(Clone)]
struct Objeto {
    gen_: u16,
    crudo: Arc<Vec<u8>>,
    valor: Arc<V>,
    /// Dónde empiezan los datos si es un flujo.
    flujo: Option<usize>,
    suelto: bool,
}

struct Disperso {
    tam: u64,
    tabla: HashMap<u32, Lugar>,
    /// Todas las posiciones conocidas, para saber dónde acaba cada objeto.
    limites: BTreeSet<u64>,
    arbol: u32,
    total: usize,
    cifrado: Option<(V, Option<V>)>,
    memoria: Mutex<Memoria>,
}

#[derive(Default)]
struct Memoria {
    objetos: HashMap<u32, Objeto>,
    bytes: usize,
    /// Contenedores ya abiertos: lo que no salió de ellos no está, y no hay que volver a descomprimirlos.
    abiertos: HashSet<u32>,
}

impl Memoria {
    fn guardar(&mut self, n: u32, o: Objeto) {
        if self.bytes + o.crudo.len() <= MAX_MEMORIA_OBJETOS && !self.objetos.contains_key(&n) {
            self.bytes += o.crudo.len() + 64;
            self.objetos.insert(n, o);
        }
    }
}

fn roto(que: &str) -> Fallo {
    Fallo::Danado(format!("PDF: {que}"))
}

/// Lee `N G obj <valor>` y, si le sigue, el inicio del flujo.
fn leer_objeto(b: &[u8]) -> Option<(u32, u16, V, Option<usize>)> {
    let mut l = Lexico::nuevo(b);
    let n = u32::try_from(l.entero()?).ok()?;
    let g = u16::try_from(l.entero()?).ok()?;
    if !l.consumir(b"obj") {
        return None;
    }
    let v = l.valor(0)?;
    let flujo = l.consumir(b"stream").then(|| {
        let mut i = l.i;
        if b.get(i) == Some(&13) {
            i += 1;
        }
        if b.get(i) == Some(&10) {
            i += 1;
        }
        i
    });
    Some((n, g, v, flujo))
}

/// Descomprime un flujo estructural: solo Flate con o sin predictor PNG, que es lo que usan los índices.
fn descomprimir(v: &V, datos: &[u8]) -> Resultado<Vec<u8>> {
    let primero = |k: &str| match v.get(k) {
        Some(V::Lista(l)) if l.len() == 1 => l.first().cloned(),
        Some(V::Lista(l)) if l.is_empty() => None,
        otro => otro.cloned(),
    };
    let filtro = primero("Filter");
    if filtro.is_none() {
        let n = v.get("Length").and_then(V::num).and_then(|n| usize::try_from(n).ok()).unwrap_or(datos.len());
        return Ok(datos[..n.min(datos.len())].to_vec());
    }
    if !filtro.is_some_and(|f| f.es("FlateDecode")) {
        return Err(roto("índice con un filtro poco habitual"));
    }
    let mut s = Vec::new();
    // Un final dañado no impide usar lo ya descomprimido.
    let _ = flate2::read::ZlibDecoder::new(datos).take(MAX_ESTRUCTURA + 1).read_to_end(&mut s);
    if s.len() as u64 > MAX_ESTRUCTURA {
        return Err(Fallo::Excesivo("un índice del PDF se expande sin fin".into()));
    }
    let par = primero("DecodeParms");
    let par = |k: &str| par.as_ref().and_then(|p| p.get(k)).and_then(V::num);
    match par("Predictor").unwrap_or(1) {
        1 => Ok(s),
        10..=15 => {
            let ancho = usize::try_from(par("Columns").unwrap_or(1)).ok().filter(|c| (1..=1 << 16).contains(c));
            let ancho = ancho.ok_or_else(|| roto("predictor"))?;
            let mut previa = vec![0u8; ancho];
            let mut r = Vec::with_capacity(s.len());
            for fila in s.chunks_exact(ancho + 1) {
                let mut act = fila[1..].to_vec();
                for i in 0..ancho {
                    let a = if i > 0 { act[i - 1] } else { 0 };
                    let (b, c) = (previa[i], if i > 0 { previa[i - 1] } else { 0 });
                    act[i] = act[i].wrapping_add(match fila[0] {
                        1 => a,
                        2 => b,
                        3 => ((u16::from(a) + u16::from(b)) / 2) as u8,
                        4 => {
                            let p = i32::from(a) + i32::from(b) - i32::from(c);
                            let (pa, pb, pc) =
                                ((p - i32::from(a)).abs(), (p - i32::from(b)).abs(), (p - i32::from(c)).abs());
                            if pa <= pb && pa <= pc {
                                a
                            } else if pb <= pc {
                                b
                            } else {
                                c
                            }
                        }
                        _ => 0,
                    });
                }
                r.extend_from_slice(&act);
                previa = act;
            }
            Ok(r)
        }
        _ => Err(roto("predictor")),
    }
}

/// `hayro` descomprime sin límite: aquí se rechaza lo que se expandiría hasta agotar la memoria.
fn vigilar(v: &V, datos: Option<&[u8]>) -> Resultado<()> {
    let bomba = || Fallo::Excesivo("una parte del PDF se expande sin fin".into());
    let Some(datos) = datos else { return Ok(()) };
    let campo = |a: &str, b: &str| v.get(a).or_else(|| v.get(b));
    let es_imagen = campo("Subtype", "Subtype").is_some_and(|s| s.es("Image"));
    if es_imagen {
        let lado = |a, b| campo(a, b).and_then(V::num).and_then(|n| u64::try_from(n).ok());
        match (lado("Width", "W"), lado("Height", "H")) {
            (Some(w), Some(h)) if cabe(w, h) => {}
            _ => return Err(Fallo::Excesivo("una imagen del PDF tiene un tamaño desmedido".into())),
        }
    }
    let filtros: Vec<&V> = match campo("Filter", "F") {
        Some(V::Lista(l)) => l.iter().collect(),
        Some(f @ V::Nombre(_)) => vec![f],
        // Un filtro en otro objeto es rarísimo y no se puede comprobar aquí.
        Some(_) => return Err(roto("filtro indirecto")),
        None => return if es_imagen { Ok(()) } else { sin_imagen_desmedida(datos) },
    };
    let es = |f: &V, a: &str, b: &str| f.es(a) || f.es(b);
    let flate = filtros.iter().filter(|f| es(f, "FlateDecode", "Fl")).count();
    let lzw = filtros.iter().filter(|f| es(f, "LZWDecode", "LZW")).count();
    let rle = filtros.iter().filter(|f| es(f, "RunLengthDecode", "RL")).count();
    // LZW expande hasta unas 2.700 veces y no hay con qué medirlo: solo se admite si es pequeño.
    if flate + lzw + rle > 1 || (lzw > 0 && datos.len() > 128 << 10) {
        return Err(bomba());
    }
    if flate == 1 {
        let primero = filtros.first().is_some_and(|f| es(f, "FlateDecode", "Fl"));
        if !primero {
            // ASCII85 o hexadecimal delante: no se puede medir, así que se limita por el peor caso posible.
            return if datos.len() < 256 << 10 { Ok(()) } else { Err(bomba()) };
        }
        let mut lector = flate2::read::ZlibDecoder::new(datos).take(MAX_PAGINA + 1);
        if es_imagen {
            // Deflate expande como mucho 1.032 veces: lo pequeño no hace falta medirlo.
            if datos.len() as u64 * 1032 > MAX_PAGINA {
                let n = std::io::copy(&mut lector, &mut std::io::sink()).unwrap_or(0);
                if n > MAX_PAGINA {
                    return Err(bomba());
                }
            }
        } else {
            let mut s = Vec::new();
            let _ = lector.take(MAX_ESTRUCTURA + 1).read_to_end(&mut s);
            if s.len() as u64 > MAX_ESTRUCTURA {
                return Err(bomba());
            }
            return sin_imagen_desmedida(&s);
        }
    }
    Ok(())
}

fn cabe(w: u64, h: u64) -> bool {
    use crate::imagen::{MAX_LADO, MAX_PIXELES};
    w <= u64::from(MAX_LADO) && h <= u64::from(MAX_LADO) && w * h <= MAX_PIXELES
}

/// Las imágenes también pueden ir escritas dentro del dibujo de la página: `BI /W 100 /H 100 … ID`.
fn sin_imagen_desmedida(dibujo: &[u8]) -> Resultado<()> {
    let mut desde = 0;
    while let Some(p) = dibujo[desde..].windows(2).position(|v| v == b"BI") {
        let ini = desde + p + 2;
        desde = ini;
        let mut l = Lexico { b: &dibujo[ini..], i: 0, quedan: 64 };
        let (mut w, mut h) = (1, 1);
        while let Some(V::Nombre(k)) = l.valor(60) {
            let v = l.valor(60).and_then(|v| v.num()).and_then(|n| u64::try_from(n).ok());
            match (k.as_slice(), v) {
                (b"W" | b"Width", Some(n)) => w = n,
                (b"H" | b"Height", Some(n)) => h = n,
                _ => {}
            }
        }
        if !cabe(w, h) {
            return Err(Fallo::Excesivo("una imagen del PDF tiene un tamaño desmedido".into()));
        }
    }
    Ok(())
}

/// Plan B: el archivo entero va a `hayro`, así que se vigila cada objeto que se reconozca en él.
fn vigilar_todo(b: &[u8], c: &Cancelacion) -> Resultado<()> {
    let mut i = 0;
    while let Some(p) = b[i..].windows(4).position(|v| v == b" obj") {
        let fin = i + p;
        i = fin + 4;
        c.comprobar()?;
        let mut l = Lexico::nuevo(&b[i..]);
        let Some(v) = l.valor(0) else { continue };
        if l.consumir(b"stream") {
            let datos = &b[i + l.i..];
            let largo = v.get("Length").and_then(V::num).and_then(|n| usize::try_from(n).ok());
            let datos = datos.get(..largo.unwrap_or(datos.len()).min(datos.len())).unwrap_or(datos);
            let datos = datos.strip_prefix(b"\r").unwrap_or(datos);
            vigilar(&v, Some(datos.strip_prefix(b"\n").unwrap_or(datos)))?;
            i += largo.unwrap_or(0).min(b.len() - i);
        }
    }
    Ok(())
}

impl Disperso {
    fn abrir(pdf: &Pdf, c: &Cancelacion) -> Resultado<Self> {
        let cola = &pdf.extremos.cola;
        let p = cola.windows(9).rposition(|v| v == b"startxref").ok_or_else(|| roto("sin startxref"))?;
        let mut sig = Lexico::nuevo(&cola[p + 9..]).entero().and_then(|n| u64::try_from(n).ok());
        let mut d = Self {
            tam: pdf.archivo.tam(),
            tabla: HashMap::new(),
            limites: BTreeSet::from([pdf.archivo.tam()]),
            arbol: 0,
            total: 0,
            cifrado: None,
            memoria: Mutex::default(),
        };
        let (mut raiz, mut vistas) = (None, HashSet::new());
        let (mut encriptado, mut id) = (None, None);
        while let Some(pos) = sig {
            if !vistas.insert(pos) || vistas.len() > 64 {
                break;
            }
            let t = d.seccion(pdf, pos, c)?;
            raiz = raiz.or_else(|| t.get("Root").cloned());
            encriptado = encriptado.or_else(|| t.get("Encrypt").cloned());
            id = id.or_else(|| t.get("ID").cloned());
            // Los archivos híbridos guardan una segunda tabla aparte.
            if let Some(x) = t.get("XRefStm").and_then(V::num).and_then(|n| u64::try_from(n).ok())
                && vistas.insert(x)
            {
                d.seccion(pdf, x, c)?;
            }
            sig = t.get("Prev").and_then(V::num).and_then(|n| u64::try_from(n).ok());
        }
        if let Some(e) = encriptado {
            if d.tabla.values().any(|l| matches!(l, Lugar::Dentro { .. })) {
                return Err(roto("cifrado con objetos comprimidos"));
            }
            d.cifrado = Some((e, id));
        }
        let Some(V::Ref(raiz, _)) = raiz else { return Err(roto("sin raíz")) };
        let catalogo = d.objeto(pdf, raiz, c)?;
        let Some(V::Ref(arbol, _)) = catalogo.valor.get("Pages") else { return Err(roto("sin páginas")) };
        d.arbol = *arbol;
        let nodo = d.objeto(pdf, d.arbol, c)?;
        d.total = d
            .resolver(pdf, nodo.valor.get("Count"), c)?
            .and_then(|v| v.num())
            .and_then(|n| usize::try_from(n).ok())
            .filter(|n| *n > 0)
            .ok_or_else(|| roto("sin recuento de páginas"))?;
        Ok(d)
    }

    /// Una sección de la tabla de referencias, clásica o en flujo. Devuelve su diccionario final.
    fn seccion(&mut self, pdf: &Pdf, pos: u64, c: &Cancelacion) -> Resultado<V> {
        if pos >= self.tam {
            return Err(roto("tabla de referencias fuera del archivo"));
        }
        self.limites.insert(pos);
        let mut largo = 64 << 10;
        loop {
            let b = pdf.bytes(pos, largo, c)?;
            let entero = b.len() < largo;
            let r = if Lexico::nuevo(&b).consumir(b"xref") { self.clasica(&b) } else { self.en_flujo(&b, entero) };
            match r {
                Some(r) => return r,
                None if entero || largo > 64 << 20 => return Err(roto("tabla de referencias incompleta")),
                None => largo *= 8,
            }
        }
    }

    fn anotar(&mut self, n: u32, l: Lugar) -> Resultado<()> {
        if self.tabla.len() >= MAX_OBJETOS {
            return Err(Fallo::Excesivo("el PDF tiene demasiados objetos".into()));
        }
        // Una posición fuera del archivo es un archivo cortado o manipulado.
        let l = match l {
            Lugar::En { desde, .. } if desde >= self.tam => Lugar::Libre,
            l => l,
        };
        if let Lugar::En { desde, .. } = l {
            self.limites.insert(desde);
        }
        // Se recorre de la versión más nueva a la más vieja: gana la primera.
        self.tabla.entry(n).or_insert(l);
        Ok(())
    }

    /// `None` si faltan bytes.
    fn clasica(&mut self, b: &[u8]) -> Option<Resultado<V>> {
        let mut l = Lexico::nuevo(b);
        l.consumir(b"xref");
        while !l.consumir(b"trailer") {
            let ini = u32::try_from(l.entero()?).ok()?;
            let n = l.entero()?;
            for k in 0..n {
                let desde = u64::try_from(l.entero()?).ok()?;
                let g = l.entero()?;
                let tipo = l.palabra();
                let lugar = match tipo {
                    b"n" if desde > 0 => Lugar::En { desde, gen_: u16::try_from(g).unwrap_or(0) },
                    b"n" | b"f" => Lugar::Libre,
                    _ => return None,
                };
                if let Err(f) = self.anotar(ini.checked_add(u32::try_from(k).ok()?)?, lugar) {
                    return Some(Err(f));
                }
            }
        }
        l.valor(0).map(Ok)
    }

    fn en_flujo(&mut self, b: &[u8], entero: bool) -> Option<Resultado<V>> {
        let (_, _, v, flujo) = leer_objeto(b)?;
        let flujo = flujo?;
        let largo = v.get("Length").and_then(V::num).and_then(|n| usize::try_from(n).ok());
        // Hacen falta todos los datos, salvo que ya no haya más archivo.
        if !entero && largo.is_none_or(|n| b.len() < flujo.saturating_add(n)) {
            return None;
        }
        Some(self.entradas_de_flujo(&v, &b[flujo.min(b.len())..]).map(|()| v))
    }

    fn entradas_de_flujo(&mut self, v: &V, datos: &[u8]) -> Resultado<()> {
        let nums = |k: &str| match v.get(k) {
            Some(V::Lista(l)) => l.iter().map(|v| v.num().and_then(|n| usize::try_from(n).ok())).collect(),
            _ => None,
        };
        let w: Vec<usize> =
            nums("W").filter(|w: &Vec<usize>| w.len() == 3 && w.iter().all(|x| *x <= 8)).ok_or_else(|| roto("W"))?;
        let tam = v.get("Size").and_then(V::num).and_then(|n| usize::try_from(n).ok()).unwrap_or(0);
        let indice: Vec<usize> = nums("Index").unwrap_or_else(|| vec![0, tam]);
        let datos = descomprimir(v, datos)?;
        let ancho: usize = w.iter().sum();
        if ancho == 0 {
            return Err(roto("W"));
        }
        let mut filas = datos.chunks_exact(ancho);
        for par in indice.as_chunks::<2>().0 {
            for n in par[0]..par[0].saturating_add(par[1]) {
                let Some(f) = filas.next() else { return Ok(()) };
                let campo = |i: usize, defecto: u64| {
                    let a: usize = w[..i].iter().sum();
                    if w[i] == 0 { defecto } else { f[a..a + w[i]].iter().fold(0, |x, b| x << 8 | u64::from(*b)) }
                };
                let lugar = match campo(0, 1) {
                    1 => Lugar::En { desde: campo(1, 0), gen_: campo(2, 0) as u16 },
                    2 => Lugar::Dentro { de: campo(1, 0) as u32, indice: campo(2, 0) as usize },
                    _ => Lugar::Libre,
                };
                self.anotar(u32::try_from(n).map_err(|_| roto("índice"))?, lugar)?;
            }
        }
        Ok(())
    }

    fn objeto(&self, pdf: &Pdf, n: u32, c: &Cancelacion) -> Resultado<Objeto> {
        if let Some(o) = self.memoria.lock().objetos.get(&n) {
            return Ok(o.clone());
        }
        let o = match self.tabla.get(&n).copied().unwrap_or(Lugar::Libre) {
            Lugar::Libre => return Err(Fallo::NoExiste),
            Lugar::En { desde, gen_ } => {
                let fin = self.limites.range(desde + 1..).next().copied().unwrap_or(pdf.archivo.tam());
                if fin - desde > MAX_PAGINA {
                    return Err(Fallo::Excesivo("un objeto del PDF es enorme".into()));
                }
                let crudo = pdf.bytes(desde, (fin - desde) as usize, c)?;
                let (num, _, valor, flujo) = leer_objeto(&crudo).ok_or_else(|| roto("objeto ilegible"))?;
                if num != n {
                    return Err(roto("la tabla no cuadra con los objetos"));
                }
                Objeto { gen_, crudo: Arc::new(crudo), valor: Arc::new(valor), flujo, suelto: true }
            }
            Lugar::Dentro { de, indice } => {
                if !matches!(self.tabla.get(&de), Some(Lugar::En { .. })) {
                    return Err(roto("contenedor de objetos"));
                }
                if !self.memoria.lock().abiertos.contains(&de) {
                    self.abrir_contenedor(pdf, de, c)?;
                }
                return self.memoria.lock().objetos.get(&n).cloned().ok_or_else(|| {
                    log::debug!("objeto {n} ausente en el contenedor {de} (posición {indice})");
                    Fallo::NoExiste
                });
            }
        };
        // Las imágenes no se guardan: pesan y se usan una vez.
        if o.crudo.len() < 256 << 10 {
            self.memoria.lock().guardar(n, o.clone());
        }
        Ok(o)
    }

    fn abrir_contenedor(&self, pdf: &Pdf, de: u32, c: &Cancelacion) -> Resultado<()> {
        let o = self.objeto(pdf, de, c)?;
        let ini = o.flujo.ok_or_else(|| roto("contenedor sin datos"))?;
        let datos = descomprimir(&o.valor, o.crudo.get(ini..).unwrap_or_default())?;
        let campo = |k| o.valor.get(k).and_then(V::num).and_then(|n| usize::try_from(n).ok());
        let (n, primero) = (campo("N").unwrap_or(0).min(100_000), campo("First").unwrap_or(0));
        let mut l = Lexico::nuevo(&datos);
        let mut dir = Vec::new();
        for _ in 0..n {
            let (Some(num), Some(d)) = (l.entero(), l.entero()) else { break };
            if let (Ok(num), Ok(d)) = (u32::try_from(num), usize::try_from(d)) {
                dir.push((num, primero.saturating_add(d)));
            }
        }
        // Las posiciones van en orden. Si se solapan, cada objeto arrastraría una copia de los demás.
        if !dir.is_sorted_by(|a, b| a.1 < b.1) {
            return Err(roto("objetos comprimidos solapados"));
        }
        let mut memoria = self.memoria.lock();
        memoria.abiertos.insert(de);
        for (i, (num, a)) in dir.iter().enumerate() {
            let b = dir.get(i + 1).map_or(datos.len(), |x| x.1).min(datos.len());
            // Solo cuenta si la tabla dice que la versión vigente es esta.
            if !matches!(self.tabla.get(num), Some(Lugar::Dentro { de: d, .. }) if *d == de) || *a > b {
                continue;
            }
            let crudo = datos[*a..b].to_vec();
            if let Some(valor) = Lexico::nuevo(&crudo).valor(0) {
                let o = Objeto { gen_: 0, crudo: Arc::new(crudo), valor: Arc::new(valor), flujo: None, suelto: false };
                memoria.guardar(*num, o);
            }
        }
        Ok(())
    }

    fn resolver(&self, pdf: &Pdf, v: Option<&V>, c: &Cancelacion) -> Resultado<Option<V>> {
        match v {
            Some(V::Ref(n, _)) => Ok(Some((*self.objeto(pdf, *n, c)?.valor).clone())),
            otro => Ok(otro.cloned()),
        }
    }

    /// Baja por el árbol hasta la página `i` y anota lo que hereda.
    fn buscar(&self, pdf: &Pdf, i: usize, c: &Cancelacion) -> Resultado<(u32, Objeto, BTreeMap<Vec<u8>, V>)> {
        const HEREDA: [&str; 4] = ["Resources", "MediaBox", "CropBox", "Rotate"];
        let (mut nodo, mut quedan) = (self.arbol, i);
        let mut heredado = BTreeMap::new();
        'bajar: for _ in 0..64 {
            let o = self.objeto(pdf, nodo, c)?;
            for k in HEREDA {
                if let Some(v) = o.valor.get(k) {
                    heredado.insert(k.as_bytes().to_vec(), v.clone());
                }
            }
            let hijos = match self.resolver(pdf, o.valor.get("Kids"), c)? {
                Some(V::Lista(h)) => h,
                _ => return Ok((nodo, o, heredado)),
            };
            let cuenta = self.resolver(pdf, o.valor.get("Count"), c)?.and_then(|v| v.num()).unwrap_or(-1);
            // Árbol plano: todos los hijos son páginas y se va directo.
            if cuenta == hijos.len() as i64 {
                let Some(V::Ref(n, _)) = hijos.get(quedan) else { return Err(roto("árbol de páginas")) };
                (nodo, quedan) = (*n, 0);
                continue;
            }
            for h in &hijos {
                let V::Ref(n, _) = h else { continue };
                let hijo = self.objeto(pdf, *n, c)?;
                let cuantas = if hijo.valor.get("Kids").is_some() {
                    self.resolver(pdf, hijo.valor.get("Count"), c)?
                        .and_then(|v| v.num())
                        .and_then(|n| usize::try_from(n).ok())
                        .unwrap_or(0)
                } else {
                    1
                };
                if quedan < cuantas {
                    nodo = *n;
                    continue 'bajar;
                }
                quedan -= cuantas;
            }
            return Err(roto("árbol de páginas"));
        }
        Err(roto("árbol de páginas demasiado profundo"))
    }

    fn pagina(&self, pdf: &Pdf, i: usize, c: &Cancelacion) -> Resultado<Vec<u8>> {
        let (num, pagina, heredado) = self.buscar(pdf, i, c)?;
        let nuevo = self.tabla.keys().max().copied().unwrap_or(0).saturating_add(1);
        let madre = match pagina.valor.get("Parent") {
            Some(V::Ref(n, 0)) => *n,
            _ => nuevo + 1,
        };

        let mut sal = Vec::from(&b"%PDF-1.7\n"[..]);
        let mut tabla: BTreeMap<u32, (usize, u16)> = BTreeMap::new();
        let mut cola = VecDeque::from([num]);
        let mut vistos = HashSet::from([num, madre]);
        let mut refs = Vec::new();
        V::Dic(heredado.clone()).referencias(&mut refs);
        if let Some((e, id)) = &self.cifrado {
            e.referencias(&mut refs);
            if let Some(id) = id {
                id.referencias(&mut refs);
            }
        }
        loop {
            for r in refs.drain(..) {
                if vistos.insert(r) {
                    cola.push_back(r);
                }
            }
            let Some(n) = cola.pop_front() else { break };
            c.comprobar()?;
            let o = if n == num {
                pagina.clone()
            } else {
                match self.objeto(pdf, n, c) {
                    Ok(o) => o,
                    // Una referencia colgante equivale a null.
                    Err(Fallo::NoExiste) => continue,
                    Err(f) => return Err(f),
                }
            };
            let tipo = o.valor.get("Type");
            if n != num && tipo.is_some_and(|t| t.es("Page") || t.es("Pages") || t.es("Catalog")) {
                continue;
            }
            vigilar(&o.valor, o.flujo.and_then(|i| o.crudo.get(i..)))?;
            o.valor.referencias(&mut refs);
            tabla.insert(n, (sal.len(), o.gen_));
            if o.suelto {
                sal.extend_from_slice(&o.crudo);
                sal.push(b'\n');
            } else {
                sal.extend(format!("{n} 0 obj\n").bytes());
                sal.extend_from_slice(&o.crudo);
                sal.extend_from_slice(b"\nendobj\n");
            }
            if sal.len() as u64 > MAX_PAGINA || vistos.len() > MAX_POR_PAGINA {
                return Err(Fallo::Excesivo("una página del PDF es enorme".into()));
            }
        }

        let mut nodo = heredado;
        nodo.insert(b"Type".to_vec(), V::Nombre(b"Pages".to_vec()));
        nodo.insert(b"Count".to_vec(), V::Num(1));
        nodo.insert(b"Kids".to_vec(), V::Lista(vec![V::Ref(num, pagina.gen_)]));
        let catalogo =
            BTreeMap::from([(b"Type".to_vec(), V::Nombre(b"Catalog".to_vec())), (b"Pages".to_vec(), V::Ref(madre, 0))]);
        for (n, v) in [(madre, V::Dic(nodo)), (nuevo, V::Dic(catalogo))] {
            tabla.insert(n, (sal.len(), 0));
            sal.extend(format!("{n} 0 obj\n").bytes());
            v.escribir(&mut sal);
            sal.extend_from_slice(b"\nendobj\n");
        }
        let xref = sal.len();
        sal.extend_from_slice(b"xref\n0 1\n0000000000 65535 f \n");
        for (n, (d, g)) in &tabla {
            sal.extend(format!("{n} 1\n{d:010} {g:05} n \n").bytes());
        }
        let mut final_ =
            BTreeMap::from([(b"Size".to_vec(), V::Num(i64::from(nuevo) + 2)), (b"Root".to_vec(), V::Ref(nuevo, 0))]);
        if let Some((e, id)) = &self.cifrado {
            final_.insert(b"Encrypt".to_vec(), e.clone());
            if let Some(id) = id {
                final_.insert(b"ID".to_vec(), id.clone());
            }
        }
        sal.extend_from_slice(b"trailer\n");
        V::Dic(final_).escribir(&mut sal);
        sal.extend(format!("\nstartxref\n{xref}\n%%EOF\n").bytes());
        Ok(sal)
    }
}
