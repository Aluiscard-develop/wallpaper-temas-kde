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
    /// Propiedades de usuario cambiadas por la persona: pisan las de `project.json`.
    propias: serde_json::Map<String, serde_json::Value>,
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
            propias: serde_json::Map::new(),
        })
    }

    /// Valores de propiedades de usuario que pisan los de `project.json`.
    #[must_use]
    pub fn con_propiedades(mut self, propias: serde_json::Map<String, serde_json::Value>) -> Self {
        self.propias = propias;
        self
    }

    pub fn propias(&self) -> &serde_json::Map<String, serde_json::Value> {
        &self.propias
    }

    /// Para pruebas o paquetes ya cargados.
    pub fn desde_paquete(paquete: Paquete, carpeta: &Path) -> Self {
        Self {
            paquete: Some(paquete),
            carpeta: carpeta.to_path_buf(),
            assets: None,
            propias: serde_json::Map::new(),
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
        let texto = texto.trim_start_matches('\u{feff}');
        serde_json::from_str(texto)
            .or_else(|e| serde_json::from_str(&sin_comas_de_mas(texto)).map_err(|_| e))
            .map_err(|e| Error::formato(format!("{nombre}: {e}")))
    }
}

/// Quita las comas antes de `]` o `}` y las líneas comentadas: Wallpaper Engine las acepta.
fn sin_comas_de_mas(texto: &str) -> String {
    let texto: String = texto
        .lines()
        .filter(|l| !l.trim_start().starts_with("//"))
        .fold(String::new(), |t, l| t + l + "\n");
    let mut salida = String::with_capacity(texto.len());
    let (mut en_cadena, mut escapado) = (false, false);
    for (i, c) in texto.char_indices() {
        if en_cadena {
            (en_cadena, escapado) = (escapado || c != '"', !escapado && c == '\\');
        } else if c == '"' {
            en_cadena = true;
        } else if c == ',' && texto[i + 1..].trim_start().starts_with([']', '}']) {
            continue;
        }
        salida.push(c);
    }
    salida
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use crate::pkg::construir;

    #[test]
    fn perdona_las_comas_de_mas() {
        let v: serde_json::Value =
            serde_json::from_str(&sin_comas_de_mas(r#"{"a": [1, 2,], "b": "\\",}"#)).unwrap();
        assert_eq!(v, serde_json::json!({"a": [1, 2], "b": "\\"}));
    }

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
