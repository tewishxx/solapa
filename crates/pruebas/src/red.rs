//! Un intermediario TCP que añade latencia, limita el ancho de banda y corta la conexión a voluntad.
use std::{
    io::{Read, Write},
    net::{Shutdown, SocketAddr, TcpListener, TcpStream},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU64, Ordering::Relaxed},
    },
    thread,
    time::{Duration, Instant},
};

#[derive(Default)]
struct Estado {
    latencia_us: AtomicU64,
    bytes_por_s: AtomicU64,
    cortada: AtomicBool,
    muda: AtomicBool,
    bajados: AtomicU64,
    conexiones: Mutex<Vec<TcpStream>>,
}

pub struct Intermediario {
    pub direccion: SocketAddr,
    e: Arc<Estado>,
}

impl Intermediario {
    pub fn hacia(mut destino: String) -> std::io::Result<Self> {
        if !destino.contains(':') {
            destino.push_str(":445");
        }
        let oyente = TcpListener::bind("127.0.0.1:0")?;
        let direccion = oyente.local_addr()?;
        let e = Arc::new(Estado::default());
        let e2 = e.clone();
        thread::spawn(move || {
            for c in oyente.incoming().flatten() {
                if e2.cortada.load(Relaxed) {
                    let _ = c.shutdown(Shutdown::Both);
                    continue;
                }
                let Ok(s) = TcpStream::connect(&destino) else { continue };
                let _ = (c.set_nodelay(true), s.set_nodelay(true));
                let (Ok(c2), Ok(s2), Ok(c3)) = (c.try_clone(), s.try_clone(), c.try_clone()) else { continue };
                e2.conexiones.lock().expect("sin pánico").push(c3);
                let (ea, eb) = (e2.clone(), e2.clone());
                thread::spawn(move || copiar(c, s, &ea, false));
                thread::spawn(move || copiar(s2, c2, &eb, true));
            }
        });
        Ok(Self { direccion, e })
    }

    /// Ida y vuelta añadida.
    pub fn latencia(&self, d: Duration) {
        self.e.latencia_us.store(d.as_micros() as u64 / 2, Relaxed);
    }
    /// 0 quita el límite.
    pub fn ancho_de_banda(&self, bytes_por_s: u64) {
        self.e.bytes_por_s.store(bytes_por_s, Relaxed);
    }
    /// Cierra todo y rechaza conexiones nuevas, como un NAS que se apaga.
    pub fn cortar(&self) {
        self.e.cortada.store(true, Relaxed);
        for c in self.e.conexiones.lock().expect("sin pánico").drain(..) {
            let _ = c.shutdown(Shutdown::Both);
        }
    }
    pub fn restaurar(&self) {
        self.e.cortada.store(false, Relaxed);
        self.e.muda.store(false, Relaxed);
    }
    /// Deja de pasar datos sin cerrar nada: discos dormidos o cable desenchufado.
    pub fn enmudecer(&self, si: bool) {
        self.e.muda.store(si, Relaxed);
    }
    pub fn bajados(&self) -> u64 {
        self.e.bajados.load(Relaxed)
    }
}

/// La latencia se aplica en paralelo a la transferencia: retrasa la entrega, no reduce el caudal.
fn copiar(mut de: TcpStream, mut a: TcpStream, e: &Arc<Estado>, baja: bool) {
    let (tx, rx) = std::sync::mpsc::sync_channel::<(Instant, Vec<u8>)>(4096);
    let e2 = e.clone();
    let salida = thread::spawn(move || {
        while let Ok((cuando, b)) = rx.recv() {
            thread::sleep(cuando.saturating_duration_since(Instant::now()));
            while e2.muda.load(Relaxed) {
                thread::sleep(Duration::from_millis(5));
            }
            if a.write_all(&b).is_err() {
                break;
            }
        }
        let _ = a.shutdown(Shutdown::Both);
    });
    let mut b = vec![0; 64 << 10];
    let mut libre = Instant::now();
    while let Ok(n) = de.read(&mut b) {
        if n == 0 {
            break;
        }
        if baja {
            e.bajados.fetch_add(n as u64, Relaxed);
            let v = e.bytes_por_s.load(Relaxed);
            if v > 0 {
                libre = libre.max(Instant::now()) + Duration::from_secs_f64(n as f64 / v as f64);
            }
        }
        let cuando = libre.max(Instant::now()) + Duration::from_micros(e.latencia_us.load(Relaxed));
        if tx.send((cuando, b[..n].to_vec())).is_err() {
            break;
        }
    }
    drop(tx);
    let _ = salida.join();
    let _ = de.shutdown(Shutdown::Both);
}
