//! Base de datos local (`redb`). Los registros van en JSON: añadir un campo no invalida lo guardado.
//! Aquí no se guarda ninguna contraseña.
use super::{Clave, DeSerie, Progreso, Volumen};
use crate::fallo::{Fallo, Resultado};
use redb::{Database, ReadableDatabase, ReadableTable, TableDefinition};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use std::{collections::HashMap, hash::Hash, path::Path, str::FromStr, time::SystemTime};

type Tabla = TableDefinition<'static, &'static str, &'static [u8]>;
const VOLUMENES: Tabla = TableDefinition::new("volumenes");
const PROGRESO: Tabla = TableDefinition::new("progreso");
const SERIES: Tabla = TableDefinition::new("series");
const CARPETAS: Tabla = TableDefinition::new("carpetas");
const INDICES: Tabla = TableDefinition::new("indices");
const AJUSTES: Tabla = TableDefinition::new("ajustes");

/// Lo que se sabe de una carpeta desde el último escaneo.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FichaCarpeta {
    pub modificado: i64,
    pub hoja: bool,
}

/// Índice de un volumen ya abierto alguna vez: permite empezar a leer sin esperar al NAS.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Indice {
    pub paginas: Vec<String>,
    pub medidas: Vec<Option<(u32, u32)>>,
    pub secuencial: bool,
}

/// Cambios que se guardan juntos o no se guardan.
#[derive(Default)]
pub struct Lote {
    pub volumenes: Vec<Volumen>,
    pub quitar: Vec<Clave>,
    pub progreso: Vec<(Clave, Option<Progreso>)>,
    pub series: Vec<(Clave, DeSerie)>,
    pub carpetas: Vec<(String, Option<FichaCarpeta>)>,
    pub indices: Vec<(Clave, Indice)>,
}

impl Lote {
    /// Añade lo de otro lote posterior. Al escribir gana el último de cada clave.
    pub fn anadir(&mut self, otro: Self) {
        // Lo que se quitó y volvió a aparecer después no se quita.
        self.quitar.retain(|k| !otro.volumenes.iter().any(|v| v.clave == *k));
        self.volumenes.retain(|v| !otro.quitar.contains(&v.clave));
        self.volumenes.extend(otro.volumenes);
        self.quitar.extend(otro.quitar);
        self.progreso.extend(otro.progreso);
        self.series.extend(otro.series);
        self.carpetas.extend(otro.carpetas);
        self.indices.extend(otro.indices);
    }

    pub fn vacio(&self) -> bool {
        self.volumenes.is_empty()
            && self.quitar.is_empty()
            && self.progreso.is_empty()
            && self.series.is_empty()
            && self.carpetas.is_empty()
            && self.indices.is_empty()
    }
}

pub struct Almacen {
    db: Database,
}

fn mal(e: impl std::fmt::Display) -> Fallo {
    Fallo::Disco(format!("base de datos: {e}"))
}

fn json<T: Serialize>(v: &T) -> Resultado<Vec<u8>> {
    serde_json::to_vec(v).map_err(mal)
}

impl Almacen {
    /// Si el archivo está dañado, lo aparta con otro nombre (no lo borra) y empieza de cero.
    pub fn abrir(ruta: &Path) -> Resultado<Self> {
        if let Some(d) = ruta.parent() {
            std::fs::create_dir_all(d).map_err(Fallo::de_disco)?;
        }
        let db = match Database::create(ruta) {
            Ok(db) => db,
            Err(redb::DatabaseError::DatabaseAlreadyOpen) => return Err(Fallo::Disco("ya-abierta".into())),
            Err(redb::DatabaseError::Storage(redb::StorageError::Io(e)))
                if e.kind() != std::io::ErrorKind::InvalidData =>
            {
                return Err(Fallo::de_disco(e));
            }
            Err(e) => {
                log::error!("base de datos dañada ({e}); se aparta y se crea otra");
                let t = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map_or(0, |d| d.as_secs());
                std::fs::rename(ruta, ruta.with_extension(format!("danada-{t}"))).map_err(Fallo::de_disco)?;
                Database::create(ruta).map_err(mal)?
            }
        };
        let t = db.begin_write().map_err(mal)?;
        for tabla in [VOLUMENES, PROGRESO, SERIES, CARPETAS, INDICES, AJUSTES] {
            t.open_table(tabla).map_err(mal)?;
        }
        t.commit().map_err(mal)?;
        Ok(Self { db })
    }

    /// Un registro ilegible se ignora: mejor perder una ficha que la biblioteca.
    fn todo<K: Eq + Hash, V: DeserializeOwned>(
        &self,
        t: Tabla,
        clave: impl Fn(&str) -> Option<K>,
    ) -> Resultado<HashMap<K, V>> {
        let tabla = self.db.begin_read().map_err(mal)?.open_table(t).map_err(mal)?;
        let mut m = HashMap::new();
        for e in tabla.iter().map_err(mal)? {
            let (k, v) = e.map_err(mal)?;
            if let (Some(k), Ok(v)) = (clave(k.value()), serde_json::from_slice(v.value())) {
                m.insert(k, v);
            }
        }
        Ok(m)
    }

    fn uno<V: DeserializeOwned>(&self, t: Tabla, k: &str) -> Option<V> {
        let tabla = self.db.begin_read().ok()?.open_table(t).ok()?;
        let v = tabla.get(k).ok()??;
        serde_json::from_slice(v.value()).ok()
    }

    pub fn volumenes(&self) -> Resultado<HashMap<Clave, Volumen>> {
        self.todo(VOLUMENES, Clave::leer)
    }
    pub fn progreso(&self) -> Resultado<HashMap<Clave, Progreso>> {
        self.todo(PROGRESO, Clave::leer)
    }
    pub fn series(&self) -> Resultado<HashMap<Clave, DeSerie>> {
        self.todo(SERIES, Clave::leer)
    }
    pub fn carpetas(&self) -> Resultado<HashMap<String, FichaCarpeta>> {
        self.todo(CARPETAS, |k| String::from_str(k).ok())
    }
    pub fn indice(&self, huella: Clave) -> Option<Indice> {
        self.uno(INDICES, &huella.to_string())
    }
    pub fn ajustes<T: DeserializeOwned>(&self) -> Option<T> {
        self.uno(AJUSTES, "ajustes")
    }

    pub fn guardar_ajustes<T: Serialize>(&self, a: &T) -> Resultado<()> {
        let v = json(a)?;
        let t = self.db.begin_write().map_err(mal)?;
        t.open_table(AJUSTES).map_err(mal)?.insert("ajustes", v.as_slice()).map_err(mal)?;
        t.commit().map_err(mal)
    }

    pub fn guardar(&self, l: &Lote) -> Resultado<()> {
        if l.vacio() {
            return Ok(());
        }
        let t = self.db.begin_write().map_err(mal)?;
        {
            let mut vols = t.open_table(VOLUMENES).map_err(mal)?;
            for v in &l.volumenes {
                vols.insert(v.clave.to_string().as_str(), json(v)?.as_slice()).map_err(mal)?;
            }
            for k in &l.quitar {
                vols.remove(k.to_string().as_str()).map_err(mal)?;
            }
            let mut prog = t.open_table(PROGRESO).map_err(mal)?;
            for (k, p) in &l.progreso {
                match p {
                    Some(p) => prog.insert(k.to_string().as_str(), json(p)?.as_slice()).map_err(mal)?,
                    None => prog.remove(k.to_string().as_str()).map_err(mal)?,
                };
            }
            let mut series = t.open_table(SERIES).map_err(mal)?;
            for (k, s) in &l.series {
                series.insert(k.to_string().as_str(), json(s)?.as_slice()).map_err(mal)?;
            }
            let mut carp = t.open_table(CARPETAS).map_err(mal)?;
            for (k, f) in &l.carpetas {
                match f {
                    Some(f) => carp.insert(k.as_str(), json(f)?.as_slice()).map_err(mal)?,
                    None => carp.remove(k.as_str()).map_err(mal)?,
                };
            }
            let mut ind = t.open_table(INDICES).map_err(mal)?;
            for (k, i) in &l.indices {
                ind.insert(k.to_string().as_str(), json(i)?.as_slice()).map_err(mal)?;
            }
        }
        t.commit().map_err(mal)
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn sobrevive_a_un_archivo_danado_sin_borrarlo() {
        let t = tempfile::tempdir().unwrap();
        let r = t.path().join("solapa.redb");
        let k = Clave::de(&[b"x"]);
        let p = Progreso { pagina: 7, total: 9, leido: false, ultima: 1 };
        {
            let a = Almacen::abrir(&r).unwrap();
            a.guardar(&Lote { progreso: vec![(k, Some(p))], ..Default::default() }).unwrap();
            assert_eq!(Almacen::abrir(&r).err(), Some(Fallo::Disco("ya-abierta".into())));
        }
        assert_eq!(Almacen::abrir(&r).unwrap().progreso().unwrap(), HashMap::from([(k, p)]));
        std::fs::write(&r, vec![0x55; 9000]).unwrap();
        assert!(Almacen::abrir(&r).unwrap().progreso().unwrap().is_empty());
        let nombres: Vec<_> = std::fs::read_dir(t.path()).unwrap().flatten().map(|e| e.file_name()).collect();
        assert!(nombres.iter().any(|n| n.to_string_lossy().contains("danada-")), "{nombres:?}");
    }
}
