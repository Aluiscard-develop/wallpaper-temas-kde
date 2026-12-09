//! Desinstalar fondos. Los del Workshop los borra Steam al desuscribirse (si solo se borrara la
//! carpeta, Steam la volvería a descargar), así que mientras tanto se ocultan; los proyectos
//! propios se mandan a la papelera. Los que trae Wallpaper Engine solo se ocultan.

use std::collections::BTreeSet;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::rutas::Rutas;
use crate::we::{Biblioteca, Fondo};
use crate::{Error, Resultado, escribir_atomico};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Procedencia {
    Workshop,
    Propio,
    /// Viene con Wallpaper Engine (`defaultprojects`).
    Incluido,
}

/// De dónde viene un fondo, según la carpeta en la que está.
pub fn procedencia(rutas: &Rutas, fondo: &Fondo) -> Procedencia {
    let carpetas = rutas.carpetas_de_fondos();
    match carpetas
        .iter()
        .position(|c| fondo.carpeta.parent() == Some(c.as_path()))
    {
        Some(0) => Procedencia::Workshop,
        // Los agregados con Wallux (3) son tan tuyos como los de `myprojects`.
        Some(1 | 3) => Procedencia::Propio,
        _ => Procedencia::Incluido,
    }
}

/// Fondos ocultos: del Workshop a la espera de que Steam los borre, o incluidos con Wallpaper
/// Engine que no quieres ver.
#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Ocultos {
    #[serde(default)]
    pub ocultos: BTreeSet<String>,
}

impl Ocultos {
    /// Lee la lista; si el archivo no existe, está vacía.
    pub fn leer(ruta: &Path) -> Resultado<Self> {
        match std::fs::read_to_string(ruta) {
            Ok(texto) => toml::from_str(&texto)
                .map_err(|e| Error::usuario(format!("{} no es válido: {e}", ruta.display()))),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(Error::io(ruta, &e)),
        }
    }

    pub fn guardar(&self, ruta: &Path) -> Resultado<()> {
        let texto = toml::to_string_pretty(self)
            .map_err(|e| Error::sistema(format!("no se pudo escribir la lista de ocultos: {e}")))?;
        escribir_atomico(ruta, texto.as_bytes())
    }

    /// Quita los que ya no están instalados (Steam ya los borró). Dice si cambió algo.
    pub fn podar(&mut self, instalados: &Biblioteca) -> bool {
        let antes = self.ocultos.len();
        self.ocultos.retain(|id| instalados.por_id(id).is_some());
        antes != self.ocultos.len()
    }
}

/// La biblioteca sin los fondos ocultos. De paso olvida los que Steam ya borró.
pub fn biblioteca_visible(rutas: &Rutas) -> Biblioteca {
    let completa = Biblioteca::leer(&rutas.carpetas_de_fondos());
    let Ok(mut ocultos) = Ocultos::leer(&rutas.ocultos()) else {
        return completa;
    };
    if ocultos.ocultos.is_empty() {
        return completa;
    }
    if ocultos.podar(&completa) {
        let _ = ocultos.guardar(&rutas.ocultos());
    }
    completa.sin(&ocultos.ocultos)
}

#[cfg(test)]
mod pruebas {
    use std::path::PathBuf;

    use super::*;
    use crate::we::Tipo;

    fn rutas(raiz: &Path) -> Rutas {
        Rutas {
            steam: raiz.join("steam"),
            config: raiz.join("config"),
            estado: raiz.join("estado"),
            cache: raiz.join("cache"),
            datos: raiz.join("datos"),
            runtime: raiz.join("run"),
            config_usuario: raiz.join("xdg"),
        }
    }

    fn fondo(carpeta: PathBuf) -> Fondo {
        Fondo {
            id: carpeta.file_name().unwrap().to_string_lossy().into_owned(),
            titulo: "x".into(),
            tipo: Tipo::Scene,
            carpeta,
            archivo: "scene.json".into(),
            vista_previa: None,
            etiquetas: Vec::new(),
        }
    }

    #[test]
    fn procedencia_por_carpeta() {
        let r = rutas(Path::new("/r"));
        let [workshop, propios, incluidos, agregados]: [PathBuf; 4] =
            r.carpetas_de_fondos().try_into().unwrap();
        assert_eq!(
            procedencia(&r, &fondo(workshop.join("123"))),
            Procedencia::Workshop
        );
        assert_eq!(
            procedencia(&r, &fondo(propios.join("mio"))),
            Procedencia::Propio
        );
        assert_eq!(
            procedencia(&r, &fondo(agregados.join("wallux-x"))),
            Procedencia::Propio
        );
        assert_eq!(
            procedencia(&r, &fondo(incluidos.join("x"))),
            Procedencia::Incluido
        );
    }

    #[test]
    fn ocultos_se_guardan_y_se_podan() {
        let dir = std::env::temp_dir().join(format!("wallux-ocultos-{}", std::process::id()));
        let ruta = dir.join("ocultos.toml");
        assert_eq!(Ocultos::leer(&ruta).unwrap(), Ocultos::default());
        let mut o = Ocultos::default();
        o.ocultos.insert("1".into());
        o.ocultos.insert("2".into());
        o.guardar(&ruta).unwrap();
        let mut leido = Ocultos::leer(&ruta).unwrap();
        assert_eq!(leido, o);

        let biblioteca = Biblioteca::nueva(vec![fondo(PathBuf::from("/w/1"))]);
        assert!(leido.podar(&biblioteca));
        assert_eq!(leido.ocultos.iter().collect::<Vec<_>>(), ["1"]);
        assert!(!leido.podar(&biblioteca));
        assert_eq!(biblioteca.sin(&leido.ocultos).len(), 0);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
