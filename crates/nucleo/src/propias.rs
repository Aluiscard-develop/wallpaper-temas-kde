//! Playlists propias (`playlists.toml`) y la vista unificada con las de Wallpaper Engine.
//!
//! El intervalo y el orden de una playlist de Wallpaper Engine se pueden cambiar sin tocar su
//! `config.json`: el cambio se guarda aquí, en `[[we]]`, y tapa lo que dice Wallpaper Engine.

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
    /// Pantalla en la que se reproduce si no se pide otra; sin ella, en todas.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pantalla: Option<i32>,
    /// Cada fondo abarca todas las pantallas a la vez.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub extender: bool,
    #[serde(default)]
    pub fondos: Vec<String>,
}

/// Intervalo y orden propios para una playlist de Wallpaper Engine.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AjusteWe {
    pub nombre: String,
    pub intervalo_min: u32,
    pub orden: Orden,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Propias {
    #[serde(default, rename = "playlist", skip_serializing_if = "Vec::is_empty")]
    pub playlists: Vec<PlaylistPropia>,
    #[serde(default, rename = "we", skip_serializing_if = "Vec::is_empty")]
    pub ajustes_we: Vec<AjusteWe>,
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
        for (i, a) in self.ajustes_we.iter().enumerate() {
            validar_intervalo(a.intervalo_min)?;
            if self.ajustes_we[..i].iter().any(|o| o.nombre == a.nombre) {
                return Err(Error::usuario(format!(
                    "hay dos ajustes para la playlist de Wallpaper Engine «{}»",
                    a.nombre
                )));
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
            pantalla: None,
            extender: false,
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

    /// Dónde se reproduce: en una pantalla, en todas (`None`) o extendida por todas.
    pub fn situar(&mut self, nombre: &str, pantalla: Option<i32>, extender: bool) -> Resultado<()> {
        if extender && pantalla.is_some() {
            return Err(Error::usuario(
                "una playlist extendida ocupa todas las pantallas: no puede ir en una sola",
            ));
        }
        let playlist = self.buscar_mut(nombre)?;
        playlist.pantalla = pantalla;
        playlist.extender = extender;
        Ok(())
    }

    /// Cambia intervalo y orden de una playlist de Wallpaper Engine (solo en este archivo).
    pub fn ajustar_we(&mut self, nombre: &str, ajustes: Ajustes) -> Resultado<()> {
        validar_intervalo(ajustes.intervalo_min)?;
        let nuevo = AjusteWe {
            nombre: nombre.to_owned(),
            intervalo_min: ajustes.intervalo_min,
            orden: ajustes.orden,
        };
        match self.ajustes_we.iter_mut().find(|a| a.nombre == nombre) {
            Some(a) => *a = nuevo,
            None => self.ajustes_we.push(nuevo),
        }
        Ok(())
    }

    /// Vuelve a usar lo que diga Wallpaper Engine; `false` si no había ajuste propio.
    pub fn olvidar_we(&mut self, nombre: &str) -> bool {
        let antes = self.ajustes_we.len();
        self.ajustes_we.retain(|a| a.nombre != nombre);
        self.ajustes_we.len() != antes
    }

    fn ajuste_we(&self, nombre: &str) -> Option<Ajustes> {
        self.ajustes_we
            .iter()
            .find(|a| a.nombre == nombre)
            .map(|a| Ajustes {
                intervalo_min: a.intervalo_min,
                orden: a.orden,
            })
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
    /// De Wallpaper Engine, pero con intervalo y orden cambiados en Wallux.
    pub ajustada: bool,
    /// Como en [`PlaylistPropia`]; las de Wallpaper Engine no lo traen.
    pub pantalla: Option<i32>,
    pub extender: bool,
    pub ids: Vec<String>,
}

pub fn todas(we: &[PlaylistWe], propias: &Propias) -> Vec<Playlist> {
    let de_we = we.iter().map(|p| {
        let propio = propias.ajuste_we(&p.nombre);
        Playlist {
            nombre: p.nombre.clone(),
            origen: Origen::We,
            ajustes: propio.unwrap_or(p.ajustes),
            ajustada: propio.is_some(),
            pantalla: None,
            extender: false,
            ids: p.ids(),
        }
    });
    let mias = propias.playlists.iter().map(|p| Playlist {
        nombre: p.nombre.clone(),
        origen: Origen::Propia,
        ajustes: Ajustes {
            intervalo_min: p.intervalo_min,
            orden: p.orden,
        },
        ajustada: false,
        pantalla: p.pantalla,
        extender: p.extender,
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
        p.situar("Días", Some(1), false).unwrap();
        assert_eq!(todas(&[], &p)[1].pantalla, Some(1));
        p.situar("Días", None, true).unwrap();
        assert!(todas(&[], &p)[1].extender);
        assert!(p.situar("Días", Some(1), true).is_err());
        assert!(p.renombrar("Noches", "Días").is_err());
        p.renombrar("Noches", "Madrugadas").unwrap();
        p.borrar("Días").unwrap();
        assert!(p.borrar("Días").is_err());
        assert_eq!(p.playlists.len(), 1);
        assert_eq!(p.playlists[0].intervalo_min, 5);
    }

    #[test]
    fn ida_y_vuelta_por_disco() {
        let dir = std::env::temp_dir().join(format!("wallux-propias-{}", std::process::id()));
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
    fn ajustes_propios_para_una_playlist_de_we() {
        let we = vec![PlaylistWe {
            nombre: "Fondoslinux".into(),
            carpetas: vec!["/w/1".into()],
            ajustes: Ajustes::default(),
        }];
        let mut propias = Propias::default();
        let rapido = Ajustes {
            intervalo_min: 2,
            orden: Orden::Secuencial,
        };
        assert!(
            propias
                .ajustar_we(
                    "Fondoslinux",
                    Ajustes {
                        intervalo_min: 0,
                        ..rapido
                    }
                )
                .is_err()
        );
        propias.ajustar_we("Fondoslinux", rapido).unwrap();
        propias.ajustar_we("Fondoslinux", rapido).unwrap();
        assert_eq!(propias.ajustes_we.len(), 1);
        let lista = todas(&we, &propias);
        assert_eq!((lista[0].ajustes, lista[0].ajustada), (rapido, true));

        let dir = std::env::temp_dir().join(format!("wallux-ajuste-we-{}", std::process::id()));
        let ruta = dir.join("playlists.toml");
        propias.guardar(&ruta).unwrap();
        assert!(std::fs::read_to_string(&ruta).unwrap().contains("[[we]]"));
        assert_eq!(Propias::leer(&ruta).unwrap(), propias);
        std::fs::remove_dir_all(dir).unwrap();

        assert!(propias.olvidar_we("Fondoslinux"));
        assert!(!propias.olvidar_we("Fondoslinux"));
        let lista = todas(&we, &propias);
        assert_eq!(
            (lista[0].ajustes, lista[0].ajustada),
            (Ajustes::default(), false)
        );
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
