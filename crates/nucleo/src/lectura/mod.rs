//! La lógica de leer, sin interfaz ni red: qué páginas van juntas, qué se carga antes y dónde cae cada una.
pub mod disposicion;
pub mod pliegos;
pub mod tira;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum Modo {
    Unica,
    #[default]
    Doble,
    Tira,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum Direccion {
    #[default]
    IzquierdaADerecha,
    DerechaAIzquierda,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum Ajuste {
    #[default]
    Pantalla,
    Ancho,
    Alto,
    Original,
}

/// Un lado de la pantalla o de una flecha.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lado {
    Izquierdo,
    Derecho,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Paso {
    Siguiente,
    Anterior,
}

impl Direccion {
    /// Qué significa ir hacia un lado: flechas, zonas de clic, gestos y barra lo preguntan aquí.
    pub fn paso(self, l: Lado) -> Paso {
        if (l == Lado::Derecho) == (self == Self::IzquierdaADerecha) { Paso::Siguiente } else { Paso::Anterior }
    }

    pub fn invertida(self) -> bool {
        self == Self::DerechaAIzquierda
    }

    /// Fracción 0..1 a lo largo de la lectura → fracción a lo ancho de la barra, y al revés.
    pub fn en_barra(self, f: f32) -> f32 {
        if self.invertida() { 1.0 - f } else { f }
    }
}

/// Páginas que conviene tener listas, por orden de urgencia: primero lo visible, luego hacia donde se lee.
pub fn precarga(visibles: &[usize], total: usize, ultimo: Paso) -> Vec<usize> {
    let (Some(&ini), Some(&fin)) = (visibles.iter().min(), visibles.iter().max()) else { return Vec::new() };
    let mut v = visibles.to_vec();
    let adelante = (fin + 1..total).take(4);
    let atras = (0..ini).rev();
    match ultimo {
        Paso::Siguiente => {
            v.extend(adelante);
            v.extend(atras.take(2));
        }
        // Quien retrocede suele seguir retrocediendo, pero lo de delante ya se leyó y está en caché.
        Paso::Anterior => {
            v.extend(atras.take(4));
            v.extend((fin + 1..total).take(2));
        }
    }
    v
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn en_manga_todo_se_invierte() {
        use Direccion::*;
        assert_eq!(IzquierdaADerecha.paso(Lado::Derecho), Paso::Siguiente);
        assert_eq!(IzquierdaADerecha.paso(Lado::Izquierdo), Paso::Anterior);
        assert_eq!(DerechaAIzquierda.paso(Lado::Izquierdo), Paso::Siguiente);
        assert_eq!(DerechaAIzquierda.paso(Lado::Derecho), Paso::Anterior);
        assert_eq!(DerechaAIzquierda.en_barra(0.25), 0.75);
    }

    #[test]
    fn precarga_hacia_donde_se_lee() {
        assert_eq!(precarga(&[4, 5], 200, Paso::Siguiente), [4, 5, 6, 7, 8, 9, 3, 2]);
        assert_eq!(precarga(&[4], 200, Paso::Anterior), [4, 3, 2, 1, 0, 5, 6]);
        assert_eq!(precarga(&[1], 2, Paso::Siguiente), [1, 0]);
        assert!(precarga(&[], 2, Paso::Siguiente).is_empty());
    }
}
