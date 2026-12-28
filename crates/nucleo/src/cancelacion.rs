//! Cancelación compartida entre hilos y futuros.
use crate::fallo::{Fallo, Resultado};
use tokio_util::sync::CancellationToken;

#[derive(Clone, Debug, Default)]
pub struct Cancelacion(CancellationToken);

impl Cancelacion {
    pub fn nueva() -> Self {
        Self::default()
    }

    /// Se cancela cuando se cancela esta o su madre.
    pub fn hija(&self) -> Self {
        Self(self.0.child_token())
    }

    pub fn cancelar(&self) {
        self.0.cancel();
    }

    pub fn cancelada(&self) -> bool {
        self.0.is_cancelled()
    }

    pub fn comprobar(&self) -> Resultado<()> {
        if self.cancelada() { Err(Fallo::Cancelado) } else { Ok(()) }
    }

    pub async fn esperar(&self) {
        self.0.cancelled().await;
    }
}

/// Cancela al soltarse. Quien pide un trabajo guarda esto; si deja de interesarle, basta con soltarlo.
#[derive(Debug)]
pub struct AlSoltar(pub Cancelacion);

impl Drop for AlSoltar {
    fn drop(&mut self) {
        self.0.cancelar();
    }
}
