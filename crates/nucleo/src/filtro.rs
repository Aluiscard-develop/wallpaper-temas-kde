//! Búsqueda en la biblioteca: texto, tipo y etiquetas, combinables.

use crate::we::{Fondo, Tipo};

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Filtro {
    /// Se busca en el título, el id y las etiquetas, sin distinguir mayúsculas ni tildes. Una
    /// palabra que empieza por `-` excluye los fondos que la tengan.
    pub texto: String,
    /// Vacío = cualquier tipo.
    pub tipos: Vec<Tipo>,
    /// El fondo debe tener todas estas etiquetas.
    pub etiquetas: Vec<String>,
}

/// Minúsculas y sin tildes, para que «video» encuentre «Vídeo».
pub fn normalizar(texto: &str) -> String {
    texto
        .chars()
        .flat_map(char::to_lowercase)
        .map(|c| match c {
            'á' | 'à' | 'ä' | 'â' | 'ã' => 'a',
            'é' | 'è' | 'ë' | 'ê' => 'e',
            'í' | 'ì' | 'ï' | 'î' => 'i',
            'ó' | 'ò' | 'ö' | 'ô' | 'õ' => 'o',
            'ú' | 'ù' | 'ü' | 'û' => 'u',
            otro => otro,
        })
        .collect()
}

impl Filtro {
    pub fn vacio(&self) -> bool {
        self.texto.trim().is_empty() && self.tipos.is_empty() && self.etiquetas.is_empty()
    }

    pub fn coincide(&self, fondo: &Fondo) -> bool {
        if !self.tipos.is_empty() && !self.tipos.contains(&fondo.tipo) {
            return false;
        }
        if !self
            .etiquetas
            .iter()
            .all(|e| fondo.etiquetas.iter().any(|f| f.eq_ignore_ascii_case(e)))
        {
            return false;
        }
        let texto = normalizar(self.texto.trim());
        if texto.is_empty() {
            return true;
        }
        let titulo = normalizar(&fondo.titulo);
        let etiquetas: Vec<String> = fondo.etiquetas.iter().map(|e| normalizar(e)).collect();
        let tiene = |palabra: &str| {
            titulo.contains(palabra)
                || fondo.id.contains(palabra)
                || etiquetas.iter().any(|e| e.contains(palabra))
        };
        texto
            .split_whitespace()
            .all(|palabra| match palabra.strip_prefix('-') {
                Some("") => true,
                Some(excluida) => !tiene(excluida),
                None => tiene(palabra),
            })
    }

    pub fn aplicar<'a>(&self, fondos: impl IntoIterator<Item = &'a Fondo>) -> Vec<&'a Fondo> {
        fondos.into_iter().filter(|f| self.coincide(f)).collect()
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use std::path::PathBuf;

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

    #[test]
    fn combina_texto_tipo_y_etiquetas() {
        let fondos = [
            fondo("111", "Ciudad Neón", Tipo::Video, &["Cyberpunk", "Anime"]),
            fondo("222", "Bosque de noche", Tipo::Scene, &["Anime"]),
            fondo("333", "Reloj web", Tipo::Web, &[]),
        ];
        let ids = |f: &Filtro| {
            f.aplicar(&fondos)
                .iter()
                .map(|f| f.id.clone())
                .collect::<Vec<_>>()
        };

        assert_eq!(ids(&Filtro::default()).len(), 3);
        let neon = Filtro {
            texto: "  ciudad NEON ".into(),
            ..Filtro::default()
        };
        assert_eq!(ids(&neon), ["111"]);
        let anime = Filtro {
            etiquetas: vec!["anime".into()],
            ..Filtro::default()
        };
        assert_eq!(ids(&anime), ["111", "222"]);
        let escenas_anime = Filtro {
            tipos: vec![Tipo::Scene],
            ..anime
        };
        assert_eq!(ids(&escenas_anime), ["222"]);
        assert_eq!(
            ids(&Filtro {
                texto: "33".into(),
                ..Filtro::default()
            }),
            ["333"]
        );
        let nada = Filtro {
            texto: "nada".into(),
            ..Filtro::default()
        };
        assert_eq!(ids(&nada), Vec::<String>::new());
        let por_etiqueta = Filtro {
            texto: "cyber".into(),
            ..Filtro::default()
        };
        assert_eq!(ids(&por_etiqueta), ["111"]);
        let sin_anime = Filtro {
            texto: "-anime -".into(),
            ..Filtro::default()
        };
        assert_eq!(ids(&sin_anime), ["333"]);
        assert!(Filtro::default().vacio());
    }

    #[test]
    fn normaliza_tildes() {
        assert_eq!(normalizar("Vídeo ÁRBOL"), "video arbol");
    }
}
