//! Lo que el selector a pantalla completa recuerda (favoritos, fondos puestos hace poco, modo y
//! orden) y cómo arma la vista: filtrar por texto, tipo y favoritos, y ordenar.

use std::collections::BTreeSet;
use std::path::Path;
use std::time::SystemTime;

use serde::{Deserialize, Serialize};

use crate::filtro::Filtro;
use crate::we::{Biblioteca, Fondo, Tipo};
use crate::{Error, Resultado, escribir_atomico};

/// Cuántos fondos puestos se recuerdan para el orden «Usados hace poco».
pub const MAX_RECIENTES: usize = 100;

/// Cómo se muestran las tarjetas.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Modo {
    /// Tarjetas inclinadas en una fila, la elegida en grande.
    #[default]
    Carrusel,
    /// Varias filas de miniaturas.
    Rejilla,
}

impl Modo {
    pub const TODOS: [Modo; 2] = [Modo::Carrusel, Modo::Rejilla];

    pub fn nombre(self) -> &'static str {
        match self {
            Modo::Carrusel => "Carrusel",
            Modo::Rejilla => "Rejilla",
        }
    }

    /// El siguiente (`paso` > 0) o el anterior, dando la vuelta.
    #[must_use]
    pub fn mover(self, paso: i32) -> Self {
        mover_en(&Self::TODOS, self, paso)
    }
}

/// En qué orden se ven los fondos de la lista.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Orden {
    /// El de la lista: por título en la biblioteca, el de la playlist en una playlist.
    #[default]
    Lista,
    Nombre,
    /// Los instalados más recientemente primero.
    Instalados,
    /// Los puestos desde el selector más recientemente primero; luego el resto, por la lista.
    Recientes,
}

impl Orden {
    pub const TODOS: [Orden; 4] = [
        Orden::Lista,
        Orden::Nombre,
        Orden::Instalados,
        Orden::Recientes,
    ];

    pub fn nombre(self) -> &'static str {
        match self {
            Orden::Lista => "el de la lista",
            Orden::Nombre => "nombre",
            Orden::Instalados => "recién instalados",
            Orden::Recientes => "usados hace poco",
        }
    }

    #[must_use]
    pub fn mover(self, paso: i32) -> Self {
        mover_en(&Self::TODOS, self, paso)
    }
}

fn mover_en<T: Copy + PartialEq>(todos: &[T], actual: T, paso: i32) -> T {
    let n = i64::try_from(todos.len()).unwrap_or(1);
    let i = todos.iter().position(|&t| t == actual).unwrap_or(0);
    let nuevo = (i64::try_from(i).unwrap_or(0) + i64::from(paso)).rem_euclid(n);
    todos[usize::try_from(nuevo).unwrap_or(0)]
}

/// Filtro de tipo que recorre Tab: todos, y luego cada tipo.
pub fn mover_tipo(actual: Option<Tipo>, paso: i32) -> Option<Tipo> {
    let opciones: Vec<Option<Tipo>> = std::iter::once(None)
        .chain(Tipo::TODOS.iter().copied().map(Some))
        .collect();
    mover_en(&opciones, actual, paso)
}

/// Lo que el selector guarda entre usos, en `selector.toml` de la configuración de Wallux.
#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Preferencias {
    #[serde(default)]
    pub modo: Modo,
    #[serde(default)]
    pub orden: Orden,
    #[serde(default)]
    pub favoritos: BTreeSet<String>,
    /// El más reciente primero, sin repetidos.
    #[serde(default)]
    pub recientes: Vec<String>,
}

impl Preferencias {
    /// Lee el archivo; si no existe, valores por defecto.
    pub fn leer(ruta: &Path) -> Resultado<Self> {
        match std::fs::read_to_string(ruta) {
            Ok(texto) => toml::from_str(&texto)
                .map_err(|e| Error::usuario(format!("{} no es válido: {e}", ruta.display()))),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(Error::io(ruta, &e)),
        }
    }

    pub fn guardar(&self, ruta: &Path) -> Resultado<()> {
        let texto = toml::to_string_pretty(self).map_err(|e| {
            Error::sistema(format!(
                "no se pudieron escribir los ajustes del selector: {e}"
            ))
        })?;
        escribir_atomico(ruta, texto.as_bytes())
    }

    /// Marca o desmarca un favorito. Devuelve si quedó marcado.
    pub fn alternar_favorito(&mut self, id: &str) -> bool {
        if self.favoritos.remove(id) {
            false
        } else {
            self.favoritos.insert(id.to_owned());
            true
        }
    }

    pub fn es_favorito(&self, id: &str) -> bool {
        self.favoritos.contains(id)
    }

    /// Anota un fondo recién puesto al principio de los recientes.
    pub fn anotar_reciente(&mut self, id: &str) {
        self.recientes.retain(|r| r != id);
        self.recientes.insert(0, id.to_owned());
        self.recientes.truncate(MAX_RECIENTES);
    }
}

/// Qué se ve de la lista: búsqueda, tipo, solo favoritos y orden.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Vista {
    /// Como en [`Filtro::texto`]: título, id o etiquetas; `-palabra` excluye.
    pub texto: String,
    pub tipo: Option<Tipo>,
    pub solo_favoritos: bool,
    pub orden: Orden,
}

impl Vista {
    /// Los ids de `ids` que pasan el filtro, en el orden pedido. `instalado` da la fecha de
    /// instalación de un fondo (se inyecta para que el núcleo no lea metadatos por su cuenta).
    pub fn aplicar(
        &self,
        ids: &[String],
        biblioteca: &Biblioteca,
        preferencias: &Preferencias,
        instalado: impl Fn(&Fondo) -> Option<SystemTime>,
    ) -> Vec<String> {
        let filtro = Filtro {
            texto: self.texto.clone(),
            tipos: self.tipo.into_iter().collect(),
            etiquetas: Vec::new(),
        };
        let mut fondos: Vec<&Fondo> = ids
            .iter()
            .filter_map(|id| biblioteca.por_id(id))
            .filter(|f| !self.solo_favoritos || preferencias.es_favorito(&f.id))
            .filter(|f| filtro.coincide(f))
            .collect();
        // `sort_by_cached_key` es estable: a igualdad queda el orden de la lista.
        match self.orden {
            Orden::Lista => {}
            Orden::Nombre => fondos.sort_by_cached_key(|f| crate::filtro::normalizar(&f.titulo)),
            Orden::Instalados => {
                fondos.sort_by_cached_key(|f| std::cmp::Reverse(instalado(f)));
            }
            Orden::Recientes => fondos.sort_by_cached_key(|f| {
                preferencias
                    .recientes
                    .iter()
                    .position(|r| *r == f.id)
                    .unwrap_or(usize::MAX)
            }),
        }
        fondos.into_iter().map(|f| f.id.clone()).collect()
    }
}

/// Un índice al azar entre `0..total` distinto de `actual` (si hay más de uno).
pub fn otro_al_azar(total: usize, actual: usize, semilla: u64) -> usize {
    if total < 2 {
        return 0;
    }
    let n = u64::try_from(total - 1).unwrap_or(u64::MAX);
    let elegido = usize::try_from(semilla % n).unwrap_or(0);
    if elegido >= actual {
        elegido + 1
    } else {
        elegido
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use std::path::PathBuf;
    use std::time::Duration;

    fn fondo(id: &str, titulo: &str, tipo: Tipo, etiquetas: &[&str]) -> Fondo {
        Fondo {
            id: id.into(),
            titulo: titulo.into(),
            tipo,
            carpeta: PathBuf::from("/w"),
            archivo: "x".into(),
            vista_previa: None,
            etiquetas: etiquetas.iter().map(|&e| e.to_owned()).collect(),
        }
    }

    fn biblioteca() -> Biblioteca {
        Biblioteca::nueva(vec![
            fondo("1", "Ciudad", Tipo::Video, &["Cyberpunk"]),
            fondo("2", "Bosque", Tipo::Scene, &["Anime"]),
            fondo("3", "Reloj", Tipo::Web, &[]),
            fondo("4", "Arena", Tipo::Scene, &["Anime"]),
        ])
    }

    fn ids(v: &[&str]) -> Vec<String> {
        v.iter().map(|&s| s.to_owned()).collect()
    }

    #[test]
    fn filtra_y_ordena() {
        let b = biblioteca();
        let lista = ids(&["1", "2", "3", "4"]);
        let mut p = Preferencias::default();
        let fecha = |f: &Fondo| {
            let n: u64 = f.id.parse().unwrap();
            Some(SystemTime::UNIX_EPOCH + Duration::from_secs(n))
        };

        let todo = Vista::default();
        assert_eq!(todo.aplicar(&lista, &b, &p, fecha), lista);

        let nombre = Vista {
            orden: Orden::Nombre,
            ..Vista::default()
        };
        assert_eq!(
            nombre.aplicar(&lista, &b, &p, fecha),
            ids(&["4", "2", "1", "3"])
        );

        let instalados = Vista {
            orden: Orden::Instalados,
            ..Vista::default()
        };
        assert_eq!(
            instalados.aplicar(&lista, &b, &p, fecha),
            ids(&["4", "3", "2", "1"])
        );

        p.anotar_reciente("3");
        p.anotar_reciente("2");
        p.anotar_reciente("3");
        assert_eq!(p.recientes, ids(&["3", "2"]));
        let recientes = Vista {
            orden: Orden::Recientes,
            ..Vista::default()
        };
        assert_eq!(
            recientes.aplicar(&lista, &b, &p, fecha),
            ids(&["3", "2", "1", "4"])
        );

        let escenas = Vista {
            tipo: Some(Tipo::Scene),
            ..Vista::default()
        };
        assert_eq!(escenas.aplicar(&lista, &b, &p, fecha), ids(&["2", "4"]));

        assert!(p.alternar_favorito("4"));
        assert!(p.alternar_favorito("1"));
        assert!(!p.alternar_favorito("1"));
        let favoritos = Vista {
            solo_favoritos: true,
            ..Vista::default()
        };
        assert_eq!(favoritos.aplicar(&lista, &b, &p, fecha), ids(&["4"]));

        let sin_anime = Vista {
            texto: "-anime".into(),
            ..Vista::default()
        };
        assert_eq!(sin_anime.aplicar(&lista, &b, &p, fecha), ids(&["1", "3"]));
    }

    #[test]
    fn recientes_con_tope() {
        let mut p = Preferencias::default();
        for i in 0..=MAX_RECIENTES {
            p.anotar_reciente(&i.to_string());
        }
        assert_eq!(p.recientes.len(), MAX_RECIENTES);
        assert_eq!(p.recientes[0], MAX_RECIENTES.to_string());
    }

    #[test]
    fn recorre_modos_ordenes_y_tipos() {
        assert_eq!(Modo::Carrusel.mover(1), Modo::Rejilla);
        assert_eq!(Modo::Carrusel.mover(-1), Modo::Rejilla);
        assert_eq!(Orden::Lista.mover(-1), Orden::Recientes);
        assert_eq!(Orden::Recientes.mover(1), Orden::Lista);
        assert_eq!(mover_tipo(None, 1), Some(Tipo::Scene));
        assert_eq!(mover_tipo(None, -1), Some(Tipo::Web));
        assert_eq!(mover_tipo(Some(Tipo::Web), 1), None);
    }

    #[test]
    fn azar_nunca_repite_el_actual() {
        assert_eq!(otro_al_azar(0, 0, 7), 0);
        assert_eq!(otro_al_azar(1, 0, 7), 0);
        for semilla in 0..50 {
            for actual in 0..5 {
                let i = otro_al_azar(5, actual, semilla);
                assert!(i < 5 && i != actual);
            }
        }
    }

    #[test]
    fn guarda_y_lee() {
        let dir = std::env::temp_dir().join(format!("wallux-selector-{}", std::process::id()));
        let ruta = dir.join("selector.toml");
        assert_eq!(Preferencias::leer(&ruta).unwrap(), Preferencias::default());
        let mut p = Preferencias {
            modo: Modo::Rejilla,
            orden: Orden::Instalados,
            ..Preferencias::default()
        };
        p.alternar_favorito("9");
        p.anotar_reciente("9");
        p.guardar(&ruta).unwrap();
        assert_eq!(Preferencias::leer(&ruta).unwrap(), p);
        let _ = std::fs::remove_dir_all(dir);
    }
}
