//! El NAS, por SMB 2/3.
//!
//! `smb2` sabe escribir; aquí no se expone nada de eso. Ningún tipo de `smb2` sale de este módulo.
//!
//! Hay dos conexiones independientes ([`Via`]): lo que se está leyendo nunca espera detrás de portadas o escaneo.
//! Cada una se restablece sola tras suspender el equipo, cambiar de red o despertar los discos.
use super::{Archivo, Entrada, Fuente, Via, ruta_segura};
use crate::{
    cancelacion::Cancelacion,
    fallo::{Fallo, Resultado},
};
use parking_lot::Mutex;
use smb2::{ClientConfig, ErrorKind, SmbClient, Tree, client::stream::FileReader};
use std::{
    fmt,
    future::Future,
    net::ToSocketAddrs,
    sync::{Arc, LazyLock, OnceLock},
    time::{Duration, Instant, UNIX_EPOCH},
};
use tokio::{net::TcpStream, runtime::Runtime, time::timeout};

/// Un solo motor asíncrono para toda la app; solo mueve bytes de red.
static RED: LazyLock<Option<Runtime>> = LazyLock::new(|| {
    tokio::runtime::Builder::new_multi_thread().worker_threads(2).thread_name("solapa-red").enable_all().build().ok()
});

fn red() -> Resultado<&'static Runtime> {
    RED.as_ref().ok_or_else(|| Fallo::Disco("no se pudo iniciar la red".into()))
}

const PUERTO: u16 = 445;
const ESPERA_CONEXION: Duration = Duration::from_secs(6);
/// Un NAS con los discos dormidos tarda de 10 a 20 s en contestar a la primera lectura.
const ESPERA_RESPUESTA: Duration = Duration::from_secs(30);
/// Cuánto se insiste antes de contar el fallo. Después, la siguiente petición vuelve a empezar.
const INSISTIR_LECTURA: Duration = Duration::from_secs(20);
const INSISTIR_FONDO: Duration = Duration::from_secs(8);
/// Tras un intento fallido, el trabajo de fondo no vuelve a llamar a la puerta durante este tiempo.
const ENFRIAMIENTO: Duration = Duration::from_secs(5);
/// Windows reintenta un puerto cerrado durante unos 2 s antes de darlo por rechazado.
const ESPERA_RECHAZO: Duration = Duration::from_secs(5);
const TROZO: usize = 1 << 20;

/// Una contraseña que no se puede imprimir por accidente.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct Secreto(String);

impl Secreto {
    pub fn nuevo(s: impl Into<String>) -> Self {
        Self(s.into())
    }
    pub fn exponer(&self) -> &str {
        &self.0
    }
}
impl fmt::Debug for Secreto {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("•••")
    }
}

#[derive(Clone, Debug)]
pub struct Acceso {
    /// IP o nombre, con puerto opcional. Vale una dirección de VPN o Tailscale.
    pub direccion: String,
    pub usuario: String,
    pub clave: Secreto,
}

impl Acceso {
    /// Acepta lo que la gente escribe: `smb://nas/`, `\\nas`, `nas.local`, `192.168.1.2:445`, `[fe80::1]`.
    pub fn normalizar(direccion: &str) -> String {
        let d = direccion.trim();
        let d = d.strip_prefix("smb://").or_else(|| d.strip_prefix("SMB://")).unwrap_or(d);
        let d = d.trim_start_matches(['\\', '/']);
        d.split(['/', '\\']).next().unwrap_or("").to_owned()
    }

    fn con_puerto(&self) -> String {
        let d = Self::normalizar(&self.direccion);
        let dos_puntos = d.matches(':').count();
        if d.starts_with('[') {
            if d.contains("]:") { d } else { format!("{d}:{PUERTO}") }
        } else if dos_puntos > 1 {
            format!("[{d}]:{PUERTO}")
        } else if dos_puntos == 1 {
            d
        } else {
            format!("{d}:{PUERTO}")
        }
    }

    fn config(&self) -> ClientConfig {
        // «DOMINIO\usuario» es habitual en NAS unidos a un directorio.
        let (domain, username) = match self.usuario.split_once('\\') {
            Some((d, u)) => (d.to_owned(), u.to_owned()),
            None => (String::new(), self.usuario.trim().to_owned()),
        };
        ClientConfig {
            addr: self.con_puerto(),
            timeout: ESPERA_CONEXION,
            username,
            password: self.clave.exponer().to_owned(),
            domain,
            // La reconexión la llevamos nosotros: hay que saber cuándo ocurre para contárselo a la interfaz.
            auto_reconnect: false,
            compression: false,
            // Un NAS doméstico no usa DFS, y así ningún servidor puede mandarnos a otro.
            dfs_enabled: false,
            dfs_target_overrides: Default::default(),
            dfs_target_policy: Default::default(),
            connect_options: None,
            response_timeout: Some(ESPERA_RESPUESTA),
            previous_session_id: None,
            require_encryption: false,
            one_frame_small_writes: false,
        }
    }
}

fn traducir(e: &smb2::Error) -> Fallo {
    match e.kind() {
        ErrorKind::AuthRequired | ErrorKind::GuestSessionRefused => Fallo::CredencialesMalas,
        ErrorKind::AccessDenied => Fallo::SinPermiso,
        ErrorKind::NotFound | ErrorKind::NotADirectory | ErrorKind::IsADirectory | ErrorKind::InvalidName => {
            Fallo::NoExiste
        }
        ErrorKind::HostLookupFailed => Fallo::NasNoEncontrado,
        ErrorKind::TimedOut => Fallo::SinRespuesta,
        ErrorKind::ConnectionLost
        | ErrorKind::SessionExpired
        | ErrorKind::Io
        | ErrorKind::SignatureInvalid
        | ErrorKind::NegotiateValidationFailed => Fallo::SinConexion,
        ErrorKind::SharingViolation => Fallo::Disco("otro programa lo tiene abierto".into()),
        ErrorKind::SigningRequired | ErrorKind::Unsupported => {
            Fallo::NoCompatible("el servidor pide una versión de SMB no admitida".into())
        }
        // El texto de `smb2` no incluye credenciales, pero tampoco hace falta enseñarlo.
        k => Fallo::Disco(format!("SMB {k:?}")),
    }
}

/// Por qué no se pudo ni empezar a hablar. Distingue «no está» de «está, pero sin SMB».
async fn diagnosticar(direccion: &str) -> Fallo {
    let (host, _) = direccion.rsplit_once(':').unwrap_or((direccion, ""));
    let host = host.trim_matches(['[', ']']).to_owned();
    let Ok(Ok(ip)) = tokio::task::spawn_blocking({
        let d = direccion.to_owned();
        move || d.to_socket_addrs().map(|mut i| i.next())
    })
    .await
    else {
        return Fallo::NasNoEncontrado;
    };
    let Some(ip) = ip else { return Fallo::NasNoEncontrado };
    match timeout(ESPERA_RECHAZO, TcpStream::connect(ip)).await {
        Ok(Ok(_)) => return Fallo::SinRespuesta,
        // Alguien rechaza activamente la conexión: el equipo está encendido y SMB no.
        Ok(Err(e)) if e.kind() == std::io::ErrorKind::ConnectionRefused => return Fallo::SmbDesactivado,
        _ => {}
    }
    // Puerto filtrado: si contesta la web de DSM, el equipo existe.
    for puerto in [5000, 5001] {
        if let Ok(Ok(_)) = timeout(Duration::from_millis(700), TcpStream::connect((host.as_str(), puerto))).await {
            return Fallo::SmbDesactivado;
        }
    }
    Fallo::NasNoEncontrado
}

async fn conectar(acceso: &Acceso) -> Resultado<SmbClient> {
    let config = acceso.config();
    let direccion = config.addr.clone();
    match SmbClient::connect(config).await {
        Ok(c) => Ok(c),
        Err(e) => Err(match traducir(&e) {
            f if f.es_de_conexion() => diagnosticar(&direccion).await,
            f => f,
        }),
    }
}

/// Ejecuta en el motor de red y abandona en cuanto se cancele.
fn esperar<T>(c: &Cancelacion, f: impl Future<Output = Resultado<T>>) -> Resultado<T> {
    red()?.block_on(async {
        tokio::select! {
            biased;
            () = c.esperar() => Err(Fallo::Cancelado),
            r = f => r,
        }
    })
}

/// Carpetas compartidas visibles para este usuario, sin las administrativas.
pub fn listar_compartidas(acceso: &Acceso, c: &Cancelacion) -> Resultado<Vec<String>> {
    esperar(c, async {
        let mut cliente = conectar(acceso).await?;
        let lista = cliente.list_shares().await.map_err(|e| traducir(&e))?;
        let mut nombres: Vec<_> = lista.into_iter().map(|s| s.name).filter(|n| !n.ends_with('$')).collect();
        nombres.sort_by(|a, b| crate::orden::natural(a, b));
        Ok(nombres)
    })
}

struct Sesion {
    cliente: SmbClient,
    arbol: Arc<Tree>,
}

/// Una conexión que se rehace sola.
struct Canal {
    acceso: Acceso,
    compartida: String,
    sesion: tokio::sync::Mutex<Option<Arc<Sesion>>>,
    ultimo_fallo: Mutex<Option<(Instant, Fallo)>>,
    avisar: Aviso,
}

/// Se llama con `None` al conectar y con el fallo al perder la conexión.
pub type Aviso = Arc<dyn Fn(Option<Fallo>) + Send + Sync>;

impl Canal {
    /// La sesión y si acaba de crearse.
    async fn sesion(&self) -> Resultado<(Arc<Sesion>, bool)> {
        let mut hueco = self.sesion.lock().await;
        if let Some(s) = &*hueco {
            return Ok((s.clone(), false));
        }
        // Mientras se esperaba el turno, otro pudo comprobar que la contraseña no vale: no se prueba otra vez.
        if let Some((_, f @ Fallo::CredencialesMalas)) = &*self.ultimo_fallo.lock() {
            return Err(f.clone());
        }
        let r: Resultado<Arc<Sesion>> = async {
            let mut cliente = conectar(&self.acceso).await?;
            let arbol = cliente.connect_share(&self.compartida).await.map_err(|e| match traducir(&e) {
                Fallo::NoExiste | Fallo::Disco(_) => Fallo::CompartidaNoExiste,
                f => f,
            })?;
            Ok(Arc::new(Sesion { cliente, arbol: Arc::new(arbol) }))
        }
        .await;
        match r {
            Ok(s) => {
                *hueco = Some(s.clone());
                *self.ultimo_fallo.lock() = None;
                (self.avisar)(None);
                Ok((s, true))
            }
            Err(f) => {
                *self.ultimo_fallo.lock() = Some((Instant::now(), f.clone()));
                (self.avisar)(Some(f.clone()));
                Err(f)
            }
        }
    }

    async fn descartar(&self, vieja: &Arc<Sesion>) {
        let mut hueco = self.sesion.lock().await;
        if hueco.as_ref().is_some_and(|s| Arc::ptr_eq(s, vieja)) {
            *hueco = None;
        }
    }

    /// Repite `f` con sesiones nuevas mientras el fallo sea de conexión y quede tiempo.
    async fn con_sesion<T, F, Fut>(&self, insistir: Duration, f: F) -> Resultado<T>
    where
        F: Fn(Arc<Sesion>) -> Fut,
        Fut: Future<Output = Result<T, smb2::Error>>,
    {
        let reciente = self.ultimo_fallo.lock().clone();
        if let Some((cuando, fallo)) = reciente {
            // Una contraseña mala no se reintenta: DSM bloquea la IP tras varios intentos.
            // Para volver a probar hay que crear otra fuente con las credenciales nuevas.
            if fallo == Fallo::CredencialesMalas {
                return Err(fallo);
            }
            if insistir == INSISTIR_FONDO && cuando.elapsed() < ENFRIAMIENTO {
                return Err(fallo);
            }
        }
        let mut empezo = Instant::now();
        let mut pausa = Duration::from_millis(200);
        loop {
            let fallo = match self.sesion().await {
                Ok((s, nueva)) => match f(s.clone()).await {
                    Ok(v) => return Ok(v),
                    Err(e) => {
                        let fallo = traducir(&e);
                        if !fallo.es_de_conexion() {
                            return Err(fallo);
                        }
                        log::info!("SMB: sesión perdida ({fallo}); se rehace");
                        self.descartar(&s).await;
                        if !nueva {
                            // Una sesión vieja puede tardar 15 s en darse por muerta (al despertar en otra red).
                            // Ese tiempo no cuenta: siempre se prueba al menos una conexión nueva.
                            empezo = Instant::now();
                            continue;
                        }
                        fallo
                    }
                },
                Err(f) if f.es_de_conexion() => f,
                Err(f) => return Err(f),
            };
            if empezo.elapsed() + pausa >= insistir {
                (self.avisar)(Some(fallo.clone()));
                return Err(fallo);
            }
            tokio::time::sleep(pausa).await;
            pausa = (pausa * 2).min(Duration::from_secs(4));
        }
    }
}

pub struct FuenteSmb {
    lectura: Arc<Canal>,
    fondo: Arc<Canal>,
}

impl FuenteSmb {
    /// No conecta todavía: la primera petición lo hace.
    pub fn nueva(acceso: Acceso, compartida: impl Into<String>, avisar: Aviso) -> Self {
        let compartida = compartida.into();
        let canal = || {
            Arc::new(Canal {
                acceso: acceso.clone(),
                compartida: compartida.clone(),
                sesion: tokio::sync::Mutex::new(None),
                ultimo_fallo: Mutex::new(None),
                avisar: avisar.clone(),
            })
        };
        Self { lectura: canal(), fondo: canal() }
    }

    fn via(&self, v: Via) -> (&Arc<Canal>, Duration) {
        match v {
            Via::Lectura => (&self.lectura, INSISTIR_LECTURA),
            Via::Fondo => (&self.fondo, INSISTIR_FONDO),
        }
    }
}

impl Drop for Canal {
    fn drop(&mut self) {
        // El cliente cierra su conexión al soltarse, y para eso necesita el motor.
        if let Ok(rt) = red() {
            let _dentro = rt.enter();
            drop(self.sesion.get_mut().take());
        }
    }
}

impl Fuente for FuenteSmb {
    fn listar(&self, ruta: &str, via: Via, c: &Cancelacion) -> Resultado<Vec<Entrada>> {
        if !ruta_segura(ruta) {
            return Err(Fallo::NoExiste);
        }
        let (canal, insistir) = self.via(via);
        let lista = esperar(
            c,
            canal.con_sesion(insistir, |s| async move {
                let mut con = s.cliente.connection_for(&s.arbol)?;
                s.arbol.list_directory(&mut con, ruta).await
            }),
        )?;
        Ok(lista
            .into_iter()
            .filter(|e| e.name != "." && e.name != ".." && !e.name.contains('/'))
            .map(|e| Entrada {
                es_carpeta: e.is_directory,
                tam: e.size,
                modificado: e
                    .modified
                    .to_system_time()
                    .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                    .map_or(0, |d| d.as_secs() as i64),
                nombre: e.name,
            })
            .collect())
    }

    fn abrir(&self, ruta: &str, via: Via, c: &Cancelacion) -> Resultado<Arc<dyn Archivo>> {
        if !ruta_segura(ruta) || ruta.is_empty() {
            return Err(Fallo::NoExiste);
        }
        let (canal, insistir) = self.via(via);
        let archivo = ArchivoSmb {
            canal: canal.clone(),
            insistir,
            ruta: ruta.to_owned(),
            tam: OnceLock::new(),
            lector: tokio::sync::Mutex::new(None),
        };
        esperar(c, canal.con_sesion(insistir, |s| archivo.lector(s)))?;
        Ok(Arc::new(archivo))
    }
}

type Abierto = (Arc<Sesion>, Arc<FileReader>);

struct ArchivoSmb {
    canal: Arc<Canal>,
    insistir: Duration,
    ruta: String,
    tam: OnceLock<u64>,
    /// El manejador abierto y la sesión a la que pertenece; se reabre si la sesión cambió.
    lector: tokio::sync::Mutex<Option<Abierto>>,
}

impl ArchivoSmb {
    async fn lector(&self, s: Arc<Sesion>) -> Result<Arc<FileReader>, smb2::Error> {
        let mut hueco = self.lector.lock().await;
        if let Some((de, l)) = &*hueco
            && Arc::ptr_eq(de, &s)
        {
            return Ok(l.clone());
        }
        let con = s.cliente.connection_for(&s.arbol)?;
        let l = Arc::new(s.arbol.open_file_reader(con, &self.ruta).await?);
        self.tam.get_or_init(|| l.size());
        *hueco = Some((s, l.clone()));
        Ok(l)
    }
}

impl Archivo for ArchivoSmb {
    fn tam(&self) -> u64 {
        self.tam.get().copied().unwrap_or(0)
    }

    fn leer(&self, desde: u64, largo: usize, c: &Cancelacion) -> Resultado<Vec<u8>> {
        let largo = (largo as u64).min(self.tam().saturating_sub(desde)) as usize;
        if largo == 0 {
            return Ok(Vec::new());
        }
        let datos = esperar(
            c,
            self.canal.con_sesion(self.insistir, |s| async move {
                let l = self.lector(s).await?;
                // Trozos en paralelo sobre la misma sesión: llenan el enlace y se cancelan antes.
                let trozos = (0..largo).step_by(TROZO).map(|d| {
                    let l = l.clone();
                    async move { l.read_at(desde + d as u64, TROZO.min(largo - d) as u64).await }
                });
                let partes: Vec<Vec<u8>> = futures_util::TryStreamExt::try_collect(futures_util::StreamExt::buffered(
                    futures_util::stream::iter(trozos),
                    4,
                ))
                .await?;
                Ok(partes.concat())
            }),
        )?;
        if datos.len() < largo {
            return Err(Fallo::Danado("el archivo cambió mientras se leía".into()));
        }
        Ok(datos)
    }
}

impl Drop for ArchivoSmb {
    fn drop(&mut self) {
        if let Ok(rt) = red() {
            let _dentro = rt.enter();
            drop(self.lector.get_mut().take());
        }
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn acceso(d: &str) -> Acceso {
        Acceso { direccion: d.into(), usuario: "u".into(), clave: Secreto::nuevo("no-debe-verse") }
    }

    #[test]
    fn direcciones_como_las_escribe_la_gente() {
        for (dado, esperado) in [
            ("nas.local", "nas.local:445"),
            (" smb://nas/comics ", "nas:445"),
            (r"\\DISKSTATION\comics", "DISKSTATION:445"),
            ("192.168.1.20:4450", "192.168.1.20:4450"),
            ("fe80::1", "[fe80::1]:445"),
            ("[fe80::1]:99", "[fe80::1]:99"),
        ] {
            assert_eq!(acceso(dado).con_puerto(), esperado, "{dado}");
        }
    }

    #[test]
    fn la_clave_no_se_imprime() {
        let texto = format!("{:?} {:?}", acceso("nas"), acceso("nas").config());
        assert!(!texto.contains("no-debe-verse"), "{texto}");
    }

    #[test]
    fn puerto_cerrado_y_nombre_inexistente_se_distinguen() {
        let c = Cancelacion::nueva();
        assert_eq!(listar_compartidas(&acceso("127.0.0.1:1"), &c), Err(Fallo::SmbDesactivado));
        assert_eq!(listar_compartidas(&acceso("no-existe.invalid"), &c), Err(Fallo::NasNoEncontrado));
    }

    #[test]
    fn cancelar_corta_la_espera() {
        // Un servidor que acepta y no contesta nunca.
        let mudo = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let a = acceso(&mudo.local_addr().unwrap().to_string());
        let c = Cancelacion::nueva();
        let c2 = c.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(150));
            c2.cancelar();
        });
        let t = Instant::now();
        assert_eq!(listar_compartidas(&a, &c), Err(Fallo::Cancelado));
        assert!(t.elapsed() < Duration::from_secs(1));
    }
}
