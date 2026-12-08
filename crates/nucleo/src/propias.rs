//! Playlists propias (`playlists.toml`) y la vista unificada con las de Wallpaper Engine.

use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::we::{Ajustes, Orden, PlaylistWe};
use crate::{Error, Resultado, escribir_atomico};

pub const INTERVALO_MAXIMO: u32 = 1440;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlaylistPropia {
    pub nombre: String,
    pub intervalo_min: u32,
    pub orden: Orden,
    #[serde(default)]
    pub fondos: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Propias {
    #[serde(default, rename = "playlist")]
    pub playlists: Vec<PlaylistPropia>,
}

fn validar_intervalo(minutos: u32) -> Resultado<()> {
    if (1..=INTERVALO_MAXIMO).contains(&minutos) {
        Ok(())
    } else {
        Err(Error::usuario(format!(
            "el intervalo debe estar entre 1 y {INTERVALO_MAXIMO} minutos (es {minutos})"
        )))
    }
}

fn validar_nombre(nombre: &str) -> Resultado<String> {
    let limpio = nombre.trim();
    if limpio.is_empty() {
        return Err(Error::usuario("la playlist necesita un nombre"));
    }
    Ok(limpio.to_owned())
}

impl Propias {
    /// Si el archivo no existe, no hay playlists propias.
    pub fn leer(ruta: &Path) -> Resultado<Self> {
        let texto = match std::fs::read_to_string(ruta) {
            Ok(t) => t,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Self::default()),
            Err(e) => return Err(Error::io(ruta, &e)),
        };
        let propias: Self = toml::from_str(&texto)
            .map_err(|e| Error::usuario(format!("{}: {e}", ruta.display())))?;
        propias
            .validar()
            .map_err(|e| Error::usuario(format!("{}: {e}", ruta.display())))?;
        Ok(propias)
    }

    pub fn guardar(&self, ruta: &Path) -> Resultado<()> {
        self.validar()?;
        let texto = toml::to_string_pretty(self)
            .map_err(|e| Error::sistema(format!("no se pudo escribir el TOML: {e}")))?;
        escribir_atomico(ruta, texto.as_bytes())
    }

    pub fn validar(&self) -> Resultado<()> {
        for (i, p) in self.playlists.iter().enumerate() {
            validar_nombre(&p.nombre)?;
            validar_intervalo(p.intervalo_min)?;
            if self.playlists[..i].iter().any(|o| o.nombre == p.nombre) {
                return Err(Error::usuario(format!("hay dos playlists «{}»", p.nombre)));
            }
        }
        Ok(())
    }

    pub fn buscar(&self, nombre: &str) -> Option<&PlaylistPropia> {
        self.playlists.iter().find(|p| p.nombre == nombre)
    }

    fn buscar_mut(&mut self, nombre: &str) -> Resultado<&mut PlaylistPropia> {
        self.playlists
            .iter_mut()
            .find(|p| p.nombre == nombre)
            .ok_or_else(|| Error::usuario(format!("no existe la playlist propia «{nombre}»")))
    }

    pub fn crear(&mut self, nombre: &str) -> Resultado<()> {
        let nombre = validar_nombre(nombre)?;
        if self.buscar(&nombre).is_some() {
            return Err(Error::usuario(format!("ya existe la playlist «{nombre}»")));
        }
        let ajustes = Ajustes::default();
        self.playlists.push(PlaylistPropia {
            nombre,
            intervalo_min: ajustes.intervalo_min,
            orden: ajustes.orden,
            fondos: Vec::new(),
        });
        Ok(())
    }

    pub fn renombrar(&mut self, viejo: &str, nuevo: &str) -> Resultado<()> {
        let nuevo = validar_nombre(nuevo)?;
        if nuevo != viejo && self.buscar(&nuevo).is_some() {
            return Err(Error::usuario(format!("ya existe la playlist «{nuevo}»")));
        }
        self.buscar_mut(viejo)?.nombre = nuevo;
        Ok(())
    }

    pub fn borrar(&mut self, nombre: &str) -> Resultado<()> {
        let antes = self.playlists.len();
        self.playlists.retain(|p| p.nombre != nombre);
        if self.playlists.len() == antes {
            return Err(Error::usuario(format!(
                "no existe la playlist propia «{nombre}»"
            )));
        }
        Ok(())
    }

    /// Añade los fondos que no estén ya; devuelve cuántos entraron.
    pub fn anadir(&mut self, nombre: &str, ids: &[String]) -> Resultado<usize> {
        let playlist = self.buscar_mut(nombre)?;
        let mut nuevos = 0;
        for id in ids {
            if !playlist.fondos.contains(id) {
                playlist.fondos.push(id.clone());
                nuevos += 1;
            }
        }
        Ok(nuevos)
    }

    pub fn quitar(&mut self, nombre: &str, id: &str) -> Resultado<()> {
        self.buscar_mut(nombre)?.fondos.retain(|f| f != id);
        Ok(())
    }

    pub fn ajustar(&mut self, nombre: &str, ajustes: Ajustes) -> Resultado<()> {
        validar_intervalo(ajustes.intervalo_min)?;
        let playlist = self.buscar_mut(nombre)?;
        playlist.intervalo_min = ajustes.intervalo_min;
        playlist.orden = ajustes.orden;
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Origen {
    We,
    Propia,
}

impl Origen {
    pub fn nombre(self) -> &'static str {
        match self {
            Origen::We => "Wallpaper Engine",
            Origen::Propia => "propia",
        }
    }
}

/// Una playlist de cualquier origen, lista para reproducir.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Playlist {
    pub nombre: String,
    pub origen: Origen,
    pub ajustes: Ajustes,
    pub ids: Vec<String>,
}

pub fn todas(we: &[PlaylistWe], propias: &Propias) -> Vec<Playlist> {
    let de_we = we.iter().map(|p| Playlist {
        nombre: p.nombre.clone(),
        origen: Origen::We,
        ajustes: p.ajustes,
        ids: p.ids(),
    });
    let mias = propias.playlists.iter().map(|p| Playlist {
        nombre: p.nombre.clone(),
        origen: Origen::Propia,
        ajustes: Ajustes {
            intervalo_min: p.intervalo_min,
            orden: p.orden,
        },
        ids: p.fondos.clone(),
    });
    de_we.chain(mias).collect()
}

/// Busca por nombre. Si hay una de cada origen con el mismo nombre, hay que decir cuál.
pub fn buscar<'a>(
    playlists: &'a [Playlist],
    nombre: &str,
    origen: Option<Origen>,
) -> Resultado<&'a Playlist> {
    let candidatas: Vec<&Playlist> = playlists
        .iter()
        .filter(|p| p.nombre == nombre && origen.is_none_or(|o| p.origen == o))
        .collect();
    match candidatas.as_slice() {
        [una] => Ok(una),
        [] => {
            let disponibles: Vec<&str> = playlists.iter().map(|p| p.nombre.as_str()).collect();
            Err(Error::usuario(format!(
                "no existe la playlist «{nombre}» (disponibles: {})",
                if disponibles.is_empty() {
                    "ninguna".to_owned()
                } else {
                    disponibles.join(", ")
                }
            )))
        }
        _ => Err(Error::usuario(format!(
            "hay una playlist «{nombre}» en Wallpaper Engine y otra propia: indica cuál (--we o --propia)"
        ))),
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn ids(lista: &[&str]) -> Vec<String> {
        lista.iter().map(|&s| s.to_owned()).collect()
    }

    #[test]
    fn crear_editar_y_borrar() {
        let mut p = Propias::default();
        p.crear(" Noches ").unwrap();
        assert!(p.crear("Noches").is_err());
        assert!(p.crear("  ").is_err());
        assert_eq!(p.anadir("Noches", &ids(&["1", "2", "1"])).unwrap(), 2);
        assert_eq!(p.anadir("Noches", &ids(&["2", "3"])).unwrap(), 1);
        p.quitar("Noches", "1").unwrap();
        assert_eq!(p.buscar("Noches").unwrap().fondos, ["2", "3"]);
        p.ajustar(
            "Noches",
            Ajustes {
                intervalo_min: 5,
                orden: Orden::Secuencial,
            },
        )
        .unwrap();
        assert!(
            p.ajustar(
                "Noches",
                Ajustes {
                    intervalo_min: 0,
                    orden: Orden::Secuencial
                }
            )
            .is_err()
        );
        p.crear("Días").unwrap();
        assert!(p.renombrar("Noches", "Días").is_err());
        p.renombrar("Noches", "Madrugadas").unwrap();
        p.borrar("Días").unwrap();
        assert!(p.borrar("Días").is_err());
        assert_eq!(p.playlists.len(), 1);
        assert_eq!(p.playlists[0].intervalo_min, 5);
    }

    #[test]
    fn ida_y_vuelta_por_disco() {
        let dir = std::env::temp_dir().join(format!("wegestor-propias-{}", std::process::id()));
        let ruta = dir.join("playlists.toml");
        assert_eq!(Propias::leer(&ruta).unwrap(), Propias::default());
        let mut p = Propias::default();
        p.crear("A").unwrap();
        p.anadir("A", &ids(&["7"])).unwrap();
        p.guardar(&ruta).unwrap();
        let texto = std::fs::read_to_string(&ruta).unwrap();
        assert!(texto.contains("[[playlist]]") && texto.contains("orden = \"aleatorio\""));
        assert_eq!(Propias::leer(&ruta).unwrap(), p);
        std::fs::write(
            &ruta,
            "[[playlist]]\nnombre='A'\nintervalo_min=0\norden='aleatorio'\n",
        )
        .unwrap();
        assert!(matches!(Propias::leer(&ruta), Err(Error::Usuario(_))));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn buscar_con_nombres_repetidos() {
        let we = vec![PlaylistWe {
            nombre: "A".into(),
            carpetas: vec!["/w/1".into()],
            ajustes: Ajustes::default(),
        }];
        let mut propias = Propias::default();
        propias.crear("A").unwrap();
        propias.crear("B").unwrap();
        let lista = todas(&we, &propias);
        assert_eq!(lista.len(), 3);
        assert!(buscar(&lista, "A", None).is_err());
        assert_eq!(buscar(&lista, "A", Some(Origen::We)).unwrap().ids, ["1"]);
        assert_eq!(buscar(&lista, "B", None).unwrap().origen, Origen::Propia);
        assert!(
            buscar(&lista, "Z", None)
                .unwrap_err()
                .texto()
                .contains("disponibles: A, A, B")
        );
    }
}
