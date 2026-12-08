use std::path::{Path, PathBuf};

/// Dónde está cada cosa. Se construye una vez desde el entorno; las pruebas la construyen a mano.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rutas {
    pub steam: PathBuf,
    pub config: PathBuf,
    pub estado: PathBuf,
    pub cache: PathBuf,
    pub runtime: PathBuf,
    /// `~/.config`, donde viven los archivos de Plasma y del plugin.
    pub config_usuario: PathBuf,
}

fn var(nombre: &str) -> Option<PathBuf> {
    std::env::var_os(nombre)
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
}

/// Expande `~/` al principio de una ruta.
pub fn expandir(ruta: &str, home: &Path) -> PathBuf {
    match ruta.strip_prefix("~/") {
        Some(resto) => home.join(resto),
        None if ruta == "~" => home.to_path_buf(),
        None => PathBuf::from(ruta),
    }
}

impl Rutas {
    pub fn desde_entorno() -> Self {
        let home = var("HOME").unwrap_or_else(|| PathBuf::from("/"));
        let config_usuario = var("XDG_CONFIG_HOME").unwrap_or_else(|| home.join(".config"));
        let estado = var("XDG_STATE_HOME").unwrap_or_else(|| home.join(".local/state"));
        let cache = var("XDG_CACHE_HOME").unwrap_or_else(|| home.join(".cache"));
        let runtime = var("XDG_RUNTIME_DIR").unwrap_or_else(std::env::temp_dir);
        let config = config_usuario.join("wegestor");
        let steam = var("WEGESTOR_STEAM")
            .or_else(|| steam_de_config(&config.join("config.toml"), &home))
            .unwrap_or_else(|| home.join(".local/share/Steam"));
        Self {
            steam,
            config,
            estado: estado.join("wegestor"),
            cache: cache.join("wegestor"),
            runtime,
            config_usuario,
        }
    }

    pub fn wallpaper_engine(&self) -> PathBuf {
        self.steam.join("steamapps/common/wallpaper_engine")
    }

    pub fn config_we(&self) -> PathBuf {
        self.wallpaper_engine().join("config.json")
    }

    /// Carpetas donde hay fondos: Workshop, proyectos propios y los de serie.
    pub fn carpetas_de_fondos(&self) -> Vec<PathBuf> {
        let we = self.wallpaper_engine();
        vec![
            self.steam.join("steamapps/workshop/content/431960"),
            we.join("projects/myprojects"),
            we.join("projects/defaultprojects"),
        ]
    }

    pub fn ocultos(&self) -> PathBuf {
        self.config.join("ocultos.toml")
    }

    pub fn playlists_propias(&self) -> PathBuf {
        self.config.join("playlists.toml")
    }

    pub fn archivo_estado(&self) -> PathBuf {
        self.estado.join("estado.json")
    }

    pub fn miniaturas(&self) -> PathBuf {
        self.cache.join("miniaturas")
    }

    pub fn socket(&self) -> PathBuf {
        self.runtime.join("wegestor.sock")
    }

    pub fn global_del_plugin(&self) -> PathBuf {
        self.config_usuario.join("wekde/global.json")
    }

    pub fn appletsrc(&self) -> PathBuf {
        self.config_usuario
            .join("plasma-org.kde.plasma.desktop-appletsrc")
    }
}

#[derive(serde::Deserialize)]
struct ConfigSteam {
    steam: Option<String>,
}

fn steam_de_config(archivo: &Path, home: &Path) -> Option<PathBuf> {
    let texto = std::fs::read_to_string(archivo).ok()?;
    let config: ConfigSteam = toml::from_str(&texto).ok()?;
    config.steam.map(|s| expandir(&s, home))
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn expande_la_carpeta_personal() {
        let home = Path::new("/home/u");
        assert_eq!(expandir("~/Steam", home), PathBuf::from("/home/u/Steam"));
        assert_eq!(expandir("~", home), PathBuf::from("/home/u"));
        assert_eq!(expandir("/opt/x", home), PathBuf::from("/opt/x"));
    }

    #[test]
    fn steam_desde_config_toml() {
        let dir = std::env::temp_dir().join(format!("wegestor-rutas-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let archivo = dir.join("config.toml");
        std::fs::write(&archivo, "steam = \"~/OtroSteam\"\n").unwrap();
        assert_eq!(
            steam_de_config(&archivo, Path::new("/h")),
            Some(PathBuf::from("/h/OtroSteam"))
        );
        std::fs::remove_dir_all(dir).unwrap();
    }
}
