//! Un volumen abierto en el lector.
//!
//! Si ya se abrió antes, su índice está guardado y se puede empezar a leer sin esperar al NAS.
use super::{Evento, Motor, Receptor, dato};
use crate::{
    biblioteca::{Clave, Progreso, Volumen, almacen::Indice},
    cache::Clase,
    cancelacion::{AlSoltar, Cancelacion},
    comicinfo::ComicInfo,
    fallo::{Fallo, Resultado},
    formatos::{self, Acceso, Contenedor, Extraido, carpeta::Carpeta},
    fuente::{Archivo, Via, local::ArchivoLocal, rango::Extremos},
    imagen::{ImagenLista, Pedido, decodificar},
    planificador::Turno,
};
use futures_channel::oneshot;
use parking_lot::Mutex;
use std::{
    collections::HashSet,
    ops::ControlFlow,
    sync::{
        Arc, Weak,
        atomic::{AtomicBool, Ordering::Relaxed},
    },
};

type Aplazado = Box<dyn FnOnce(&Resultado<()>) + Send>;

pub struct VolumenAbierto {
    motor: Weak<Motor>,
    pub clave: Clave,
    pub huella: Clave,
    paginas: Vec<String>,
    medidas: Mutex<Vec<Option<(u32, u32)>>>,
    pub secuencial: bool,
    contenedor: Mutex<Option<Arc<dyn Contenedor>>>,
    /// Peticiones de páginas que todavía no han salido de un archivo sólido.
    esperando: Mutex<Vec<(usize, Aplazado)>>,
    extrayendo: AtomicBool,
    /// Páginas que ya salieron en el recorrido actual de un archivo sólido.
    entregadas: Mutex<HashSet<usize>>,
    /// Progreso guardado de este contenido, aunque el archivo tuviera otro nombre.
    pub progreso: Progreso,
    c: Cancelacion,
}

impl Drop for VolumenAbierto {
    fn drop(&mut self) {
        self.c.cancelar();
        if let Some(m) = self.motor.upgrade() {
            m.lote.lock().indices.push((self.huella, self.indice()));
            m.cambio();
        }
    }
}

impl Motor {
    /// Abre el contenedor y calcula la identidad del volumen con las mismas dos lecturas.
    pub(super) fn contenedor(&self, v: &Volumen, via: Via, c: &Cancelacion) -> Resultado<(Arc<dyn Contenedor>, Clave)> {
        let descargado = v.descargado.then(|| ArchivoLocal::abrir(self.ruta_descarga(v.clave)).ok()).flatten();
        let archivo: Arc<dyn Archivo> = match descargado {
            Some(a) => Arc::new(a),
            None => {
                let f = self.fuente(v.biblioteca)?;
                if v.carpeta {
                    let k = Carpeta::abrir(f, &v.ruta, via, c)?;
                    let h = Clave::de(&[k.huella()]);
                    return Ok((Arc::new(k), h));
                }
                f.abrir(&v.ruta, via, c)?
            }
        };
        let e = Arc::new(Extremos::leer(&*archivo, c)?);
        let huella = Clave::de(&[&archivo.tam().to_le_bytes(), &e.cabeza, &e.cola]);
        Ok((formatos::abrir(archivo, e, c)?, huella))
    }

    pub fn abrir(&self, k: Clave) -> Receptor<Arc<VolumenAbierto>> {
        self.pedir(Turno::Visible, move |m, c| {
            let v = m.volumen(k)?;
            let nuevo = |huella, i: Indice, cont| {
                Arc::new(VolumenAbierto {
                    motor: Arc::downgrade(m),
                    clave: k,
                    huella,
                    medidas: Mutex::new(if i.medidas.len() == i.paginas.len() {
                        i.medidas
                    } else {
                        vec![None; i.paginas.len()]
                    }),
                    paginas: i.paginas,
                    secuencial: i.secuencial,
                    contenedor: Mutex::new(cont),
                    esperando: Mutex::default(),
                    extrayendo: AtomicBool::new(false),
                    entregadas: Mutex::default(),
                    progreso: dato(&m.datos).progreso.get(&huella).copied().unwrap_or_default(),
                    c: m.vida.hija(),
                })
            };
            if let Some(h) = v.huella
                && let Some(i) = m.almacen.indice(h).filter(|i| !i.paginas.is_empty())
            {
                return Ok(nuevo(h, i, None));
            }
            let (cont, huella) = m.contenedor(&v, Via::Lectura, c)?;
            // Una descarga de imágenes sueltas es un ZIP: su identidad sigue siendo la de la carpeta.
            let huella = if v.carpeta { v.huella.unwrap_or(huella) } else { huella };
            let paginas = cont.paginas().to_vec();
            let i =
                Indice { medidas: vec![None; paginas.len()], paginas, secuencial: cont.acceso() == Acceso::Secuencial };
            m.lote.lock().indices.push((huella, i.clone()));
            m.anotar_huella(k, huella);
            let info = if v.info.is_none() { cont.info(c) } else { None };
            m.cambiar_volumen(k, |v| {
                v.paginas = Some(i.paginas.len() as u32);
                if info.is_some() {
                    v.info = info;
                }
            });
            Ok(nuevo(huella, i, Some(cont)))
        })
    }
}

impl VolumenAbierto {
    /// El lector se cierra: se deja de extraer y se libera a quien esperaba. No basta con soltarlo, porque
    /// los trabajos en marcha también lo sujetan.
    pub fn cerrar(&self) {
        self.c.cancelar();
        self.liberar(&Err(Fallo::Cancelado));
    }

    fn liberar(&self, r: &Resultado<()>) {
        let quedan = std::mem::take(&mut *self.esperando.lock());
        quedan.into_iter().for_each(|(_, f)| f(r));
    }

    pub fn total(&self) -> usize {
        self.paginas.len()
    }

    pub fn nombre(&self, i: usize) -> &str {
        self.paginas.get(i).map_or("", String::as_str)
    }

    pub fn medidas(&self) -> Vec<Option<(u32, u32)>> {
        self.medidas.lock().clone()
    }

    fn indice(&self) -> Indice {
        Indice { paginas: self.paginas.clone(), medidas: self.medidas(), secuencial: self.secuencial }
    }

    /// Cuántas páginas de un archivo sólido están ya disponibles.
    pub fn disponibles(&self) -> usize {
        let Some(m) = self.motor.upgrade() else { return 0 };
        let k = self.huella.to_string();
        (0..self.total()).filter(|i| m.disco.tiene(Clase::Pagina, &k, &i.to_string())).count()
    }

    fn anotar_medida(&self, i: usize, medida: (u32, u32)) {
        let mut m = self.medidas.lock();
        if m.get(i).is_some_and(|x| *x != Some(medida)) {
            m[i] = Some(medida);
            drop(m);
            if let Some(m) = self.motor.upgrade() {
                m.avisar(Evento::Paginas(self.clave));
            }
        }
    }

    /// La página lista para pintar. `visible` decide si pasa por delante de todo lo demás.
    pub fn pagina(self: &Arc<Self>, i: usize, p: Pedido, visible: bool) -> Receptor<ImagenLista> {
        let (tx, rx) = oneshot::channel();
        let c = self.c.hija();
        let turno = if visible { Turno::Visible } else { Turno::Precarga };
        self.encolar(turno, &c, i, move |r| {
            let _ = tx.send(r.and_then(|d| decodificar::pagina(d, p)));
        });
        Receptor { rx, _c: AlSoltar(c) }
    }

    /// Miniatura para la barra de saltos.
    pub fn miniatura(self: &Arc<Self>, i: usize, alto: u32) -> Receptor<ImagenLista> {
        let (tx, rx) = oneshot::channel();
        let c = self.c.hija();
        self.encolar(Turno::Miniatura, &c, i, move |r| {
            let p = Pedido { ancho: u32::MAX, alto, recortar: false };
            let _ = tx.send(r.and_then(|d| decodificar::pagina(d, p)));
        });
        Receptor { rx, _c: AlSoltar(c) }
    }

    fn encolar(
        self: &Arc<Self>,
        turno: Turno,
        c: &Cancelacion,
        i: usize,
        entregar: impl FnOnce(Resultado<Vec<u8>>) + Send + 'static,
    ) {
        let Some(m) = self.motor.upgrade() else { return };
        let (yo, c2) = (self.clone(), c.clone());
        m.plan.encolar(turno, c, move || {
            let Some(m) = yo.motor.upgrade() else { return };
            if let Some(d) = m.disco.leer(Clase::Pagina, &yo.huella.to_string(), &i.to_string()) {
                yo.conocer(i, &d);
                return entregar(Ok(d));
            }
            if yo.secuencial {
                return yo.esperar_extraccion(&m, turno, c2, i, entregar);
            }
            match yo.con_contenedor(&m, &c2).and_then(|k| k.leer(i, &c2)) {
                Ok(d) => {
                    yo.conocer(i, &d);
                    let copia = d.clone();
                    entregar(Ok(d));
                    // Se guarda después de entregar: la página no espera al disco.
                    if let Err(f) = m.disco.guardar(Clase::Pagina, &yo.huella.to_string(), &i.to_string(), &copia) {
                        log::warn!("la página no se pudo guardar en la caché: {f}");
                    }
                }
                Err(f) => entregar(Err(f)),
            }
        });
    }

    fn conocer(&self, i: usize, datos: &[u8]) {
        let falta = self.medidas.lock().get(i).is_some_and(Option::is_none);
        if falta && let Some(d) = decodificar::dimensiones(datos) {
            self.anotar_medida(i, d);
        }
    }

    fn con_contenedor(&self, m: &Motor, c: &Cancelacion) -> Resultado<Arc<dyn Contenedor>> {
        let mut hueco = self.contenedor.lock();
        if let Some(k) = &*hueco {
            return Ok(k.clone());
        }
        let v = m.volumen(self.clave)?;
        let (k, huella) = m.contenedor(&v, Via::Lectura, c)?;
        if !v.carpeta && huella != self.huella {
            return Err(Fallo::Danado("el archivo cambió; vuelve a abrirlo".into()));
        }
        *hueco = Some(k.clone());
        Ok(k)
    }

    // ----- archivos sólidos ----------------------------------------------------------------------------------

    /// La página llegará cuando el recorrido pase por ella. No ocupa un hilo mientras tanto.
    fn esperar_extraccion(
        self: &Arc<Self>,
        m: &Arc<Motor>,
        turno: Turno,
        c: Cancelacion,
        i: usize,
        entregar: impl FnOnce(Resultado<Vec<u8>>) + Send + 'static,
    ) {
        let yo = self.clone();
        self.esperando.lock().push((
            i,
            Box::new(move |r| {
                let (Ok(()), Some(m)) = (r, yo.motor.upgrade()) else {
                    return entregar(Err(r.clone().err().unwrap_or(Fallo::Cancelado)));
                };
                let yo2 = yo.clone();
                m.plan.encolar(turno, &c, move || {
                    let d = yo2
                        .motor
                        .upgrade()
                        .and_then(|m| m.disco.leer(Clase::Pagina, &yo2.huella.to_string(), &i.to_string()));
                    entregar(d.ok_or_else(|| Fallo::Disco("la caché es demasiado pequeña para este volumen".into())));
                });
            }),
        ));
        // Pudo salir justo entre mirar la caché y apuntarse.
        if m.disco.tiene(Clase::Pagina, &self.huella.to_string(), &i.to_string()) {
            return self.despertar(i, &Ok(()));
        }
        self.lanzar_extraccion(m);
    }

    fn lanzar_extraccion(self: &Arc<Self>, m: &Arc<Motor>) {
        if self.extrayendo.swap(true, Relaxed) {
            return;
        }
        let yo = self.clone();
        m.plan.encolar(Turno::Extraccion, &self.c, move || {
            /// Aunque el descompresor entre en pánico, nadie se queda esperando para siempre.
            struct Fin(Arc<VolumenAbierto>, Resultado<()>);
            impl Drop for Fin {
                fn drop(&mut self) {
                    self.0.extrayendo.store(false, Relaxed);
                    self.0.liberar(&self.1);
                }
            }
            let mut fin = Fin(yo, Err(Fallo::Danado("no se pudo descomprimir".into())));
            fin.0.entregadas.lock().clear();
            let r = fin.0.extraer();
            if let Err(f) = &r {
                log::info!("extracción detenida: {f}");
            }
            let falta = Fallo::Danado("la página no está en el archivo".into());
            if r.is_ok() {
                // Una página que sí salió, pero que la caché ya descartó, necesita otro recorrido.
                let salieron = fin.0.entregadas.lock().clone();
                let (otra_vez, no_estan): (Vec<_>, Vec<_>) =
                    std::mem::take(&mut *fin.0.esperando.lock()).into_iter().partition(|(i, _)| salieron.contains(i));
                no_estan.into_iter().for_each(|(_, f)| f(&Err(falta.clone())));
                if !otra_vez.is_empty() {
                    let yo = fin.0.clone();
                    fin.1 = Err(falta);
                    drop(fin);
                    yo.esperando.lock().extend(otra_vez);
                    if let Some(m) = yo.motor.upgrade() {
                        yo.lanzar_extraccion(&m);
                    }
                    return;
                }
            }
            fin.1 = r.and(Err(falta));
        });
    }

    fn extraer(&self) -> Resultado<()> {
        let m = self.motor.upgrade().ok_or(Fallo::Cancelado)?;
        let cont = self.con_contenedor(&m, &self.c)?;
        let k = self.huella.to_string();
        let mut info: Option<ComicInfo> = None;
        let mut disco = Ok(());
        cont.extraer(&self.c, &mut |e| {
            match e {
                Extraido::Pagina(i, Ok(d)) => {
                    self.conocer(i, &d);
                    if !m.disco.tiene(Clase::Pagina, &k, &i.to_string())
                        && let Err(f) = m.disco.guardar(Clase::Pagina, &k, &i.to_string(), &d)
                    {
                        disco = Err(f);
                        return ControlFlow::Break(());
                    }
                    self.entregadas.lock().insert(i);
                    self.despertar(i, &Ok(()));
                    m.avisar(Evento::Paginas(self.clave));
                }
                Extraido::Pagina(i, Err(f)) => self.despertar(i, &Err(f)),
                Extraido::Info(x) => info = Some(x),
            }
            ControlFlow::Continue(())
        })?;
        if info.is_some() {
            m.cambiar_volumen(self.clave, |v| v.info = info);
        }
        disco
    }

    fn despertar(&self, i: usize, r: &Resultado<()>) {
        let listas: Vec<_> = {
            let mut e = self.esperando.lock();
            let (si, no) = std::mem::take(&mut *e).into_iter().partition(|(p, _)| *p == i);
            *e = no;
            si
        };
        listas.into_iter().for_each(|(_, f)| f(r));
    }
}
