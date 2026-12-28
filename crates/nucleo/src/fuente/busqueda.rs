//! Busca equipos con SMB en la red local por mDNS (Bonjour). Solo se usa cuando la persona abre el asistente.
use crate::cancelacion::Cancelacion;
use mdns_sd::{ServiceDaemon, ServiceEvent};
use std::time::{Duration, Instant};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Equipo {
    pub nombre: String,
    pub direccion: String,
}

/// Llama a `hallado` por cada equipo según aparece. Bloquea hasta `durante` o hasta que se cancele.
pub fn buscar(durante: Duration, c: &Cancelacion, mut hallado: impl FnMut(Equipo)) {
    const SERVICIO: &str = "_smb._tcp.local.";
    let Ok(demonio) = ServiceDaemon::new() else { return };
    let Ok(eventos) = demonio.browse(SERVICIO) else { return };
    let fin = Instant::now() + durante;
    let mut vistos: Vec<String> = Vec::new();
    while Instant::now() < fin && !c.cancelada() {
        let Ok(ServiceEvent::ServiceResolved(info)) = eventos.recv_timeout(Duration::from_millis(200)) else {
            continue;
        };
        let nombre = info.get_fullname().trim_end_matches(SERVICIO).trim_end_matches('.').replace("\\", "");
        // Mejor IPv4: es lo que la gente reconoce y lo que mejor funciona en redes domésticas.
        let direccion = info
            .get_addresses_v4()
            .into_iter()
            .next()
            .map(|ip| ip.to_string())
            .unwrap_or_else(|| info.get_hostname().trim_end_matches('.').to_owned());
        if !nombre.is_empty() && !vistos.contains(&nombre) {
            vistos.push(nombre.clone());
            hallado(Equipo { nombre, direccion });
        }
    }
    let _ = demonio.shutdown();
}
