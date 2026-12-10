//! Busca los archivos de una escena: primero en `scene.pkg`, luego sueltos en la carpeta del fondo
//! y por último en `assets/` de la instalación de Wallpaper Engine (shaders, materiales y texturas
//! comunes). Solo lectura.

use std::path::{Component, Path, PathBuf};

use crate::pkg::{Paquete, normalizar};
use crate::{Error, Resultado};

#[derive(Debug)]
pub struct Fuente {
    paquete: Option<Paquete>,
    carpeta: PathBuf,
    assets: Option<PathBuf>,
}

impl Fuente {
    /// `carpeta` es la del fondo; `assets`, la de WE si se conoce.
    pub fn abrir(carpeta: &Path, assets: Option<&Path>) -> Resultado<Self> {
        // Los fondos hechos de un GIF se llaman `gifscene.pkg`.
        let paquete = match ["scene.pkg", "gifscene.pkg"]
            .iter()
            .map(|n| carpeta.join(n))
            .find(|r| r.is_file())
        {
            Some(ruta) => Some(Paquete::leer(std::fs::read(ruta)?)?),
            None => None,
        };
        Ok(Self {
            paquete,
            carpeta: carpeta.to_path_buf(),
            assets: assets.map(Path::to_path_buf),
        })
    }

    /// Para pruebas o paquetes ya cargados.
    pub fn desde_paquete(paquete: Paquete, carpeta: &Path) -> Self {
        Self {
            paquete: Some(paquete),
            carpeta: carpeta.to_path_buf(),
            assets: None,
        }
    }

    pub fn leer(&self, nombre: &str) -> Resultado<Vec<u8>> {
        let nombre = normalizar(nombre);
        let relativa = Path::new(&nombre);
        if relativa
            .components()
            .any(|c| !matches!(c, Component::Normal(_)))
        {
            return Err(Error::Falta(format!("{nombre} (ruta no permitida)")));
        }
        if let Some(datos) = self.paquete.as_ref().and_then(|p| p.archivo(&nombre)) {
            return Ok(datos.to_vec());
        }
        for base in std::iter::once(&self.carpeta).chain(self.assets.as_ref()) {
            let ruta = base.join(relativa);
            if ruta.is_file() {
                return Ok(std::fs::read(ruta)?);
            }
        }
        Err(Error::Falta(nombre))
    }

    pub fn leer_json(&self, nombre: &str) -> Resultado<serde_json::Value> {
        let datos = self.leer(nombre)?;
        let texto = String::from_utf8_lossy(&datos);
        serde_json::from_str(texto.trim_start_matches('\u{feff}'))
            .map_err(|e| Error::formato(format!("{nombre}: {e}")))
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use crate::pkg::construir;

    #[test]
    fn busca_en_el_paquete_luego_en_la_carpeta_y_en_assets() {
        let raiz = std::env::temp_dir().join(format!("escena-fuente-{}", std::process::id()));
        let carpeta = raiz.join("fondo");
        let assets = raiz.join("assets");
        std::fs::create_dir_all(carpeta.join("materials")).unwrap();
        std::fs::create_dir_all(assets.join("shaders")).unwrap();
        std::fs::write(carpeta.join("materials/suelto.json"), "{\"a\":1}").unwrap();
        std::fs::write(assets.join("shaders/comun.frag"), "x").unwrap();
        std::fs::write(
            carpeta.join("scene.pkg"),
            construir(&[("scene.json", b"\xEF\xBB\xBF{\"b\":2}")]),
        )
        .unwrap();

        let f = Fuente::abrir(&carpeta, Some(&assets)).unwrap();
        assert_eq!(f.leer_json("scene.json").unwrap()["b"], 2);
        assert_eq!(f.leer_json("materials\\suelto.json").unwrap()["a"], 1);
        assert_eq!(f.leer("shaders/comun.frag").unwrap(), b"x");
        assert!(matches!(f.leer("nada.tex"), Err(Error::Falta(_))));
        assert!(f.leer("../assets/shaders/comun.frag").is_err());
        std::fs::remove_dir_all(raiz).unwrap();
    }
}
