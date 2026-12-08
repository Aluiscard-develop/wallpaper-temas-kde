//! Estado persistente del gestor: qué se reproduce y la copia del plugin para restaurar.

use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::propias::Origen;
use crate::reproductor::Posicion;
use crate::{Error, Resultado, escribir_atomico};

/// Lo que el plugin tiene configurado en un escritorio (una pantalla).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Escritorio {
    pub id: i64,
    pub pantalla: i32,
    pub plugin: String,
    pub fuente: String,
    pub workshop_id: String,
    pub aleatorio: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Reproduccion {
    pub nombre: String,
    pub origen: Origen,
    /// `None` = todas las pantallas con el plugin.
    pub pantalla: Option<i32>,
    pub posicion: Posicion,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Estado {
    pub reproduccion: Option<Reproduccion>,
    /// Configuración del plugin antes del primer cambio; `restaurar` la devuelve.
    pub respaldo: Option<Vec<Escritorio>>,
}

impl Estado {
    /// Sin archivo, estado vacío. Si está dañado, también: es mejor arrancar que bloquearse,
    /// pero se avisa con el error para que quien llame lo registre.
    pub fn cargar(ruta: &Path) -> (Self, Option<Error>) {
        match std::fs::read_to_string(ruta) {
            Ok(texto) => match serde_json::from_str(&texto) {
                Ok(estado) => (estado, None),
                Err(e) => (
                    Self::default(),
                    Some(Error::sistema(format!(
                        "{} dañado, se ignora: {e}",
                        ruta.display()
                    ))),
                ),
            },
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => (Self::default(), None),
            Err(e) => (Self::default(), Some(Error::io(ruta, &e))),
        }
    }

    pub fn guardar(&self, ruta: &Path) -> Resultado<()> {
        let texto = serde_json::to_vec_pretty(self)
            .map_err(|e| Error::sistema(format!("no se pudo serializar el estado: {e}")))?;
        escribir_atomico(ruta, &texto)
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn ida_y_vuelta_y_archivo_danado() {
        let dir = std::env::temp_dir().join(format!("wegestor-estado-{}", std::process::id()));
        let ruta = dir.join("estado.json");
        assert_eq!(Estado::cargar(&ruta), (Estado::default(), None));
        let estado = Estado {
            reproduccion: Some(Reproduccion {
                nombre: "A".into(),
                origen: Origen::Propia,
                pantalla: Some(1),
                posicion: Posicion {
                    actual: Some("7".into()),
                    historial: vec!["6".into()],
                },
            }),
            respaldo: Some(vec![Escritorio {
                id: 500,
                pantalla: 0,
                plugin: "p".into(),
                fuente: "file:$HOME/x+scene".into(),
                workshop_id: "1".into(),
                aleatorio: true,
            }]),
        };
        estado.guardar(&ruta).unwrap();
        assert_eq!(Estado::cargar(&ruta), (estado, None));
        std::fs::write(&ruta, "{").unwrap();
        let (vacio, aviso) = Estado::cargar(&ruta);
        assert_eq!(vacio, Estado::default());
        assert!(aviso.is_some());
        std::fs::remove_dir_all(dir).unwrap();
    }
}
