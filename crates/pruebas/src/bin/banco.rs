//! Bancos de rendimiento reproducibles. En release: `cargo run --release -p solapa-pruebas --bin banco -- <carpeta>`.
//! Cada medida corre en su propio proceso para que la memoria de una no manche a otra.
use solapa_nucleo::{
    biblioteca::Portada,
    fuente::smb::{Acceso, Secreto},
    imagen::Pedido,
    lectura::Modo,
    motor::{Motor, Rutas},
};
use solapa_pruebas::{
    biblioteca, dibujo, empaquetar,
    red::Intermediario,
    ventana::{Opciones, Ventana},
};
use std::{
    path::{Path, PathBuf},
    time::{Duration, Instant},
};
use zip::CompressionMethod::Stored;

const PORTADAS: usize = 5000;

fn ms(d: Duration) -> f64 {
    d.as_secs_f64() * 1e3
}

fn resumen(que: &str, mut v: Vec<f64>) {
    v.sort_by(f64::total_cmp);
    let p = |q: f64| v[((v.len() - 1) as f64 * q) as usize];
    println!(
        "{que}: n={} · mediana {:.2} · p95 {:.2} · p99 {:.2} · máx {:.2} ms",
        v.len(),
        p(0.5),
        p(0.95),
        p(0.99),
        p(1.)
    );
}

/// Memoria que de verdad ocupa el proceso (`phys_footprint` en macOS), en MB.
fn memoria() -> f64 {
    if cfg!(target_os = "macos") {
        let o = std::process::Command::new("footprint").args(["-f", "bytes", &std::process::id().to_string()]).output();
        let t = o.map(|o| String::from_utf8_lossy(&o.stdout).into_owned()).unwrap_or_default();
        for l in t.lines() {
            if let Some(r) = l.trim().strip_prefix("phys_footprint:") {
                let n: String = r.chars().filter(char::is_ascii_digit).collect();
                return n.parse::<f64>().unwrap_or(0.) / 1e6;
            }
        }
    }
    0.
}

fn preparar(b: &Path) {
    let nas = b.join("nas");
    if nas.join("listo").exists() {
        return;
    }
    println!("generando {PORTADAS} volúmenes y dos de lectura…");
    std::fs::create_dir_all(&nas).expect("carpeta");
    std::thread::scope(|s| {
        for h in 0..5 {
            let nas = &nas;
            s.spawn(move || {
                for n in (h..PORTADAS).step_by(5) {
                    let t = biblioteca::TITULOS[n % biblioteca::TITULOS.len()];
                    let a = vec![("1.jpg".to_owned(), dibujo::jpeg(&dibujo::portada(t, n as u32, 400, 600), 80))];
                    let d = nas.join(format!("{t} {n:04}"));
                    std::fs::create_dir_all(&d).expect("carpeta");
                    std::fs::write(d.join("v01.cbz"), empaquetar::cbz(&a, Stored)).expect("cbz");
                }
            });
        }
    });
    // Escaneo realista: 1.800 × 2.700, con ruido para que el JPEG pese lo suyo.
    let mut a = dibujo::Azar::nuevo(3);
    let base: Vec<_> = (0..12)
        .map(|i| {
            let mut p = dibujo::pagina(i + 1, 12, 1800, 2700);
            for v in p.iter_mut() {
                *v = v.saturating_add((a.sig() % 18) as u8);
            }
            dibujo::jpeg(&p, 92)
        })
        .collect();
    let v: Vec<_> = (0..300).map(|i| (format!("{i:03}.jpg"), base[i % 12].clone())).collect();
    println!("volumen de lectura: 300 páginas de {:.1} MB", base[0].len() as f64 / 1e6);
    std::fs::create_dir_all(nas.join("AAA Lectura")).expect("carpeta");
    std::fs::write(nas.join("AAA Lectura/Lectura v01.cbz"), empaquetar::cbz(&v, Stored)).expect("cbz");
    std::fs::write(nas.join("listo"), b"").expect("marca");
}

fn cargar(b: &Path) {
    let (m, _ev) = Motor::iniciar(Rutas::en(b.join("app"))).expect("motor");
    if m.ajustes().bibliotecas.is_empty() {
        let t = Instant::now();
        m.agregar_carpeta(b.join("nas")).esperar().expect("biblioteca");
        while m.catalogo().volumenes.len() < PORTADAS
            || m.catalogo().volumenes.values().any(|v| v.portada == Portada::Pendiente)
        {
            std::thread::sleep(Duration::from_millis(50));
        }
        println!("primer escaneo con {PORTADAS} portadas (disco local): {:.1} s", t.elapsed().as_secs_f64());
        m.guardar();
    }
}

fn ventana(b: &Path) -> Ventana {
    Ventana::abrir(Rutas::en(b.join("app")), &Opciones::default(), true)
}

fn arranque(b: &Path) {
    // El NAS «apagado»: la carpeta no está.
    let (nas, lejos) = (b.join("nas"), b.join("nas-apagado"));
    std::fs::rename(&nas, &lejos).expect("apagar");
    let t = Instant::now();
    let mut v = ventana(b);
    let abierta = t.elapsed();
    // Hasta que las portadas visibles están pintadas.
    let mut quietos = 0;
    let mut antes = 0;
    while quietos < 6 {
        std::thread::sleep(Duration::from_millis(3));
        v.cuadro();
        let n = v.leer(|r, cx| r.portadas().read(cx).bytes());
        quietos = if n == antes && n > 0 { quietos + 1 } else { 0 };
        antes = n;
        assert!(t.elapsed() < Duration::from_secs(20));
    }
    println!(
        "arranque con el NAS apagado: biblioteca a la vista {:.0} ms, portadas visibles {:.0} ms",
        ms(abierta),
        ms(t.elapsed())
    );
    drop(v);
    std::fs::rename(&lejos, &nas).expect("encender");
}

fn desplazar(b: &Path) {
    let mut v = ventana(b);
    v.durante(Duration::from_millis(600));
    // Velocidad de un buen golpe de trackpad: unos 5.000 puntos por segundo a 60 Hz.
    let (mut total, mut partes) = (Vec::new(), [Vec::new(), Vec::new(), Vec::new()]);
    for _ in 0..900 {
        let t = v.fotograma(-84.);
        let gasto: Duration = t.iter().sum();
        total.push(ms(gasto));
        partes.iter_mut().zip(t).for_each(|(p, t)| p.push(ms(t)));
        std::thread::sleep(Duration::from_micros(16_667).saturating_sub(gasto));
    }
    resumen("desplazarse por 5.000 portadas, fotograma completo en el hilo de interfaz", total);
    for (que, p) in ["evento", "llegadas", "dibujo"].into_iter().zip(partes) {
        resumen(&format!("  · {que}"), p);
    }
    println!("memoria tras desplazarse: {:.0} MB", memoria());
}

fn clave(m: &Motor) -> solapa_nucleo::biblioteca::Clave {
    m.catalogo().volumenes.values().find(|v| v.ruta.ends_with("Lectura v01.cbz")).expect("lectura").clave
}

fn leer_300(b: &Path) {
    let mut v = ventana(b);
    let (k, r) = (clave(&v.motor), v.raiz.clone());
    v.motor.marcar_leido(&[k], false);
    v.con(|w, cx| r.update(cx, |r, cx| r.leer(k, None, w, cx)));
    v.hasta("lector", |r, cx| r.lector().is_some_and(|l| l.read(cx).todo_listo() && !l.read(cx).volando()));
    let l = v.leer(|r, _| r.lector().cloned()).expect("lector");
    v.con(|_, cx| l.update(cx, |l, cx| l.poner_modo(Modo::Unica, cx)));
    let (mut giro, mut hist, mut sin_esperar) = (Vec::new(), Vec::new(), 0);
    for i in 1..300 {
        v.hasta("página lista", |r, cx| r.lector().is_some_and(|l| l.read(cx).todo_listo()));
        let t = Instant::now();
        v.tecla("right");
        giro.push(ms(t.elapsed()));
        // ¿El primer cuadro tras la tecla ya enseña la página nueva?
        sin_esperar += usize::from(v.leer(|r, cx| {
            let l = r.lector().expect("lector").read(cx);
            l.pagina() == i && l.pagina_en_pantalla()
        }));
        if i % 50 == 0 {
            hist.push(format!("{i}: {:.0}", memoria()));
        }
    }
    resumen("pasar a una página precargada (tecla → cuadro dibujado)", giro);
    println!("en el primer cuadro tras la tecla: {sin_esperar} de 299");
    println!("memoria (MB) según se lee: {}", hist.join(" · "));
}

fn red(b: &Path) {
    let v = |n: &str| std::env::var(format!("SOLAPA_SMB_{n}")).ok();
    let (Some(d), Some(u), Some(c), Some(comp), Some(carp)) =
        (v("DIRECCION"), v("USUARIO"), v("CLAVE"), v("COMPARTIDA"), v("CARPETA"))
    else {
        return println!("red: OMITIDO, faltan las variables SOLAPA_SMB_*");
    };
    let destino = Path::new(&carp).join("banco");
    std::fs::create_dir_all(&destino).expect("carpeta");
    if !destino.join("Lectura v01.cbz").exists() {
        std::fs::copy(b.join("nas/AAA Lectura/Lectura v01.cbz"), destino.join("Lectura v01.cbz")).expect("copiar");
    }
    let i = Intermediario::hacia(d).expect("intermediario");
    // Red gigabit cableada: 1 ms de ida y vuelta, 117 MB/s.
    i.latencia(Duration::from_millis(1));
    i.ancho_de_banda(117_000_000);
    let dir = tempfile::tempdir().expect("temporal");
    let (m, _ev) = Motor::iniciar(Rutas::en(dir.path())).expect("motor");
    let a = Acceso { direccion: i.direccion.to_string(), usuario: u, clave: Secreto::nuevo(c) };
    let t = Instant::now();
    m.agregar_nas(a, comp, vec!["banco".into()]).esperar().expect("biblioteca");
    while m.catalogo().volumenes.values().all(|v| m.portada(v.clave, 340).esperar().is_err()) {
        std::thread::sleep(Duration::from_millis(5));
    }
    println!("de añadir el NAS a la primera portada: {:.0} ms", ms(t.elapsed()));
    let k = clave(&m);
    let t = Instant::now();
    let l = m.abrir(k).esperar().expect("abrir");
    println!("abrir un CBZ de 300 páginas: {:.0} ms", ms(t.elapsed()));
    let p = Pedido { ancho: 1120, alto: 1680, recortar: false };
    let mut tiempos = Vec::new();
    let antes = i.bajados();
    // Saltos lejanos: ninguna está precargada ni en la caché.
    for n in (5..300).step_by(7) {
        let t = Instant::now();
        l.pagina(n, p, true).esperar().expect("página");
        tiempos.push(ms(t.elapsed()));
    }
    println!("bajado por página: {:.2} MB", (i.bajados() - antes) as f64 / 1e6 / tiempos.len() as f64);
    resumen("página CBZ sin precargar por SMB, red gigabit (petición → píxeles)", tiempos);
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let b = PathBuf::from(a.get(1).cloned().unwrap_or_else(|| "target/banco".into()));
    if let Some(que) = a.get(2) {
        return match que.as_str() {
            "arranque" => arranque(&b),
            "desplazar" => desplazar(&b),
            "leer" => leer_300(&b),
            "red" => red(&b),
            _ => eprintln!("arranque | desplazar | leer | red"),
        };
    }
    preparar(&b);
    cargar(&b);
    for que in ["arranque", "desplazar", "leer", "red"] {
        let s = std::process::Command::new(&a[0]).arg(&b).arg(que).status().expect("banco");
        if !s.success() {
            println!("{que}: FALLÓ");
        }
    }
}
