//! La única puerta entre la interfaz y todo lo demás.
//!
//! Ningún método bloquea: devuelven un [`Receptor`] que se espera desde la interfaz, o avisan con un [`Evento`].
//! Soltar un `Receptor` cancela su trabajo.
mod portadas;
mod registro;
pub mod volumen;

pub use registro::Rutas;
pub use volumen::VolumenAbierto;

use crate::{
    ajustes::{Ajustes, Biblioteca, Origen},
    biblioteca::{
        Catalogo, Clave, DeSerie, Portada, Progreso, Volumen, agrupar, ahora,
        almacen::{Almacen, FichaCarpeta, Lote},
        escaner,
    },
    cache::Disco,
    cancelacion::{AlSoltar, Cancelacion},
    credenciales,
    fallo::{Fallo, Resultado},
    fuente::{
        Fuente, busqueda,
        local::FuenteLocal,
        nombre_de,
        smb::{self, Acceso, FuenteSmb, Secreto},
    },
    nombres::interpretar,
    planificador::{Planificador, Turno},
};
use futures_channel::{mpsc, oneshot};
use parking_lot::{Mutex, RwLock};
use std::{
    collections::{HashMap, HashSet},
    pin::Pin,
    sync::{
        Arc, Weak,
        atomic::{AtomicBool, Ordering::Relaxed},
    },
    task::{Context, Poll},
    time::{Duration, Instant},
};

/// Resultado que llegará. Si se suelta, el trabajo se cancela.
pub struct Receptor<T> {
    rx: oneshot::Receiver<Resultado<T>>,
    _c: AlSoltar,
}

impl<T> Future for Receptor<T> {
    type Output = Resultado<T>;
    fn poll(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
        // Si el emisor desapareció sin contestar, el trabajo falló por dentro o se canceló.
        Pin::new(&mut self.rx).poll(cx).map(|r| r.unwrap_or_else(|_| Err(Fallo::Danado("no se pudo procesar".into()))))
    }
}

impl<T> Receptor<T> {
    /// Para pruebas y bancos: bloquea hasta tener el resultado.
    pub fn esperar(self) -> Resultado<T> {
        struct Despertar(std::thread::Thread);
        impl std::task::Wake for Despertar {
            fn wake(self: Arc<Self>) {
                self.0.unpark();
            }
        }
        let w = Arc::new(Despertar(std::thread::current())).into();
        let mut yo = std::pin::pin!(self);
        loop {
            if let Poll::Ready(r) = yo.as_mut().poll(&mut Context::from_waker(&w)) {
                return r;
            }
            std::thread::park();
        }
    }
}

#[derive(Debug, Clone)]
pub enum Evento {
    /// Hay una foto nueva de la biblioteca.
    Catalogo(Arc<Catalogo>),
    /// `None`: conexión correcta.
    Conexion {
        biblioteca: u32,
        fallo: Option<Fallo>,
    },
    Escaneo {
        biblioteca: u32,
        activo: bool,
        fallo: Option<Fallo>,
    },
    /// La portada de este volumen ya se puede pedir.
    PortadaLista(Clave),
    /// Se conocen más medidas o páginas de un volumen abierto.
    Paginas(Clave),
    Descarga {
        volumen: Clave,
        hecho: u64,
        total: u64,
        fallo: Option<Fallo>,
    },
}

#[derive(Default)]
struct Datos {
    volumenes: HashMap<Clave, Arc<Volumen>>,
    progreso: HashMap<Clave, Progreso>,
    series: HashMap<Clave, DeSerie>,
    carpetas: HashMap<String, FichaCarpeta>,
}

pub struct Motor {
    yo: Weak<Self>,
    rutas: Rutas,
    plan: Planificador,
    almacen: Almacen,
    disco: Disco,
    ajustes: RwLock<Ajustes>,
    datos: Mutex<Datos>,
    catalogo: RwLock<Arc<Catalogo>>,
    fuentes: Mutex<HashMap<u32, Arc<dyn Fuente>>>,
    eventos: mpsc::UnboundedSender<Evento>,
    /// Cambios pendientes de guardar.
    lote: Mutex<Lote>,
    /// Quien guarda, coge el lote y lo escribe sin que nadie se cuele: si no, lo viejo podría pisar a lo nuevo.
    escribiendo: Mutex<()>,
    ajustes_sucios: AtomicBool,
    guardado_pedido: AtomicBool,
    catalogo_pedido: AtomicBool,
    escaneos: Mutex<HashMap<u32, Cancelacion>>,
    descargas: Mutex<HashMap<Clave, Cancelacion>>,
    portadas: portadas::EnCurso,
    /// Contraseñas que el almacén del sistema no quiso guardar: solo mientras la app esté abierta.
    claves_en_memoria: Mutex<HashMap<(String, String), Secreto>>,
    vida: Cancelacion,
}

/// Cada cuánto, como mucho, se publica una foto nueva mientras se escanea.
const RITMO_CATALOGO: Duration = Duration::from_millis(250);

fn dato<T>(m: &Mutex<T>) -> parking_lot::MutexGuard<'_, T> {
    m.lock()
}

impl Motor {
    /// Abre la base de datos y la caché. Tarda milisegundos, pero toca disco: llamar fuera del hilo de interfaz.
    pub fn iniciar(rutas: Rutas) -> Resultado<(Arc<Self>, mpsc::UnboundedReceiver<Evento>)> {
        let almacen = Almacen::abrir(&rutas.datos.join("solapa.redb"))?;
        let ajustes: Ajustes = almacen.ajustes().unwrap_or_default();
        let datos = Datos {
            volumenes: almacen.volumenes()?.into_iter().map(|(k, v)| (k, Arc::new(v))).collect(),
            progreso: almacen.progreso()?,
            series: almacen.series()?,
            carpetas: almacen.carpetas()?,
        };
        let disco = Disco::abrir(rutas.cache.join("solapa"), ajustes.tope_cache)?;
        let (tx, rx) = mpsc::unbounded();
        let motor = Arc::new_cyclic(|yo| Self {
            yo: yo.clone(),
            rutas,
            plan: Planificador::nuevo(),
            almacen,
            disco,
            ajustes: RwLock::new(ajustes),
            datos: Mutex::new(datos),
            catalogo: RwLock::default(),
            fuentes: Mutex::default(),
            eventos: tx,
            lote: Mutex::default(),
            escribiendo: Mutex::new(()),
            ajustes_sucios: AtomicBool::new(false),
            guardado_pedido: AtomicBool::new(false),
            catalogo_pedido: AtomicBool::new(false),
            escaneos: Mutex::default(),
            descargas: Mutex::default(),
            portadas: Default::default(),
            claves_en_memoria: Mutex::default(),
            vida: Cancelacion::nueva(),
        });
        motor.rehacer_catalogo();
        Ok((motor, rx))
    }

    fn yo(&self) -> Option<Arc<Self>> {
        self.yo.upgrade()
    }

    fn avisar(&self, e: Evento) {
        let _ = self.eventos.unbounded_send(e);
    }

    /// Trabajo que sigue aunque nadie espere el resultado.
    fn hacer(&self, t: Turno, f: impl FnOnce(&Arc<Self>) -> Resultado<()> + Send + 'static) {
        let debil = self.yo.clone();
        self.plan.encolar(t, &self.vida, move || {
            if let Some(yo) = debil.upgrade()
                && let Err(f) = f(&yo)
            {
                log::warn!("{f}");
            }
        });
    }

    /// Ejecuta `f` en un hilo del planificador y entrega el resultado.
    fn pedir<T: Send + 'static>(
        &self,
        t: Turno,
        f: impl FnOnce(&Arc<Self>, &Cancelacion) -> Resultado<T> + Send + 'static,
    ) -> Receptor<T> {
        let (tx, rx) = oneshot::channel();
        let c = self.vida.hija();
        if let Some(yo) = self.yo() {
            let c2 = c.clone();
            // El hilo no puede quedarse con la última referencia al motor: se soltaría a sí mismo.
            let debil = Arc::downgrade(&yo);
            self.plan.encolar(t, &c, move || {
                let Some(yo) = debil.upgrade() else { return };
                let r = f(&yo, &c2);
                let _ = tx.send(r);
            });
        }
        Receptor { rx, _c: AlSoltar(c) }
    }

    // ----- catálogo ------------------------------------------------------------------------------------------

    pub fn catalogo(&self) -> Arc<Catalogo> {
        self.catalogo.read().clone()
    }

    fn rehacer_catalogo(&self) {
        let raices = self.ajustes.read().bibliotecas.iter().map(|b| (b.id, b.carpetas.clone())).collect();
        let (v, p, s) = {
            let d = dato(&self.datos);
            (d.volumenes.clone(), d.progreso.clone(), d.series.clone())
        };
        let c = Arc::new(agrupar::catalogo(v, p, &s, &raices));
        *self.catalogo.write() = c.clone();
        self.avisar(Evento::Catalogo(c));
    }

    /// Junta muchos cambios seguidos en una sola foto y un solo guardado.
    fn cambio(&self) {
        if !self.catalogo_pedido.swap(true, Relaxed) {
            self.aplazar(RITMO_CATALOGO, |m| {
                m.catalogo_pedido.store(false, Relaxed);
                m.rehacer_catalogo();
            });
        }
        self.pedir_guardado();
    }

    fn pedir_guardado(&self) {
        if !self.guardado_pedido.swap(true, Relaxed) {
            self.aplazar(Duration::from_millis(600), |m| m.guardar());
        }
    }

    fn aplazar(&self, t: Duration, f: impl FnOnce(&Arc<Self>) + Send + 'static) {
        let debil = self.yo.clone();
        let _ = std::thread::Builder::new().name("solapa-aplazado".into()).spawn(move || {
            std::thread::sleep(t);
            if let Some(yo) = debil.upgrade() {
                f(&yo);
            }
        });
    }

    /// Escribe en disco lo pendiente. Espera a que termine cualquier escritura anterior.
    pub fn guardar(&self) {
        let _turno = self.escribiendo.lock();
        self.guardado_pedido.store(false, Relaxed);
        let lote = std::mem::take(&mut *dato(&self.lote));
        if let Err(f) = self.almacen.guardar(&lote) {
            log::error!("no se pudo guardar: {f}");
            // Disco lleno, por ejemplo: se conserva para el próximo intento, sin pisar lo que haya llegado después.
            let mut nuevo = dato(&self.lote);
            let despues = std::mem::replace(&mut *nuevo, lote);
            nuevo.anadir(despues);
        }
        if self.ajustes_sucios.swap(false, Relaxed)
            && let Err(f) = self.almacen.guardar_ajustes(&self.ajustes())
        {
            log::error!("no se pudieron guardar los ajustes: {f}");
            self.ajustes_sucios.store(true, Relaxed);
        }
    }

    /// Al salir de la app.
    pub fn cerrar(&self) {
        self.vida.cancelar();
        self.guardar();
        // Un cierre normal no cuenta como caída.
        let _ = std::fs::remove_dir_all(self.rutas.datos.join("intentos"));
    }

    fn cambiar_volumen(&self, k: Clave, f: impl FnOnce(&mut Volumen)) -> Option<Arc<Volumen>> {
        let nuevo = {
            let mut d = dato(&self.datos);
            let v = d.volumenes.get_mut(&k)?;
            let mut n = (**v).clone();
            f(&mut n);
            if n == **v {
                return Some(v.clone());
            }
            *v = Arc::new(n);
            v.clone()
        };
        dato(&self.lote).volumenes.push((*nuevo).clone());
        self.cambio();
        Some(nuevo)
    }

    fn volumen(&self, k: Clave) -> Resultado<Arc<Volumen>> {
        dato(&self.datos).volumenes.get(&k).cloned().ok_or(Fallo::NoExiste)
    }

    /// Al conocer el contenido de un volumen se une con el progreso que tuviera con otro nombre.
    fn anotar_huella(&self, k: Clave, huella: Clave) {
        {
            let mut d = dato(&self.datos);
            if let Some(p) = d.progreso.remove(&k) {
                let mut l = dato(&self.lote);
                l.progreso.push((k, None));
                if d.progreso.get(&huella).is_none_or(|q| q.ultima < p.ultima) {
                    d.progreso.insert(huella, p);
                    l.progreso.push((huella, Some(p)));
                }
            }
        }
        self.cambiar_volumen(k, |v| v.huella = Some(huella));
    }

    // ----- progreso y preferencias ---------------------------------------------------------------------------

    pub fn anotar_pagina(&self, k: Clave, pagina: usize, total: usize, terminado: bool) {
        self.con_progreso(&[k], |p| {
            // Volver a hojear algo ya leído no lo marca como pendiente hasta avanzar de verdad.
            let sigue_leido = p.leido && (terminado || pagina == 0);
            *p = Progreso {
                pagina: pagina as u32,
                total: total as u32,
                leido: terminado || sigue_leido,
                ultima: ahora(),
            };
        });
    }

    pub fn marcar_leido(&self, ks: &[Clave], leido: bool) {
        self.con_progreso(ks, |p| {
            *p = Progreso { pagina: 0, leido, ultima: if leido { p.ultima.max(1) } else { 0 }, total: p.total };
        });
    }

    fn con_progreso(&self, ks: &[Clave], f: impl Fn(&mut Progreso)) {
        {
            let mut d = dato(&self.datos);
            let mut l = dato(&self.lote);
            for k in ks {
                let Some(v) = d.volumenes.get(k).cloned() else { continue };
                let kp = v.clave_progreso();
                let p = d.progreso.entry(kp).or_default();
                f(p);
                l.progreso.push((kp, Some(*p)));
            }
        }
        self.cambio();
    }

    pub fn cambiar_serie(&self, id: Clave, f: impl FnOnce(&mut DeSerie)) {
        {
            let mut d = dato(&self.datos);
            let s = d.series.entry(id).or_default();
            f(s);
            dato(&self.lote).series.push((id, *s));
        }
        self.cambio();
    }

    pub fn de_serie(&self, id: Clave) -> DeSerie {
        dato(&self.datos).series.get(&id).copied().unwrap_or_default()
    }

    pub fn ajustes(&self) -> Ajustes {
        self.ajustes.read().clone()
    }

    pub fn cambiar_ajustes(&self, f: impl FnOnce(&mut Ajustes)) {
        let (antes, a) = {
            let mut a = self.ajustes.write();
            let antes = a.clone();
            f(&mut a);
            (antes, a.clone())
        };
        if a == antes {
            return;
        }
        if a.tope_cache != antes.tope_cache {
            self.hacer(Turno::Miniatura, move |m| {
                m.disco.cambiar_tope(a.tope_cache);
                Ok(())
            });
        }
        // Mover la ventana cambia los ajustes muchas veces por segundo: se escriben juntos.
        self.ajustes_sucios.store(true, Relaxed);
        self.pedir_guardado();
    }

    pub fn tamano_cache(&self) -> u64 {
        self.disco.total()
    }

    pub fn vaciar_cache(&self) -> Receptor<()> {
        self.pedir(Turno::Miniatura, |m, _| {
            m.disco.vaciar();
            Ok(())
        })
    }

    // ----- servidores ----------------------------------------------------------------------------------------

    /// Comprueba el acceso y devuelve las carpetas compartidas.
    pub fn probar_servidor(&self, a: Acceso) -> Receptor<Vec<String>> {
        self.pedir(Turno::Visible, move |_, c| smb::listar_compartidas(&a, c))
    }

    /// Subcarpetas, para elegir las de la biblioteca antes de guardarla.
    pub fn explorar(&self, a: Acceso, compartida: String, ruta: String) -> Receptor<Vec<String>> {
        self.pedir(Turno::Visible, move |_, c| {
            let f = FuenteSmb::nueva(a, compartida, Arc::new(|_| {}));
            let mut v: Vec<String> = f
                .listar(&ruta, crate::fuente::Via::Lectura, c)?
                .into_iter()
                .filter(|e| e.es_carpeta && !crate::fuente::es_basura(&e.nombre))
                .map(|e| e.nombre)
                .collect();
            v.sort_by(|a, b| crate::orden::natural(a, b));
            Ok(v)
        })
    }

    /// Equipos con SMB en la red local. Acaba al soltar el receptor o a los pocos segundos.
    pub fn buscar_equipos(&self) -> (mpsc::UnboundedReceiver<busqueda::Equipo>, AlSoltar) {
        let (tx, rx) = mpsc::unbounded();
        let c = self.vida.hija();
        let c2 = c.clone();
        let _ = std::thread::Builder::new().name("solapa-buscar".into()).spawn(move || {
            busqueda::buscar(Duration::from_secs(20), &c2, |e| {
                let _ = tx.unbounded_send(e);
            });
        });
        (rx, AlSoltar(c))
    }

    fn recordar_clave(&self, a: &Acceso) {
        if self.rutas.llavero
            && let Err(f) = credenciales::guardar(&a.direccion, &a.usuario, &a.clave)
        {
            log::warn!("la contraseña solo se recordará hasta cerrar la app: {f}");
        }
        dato(&self.claves_en_memoria).insert((Acceso::normalizar(&a.direccion), a.usuario.clone()), a.clave.clone());
    }

    pub fn agregar_nas(&self, a: Acceso, compartida: String, carpetas: Vec<String>) -> Receptor<u32> {
        self.pedir(Turno::Visible, move |m, _| {
            m.recordar_clave(&a);
            let origen = Origen::Smb { direccion: Acceso::normalizar(&a.direccion), usuario: a.usuario, compartida };
            Ok(m.agregar(origen, carpetas))
        })
    }

    pub fn agregar_carpeta(&self, ruta: std::path::PathBuf) -> Receptor<u32> {
        self.pedir(Turno::Visible, move |m, _| {
            let ruta =
                ruta.to_str().ok_or_else(|| Fallo::Disco("el nombre de la carpeta no es texto válido".into()))?;
            Ok(m.agregar(Origen::Local { ruta: ruta.to_owned() }, vec![String::new()]))
        })
    }

    fn agregar(&self, origen: Origen, carpetas: Vec<String>) -> u32 {
        let mut id = 0;
        self.cambiar_ajustes(|a| {
            // Volver a añadir lo mismo actualiza las carpetas, no lo duplica.
            if let Some(b) = a.bibliotecas.iter_mut().find(|b| b.origen == origen) {
                b.carpetas = carpetas.clone();
                id = b.id;
            } else {
                id = a.bibliotecas.iter().map(|b| b.id).max().unwrap_or(0) + 1;
                a.bibliotecas.push(Biblioteca { id, origen, carpetas });
            }
        });
        dato(&self.fuentes).remove(&id);
        self.escanear(Some(id), true);
        id
    }

    /// Nueva contraseña para un servidor ya configurado.
    pub fn cambiar_clave(&self, id: u32, clave: Secreto) -> Receptor<()> {
        self.pedir(Turno::Visible, move |m, c| {
            let b = m.ajustes().bibliotecas.into_iter().find(|b| b.id == id).ok_or(Fallo::NoExiste)?;
            let Origen::Smb { direccion, usuario, .. } = b.origen else { return Ok(()) };
            let a = Acceso { direccion, usuario, clave };
            smb::listar_compartidas(&a, c)?;
            m.recordar_clave(&a);
            dato(&m.fuentes).clear();
            m.escanear(Some(id), false);
            Ok(())
        })
    }

    /// Olvida una biblioteca: su catálogo, su contraseña y sus descargas. No toca el NAS ni el progreso.
    pub fn quitar_biblioteca(&self, id: u32) {
        if let Some(c) = dato(&self.escaneos).remove(&id) {
            c.cancelar();
        }
        // Un escaneo cancelado no avisa de que terminó: sin esto la interfaz seguiría «buscando».
        self.avisar(Evento::Escaneo { biblioteca: id, activo: false, fallo: None });
        let mut origen = None;
        self.cambiar_ajustes(|a| {
            if let Some(i) = a.bibliotecas.iter().position(|b| b.id == id) {
                origen = Some(a.bibliotecas.remove(i).origen);
            }
        });
        dato(&self.fuentes).remove(&id);
        let vols: Vec<_> = {
            let mut d = dato(&self.datos);
            let v: Vec<_> = d.volumenes.values().filter(|v| v.biblioteca == id).cloned().collect();
            for x in &v {
                d.volumenes.remove(&x.clave);
            }
            let pre = format!("{id}:");
            let carp: Vec<_> = d.carpetas.keys().filter(|k| k.starts_with(&pre)).cloned().collect();
            let mut l = dato(&self.lote);
            for k in carp {
                d.carpetas.remove(&k);
                l.carpetas.push((k, None));
            }
            l.volumenes.retain(|x| x.biblioteca != id);
            l.quitar.extend(v.iter().map(|x| x.clave));
            v
        };
        for v in &vols {
            if let Some(c) = dato(&self.descargas).remove(&v.clave) {
                c.cancelar();
            }
        }
        self.cambio();
        self.hacer(Turno::Miniatura, move |m| {
            for v in vols.iter().filter(|v| v.descargado) {
                let _ = std::fs::remove_file(m.ruta_descarga(v.clave));
            }
            if let Some(Origen::Smb { direccion, usuario, .. }) = origen {
                let queda = m.ajustes().bibliotecas.iter().any(|b| {
                    matches!(&b.origen, Origen::Smb { direccion: d, usuario: u, .. } if *d == direccion && *u == usuario)
                });
                if !queda && m.rutas.llavero {
                    dato(&m.claves_en_memoria).remove(&(direccion.clone(), usuario.clone()));
                    credenciales::borrar(&direccion, &usuario)?;
                }
            }
            Ok(())
        });
    }

    fn fuente(&self, id: u32) -> Resultado<Arc<dyn Fuente>> {
        if let Some(f) = dato(&self.fuentes).get(&id) {
            return Ok(f.clone());
        }
        let b = self.ajustes.read().bibliotecas.iter().find(|b| b.id == id).cloned().ok_or(Fallo::NoExiste)?;
        let f: Arc<dyn Fuente> = match b.origen {
            Origen::Local { ruta } => Arc::new(FuenteLocal::nueva(ruta)),
            Origen::Smb { direccion, usuario, compartida } => {
                let k = (direccion.clone(), usuario.clone());
                let guardada = dato(&self.claves_en_memoria).get(&k).cloned();
                let clave = match guardada {
                    Some(c) => c,
                    None if !self.rutas.llavero => return Err(Fallo::Llavero("no hay contraseña guardada".into())),
                    None => {
                        let c = credenciales::leer(&direccion, &usuario)?;
                        dato(&self.claves_en_memoria).insert(k, c.clone());
                        c
                    }
                };
                let debil = self.yo.clone();
                let aviso = Arc::new(move |fallo| {
                    if let Some(m) = debil.upgrade() {
                        m.avisar(Evento::Conexion { biblioteca: id, fallo });
                    }
                });
                Arc::new(FuenteSmb::nueva(Acceso { direccion, usuario, clave }, compartida, aviso))
            }
        };
        Ok(dato(&self.fuentes).entry(id).or_insert(f).clone())
    }

    // ----- escaneo -------------------------------------------------------------------------------------------

    /// Busca cambios. `completo` vuelve a listar todas las carpetas.
    pub fn escanear(&self, solo: Option<u32>, completo: bool) {
        let bibs = self.ajustes.read().bibliotecas.clone();
        for b in bibs.into_iter().filter(|b| solo.is_none_or(|s| s == b.id)) {
            let c = self.vida.hija();
            if let Some(vieja) = dato(&self.escaneos).insert(b.id, c.clone()) {
                vieja.cancelar();
            }
            let debil = self.yo.clone();
            self.avisar(Evento::Escaneo { biblioteca: b.id, activo: true, fallo: None });
            let c2 = c.clone();
            self.plan.encolar(Turno::Escaneo, &c, move || {
                let Some(m) = debil.upgrade() else { return };
                let r = m.escanear_una(&b, completo, &c2);
                if r != Err(Fallo::Cancelado) {
                    if let Err(f) = &r {
                        log::info!("escaneo detenido: {f}");
                    }
                    // La foto definitiva va antes que el aviso de fin: la interfaz nunca ve «vacía y sin buscar».
                    m.rehacer_catalogo();
                    m.avisar(Evento::Escaneo { biblioteca: b.id, activo: false, fallo: r.clone().err() });
                }
                if r.is_ok() {
                    m.rellenar_portadas(b.id, &c2);
                }
            });
        }
    }

    fn escanear_una(&self, b: &Biblioteca, completo: bool, c: &Cancelacion) -> Resultado<()> {
        let fuente = self.fuente(b.id)?;
        let pre = format!("{}:", b.id);
        let antes: HashMap<String, FichaCarpeta> = {
            let d = dato(&self.datos);
            d.carpetas.iter().filter_map(|(k, f)| Some((k.strip_prefix(&pre)?.to_owned(), f.clone()))).collect()
        };
        let mut vistos = HashSet::new();
        let t = ahora();
        let r = escaner::escanear(&*fuente, &b.carpetas, &antes, completo, t, c, &mut |h| {
            let clave = Clave::de(&[&b.id.to_le_bytes(), h.ruta.as_bytes()]);
            vistos.insert(clave);
            self.anotar_hallado(b.id, clave, h, t);
        })?;
        // Solo tras un recorrido completo sin fallos se sabe qué falta.
        let conserva = |v: &Volumen| {
            let dentro = |c: &str| v.ruta == c || v.ruta.strip_prefix(c).is_some_and(|r| r.starts_with('/'));
            r.intactas.contains(crate::fuente::carpeta_de(&v.ruta))
                || r.intactas.contains(&v.ruta)
                || r.ilegibles.iter().any(|c| dentro(c))
        };
        {
            let mut d = dato(&self.datos);
            let fuera: Vec<Clave> = d
                .volumenes
                .values()
                .filter(|v| v.biblioteca == b.id && !vistos.contains(&v.clave) && !v.descargado && !conserva(v))
                .map(|v| v.clave)
                .collect();
            let mut l = dato(&self.lote);
            for k in &fuera {
                d.volumenes.remove(k);
            }
            l.volumenes.retain(|v| !fuera.contains(&v.clave));
            l.quitar.extend(fuera);
            for k in antes.keys().filter(|k| !r.carpetas.contains_key(*k)) {
                let k = format!("{pre}{k}");
                d.carpetas.remove(&k);
                l.carpetas.push((k, None));
            }
            for (k, f) in r.carpetas {
                if antes.get(&k) != Some(&f) {
                    let k = format!("{pre}{k}");
                    d.carpetas.insert(k.clone(), f.clone());
                    l.carpetas.push((k, Some(f)));
                }
            }
        }
        self.cambio();
        Ok(())
    }

    fn anotar_hallado(&self, biblioteca: u32, clave: Clave, h: escaner::Hallado, ahora: i64) {
        {
            let mut d = dato(&self.datos);
            let viejo = d.volumenes.get(&clave);
            if viejo.is_some_and(|v| v.tam == h.tam && v.modificado == h.modificado && v.carpeta == h.carpeta) {
                return;
            }
            let v = Volumen {
                clave,
                biblioteca,
                nombre: interpretar(nombre_de(&h.ruta)),
                ruta: h.ruta,
                carpeta: h.carpeta,
                tam: h.tam,
                modificado: h.modificado,
                agregado: viejo.map_or(ahora, |v| v.agregado),
                huella: None,
                info: None,
                paginas: None,
                portada: Portada::Pendiente,
                descargado: viejo.is_some_and(|v| v.descargado),
            };
            dato(&self.lote).volumenes.push(v.clone());
            d.volumenes.insert(clave, Arc::new(v));
        }
        self.cambio();
    }

    // ----- descargas -----------------------------------------------------------------------------------------

    fn ruta_descarga(&self, k: Clave) -> std::path::PathBuf {
        self.rutas.datos.join("descargas").join(k.to_string())
    }

    pub fn descargar(&self, k: Clave) {
        let c = self.vida.hija();
        if dato(&self.descargas).insert(k, c.clone()).is_some_and(|v| {
            v.cancelar();
            true
        }) {
            log::debug!("descarga reiniciada");
        }
        self.avisar(Evento::Descarga { volumen: k, hecho: 0, total: 1, fallo: None });
        let debil = self.yo.clone();
        let c2 = c.clone();
        self.plan.encolar(Turno::Descarga, &c, move || {
            let Some(m) = debil.upgrade() else { return };
            let r = m.descargar_ahora(k, &c2);
            dato(&m.descargas).remove(&k);
            match r {
                Ok(()) => {
                    // La biblioteca pudo quitarse mientras bajaba: no se deja un archivo huérfano.
                    if m.cambiar_volumen(k, |v| v.descargado = true).is_none() {
                        let _ = std::fs::remove_file(m.ruta_descarga(k));
                    }
                }
                Err(Fallo::Cancelado) => {}
                Err(f) => m.avisar(Evento::Descarga { volumen: k, hecho: 0, total: 1, fallo: Some(f) }),
            }
        });
    }

    pub fn quitar_descarga(&self, k: Clave) {
        if let Some(c) = dato(&self.descargas).remove(&k) {
            c.cancelar();
        }
        self.cambiar_volumen(k, |v| v.descargado = false);
        self.hacer(Turno::Miniatura, move |m| {
            let _ = std::fs::remove_file(m.ruta_descarga(k));
            Ok(())
        });
    }

    fn descargar_ahora(&self, k: Clave, c: &Cancelacion) -> Resultado<()> {
        use std::io::Write;
        let v = self.volumen(k)?;
        let destino = self.ruta_descarga(k);
        let tmp = destino.with_extension("tmp");
        std::fs::create_dir_all(destino.parent().unwrap_or(&self.rutas.datos)).map_err(Fallo::de_disco)?;
        let mut sale = std::fs::File::create(&tmp).map_err(Fallo::de_disco)?;
        let fuente = self.fuente(v.biblioteca)?;
        let mut ultimo = Instant::now();
        let mut avance = |hecho: u64, total: u64| {
            if ultimo.elapsed() > Duration::from_millis(100) || hecho == total {
                ultimo = Instant::now();
                self.avisar(Evento::Descarga { volumen: k, hecho, total: total.max(1), fallo: None });
            }
        };
        let r = (|| {
            if v.carpeta {
                // Las imágenes sueltas se guardan juntas en un ZIP sin comprimir.
                let cont = crate::formatos::carpeta::Carpeta::abrir(fuente, &v.ruta, crate::fuente::Via::Fondo, c)?;
                let pags = crate::formatos::Contenedor::paginas(&cont).to_vec();
                let mut z = zip::ZipWriter::new(&mut sale);
                let op = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
                let mal = |_| Fallo::Disco("no se pudo escribir la descarga".into());
                for (i, n) in pags.iter().enumerate() {
                    let d = crate::formatos::Contenedor::leer(&cont, i, c)?;
                    z.start_file(n.as_str(), op).map_err(mal)?;
                    z.write_all(&d).map_err(Fallo::de_disco)?;
                    avance(i as u64 + 1, pags.len() as u64);
                }
                z.finish().map_err(mal)?;
            } else {
                let a = fuente.abrir(&v.ruta, crate::fuente::Via::Fondo, c)?;
                let mut pos = 0;
                while pos < a.tam() {
                    let d = a.leer(pos, 4 << 20, c)?;
                    sale.write_all(&d).map_err(Fallo::de_disco)?;
                    pos += d.len() as u64;
                    avance(pos, a.tam());
                }
            }
            sale.sync_all().map_err(Fallo::de_disco)?;
            std::fs::rename(&tmp, &destino).map_err(Fallo::de_disco)
        })();
        if r.is_err() {
            let _ = std::fs::remove_file(&tmp);
        }
        r
    }
}

impl Drop for Motor {
    fn drop(&mut self) {
        self.cerrar();
    }
}
