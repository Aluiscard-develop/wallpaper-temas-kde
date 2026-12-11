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
    /// Ajustes de la pantalla; `None` en respaldos de antes de que existieran (no se restauran).
    #[serde(default)]
    pub ajustes: Option<AjustesPantalla>,
    /// Tamaño lógico de la pantalla según Plasma. Solo informativo: no se guarda en el respaldo.
    #[serde(default, skip_serializing)]
    pub tamano: Option<(i32, i32)>,
    /// Esquina superior izquierda de la pantalla en el escritorio global (para situar el ratón).
    /// Solo informativa, como `tamano`.
    #[serde(default, skip_serializing)]
    pub posicion: Option<(i32, i32)>,
}

/// Quién pinta el fondo de una pantalla: el plugin de Wallpaper Engine para KDE o el
/// renderizador propio de Wallux (ADR 0003).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Motor {
    Plugin,
    Wallux,
}

impl Motor {
    pub const TODOS: [Motor; 2] = [Motor::Plugin, Motor::Wallux];

    pub fn clave(self) -> &'static str {
        match self {
            Motor::Plugin => "plugin",
            Motor::Wallux => "wallux",
        }
    }

    pub fn nombre(self) -> &'static str {
        match self {
            Motor::Plugin => "plugin de Wallpaper Engine",
            Motor::Wallux => "renderizador de Wallux",
        }
    }

    pub fn desde_clave(texto: &str) -> Option<Self> {
        Motor::TODOS
            .into_iter()
            .find(|m| m.clave().eq_ignore_ascii_case(texto))
    }
}

/// Cómo encaja el fondo en la pantalla (`DisplayMode` del plugin: 0, 1, 2).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Encaje {
    /// Entero, con bandas si la proporción no coincide.
    #[default]
    Ajustar,
    /// Llena la pantalla recortando lo que sobra.
    Recortar,
    /// Llena la pantalla deformando.
    Estirar,
}

impl Encaje {
    pub const TODOS: [Encaje; 3] = [Encaje::Ajustar, Encaje::Recortar, Encaje::Estirar];

    pub fn modo(self) -> i64 {
        match self {
            Encaje::Ajustar => 0,
            Encaje::Recortar => 1,
            Encaje::Estirar => 2,
        }
    }

    pub fn desde_modo(modo: i64) -> Self {
        match modo {
            1 => Encaje::Recortar,
            2 => Encaje::Estirar,
            _ => Encaje::Ajustar,
        }
    }

    pub fn nombre(self) -> &'static str {
        match self {
            Encaje::Ajustar => "Ajustar",
            Encaje::Recortar => "Rellenar (recorta)",
            Encaje::Estirar => "Estirar",
        }
    }

    pub fn desde_clave(texto: &str) -> Option<Self> {
        match texto.to_lowercase().as_str() {
            "ajustar" => Some(Encaje::Ajustar),
            "recortar" | "rellenar" => Some(Encaje::Recortar),
            "estirar" => Some(Encaje::Estirar),
            _ => None,
        }
    }
}

/// Lo que se ajusta por pantalla, con los mismos límites que la configuración del plugin.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct AjustesPantalla {
    pub encaje: Encaje,
    pub fps: u32,
    pub silencio: bool,
    pub volumen: u32,
    /// Un mismo fondo a lo ancho de todas las pantallas (`SpanScreens`).
    pub extender: bool,
    /// Fondo quieto: no se anima ni suena (`Pausado`).
    #[serde(default)]
    pub pausa: bool,
}

impl Default for AjustesPantalla {
    /// Los valores por defecto del plugin.
    fn default() -> Self {
        Self {
            encaje: Encaje::Ajustar,
            fps: 15,
            silencio: true,
            volumen: 100,
            extender: false,
            pausa: false,
        }
    }
}

pub const FPS: std::ops::RangeInclusive<u32> = 5..=60;
pub const VOLUMEN: std::ops::RangeInclusive<u32> = 0..=100;

/// Cambio parcial: lo que es `None` se deja como está en cada pantalla.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CambioPantalla {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub encaje: Option<Encaje>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fps: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub silencio: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub volumen: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub extender: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pausa: Option<bool>,
}

impl CambioPantalla {
    pub fn vacio(&self) -> bool {
        *self == Self::default()
    }

    pub fn validar(&self) -> Resultado<()> {
        if let Some(fps) = self.fps
            && !FPS.contains(&fps)
        {
            return Err(Error::usuario(format!(
                "los FPS van de {} a {}",
                FPS.start(),
                FPS.end()
            )));
        }
        if let Some(v) = self.volumen
            && !VOLUMEN.contains(&v)
        {
            return Err(Error::usuario("el volumen va de 0 a 100"));
        }
        Ok(())
    }

    /// Los ajustes resultantes de aplicar el cambio sobre los actuales.
    pub fn sobre(&self, actuales: AjustesPantalla) -> AjustesPantalla {
        AjustesPantalla {
            encaje: self.encaje.unwrap_or(actuales.encaje),
            fps: self.fps.unwrap_or(actuales.fps),
            silencio: self.silencio.unwrap_or(actuales.silencio),
            volumen: self.volumen.unwrap_or(actuales.volumen),
            extender: self.extender.unwrap_or(actuales.extender),
            pausa: self.pausa.unwrap_or(actuales.pausa),
        }
    }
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
    /// Las demás playlists en marcha, si cada pantalla tiene la suya.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub otras: Vec<Reproduccion>,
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
    fn cambio_de_pantalla_parcial_y_limites() {
        let cambio = CambioPantalla {
            fps: Some(30),
            encaje: Some(Encaje::Recortar),
            ..CambioPantalla::default()
        };
        let r = cambio.sobre(AjustesPantalla::default());
        assert_eq!((r.fps, r.encaje, r.volumen), (30, Encaje::Recortar, 100));
        assert!(cambio.validar().is_ok());
        let malo = CambioPantalla {
            fps: Some(4),
            ..CambioPantalla::default()
        };
        assert!(malo.validar().is_err());
        let malo = CambioPantalla {
            volumen: Some(101),
            ..CambioPantalla::default()
        };
        assert!(malo.validar().is_err());
        assert!(CambioPantalla::default().vacio());
        for e in Encaje::TODOS {
            assert_eq!(Encaje::desde_modo(e.modo()), e);
        }
        assert_eq!(Encaje::desde_clave("Rellenar"), Some(Encaje::Recortar));
    }

    #[test]
    fn un_respaldo_antiguo_sin_ajustes_se_sigue_leyendo() {
        let viejo = r#"{"id":1,"pantalla":0,"plugin":"p","fuente":"f","workshop_id":"1","aleatorio":false}"#;
        let e: Escritorio = serde_json::from_str(viejo).unwrap();
        assert_eq!(e.ajustes, None);
    }

    #[test]
    fn ida_y_vuelta_y_archivo_danado() {
        let dir = std::env::temp_dir().join(format!("wallux-estado-{}", std::process::id()));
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
            otras: Vec::new(),
            respaldo: Some(vec![Escritorio {
                id: 500,
                pantalla: 0,
                plugin: "p".into(),
                fuente: "file:$HOME/x+scene".into(),
                workshop_id: "1".into(),
                aleatorio: true,
                ajustes: Some(AjustesPantalla::default()),
                tamano: None,
                posicion: None,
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
