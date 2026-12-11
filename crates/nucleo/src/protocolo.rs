//! Mensajes entre la CLI o la ventana y el rotador: un objeto JSON por línea en un socket Unix.

use serde::{Deserialize, Serialize};

use crate::propias::Origen;
use crate::we::Orden;
use crate::{Error, Resultado};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "accion", rename_all = "snake_case")]
pub enum Peticion {
    Estado,
    Poner {
        fondo: String,
        #[serde(default)]
        pantalla: Option<i32>,
    },
    /// Ajustes de pantalla (encaje, FPS, audio, extender); lo que no se indica no cambia.
    Ajustar {
        #[serde(default)]
        pantalla: Option<i32>,
        cambio: crate::estado::CambioPantalla,
    },
    /// Cambia quién pinta el fondo: el plugin de Wallpaper Engine o el renderizador de Wallux.
    Motor {
        #[serde(default)]
        pantalla: Option<i32>,
        motor: crate::estado::Motor,
    },
    Reproducir {
        playlist: String,
        #[serde(default)]
        origen: Option<Origen>,
        #[serde(default)]
        pantalla: Option<i32>,
    },
    Siguiente,
    Anterior,
    IrA {
        fondo: String,
    },
    Detener,
    Restaurar,
    /// Releer playlists y biblioteca (tras editarlas en la ventana).
    Recargar,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Mensaje {
    pub id: u64,
    #[serde(flatten)]
    pub peticion: Peticion,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FondoActual {
    pub id: String,
    pub titulo: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InfoReproduccion {
    pub nombre: String,
    pub origen: Origen,
    pub pantalla: Option<i32>,
    pub lugar: usize,
    pub total: usize,
    pub faltan: usize,
    pub intervalo_min: u32,
    pub orden: Orden,
    pub segundos_restantes: u64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct EstadoRotador {
    pub fondo: Option<FondoActual>,
    pub reproduccion: Option<InfoReproduccion>,
    /// Las demás playlists en marcha, si cada pantalla tiene la suya.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub otras: Vec<InfoReproduccion>,
    pub hay_respaldo: bool,
}

impl EstadoRotador {
    /// Todas las playlists en marcha.
    pub fn reproducciones(&self) -> impl Iterator<Item = &InfoReproduccion> {
        self.reproduccion.iter().chain(&self.otras)
    }

    pub fn suena(&self, nombre: &str, origen: Origen) -> bool {
        self.reproducciones()
            .any(|r| r.nombre == nombre && r.origen == origen)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Respuesta {
    pub id: u64,
    pub ok: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub datos: Option<EstadoRotador>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    /// El error es del usuario (dato mal puesto) y no del sistema.
    #[serde(default)]
    pub de_usuario: bool,
}

impl Respuesta {
    pub fn desde(id: u64, resultado: Resultado<EstadoRotador>) -> Self {
        match resultado {
            Ok(datos) => Self {
                id,
                ok: true,
                datos: Some(datos),
                error: None,
                de_usuario: false,
            },
            Err(e) => Self {
                id,
                ok: false,
                datos: None,
                de_usuario: matches!(e, Error::Usuario(_)),
                error: Some(e.texto().to_owned()),
            },
        }
    }

    pub fn resultado(self) -> Resultado<EstadoRotador> {
        if self.ok {
            return self
                .datos
                .ok_or_else(|| Error::sistema("respuesta del rotador sin datos"));
        }
        let texto = self.error.unwrap_or_else(|| "error desconocido".to_owned());
        Err(if self.de_usuario {
            Error::Usuario(texto)
        } else {
            Error::Sistema(texto)
        })
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn mensajes_en_json_plano() {
        let m: Mensaje = serde_json::from_str(
            r#"{"id":3,"accion":"reproducir","playlist":"A","origen":"propia"}"#,
        )
        .unwrap();
        assert_eq!(
            m.peticion,
            Peticion::Reproducir {
                playlist: "A".into(),
                origen: Some(Origen::Propia),
                pantalla: None
            }
        );
        let texto = serde_json::to_string(&Mensaje {
            id: 1,
            peticion: Peticion::IrA { fondo: "9".into() },
        })
        .unwrap();
        assert_eq!(texto, r#"{"id":1,"accion":"ir_a","fondo":"9"}"#);
        assert!(serde_json::from_str::<Mensaje>(r#"{"id":1,"accion":"borrar_todo"}"#).is_err());
    }

    #[test]
    fn respuesta_conserva_el_tipo_de_error() {
        let r = Respuesta::desde(4, Err(Error::usuario("mal")));
        let vuelta: Respuesta = serde_json::from_str(&serde_json::to_string(&r).unwrap()).unwrap();
        assert_eq!(vuelta.resultado(), Err(Error::usuario("mal")));
        let ok = Respuesta::desde(5, Ok(EstadoRotador::default()));
        assert_eq!(ok.resultado(), Ok(EstadoRotador::default()));
    }
}
