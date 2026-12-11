//! Valores de `scene.json`: pueden ser número, texto con varios números (`"1.0 0.5 0"`), booleano o
//! un objeto `{"user": …, "value": …}` cuando el autor los ligó a una propiedad de usuario.

use serde_json::{Map, Value};

/// Quita el envoltorio `{"value": …}` de las propiedades de usuario.
pub fn crudo(v: &Value) -> &Value {
    match v.get("value") {
        Some(dentro) if v.is_object() => dentro,
        _ => v,
    }
}

/// Pone en cada `{"user": …, "value": …}` lo que vale ahora esa propiedad del fondo: lo que trae
/// `scene.json` es solo lo que valía al guardar. Si la propiedad no existe, se deja como está.
pub fn poner_propiedades(v: &mut Value, propiedades: &Map<String, Value>) {
    match v {
        Value::Array(lista) => {
            for x in lista {
                poner_propiedades(x, propiedades);
            }
        }
        Value::Object(o) => {
            for x in o.values_mut() {
                poner_propiedades(x, propiedades);
            }
            let actual = match o.get("user") {
                Some(Value::String(nombre)) => propiedades.get(nombre).cloned(),
                // Ligado a una opción concreta de un desplegable.
                Some(Value::Object(u)) => u
                    .get("name")
                    .and_then(Value::as_str)
                    .and_then(|n| propiedades.get(n))
                    .zip(u.get("condition"))
                    .map(|(v, c)| Value::Bool(en_texto(v) == en_texto(c))),
                _ => return,
            };
            let Some(dentro) = o.get_mut("value") else {
                return;
            };
            if dentro.get("user").is_some() {
                // Una dentro de otra: la de dentro ya está puesta.
                *dentro = crudo(dentro).clone();
            }
            if let Some(actual) = actual {
                *dentro = como(dentro, actual);
            }
        }
        _ => {}
    }
}

fn en_texto(v: &Value) -> String {
    match v {
        Value::String(t) => t.to_lowercase(),
        otro => otro.to_string(),
    }
}

/// `nuevo` con la forma de `viejo`: un deslizador que mueve un vector cambia todas sus partes.
fn como(viejo: &Value, nuevo: Value) -> Value {
    if nuevo.is_number() && viejo.is_string() {
        let partes = vector(viejo).len();
        if partes > 1 {
            return Value::String(vec![nuevo.to_string(); partes].join(" "));
        }
    }
    nuevo
}

/// Lista de números: `"1 2 3"`, `[1,2,3]` o un solo número.
pub fn vector(v: &Value) -> Vec<f32> {
    #[allow(clippy::cast_possible_truncation)] // coordenadas de escena: f32 basta
    match crudo(v) {
        Value::String(texto) => texto
            .split(|c: char| c.is_whitespace() || c == ',')
            .filter(|t| !t.is_empty())
            .filter_map(|t| t.parse().ok())
            .collect(),
        Value::Array(lista) => lista
            .iter()
            .filter_map(Value::as_f64)
            .map(|n| n as f32)
            .collect(),
        Value::Number(n) => n.as_f64().map(|n| n as f32).into_iter().collect(),
        _ => Vec::new(),
    }
}

/// Vector de `N` componentes; las que faltan valen `defecto`.
pub fn vector_n<const N: usize>(v: Option<&Value>, defecto: [f32; N]) -> [f32; N] {
    let Some(v) = v else { return defecto };
    let leidos = vector(v);
    if leidos.is_empty() {
        return defecto;
    }
    let mut salida = defecto;
    for (s, l) in salida.iter_mut().zip(leidos) {
        *s = l;
    }
    salida
}

pub fn numero(v: Option<&Value>, defecto: f32) -> f32 {
    v.map(vector)
        .and_then(|l| l.first().copied())
        .unwrap_or(defecto)
}

pub fn booleano(v: Option<&Value>, defecto: bool) -> bool {
    match v.map(crudo) {
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => n.as_f64().is_some_and(|n| n != 0.0),
        Some(Value::String(t)) => t.eq_ignore_ascii_case("true") || t == "1",
        _ => defecto,
    }
}

#[cfg(test)]
#[allow(clippy::float_cmp)] // se comparan valores leídos tal cual, sin cuentas
mod pruebas {
    use super::*;
    use serde_json::json;

    #[test]
    fn pone_lo_que_valen_las_propiedades() {
        let propiedades = json!({"tam": 2, "modo": "3", "hora": false});
        let mut v = json!({
            "scale": {"user": "tam", "value": "1.0 1.0 1.0"},
            "lista": [{"visible": {"user": {"name": "modo", "condition": "3"}, "value": false}}],
            "text": {"script": "s", "scriptproperties": {
                "a": {"user": "hora", "value": {"user": "otra", "value": true}},
                "b": {"user": "nada", "value": {"user": "otra", "value": 7}}
            }},
        });
        poner_propiedades(&mut v, propiedades.as_object().unwrap());
        assert_eq!(v["scale"]["value"], "2 2 2");
        assert_eq!(v["lista"][0]["visible"]["value"], true);
        let guion = &v["text"]["scriptproperties"];
        assert_eq!(guion["a"]["value"], false);
        assert_eq!(guion["b"]["value"], 7);
    }

    #[test]
    fn lee_las_formas_de_un_valor() {
        assert_eq!(vector(&json!("1.5 2 -3")), [1.5, 2.0, -3.0]);
        assert_eq!(vector(&json!([1, 2])), [1.0, 2.0]);
        assert_eq!(vector(&json!(4)), [4.0]);
        assert_eq!(vector(&json!({"user": "x", "value": "7 8"})), [7.0, 8.0]);
        assert_eq!(
            vector_n(Some(&json!("5")), [1.0, 1.0, 1.0]),
            [5.0, 1.0, 1.0]
        );
        assert_eq!(vector_n::<2>(None, [1.0, 2.0]), [1.0, 2.0]);
        assert!((numero(Some(&json!({"value": 0.25})), 1.0) - 0.25).abs() < f32::EPSILON);
        assert!(!booleano(Some(&json!({"user": "u", "value": false})), true));
        assert!(booleano(Some(&json!("true")), false));
        assert!(booleano(None, true));
    }
}
