//! Dónde instaló Steam Wallpaper Engine.
//!
//! Steam puede estar en `~/.local/share/Steam`, en `~/.steam`, como Flatpak o como Snap, y cada
//! juego puede vivir en otra biblioteca (otro disco) según `steamapps/libraryfolders.vdf`. El
//! Workshop de un juego se guarda en la misma biblioteca que el juego, así que basta con
//! encontrar esa biblioteca. Solo se leen archivos.

use std::path::{Path, PathBuf};

/// App id de Wallpaper Engine en Steam.
pub const APP_WE: &str = "431960";

/// Carpetas donde suele estar Steam, en orden de preferencia.
pub fn raices_probables(home: &Path) -> Vec<PathBuf> {
    [
        ".local/share/Steam",
        ".steam/steam",
        ".steam/root",
        ".var/app/com.valvesoftware.Steam/.local/share/Steam",
        ".var/app/com.valvesoftware.Steam/data/Steam",
        "snap/steam/common/.local/share/Steam",
    ]
    .iter()
    .map(|r| home.join(r))
    .collect()
}

fn tiene_we(biblioteca: &Path) -> bool {
    biblioteca
        .join("steamapps/common/wallpaper_engine")
        .is_dir()
}

/// La biblioteca de Steam que tiene Wallpaper Engine, o `None` si no aparece en ninguna.
pub fn buscar_biblioteca(home: &Path) -> Option<PathBuf> {
    let raices: Vec<PathBuf> = raices_probables(home)
        .into_iter()
        .filter(|r| r.is_dir())
        .collect();
    for raiz in &raices {
        if tiene_we(raiz) {
            return Some(raiz.clone());
        }
        let vdf = raiz.join("steamapps/libraryfolders.vdf");
        let Ok(texto) = std::fs::read_to_string(vdf) else {
            continue;
        };
        if let Some(b) = bibliotecas_con_app(&texto, APP_WE)
            .into_iter()
            .find(|b| tiene_we(b))
        {
            return Some(b);
        }
    }
    None
}

#[derive(Debug, PartialEq)]
enum Pieza {
    Texto(String),
    Abre,
    Cierra,
}

/// Trocea el formato `KeyValues` de Valve: cadenas entre comillas (con `\\` y `\"`) y llaves.
fn piezas(texto: &str) -> Vec<Pieza> {
    let mut salida = Vec::new();
    let mut letras = texto.chars();
    while let Some(c) = letras.next() {
        match c {
            '{' => salida.push(Pieza::Abre),
            '}' => salida.push(Pieza::Cierra),
            '"' => {
                let mut s = String::new();
                while let Some(c) = letras.next() {
                    match c {
                        '"' => break,
                        '\\' => match letras.next() {
                            Some('n') => s.push('\n'),
                            Some('t') => s.push('\t'),
                            Some(otro) => s.push(otro),
                            None => break,
                        },
                        otro => s.push(otro),
                    }
                }
                salida.push(Pieza::Texto(s));
            }
            _ => {}
        }
    }
    salida
}

/// Rutas de las bibliotecas de `libraryfolders.vdf` cuyo bloque `apps` incluye `app`.
pub fn bibliotecas_con_app(vdf: &str, app: &str) -> Vec<PathBuf> {
    // Estructura: "libraryfolders" { "0" { "path" "…" "apps" { "431960" "…" } } … }
    let mut encontradas = Vec::new();
    let mut ruta: Option<String> = None;
    let mut tiene_app = false;
    let mut pila: Vec<String> = Vec::new();
    let mut pendiente: Option<String> = None;
    for pieza in piezas(vdf) {
        match pieza {
            Pieza::Abre => {
                pila.push(pendiente.take().unwrap_or_default());
                if pila.len() == 2 {
                    ruta = None;
                    tiene_app = false;
                }
            }
            Pieza::Cierra => {
                if pila.len() == 2
                    && tiene_app
                    && let Some(r) = ruta.take()
                {
                    encontradas.push(PathBuf::from(r));
                }
                pila.pop();
                pendiente = None;
            }
            Pieza::Texto(t) => match pendiente.take() {
                None => pendiente = Some(t),
                Some(clave) => {
                    let en_apps = pila.len() == 3 && pila.last().is_some_and(|p| p == "apps");
                    if pila.len() == 2 && clave == "path" {
                        ruta = Some(t);
                    } else if en_apps && clave == app {
                        tiene_app = true;
                    }
                }
            },
        }
    }
    encontradas
}

#[cfg(test)]
mod pruebas {
    use super::*;

    const VDF: &str = r#"
"libraryfolders"
{
	"0"
	{
		"path"		"/home/u/.local/share/Steam"
		"label"		""
		"apps"
		{
			"228980"		"360524573"
		}
	}
	"1"
	{
		"path"		"/mnt/Juegos \"SSD\"/SteamLibrary"
		"apps"
		{
			"1245620"		"1"
			"431960"		"871263"
		}
	}
}
"#;

    #[test]
    fn encuentra_la_biblioteca_que_tiene_wallpaper_engine() {
        assert_eq!(
            bibliotecas_con_app(VDF, APP_WE),
            vec![PathBuf::from("/mnt/Juegos \"SSD\"/SteamLibrary")]
        );
        assert_eq!(bibliotecas_con_app(VDF, "999"), Vec::<PathBuf>::new());
        assert_eq!(
            bibliotecas_con_app("basura {{ \"", APP_WE),
            Vec::<PathBuf>::new()
        );
    }

    #[test]
    fn busca_en_otra_biblioteca_y_en_flatpak() {
        let home = std::env::temp_dir().join(format!("wallux-steam-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        assert_eq!(buscar_biblioteca(&home), None);

        // Steam en Flatpak con Wallpaper Engine en otro disco.
        let raiz = home.join(".var/app/com.valvesoftware.Steam/.local/share/Steam");
        let otra = home.join("disco/SteamLibrary");
        std::fs::create_dir_all(raiz.join("steamapps")).unwrap();
        std::fs::create_dir_all(otra.join("steamapps/common/wallpaper_engine")).unwrap();
        let vdf = format!(
            "\"libraryfolders\" {{ \"0\" {{ \"path\" \"{}\" \"apps\" {{ }} }} \
             \"1\" {{ \"path\" \"{}\" \"apps\" {{ \"431960\" \"1\" }} }} }}",
            raiz.display(),
            otra.display()
        );
        std::fs::write(raiz.join("steamapps/libraryfolders.vdf"), vdf).unwrap();
        assert_eq!(buscar_biblioteca(&home), Some(otra.clone()));

        // Si la raíz misma lo tiene, gana la raíz.
        std::fs::create_dir_all(raiz.join("steamapps/common/wallpaper_engine")).unwrap();
        assert_eq!(buscar_biblioteca(&home), Some(raiz));
        std::fs::remove_dir_all(home).unwrap();
    }
}
