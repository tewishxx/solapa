//! Todo lo que se lee en la app, en español y en inglés.
use solapa_nucleo::{ajustes::Idioma, biblioteca::Etiqueta, fallo::Fallo};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

static INGLES: AtomicBool = AtomicBool::new(false);

pub fn elegir(i: Idioma) {
    let ingles = match i {
        Idioma::Espanol => false,
        Idioma::Ingles => true,
        // Quien no tiene el sistema en español entiende mejor el inglés.
        Idioma::Sistema => !sys_locale::get_locale().is_some_and(|l| l.to_lowercase().starts_with("es")),
    };
    INGLES.store(ingles, Relaxed);
}

pub fn en_ingles() -> bool {
    INGLES.load(Relaxed)
}

macro_rules! textos {
    ($($n:ident: $es:literal, $en:literal;)*) => {
        $(pub fn $n() -> &'static str { if en_ingles() { $en } else { $es } })*
        #[cfg(test)]
        const TODOS: &[(&str, &str, &str)] = &[$((stringify!($n), $es, $en)),*];
    };
}

textos! {
    // General
    ajustes: "Ajustes", "Settings";
    cancelar: "Cancelar", "Cancel";
    cerrar: "Cerrar", "Close";
    volver: "Volver", "Back";
    reintentar: "Reintentar", "Try again";
    archivo: "Archivo", "File";
    ver: "Ver", "View";
    ventana: "Ventana", "Window";
    salir: "Salir de Solapa", "Quit Solapa";
    ocultar: "Ocultar Solapa", "Hide Solapa";
    minimizar: "Minimizar", "Minimize";
    maximizar: "Ampliar", "Zoom";
    buscar_cambios: "Buscar cambios en la biblioteca", "Check library for changes";
    pantalla_completa: "Pantalla completa", "Full screen";
    ya_abierta: "Solapa ya está abierta en otra ventana.", "Solapa is already open in another window.";
    // Bienvenida
    lema: "Tus cómics, donde ya están", "Your comics, where they live";
    promesa: "Solapa los lee directamente de tu NAS. No copia ni cambia nada.",
             "Solapa reads them straight from your NAS. It never copies or changes anything.";
    en_tu_red: "En tu red", "On your network";
    buscando: "Buscando…", "Searching…";
    nadie: "No aparece ningún equipo. Escribe su dirección aquí abajo.", "Nothing found. Type its address below.";
    direccion: "Dirección", "Address";
    direccion_ejemplo: "nas.local o 192.168.1.20", "nas.local or 192.168.1.20";
    usuario: "Usuario", "User name";
    clave: "Contraseña", "Password";
    conectar: "Conectar", "Connect";
    conectando: "Conectando…", "Connecting…";
    usar_carpeta: "Usar una carpeta de este equipo", "Use a folder on this computer";
    elegir_carpeta: "Elegir carpeta", "Choose folder";
    que_compartida: "¿En qué carpeta están los cómics?", "Which folder are your comics in?";
    que_compartida_detalle: "Marca una o varias. Puedes entrar en cada una.", "Select one or more. You can open each one.";
    ver_biblioteca: "Ver mi biblioteca", "Show my library";
    sin_subcarpetas: "No hay más carpetas aquí dentro.", "There are no more folders in here.";
    entrar: "Abrir carpeta", "Open folder";
    toda_carpeta: "Toda la carpeta", "The whole folder";
    // Biblioteca
    biblioteca: "Biblioteca", "Library";
    seguir_leyendo: "Seguir leyendo", "Continue reading";
    buscar: "Buscar", "Search";
    todo: "Todo", "All";
    sin_leer: "Sin leer", "Unread";
    en_curso: "En curso", "In progress";
    leido: "Leído", "Read";
    favoritos: "Favoritos", "Favorites";
    ordenar_por: "Ordenar por", "Sort by";
    por_nombre: "Nombre", "Name";
    por_incorporacion: "Incorporación", "Date added";
    por_lectura: "Última lectura", "Last read";
    tamano_portadas: "Tamaño de las portadas", "Cover size";
    vacia: "Aquí no hay cómics todavía", "No comics here yet";
    vacia_detalle: "Solapa abre archivos CBZ, CBR, CB7, PDF y carpetas con imágenes.",
                   "Solapa opens CBZ, CBR, CB7 and PDF files, and folders of images.";
    otra_carpeta: "Elegir otra carpeta", "Choose another folder";
    mirando: "Buscando tus cómics…", "Looking for your comics…";
    nada_coincide: "Nada coincide", "No matches";
    quitar_filtros: "Quitar filtros", "Clear filters";
    ninguna_con_filtro: "Ninguna serie cumple este filtro.", "No series match this filter.";
    marcar_leido: "Marcar como leído", "Mark as read";
    marcar_sin_leer: "Marcar como no leído", "Mark as unread";
    a_favoritos: "Añadir a favoritos", "Add to favorites";
    de_favoritos: "Quitar de favoritos", "Remove from favorites";
    descargar: "Descargar para leer sin conexión", "Download for offline reading";
    quitar_descarga: "Quitar descarga", "Remove download";
    mas: "Más acciones", "More actions";
    terminada: "Serie terminada", "Series finished";
    releer: "Volver a empezar", "Start over";
    // Lector
    pagina_rota: "Esta página está dañada", "This page is damaged";
    volumen_roto: "No se puede abrir este volumen", "This volume can't be opened";
    modo_unica: "Una página", "Single page";
    modo_doble: "Doble página", "Double page";
    modo_tira: "Tira vertical", "Vertical strip";
    ajuste_pantalla: "Ajustar a la pantalla", "Fit to screen";
    ajuste_ancho: "Ajustar al ancho", "Fit to width";
    ajuste_alto: "Ajustar al alto", "Fit to height";
    ajuste_original: "Tamaño original", "Actual size";
    izq_der: "De izquierda a derecha", "Left to right";
    der_izq: "De derecha a izquierda (manga)", "Right to left (manga)";
    corto_occidental: "Occidental →", "Western →";
    corto_manga: "← Manga (japonés)", "← Manga (Japanese)";
    sentido: "Sentido de lectura", "Reading direction";
    desplazar: "Desplazar el emparejado una página", "Shift page pairing by one";
    recortar: "Recortar márgenes", "Crop margins";
    fondo: "Fondo", "Background";
    brillo: "Brillo", "Brightness";
    opciones: "Opciones de lectura", "Reading options";
    miniaturas: "Miniaturas", "Thumbnails";
    atajos: "Atajos de teclado", "Keyboard shortcuts";
    fin: "Fin", "The end";
    a_continuacion: "A continuación", "Up next";
    leer_siguiente: "Leer el siguiente", "Read next";
    fin_serie: "Era el último volumen de la serie", "That was the last volume in the series";
    a_la_biblioteca: "Volver a la biblioteca", "Back to library";
    preparando: "Preparando el volumen…", "Preparing the volume…";
    progreso: "Página", "Page";
    // Atajos
    at_siguiente: "Página siguiente", "Next page";
    at_anterior: "Página anterior", "Previous page";
    at_lados: "Pasar página hacia ese lado", "Turn the page that way";
    at_extremos: "Primera y última página", "First and last page";
    at_modo: "Cambiar de modo", "Change mode";
    at_sentido: "Cambiar el sentido de lectura", "Change reading direction";
    at_ajuste: "Cambiar el ajuste", "Change fit";
    at_zoom: "Ampliar, reducir y restablecer", "Zoom in, out and reset";
    at_volver: "Salir de lo que esté abierto", "Leave whatever is open";
    at_ayuda: "Mostrar esta hoja", "Show this sheet";
    // Ajustes
    servidores: "Biblioteca", "Library";
    anadir: "Añadir otra", "Add another";
    quitar: "Quitar", "Remove";
    quitar_biblio: "¿Quitar esta biblioteca de Solapa?", "Remove this library from Solapa?";
    quitar_biblio_detalle: "Los archivos no se tocan. Se conserva tu progreso por si vuelves a añadirla.",
                           "Your files stay untouched. Your progress is kept in case you add it again.";
    clave_nueva: "Cambiar contraseña", "Change password";
    guardar: "Guardar contraseña", "Save password";
    lectura: "Lectura", "Reading";
    modo_inicial: "Modo inicial", "Default mode";
    almacenamiento: "Almacenamiento", "Storage";
    tope: "Tamaño máximo de la caché", "Maximum cache size";
    vaciar: "Vaciar la caché", "Empty cache";
    aspecto: "Aspecto", "Appearance";
    idioma: "Idioma", "Language";
    segun_sistema: "Según el sistema", "Match system";
    claro: "Claro", "Light";
    oscuro: "Oscuro", "Dark";
    f_oscuro: "Oscuro", "Dark";
    f_negro: "Negro", "Black";
    f_gris: "Gris", "Gray";
    f_papel: "Papel", "Paper";
    f_blanco: "Blanco", "White";
}

fn n(n: usize, uno_es: &str, varios_es: &str, uno_en: &str, varios_en: &str) -> String {
    let p = match (en_ingles(), n == 1) {
        (false, true) => uno_es,
        (false, false) => varios_es,
        (true, true) => uno_en,
        (true, false) => varios_en,
    };
    format!("{} {p}", miles(n))
}

/// Separador de millares de cada idioma. En español, solo a partir de cinco cifras.
pub fn miles(n: usize) -> String {
    let s = n.to_string();
    if s.len() < if en_ingles() { 4 } else { 5 } {
        return s;
    }
    let sep = if en_ingles() { ',' } else { '.' };
    let mut r = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 {
            r.push(sep);
        }
        r.push(c);
    }
    r
}

pub fn volumenes(k: usize) -> String {
    n(k, "volumen", "volúmenes", "volume", "volumes")
}
pub fn series(k: usize) -> String {
    n(k, "serie", "series", "series", "series")
}
pub fn leidos(k: usize, total: usize) -> String {
    let v = volumenes(total);
    match (en_ingles(), k) {
        (_, 0) => v,
        (false, 1) => format!("{v} · 1 leído"),
        (false, k) => format!("{v} · {k} leídos"),
        (true, k) => format!("{v} · {k} read"),
    }
}
pub fn sin_resultados(q: &str) -> String {
    if en_ingles() { format!("Nothing matches “{q}”.") } else { format!("Nada coincide con «{q}».") }
}
pub fn pagina_de(a: usize, b: Option<usize>, total: usize) -> String {
    let p = b.map_or_else(|| a.to_string(), |b| format!("{a}–{b}"));
    if en_ingles() { format!("{p} of {total}") } else { format!("{p} de {total}") }
}
pub fn seguir_con(e: &str, empezada: bool) -> String {
    match (en_ingles(), empezada) {
        (false, true) => format!("Seguir: {e}"),
        (false, false) => format!("Leer: {e}"),
        (true, true) => format!("Continue: {e}"),
        (true, false) => format!("Read: {e}"),
    }
}
pub fn descargando(p: u32) -> String {
    if en_ingles() { format!("Downloading · {p}%") } else { format!("Descargando · {p} %") }
}
pub fn cache_usada(b: u64) -> String {
    if en_ingles() { format!("{} in use", tamano(b)) } else { format!("{} en uso", tamano(b)) }
}

pub fn tamano(b: u64) -> String {
    let (v, u) =
        if b >= 1 << 30 { (b as f64 / f64::from(1 << 30), "GB") } else { (b as f64 / f64::from(1 << 20), "MB") };
    let s = if v >= 10.0 || v.fract() < 0.05 { format!("{v:.0}") } else { format!("{v:.1}") };
    let s = if en_ingles() { s } else { s.replace('.', ",") };
    format!("{s} {u}")
}

pub fn etiqueta(e: &Etiqueta) -> String {
    match (e, en_ingles()) {
        (Etiqueta::Volumen(n), false) => format!("Volumen {n}"),
        (Etiqueta::Volumen(n), true) => format!("Volume {n}"),
        (Etiqueta::Capitulo(n), false) => format!("Capítulo {n}"),
        (Etiqueta::Capitulo(n), true) => format!("Chapter {n}"),
        (Etiqueta::Numero(n), false) => format!("N.º {n}"),
        (Etiqueta::Numero(n), true) => format!("No. {n}"),
        (Etiqueta::Texto(t), _) => t.clone(),
    }
}

/// Qué pasó y cómo se arregla.
pub fn explicar(f: &Fallo) -> (String, String) {
    let ing = en_ingles();
    let p = |es: (&str, &str), en: (&str, &str)| {
        let (a, b) = if ing { en } else { es };
        (a.to_owned(), b.to_owned())
    };
    match f {
        Fallo::NasNoEncontrado => p(
            (
                "No se encuentra el NAS",
                "Comprueba que está encendido, que la dirección es correcta y que este equipo está en la misma red o en tu VPN.",
            ),
            (
                "The NAS can't be found",
                "Check that it's on, that the address is right, and that this computer is on the same network or your VPN.",
            ),
        ),
        Fallo::SmbDesactivado => p(
            (
                "El NAS responde, pero SMB está desactivado",
                "En DSM, ve a Panel de control > Servicios de archivos > SMB y marca «Habilitar servicio SMB».",
            ),
            (
                "The NAS answers, but SMB is turned off",
                "In DSM, go to Control Panel > File Services > SMB and check “Enable SMB service”.",
            ),
        ),
        Fallo::CredencialesMalas => p(
            (
                "El usuario o la contraseña no coinciden",
                "Son los mismos con los que entras en DSM. Si tu cuenta usa verificación en dos pasos, aquí basta la contraseña.",
            ),
            (
                "The user name or password doesn't match",
                "They're the same ones you use to sign in to DSM. If your account uses two-step verification, the password alone is enough here.",
            ),
        ),
        Fallo::SinPermiso => p(
            (
                "Este usuario no puede ver la carpeta",
                "En DSM, ve a Panel de control > Carpeta compartida > Editar > Permisos y dale «Solo lectura».",
            ),
            (
                "This user can't see the folder",
                "In DSM, go to Control Panel > Shared Folder > Edit > Permissions and grant “Read only”.",
            ),
        ),
        Fallo::CompartidaNoExiste => p(
            (
                "Esa carpeta compartida ya no está",
                "Puede que haya cambiado de nombre en el NAS. Elígela de nuevo en Ajustes.",
            ),
            ("That shared folder is gone", "It may have been renamed on the NAS. Choose it again in Settings."),
        ),
        Fallo::SinConexion => p(
            (
                "Se perdió la conexión con la biblioteca",
                "Solapa volverá a conectar en cuanto pueda. Lo que tengas descargado o en la caché se puede leer.",
            ),
            (
                "The connection to your library was lost",
                "Solapa will reconnect as soon as it can. You can still read anything downloaded or cached.",
            ),
        ),
        Fallo::SinRespuesta => p(
            (
                "El NAS está tardando en contestar",
                "Puede que esté despertando los discos. Espera unos segundos y prueba otra vez.",
            ),
            ("The NAS is taking a while to answer", "It may be waking its disks. Wait a few seconds and try again."),
        ),
        Fallo::NoExiste => p(
            (
                "El archivo ya no está en su sitio",
                "Puede que se haya movido o renombrado. Busca cambios en la biblioteca.",
            ),
            ("The file isn't there anymore", "It may have been moved or renamed. Check the library for changes."),
        ),
        Fallo::Danado(_) => p(
            ("El archivo está dañado", "Prueba a copiarlo otra vez al NAS desde el original."),
            ("The file is damaged", "Try copying it to the NAS again from the original."),
        ),
        Fallo::Cifrado => p(
            (
                "El archivo está protegido con contraseña",
                "Solapa no abre archivos cifrados. Guárdalo sin contraseña para leerlo.",
            ),
            (
                "The file is password-protected",
                "Solapa doesn't open encrypted files. Save it without a password to read it.",
            ),
        ),
        Fallo::NoCompatible(_) => p(
            (
                "Este archivo no es un cómic que se pueda abrir",
                "Solapa abre CBZ, CBR, CB7 y PDF. Manda lo que hay dentro, no la extensión del nombre.",
            ),
            (
                "This file isn't a comic Solapa can open",
                "Solapa opens CBZ, CBR, CB7 and PDF. What counts is what's inside, not the file name.",
            ),
        ),
        Fallo::Excesivo(_) => p(
            (
                "Es demasiado grande para abrirlo con seguridad",
                "Contiene una página o una estructura de tamaño desmedido. Puede estar dañado.",
            ),
            ("It's too large to open safely", "It contains a page or structure of excessive size. It may be damaged."),
        ),
        Fallo::SinPaginas => p(
            ("No contiene ninguna imagen", "El archivo se abre, pero dentro no hay páginas."),
            ("It has no images", "The file opens, but there are no pages inside."),
        ),
        Fallo::Llavero(_) => p(
            (
                "Falta la contraseña de este servidor",
                "El sistema no la tiene o no dejó leerla. Escríbela de nuevo en Ajustes.",
            ),
            (
                "This server's password is missing",
                "The system doesn't have it or didn't allow access. Enter it again in Settings.",
            ),
        ),
        Fallo::Disco(_) => p(
            ("No se pudo usar el disco de este equipo", "Comprueba que queda espacio libre y vuelve a intentarlo."),
            ("This computer's disk couldn't be used", "Check that there's free space and try again."),
        ),
        Fallo::Cancelado => p(("Cancelado", ""), ("Canceled", "")),
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn nada_se_queda_sin_traducir() {
        let iguales = ["biblioteca_"];
        for (n, es, en) in TODOS {
            assert!(!es.is_empty() && !en.is_empty(), "{n}");
            assert!(es != en || iguales.contains(n), "{n} es igual en los dos idiomas");
        }
    }

    #[test]
    fn cada_fallo_tiene_un_mensaje_propio() {
        let todos = [
            Fallo::NasNoEncontrado,
            Fallo::SmbDesactivado,
            Fallo::CredencialesMalas,
            Fallo::SinPermiso,
            Fallo::CompartidaNoExiste,
            Fallo::SinConexion,
            Fallo::SinRespuesta,
            Fallo::NoExiste,
            Fallo::Danado("x".into()),
            Fallo::Cifrado,
            Fallo::NoCompatible("x".into()),
            Fallo::Excesivo("x".into()),
            Fallo::SinPaginas,
            Fallo::Llavero("x".into()),
            Fallo::Disco("x".into()),
        ];
        let titulos: std::collections::HashSet<_> = todos.iter().map(|f| explicar(f).0).collect();
        assert_eq!(titulos.len(), todos.len());
        assert!(todos.iter().all(|f| !explicar(f).1.is_empty()));
    }
}
