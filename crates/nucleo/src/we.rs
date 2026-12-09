//! Datos de Wallpaper Engine: playlists de `config.json` y fondos de `project.json`.
//! Solo lectura: nunca se escribe en estos archivos.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::{Error, Resultado};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Tipo {
    Scene,
    Video,
    Web,
}

impl Tipo {
    pub const TODOS: [Tipo; 3] = [Tipo::Scene, Tipo::Video, Tipo::Web];

    /// Como lo escribe el plugin en `WallpaperSource` (`…+scene`).
    pub fn clave(self) -> &'static str {
        match self {
            Tipo::Scene => "scene",
            Tipo::Video => "video",
            Tipo::Web => "web",
        }
    }

    pub fn nombre(self) -> &'static str {
        match self {
            Tipo::Scene => "Escena",
            Tipo::Video => "Vídeo",
            Tipo::Web => "Web",
        }
    }

    pub fn desde_clave(texto: &str) -> Option<Tipo> {
        Tipo::TODOS
            .into_iter()
            .find(|t| t.clave().eq_ignore_ascii_case(texto))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fondo {
    /// Nombre de la carpeta: el id del Workshop, o el de un proyecto propio.
    pub id: String,
    pub titulo: String,
    pub tipo: Tipo,
    pub carpeta: PathBuf,
    pub archivo: String,
    pub vista_previa: Option<PathBuf>,
    pub etiquetas: Vec<String>,
}

impl Fondo {
    pub fn ruta_archivo(&self) -> PathBuf {
        self.carpeta.join(&self.archivo)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Orden {
    #[default]
    Aleatorio,
    Secuencial,
}

impl Orden {
    pub fn nombre(self) -> &'static str {
        match self {
            Orden::Aleatorio => "aleatorio",
            Orden::Secuencial => "secuencial",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Ajustes {
    pub intervalo_min: u32,
    pub orden: Orden,
}

impl Default for Ajustes {
    fn default() -> Self {
        Self {
            intervalo_min: 30,
            orden: Orden::Aleatorio,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlaylistWe {
    pub nombre: String,
    pub carpetas: Vec<PathBuf>,
    pub ajustes: Ajustes,
}

impl PlaylistWe {
    /// Ids en el orden de la playlist (nombre de cada carpeta).
    pub fn ids(&self) -> Vec<String> {
        self.carpetas
            .iter()
            .filter_map(|c| c.file_name())
            .map(|n| n.to_string_lossy().into_owned())
            .collect()
    }
}

/// Convierte una ruta guardada por Wallpaper Engine bajo Proton (`Z:/home/...`) a ruta de Linux.
/// `None` si apunta a otra unidad de Windows.
pub fn ruta_de_wallpaper_engine(item: &str) -> Option<PathBuf> {
    let texto = item.replace('\\', "/");
    if let Some(resto) = texto.strip_prefix("file:") {
        return Some(PathBuf::from(format!("/{}", resto.trim_start_matches('/'))));
    }
    let bytes = texto.as_bytes();
    if bytes.len() >= 2 && bytes[1] == b':' {
        if !bytes[0].eq_ignore_ascii_case(&b'z') {
            return None;
        }
        return Some(PathBuf::from(&texto[2..]));
    }
    Some(PathBuf::from(texto))
}

/// Construye un fondo desde el contenido de `project.json`; `None` si no se puede poner
/// (tipo `application`, sin archivo…).
/// Tipo deducido de la extensión del archivo principal, para los `project.json` sin `type`.
fn tipo_por_archivo(archivo: &str) -> Option<Tipo> {
    let extension = Path::new(archivo)
        .extension()?
        .to_str()?
        .to_ascii_lowercase();
    match extension.as_str() {
        "json" => Some(Tipo::Scene),
        "html" | "htm" => Some(Tipo::Web),
        "mp4" | "webm" | "mkv" | "mov" | "avi" | "m4v" => Some(Tipo::Video),
        _ => None,
    }
}

pub fn interpretar_proyecto(carpeta: &Path, datos: &Value) -> Option<Fondo> {
    let archivo = datos.get("file")?.as_str().filter(|a| !a.is_empty())?;
    let tipo = match datos.get("type").and_then(Value::as_str) {
        Some(clave) => Tipo::desde_clave(clave)?,
        // Algunos de los que trae Wallpaper Engine (Audiophile, Techno) no dicen su tipo.
        None => tipo_por_archivo(archivo)?,
    };
    let id = carpeta.file_name()?.to_string_lossy().into_owned();
    let titulo = datos
        .get("title")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|t| !t.is_empty())
        .map_or_else(|| id.clone(), str::to_owned);
    let vista_previa = datos
        .get("preview")
        .and_then(Value::as_str)
        .filter(|p| !p.is_empty())
        .map(|p| carpeta.join(p));
    let mut etiquetas: Vec<String> = datos
        .get("tags")
        .and_then(Value::as_array)
        .map(|lista| {
            lista
                .iter()
                .filter_map(Value::as_str)
                .map(str::trim)
                .filter(|t| !t.is_empty())
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default();
    etiquetas.dedup();
    Some(Fondo {
        id,
        titulo,
        tipo,
        carpeta: carpeta.to_path_buf(),
        archivo: archivo.to_owned(),
        vista_previa,
        etiquetas,
    })
}

fn ajustes(datos: Option<&Value>) -> Ajustes {
    let Some(datos) = datos else {
        return Ajustes::default();
    };
    let intervalo_min = datos
        .get("delay")
        .and_then(Value::as_u64)
        .filter(|d| *d > 0)
        .and_then(|d| u32::try_from(d).ok())
        .unwrap_or(30);
    let orden = if datos.get("order").and_then(Value::as_str) == Some("random") {
        Orden::Aleatorio
    } else {
        Orden::Secuencial
    };
    Ajustes {
        intervalo_min,
        orden,
    }
}

/// Playlists de todos los usuarios de Wallpaper Engine, sin repetir nombres.
pub fn interpretar_config(datos: &Value) -> Resultado<Vec<PlaylistWe>> {
    let usuarios = datos.as_object().ok_or_else(|| {
        Error::usuario("el config.json de Wallpaper Engine no tiene el formato esperado")
    })?;
    let mut playlists: Vec<PlaylistWe> = Vec::new();
    for usuario in usuarios.values() {
        let Some(lista) = usuario
            .get("general")
            .and_then(|g| g.get("playlists"))
            .and_then(Value::as_array)
        else {
            continue;
        };
        for cruda in lista {
            let Some(nombre) = cruda.get("name").and_then(Value::as_str) else {
                continue;
            };
            if playlists.iter().any(|p| p.nombre == nombre) {
                continue;
            }
            let mut carpetas: Vec<PathBuf> = Vec::new();
            for item in cruda
                .get("items")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
            {
                if let Some(carpeta) = ruta_de_wallpaper_engine(item)
                    .as_deref()
                    .and_then(Path::parent)
                    .map(Path::to_path_buf)
                    && !carpetas.contains(&carpeta)
                {
                    carpetas.push(carpeta);
                }
            }
            playlists.push(PlaylistWe {
                nombre: nombre.to_owned(),
                carpetas,
                ajustes: ajustes(cruda.get("settings")),
            });
        }
    }
    Ok(playlists)
}

fn leer_json(ruta: &Path) -> Resultado<Value> {
    let texto = std::fs::read_to_string(ruta).map_err(|e| Error::io(ruta, &e))?;
    let texto = texto.strip_prefix('\u{feff}').unwrap_or(&texto);
    serde_json::from_str(texto)
        .map_err(|e| Error::usuario(format!("{} no es JSON válido: {e}", ruta.display())))
}

pub fn leer_playlists(config_we: &Path) -> Resultado<Vec<PlaylistWe>> {
    if !config_we.is_file() {
        return Err(Error::usuario(format!(
            "no encuentro {}. ¿Está instalado Wallpaper Engine en Steam? \
             Wallux lo busca en las bibliotecas de Steam (también Flatpak y Snap); si está en \
             otro sitio, indica la carpeta con WALLUX_STEAM o en ~/.config/wallux/config.toml.",
            config_we.display()
        )));
    }
    interpretar_config(&leer_json(config_we)?)
}

pub fn leer_fondo(carpeta: &Path) -> Option<Fondo> {
    let datos = leer_json(&carpeta.join("project.json")).ok()?;
    interpretar_proyecto(carpeta, &datos)
}

/// Todos los fondos instalados, ordenados por título.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Biblioteca {
    fondos: Vec<Fondo>,
    indice: HashMap<String, usize>,
}

impl Biblioteca {
    pub fn nueva(mut fondos: Vec<Fondo>) -> Self {
        fondos.sort_by_cached_key(|f| (f.titulo.to_lowercase(), f.id.clone()));
        let mut indice = HashMap::with_capacity(fondos.len());
        fondos.retain(|f| {
            let nuevo = !indice.contains_key(&f.id);
            if nuevo {
                indice.insert(f.id.clone(), 0);
            }
            nuevo
        });
        for (i, f) in fondos.iter().enumerate() {
            indice.insert(f.id.clone(), i);
        }
        Self { fondos, indice }
    }

    /// Lee cada subcarpeta de `carpetas` que tenga un `project.json` utilizable.
    pub fn leer(carpetas: &[PathBuf]) -> Self {
        let mut fondos = Vec::new();
        for carpeta in carpetas {
            let Ok(entradas) = std::fs::read_dir(carpeta) else {
                continue;
            };
            for entrada in entradas.flatten() {
                if let Some(fondo) = leer_fondo(&entrada.path()) {
                    fondos.push(fondo);
                }
            }
        }
        Self::nueva(fondos)
    }

    /// La misma biblioteca sin los fondos indicados.
    #[must_use]
    pub fn sin(self, quitar: &std::collections::BTreeSet<String>) -> Self {
        let mut fondos = self.fondos;
        fondos.retain(|f| !quitar.contains(&f.id));
        Self::nueva(fondos)
    }

    pub fn fondos(&self) -> &[Fondo] {
        &self.fondos
    }

    pub fn len(&self) -> usize {
        self.fondos.len()
    }

    pub fn is_empty(&self) -> bool {
        self.fondos.is_empty()
    }

    pub fn por_id(&self, id: &str) -> Option<&Fondo> {
        self.indice.get(id).map(|&i| &self.fondos[i])
    }

    /// Separa los ids en fondos instalados y los que faltan, manteniendo el orden.
    pub fn resolver<'a>(&self, ids: &'a [String]) -> (Vec<&Fondo>, Vec<&'a str>) {
        let mut hay = Vec::new();
        let mut faltan = Vec::new();
        for id in ids {
            match self.por_id(id) {
                Some(f) => hay.push(f),
                None => faltan.push(id.as_str()),
            }
        }
        (hay, faltan)
    }

    /// Etiquetas presentes y cuántos fondos tienen cada una, de más a menos usadas.
    pub fn etiquetas(&self) -> Vec<(String, usize)> {
        let mut cuenta: HashMap<&str, usize> = HashMap::new();
        for etiqueta in self.fondos.iter().flat_map(|f| &f.etiquetas) {
            *cuenta.entry(etiqueta).or_default() += 1;
        }
        let mut lista: Vec<(String, usize)> =
            cuenta.into_iter().map(|(e, n)| (e.to_owned(), n)).collect();
        lista.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        lista
    }
}

#[cfg(test)]
mod pruebas_tipo {
    use super::*;

    #[test]
    fn sin_type_se_deduce_por_el_archivo() {
        let tipo = |archivo: &str| {
            interpretar_proyecto(Path::new("/w/a"), &serde_json::json!({"file": archivo}))
                .map(|f| f.tipo)
        };
        assert_eq!(tipo("audiophile.json"), Some(Tipo::Scene));
        assert_eq!(tipo("index.HTML"), Some(Tipo::Web));
        assert_eq!(tipo("clip.webm"), Some(Tipo::Video));
        assert_eq!(tipo("programa.exe"), None);
        let raro = serde_json::json!({"file": "a.json", "type": "application"});
        assert!(interpretar_proyecto(Path::new("/w/a"), &raro).is_none());
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use proptest::prelude::*;
    use serde_json::json;

    #[test]
    fn rutas_de_proton() {
        let casos = [
            ("Z:/home/u/a/scene.pkg", Some("/home/u/a/scene.pkg")),
            ("z:\\home\\u\\a b\\v.mp4", Some("/home/u/a b/v.mp4")),
            ("file:///home/u/x/index.html", Some("/home/u/x/index.html")),
            ("/home/u/y/scene.pkg", Some("/home/u/y/scene.pkg")),
            ("C:/Program Files/x/scene.pkg", None),
        ];
        for (entrada, esperado) in casos {
            assert_eq!(
                ruta_de_wallpaper_engine(entrada),
                esperado.map(PathBuf::from)
            );
        }
    }

    proptest! {
        #[test]
        fn una_ruta_z_siempre_es_absoluta(resto in "[a-zA-Z0-9 _./-]{0,40}") {
            let ruta = ruta_de_wallpaper_engine(&format!("Z:/{resto}")).unwrap();
            prop_assert!(ruta.is_absolute());
        }
    }

    #[test]
    fn proyecto_normaliza_tipo_y_rechaza_incompletos() {
        let carpeta = Path::new("/w/42");
        let fondo = interpretar_proyecto(
            carpeta,
            &json!({"type": "Video", "file": "v.mp4", "preview": "p.gif",
                    "tags": ["Anime", "Anime", " "]}),
        )
        .unwrap();
        assert_eq!(fondo.tipo, Tipo::Video);
        assert_eq!(fondo.titulo, "42");
        assert_eq!(fondo.vista_previa, Some(PathBuf::from("/w/42/p.gif")));
        assert_eq!(fondo.etiquetas, ["Anime"]);
        assert!(
            interpretar_proyecto(carpeta, &json!({"type": "application", "file": "x"})).is_none()
        );
        assert!(interpretar_proyecto(carpeta, &json!({"type": "scene"})).is_none());
        assert!(interpretar_proyecto(carpeta, &json!([])).is_none());
    }

    #[test]
    fn config_une_usuarios_sin_duplicar() {
        let datos = json!({
            "u1": {"general": {"playlists": [{"name": "A",
                "items": ["Z:/w/1/scene.pkg", "Z:/w/1/otro.pkg", "C:/x/y.pkg", 5],
                "settings": {"delay": 15, "order": "sequential"}}]}},
            "u2": {"general": {"playlists": [{"name": "A", "items": []}, {"name": "B"}]}},
            "?installdirectory": "Z:/x"
        });
        let playlists = interpretar_config(&datos).unwrap();
        assert_eq!(
            playlists
                .iter()
                .map(|p| p.nombre.as_str())
                .collect::<Vec<_>>(),
            ["A", "B"]
        );
        assert_eq!(playlists[0].carpetas, [PathBuf::from("/w/1")]);
        assert_eq!(playlists[0].ids(), ["1"]);
        assert_eq!(
            playlists[0].ajustes,
            Ajustes {
                intervalo_min: 15,
                orden: Orden::Secuencial
            }
        );
        assert_eq!(playlists[1].ajustes, Ajustes::default());
        assert!(interpretar_config(&json!([])).is_err());
    }

    fn fondo(id: &str, titulo: &str, etiquetas: &[&str]) -> Fondo {
        Fondo {
            id: id.into(),
            titulo: titulo.into(),
            tipo: Tipo::Scene,
            carpeta: PathBuf::from(format!("/w/{id}")),
            archivo: "scene.json".into(),
            vista_previa: None,
            etiquetas: etiquetas.iter().map(|&e| e.to_owned()).collect(),
        }
    }

    #[test]
    fn biblioteca_ordena_indexa_y_cuenta_etiquetas() {
        let b = Biblioteca::nueva(vec![
            fondo("2", "beta", &["Anime"]),
            fondo("1", "Alfa", &["Anime", "Game"]),
            fondo("2", "duplicado", &[]),
        ]);
        assert_eq!(
            b.fondos().iter().map(|f| f.id.as_str()).collect::<Vec<_>>(),
            ["1", "2"]
        );
        assert_eq!(b.por_id("2").unwrap().titulo, "beta");
        assert_eq!(
            b.etiquetas(),
            [("Anime".to_owned(), 2), ("Game".to_owned(), 1)]
        );
        let ids = vec!["2".to_owned(), "9".to_owned()];
        let (hay, faltan) = b.resolver(&ids);
        assert_eq!(hay.len(), 1);
        assert_eq!(faltan, ["9"]);
    }
}
