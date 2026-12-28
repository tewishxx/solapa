//! CB7. Suele ser sólido, así que siempre se recorre en orden mientras llega por la red.
use super::{
    Acceso, Contenedor, Extraido, MAX_MEMORIA, MAX_PAGINA, MAX_PAGINAS, es_pagina, ordenar, zip::leer_con_tope,
};
use crate::{
    cancelacion::Cancelacion,
    comicinfo,
    fallo::{Fallo, Resultado},
    fuente::{
        Archivo,
        rango::{Extremos, LectorRango},
    },
};
use sevenz_rust2::{Archive, ArchiveReader, Error, Password};
use std::{collections::HashMap, ops::ControlFlow, sync::Arc};

/// Todo lo que puede salir de un volumen descomprimido.
const MAX_TOTAL: u64 = 16 << 30;

pub struct Siete {
    archivo: Arc<dyn Archivo>,
    extremos: Arc<Extremos>,
    paginas: Vec<String>,
}

fn traducir(e: Error) -> Fallo {
    if let Some(f) = Fallo::rescatar(&e) {
        return f;
    }
    match e {
        Error::PasswordRequired | Error::MaybeBadPassword(_) => Fallo::Cifrado,
        Error::MaxMemLimited { .. } => Fallo::Excesivo("el 7z pide demasiada memoria".into()),
        Error::UnsupportedCompressionMethod(m) => Fallo::NoCompatible(format!("7z con {m}")),
        Error::Unsupported(_) => Fallo::NoCompatible("variante de 7z no admitida".into()),
        Error::Io(e, _) => Fallo::rescatar(&e).unwrap_or_else(|| Fallo::Danado("el 7z está cortado".into())),
        _ => Fallo::Danado("el 7z no se puede leer".into()),
    }
}

impl Siete {
    fn lector(&self, c: &Cancelacion) -> LectorRango {
        LectorRango::nuevo(self.archivo.clone(), self.extremos.clone(), c.clone())
    }

    pub fn abrir(archivo: Arc<dyn Archivo>, extremos: Arc<Extremos>, c: &Cancelacion) -> Resultado<Self> {
        let mut yo = Self { archivo, extremos, paginas: Vec::new() };
        let indice = Archive::read_with_memory_limit(&mut yo.lector(c), &Password::empty(), MAX_MEMORIA >> 10)
            .map_err(traducir)?;
        if indice.files.len() > MAX_PAGINAS * 2 {
            return Err(Fallo::Excesivo(format!("{} entradas", indice.files.len())));
        }
        if (0..indice.files.len()).any(|i| indice.is_file_encrypted(i)) {
            return Err(Fallo::Cifrado);
        }
        let paginas = indice
            .files
            .iter()
            .filter(|f| !f.is_directory() && f.has_stream() && es_pagina(f.name()))
            .map(|f| (f.name().to_owned(), ()))
            .collect();
        yo.paginas = ordenar(paginas)?.0;
        Ok(yo)
    }
}

impl Contenedor for Siete {
    fn paginas(&self) -> &[String] {
        &self.paginas
    }

    fn acceso(&self) -> Acceso {
        Acceso::Secuencial
    }

    fn leer(&self, pagina: usize, c: &Cancelacion) -> Resultado<Vec<u8>> {
        let mut hallada = Err(Fallo::NoExiste);
        self.extraer(c, &mut |e| match e {
            Extraido::Pagina(p, datos) if p == pagina => {
                hallada = datos;
                ControlFlow::Break(())
            }
            _ => ControlFlow::Continue(()),
        })?;
        hallada
    }

    fn extraer(&self, c: &Cancelacion, entregar: &mut dyn FnMut(Extraido) -> ControlFlow<()>) -> Resultado<()> {
        let mut r = ArchiveReader::new_with_memory_limit(self.lector(c), Password::empty(), MAX_MEMORIA >> 10)
            .map_err(traducir)?;
        // Un hilo: los demás ya están decodificando imágenes, y así la memoria queda acotada.
        r.set_thread_count(1);
        let pagina_de: HashMap<&str, usize> = self.paginas.iter().enumerate().map(|(i, n)| (n.as_str(), i)).collect();
        let mut fallo = None;
        let mut total = 0u64;
        r.for_each_entries(|e, datos| {
            total = total.saturating_add(e.size());
            if total > MAX_TOTAL {
                fallo = Some(Fallo::Excesivo("el 7z se expande sin fin".into()));
                return Ok(false);
            }
            if let Err(f) = c.comprobar() {
                fallo = Some(f);
                return Ok(false);
            }
            let sigue = if let Some(p) = pagina_de.get(e.name()) {
                let r = leer_con_tope(datos, e.size(), MAX_PAGINA);
                if let Err(f @ (Fallo::Excesivo(_) | Fallo::Cancelado)) = &r {
                    fallo = Some(f.clone());
                    return Ok(false);
                }
                if let Err(f) = &r
                    && f.es_de_fuente()
                {
                    fallo = Some(f.clone());
                    return Ok(false);
                }
                entregar(Extraido::Pagina(*p, r))
            } else if comicinfo::es_comicinfo(e.name()) && e.size() < super::MAX_XML {
                match leer_con_tope(datos, e.size(), super::MAX_XML) {
                    Ok(x) => entregar(Extraido::Info(comicinfo::leer(&x))),
                    Err(_) => ControlFlow::Continue(()),
                }
            } else {
                // La librería descomprime lo que se salta: si es desmedido, se abandona el archivo.
                if e.size() > MAX_PAGINA {
                    fallo = Some(Fallo::Excesivo("el 7z contiene un archivo enorme".into()));
                    return Ok(false);
                }
                ControlFlow::Continue(())
            };
            Ok(sigue.is_continue())
        })
        .map_err(traducir)?;
        fallo.map_or(Ok(()), Err)
    }
}
