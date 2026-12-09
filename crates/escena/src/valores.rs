//! Valores de `scene.json`: pueden ser número, texto con varios números (`"1.0 0.5 0"`), booleano o
//! un objeto `{"user": …, "value": …}` cuando el autor los ligó a una propiedad de usuario.

use serde_json::Value;

/// Quita el envoltorio `{"value": …}` de las propiedades de usuario.
pub fn crudo(v: &Value) -> &Value {
    match v.get("value") {
        Some(dentro) if v.is_object() => dentro,
        _ => v,
    }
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
