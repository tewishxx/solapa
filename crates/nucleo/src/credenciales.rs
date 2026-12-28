//! Contraseñas en el Llavero de macOS o el Administrador de credenciales de Windows. En ningún otro sitio.
use crate::{
    fallo::{Fallo, Resultado},
    fuente::smb::{Acceso, Secreto},
};

const SERVICIO: &str = "Solapa";

fn entrada(direccion: &str, usuario: &str) -> Resultado<keyring::Entry> {
    let cuenta = format!("{usuario}@{}", Acceso::normalizar(direccion).to_lowercase());
    keyring::Entry::new(SERVICIO, &cuenta).map_err(|e| mal(&e))
}

/// Solo la clase de fallo: nada de lo que devuelva el sistema llega al registro.
fn mal(e: &keyring::Error) -> Fallo {
    Fallo::Llavero(
        match e {
            keyring::Error::NoStorageAccess(_) => "bloqueado o sin permiso",
            keyring::Error::NoEntry => "no hay contraseña guardada",
            _ => "no disponible",
        }
        .into(),
    )
}

pub fn guardar(direccion: &str, usuario: &str, clave: &Secreto) -> Resultado<()> {
    entrada(direccion, usuario)?.set_password(clave.exponer()).map_err(|e| mal(&e))
}

pub fn leer(direccion: &str, usuario: &str) -> Resultado<Secreto> {
    entrada(direccion, usuario)?.get_password().map(Secreto::nuevo).map_err(|e| mal(&e))
}

pub fn borrar(direccion: &str, usuario: &str) -> Resultado<()> {
    match entrada(direccion, usuario)?.delete_credential() {
        Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
        Err(e) => Err(mal(&e)),
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    /// Escribe en el almacén real del sistema, así que solo se ejecuta a propósito:
    /// `cargo test -p solapa-nucleo -- --ignored llavero`
    #[test]
    #[ignore = "usa el almacén de contraseñas real"]
    fn llavero_ida_y_vuelta() {
        let (d, u) = ("prueba.solapa.invalid", "prueba");
        let c = Secreto::nuevo("valor ficticio ñ");
        guardar(d, u, &c).unwrap();
        assert_eq!(leer(d, u), Ok(c));
        borrar(d, u).unwrap();
        assert_eq!(leer(d, u), Err(Fallo::Llavero("no hay contraseña guardada".into())));
        borrar(d, u).unwrap();
    }
}
