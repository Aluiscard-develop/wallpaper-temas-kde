//! SceneScript: propiedades de un objeto ligadas a un guion de JavaScript
//! (`{"script": "…", "scriptproperties": {…}, "value": …}`). Aquí solo se leen; los ejecuta el
//! renderizador en cada cuadro.

use serde_json::Value;

use crate::animacion::Animacion;

/// Propiedad de una capa que un guion puede cambiar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Propiedad {
    Texto,
    Origen,
    Escala,
    Angulos,
    Alfa,
    Color,
    Visible,
}

impl Propiedad {
    pub const TODAS: [Self; 7] = [
        Self::Texto,
        Self::Origen,
        Self::Escala,
        Self::Angulos,
        Self::Alfa,
        Self::Color,
        Self::Visible,
    ];

    /// Clave en `scene.json`.
    pub fn clave(self) -> &'static str {
        match self {
            Self::Texto => "text",
            Self::Origen => "origin",
            Self::Escala => "scale",
            Self::Angulos => "angles",
            Self::Alfa => "alpha",
            Self::Color => "color",
            Self::Visible => "visible",
        }
    }
}

#[derive(Debug, Clone)]
pub struct Guion {
    pub propiedad: Propiedad,
    pub codigo: String,
    /// `scriptproperties` de la escena: valores que el autor eligió para el guion.
    pub ajustes: Value,
    /// Valor inicial de la propiedad, tal cual en `scene.json`.
    pub valor: Value,
}

/// Las propiedades de un objeto con animación por fotogramas clave.
pub fn animaciones(objeto: &Value) -> Vec<(Propiedad, Animacion)> {
    Propiedad::TODAS
        .into_iter()
        .filter_map(|p| Some((p, Animacion::leer(objeto.get(p.clave())?)?)))
        .collect()
}

/// Los guiones de un objeto de la escena.
pub fn de_objeto(objeto: &Value) -> Vec<Guion> {
    Propiedad::TODAS
        .into_iter()
        .filter_map(|p| {
            let campo = objeto.get(p.clave())?;
            let codigo = campo.get("script")?.as_str()?;
            Some(Guion {
                propiedad: p,
                codigo: codigo.to_owned(),
                ajustes: campo
                    .get("scriptproperties")
                    .cloned()
                    .unwrap_or(Value::Null),
                valor: campo.get("value").cloned().unwrap_or(Value::Null),
            })
        })
        .collect()
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use serde_json::json;

    #[test]
    fn encuentra_las_propiedades_con_guion() {
        let g = de_objeto(&json!({
            "origin": {"script": "export function update(v){return v;}", "value": "1 2 3"},
            "alpha": 0.5,
            "text": {"script": "s", "scriptproperties": {"h24": true}, "value": "x"}
        }));
        assert_eq!(g.len(), 2);
        assert_eq!(g[0].propiedad, Propiedad::Texto);
        assert_eq!(g[0].ajustes, json!({"h24": true}));
        assert_eq!(g[1].propiedad, Propiedad::Origen);
        assert_eq!(g[1].valor, json!("1 2 3"));
    }
}
