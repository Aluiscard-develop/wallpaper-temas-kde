//! Ajustes de cada fondo (las «propiedades de usuario» de Wallpaper Engine: colores, deslizadores,
//! interruptores, desplegables). Se leen de su `project.json` (solo lectura) y lo que cambias se
//! guarda aparte, en `~/.config/wallux/propiedades/<id>.json` (`{"clave": valor}`), que leen el
//! fondo web (`wallpaper.js`) y `wallux-render` para las escenas.

use std::path::{Path, PathBuf};

use serde_json::{Map, Value};

use crate::rutas::Rutas;
use crate::{Error, Resultado};

#[derive(Debug, Clone, PartialEq)]
pub enum Tipo {
    Interruptor,
    /// `"r g b"` de 0 a 1.
    Color,
    Deslizador {
        min: f64,
        max: f64,
        paso: Option<f64>,
    },
    /// (valor, etiqueta) de cada opción.
    Desplegable(Vec<(String, String)>),
    Texto,
    /// Solo un título o una explicación: no tiene valor.
    Rotulo,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Propiedad {
    pub clave: String,
    pub tipo: Tipo,
    pub texto: String,
    /// Lo que trae el fondo.
    pub original: Value,
    pub orden: i64,
    /// Expresión de Wallpaper Engine (`dotmatrix.value && noise.value`) que dice cuándo se muestra.
    pub condicion: Option<String>,
}

/// Carpeta de los ajustes guardados.
pub fn carpeta(rutas: &Rutas) -> PathBuf {
    rutas.config.join("propiedades")
}

pub fn ruta(rutas: &Rutas, id: &str) -> PathBuf {
    carpeta(rutas).join(format!("{id}.json"))
}

/// Quita etiquetas HTML y traduce los textos de serie de Wallpaper Engine que más salen.
fn limpiar(texto: &str) -> String {
    match texto {
        "ui_browse_properties_scheme_color" => return "Color del tema".into(),
        "ui_browse_properties_alignment" => return "Alineación".into(),
        _ => {}
    }
    let mut fuera = String::new();
    let mut dentro = false;
    for c in texto.chars() {
        match c {
            '<' => dentro = true,
            '>' if dentro => dentro = false,
            _ if !dentro => fuera.push(c),
            _ => {}
        }
    }
    fuera.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn tipo_de(p: &Value) -> Tipo {
    let numero = |k: &str| p.get(k).and_then(Value::as_f64);
    match p.get("type").and_then(Value::as_str).unwrap_or("") {
        "bool" => Tipo::Interruptor,
        "color" => Tipo::Color,
        "slider" => Tipo::Deslizador {
            min: numero("min").unwrap_or(0.0),
            max: numero("max").unwrap_or(100.0),
            paso: numero("step").filter(|s| *s > 0.0),
        },
        "combo" => Tipo::Desplegable(
            p.get("options")
                .and_then(Value::as_array)
                .map(|ops| {
                    ops.iter()
                        .filter_map(|o| {
                            let valor = en_texto(o.get("value")?);
                            let etiqueta = o
                                .get("label")
                                .and_then(Value::as_str)
                                .map_or_else(|| valor.clone(), limpiar);
                            Some((valor, etiqueta))
                        })
                        .collect()
                })
                .unwrap_or_default(),
        ),
        "textinput" => Tipo::Texto,
        _ => Tipo::Rotulo,
    }
}

/// Un valor como texto, sin comillas.
pub fn en_texto(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        otro => otro.to_string(),
    }
}

/// Las propiedades de un `project.json`, en el orden en que las muestra Wallpaper Engine.
pub fn de_proyecto(proyecto: &Value) -> Vec<Propiedad> {
    let Some(lista) = proyecto
        .get("general")
        .and_then(|g| g.get("properties"))
        .and_then(Value::as_object)
    else {
        return Vec::new();
    };
    let mut fuera: Vec<Propiedad> = lista
        .iter()
        .filter(|(_, p)| p.is_object())
        .map(|(clave, p)| Propiedad {
            clave: clave.clone(),
            tipo: tipo_de(p),
            texto: limpiar(p.get("text").and_then(Value::as_str).unwrap_or(clave)),
            original: p.get("value").cloned().unwrap_or(Value::Null),
            orden: p.get("order").and_then(Value::as_i64).unwrap_or(0),
            condicion: p
                .get("condition")
                .and_then(Value::as_str)
                .filter(|c| !c.trim().is_empty())
                .map(str::to_owned),
        })
        .collect();
    fuera.sort_by_key(|p| p.orden);
    fuera
}

pub fn leer_proyecto(carpeta_fondo: &Path) -> Resultado<Vec<Propiedad>> {
    let ruta = carpeta_fondo.join("project.json");
    let texto = std::fs::read_to_string(&ruta).map_err(|e| Error::io(&ruta, &e))?;
    let json: Value = serde_json::from_str(&texto)
        .map_err(|e| Error::sistema(format!("{}: {e}", ruta.display())))?;
    Ok(de_proyecto(&json))
}

/// Lo que cambiaste de un fondo (vacío si nada).
pub fn cargar(ruta: &Path) -> Map<String, Value> {
    std::fs::read_to_string(ruta)
        .ok()
        .and_then(|t| serde_json::from_str::<Value>(&t).ok())
        .and_then(|v| v.as_object().cloned())
        .unwrap_or_default()
}

/// Guarda los cambios; sin ninguno, borra el archivo.
pub fn guardar(ruta: &Path, cambios: &Map<String, Value>) -> Resultado<()> {
    if cambios.is_empty() {
        return match std::fs::remove_file(ruta) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(Error::io(ruta, &e)),
            _ => Ok(()),
        };
    }
    let texto = serde_json::to_string_pretty(&Value::Object(cambios.clone()))
        .map_err(|e| Error::sistema(e.to_string()))?;
    crate::escribir_atomico(ruta, texto.as_bytes())
}

fn color(texto: &str) -> Option<String> {
    let t = texto.trim();
    if let Some(hex) = t.strip_prefix('#') {
        if hex.len() != 6 {
            return None;
        }
        let canal = |i: usize| u8::from_str_radix(hex.get(i..i + 2)?, 16).ok();
        let [r, g, b] = [canal(0)?, canal(2)?, canal(4)?].map(|c| f64::from(c) / 255.0);
        return Some(format!("{r:.4} {g:.4} {b:.4}"));
    }
    let partes: Vec<f64> = t
        .split_whitespace()
        .map(str::parse)
        .collect::<Result<_, _>>()
        .ok()?;
    (partes.len() == 3 && partes.iter().all(|c| (0.0..=1.0).contains(c))).then(|| t.to_owned())
}

/// El valor que guardar para `texto`, comprobado según el tipo de la propiedad.
pub fn interpretar(p: &Propiedad, texto: &str) -> Resultado<Value> {
    let malo = |que: &str| Error::usuario(format!("«{}»: {que}", p.texto));
    match &p.tipo {
        Tipo::Interruptor => match texto.to_lowercase().as_str() {
            "si" | "sí" | "true" | "1" => Ok(Value::Bool(true)),
            "no" | "false" | "0" => Ok(Value::Bool(false)),
            _ => Err(malo("se esperaba si o no")),
        },
        Tipo::Color => color(texto)
            .map(Value::String)
            .ok_or_else(|| malo("color como #rrggbb o «r g b» de 0 a 1")),
        Tipo::Deslizador { min, max, .. } => {
            let n: f64 = texto
                .trim()
                .replace(',', ".")
                .parse()
                .map_err(|_| malo("se esperaba un número"))?;
            if n < *min || n > *max {
                return Err(malo(&format!("va de {min} a {max}")));
            }
            Ok(serde_json::Number::from_f64(n).map_or(Value::Null, Value::Number))
        }
        Tipo::Desplegable(ops) => {
            let elegido = ops
                .iter()
                .find(|(v, e)| v == texto || e.eq_ignore_ascii_case(texto))
                .ok_or_else(|| {
                    let lista: Vec<&str> = ops.iter().map(|(v, _)| v.as_str()).collect();
                    malo(&format!("opciones: {}", lista.join(", ")))
                })?;
            // Mismo tipo que el original: algunos fondos comparan con número y otros con texto.
            Ok(match &p.original {
                Value::Number(_) => elegido
                    .0
                    .parse::<serde_json::Number>()
                    .map_or_else(|_| Value::String(elegido.0.clone()), Value::Number),
                _ => Value::String(elegido.0.clone()),
            })
        }
        Tipo::Texto => Ok(Value::String(texto.to_owned())),
        Tipo::Rotulo => Err(malo("no se puede cambiar")),
    }
}

/// Si una propiedad se muestra según su `condicion` y los valores de ahora. Entiende lo que usan
/// los fondos: `a.value`, `!a.value`, `a.value == 1`, `!=`, `&&`, `||` y paréntesis sueltos.
/// Lo que no entiende, se muestra.
pub fn visible(condicion: Option<&str>, valores: &Map<String, Value>) -> bool {
    let Some(c) = condicion else { return true };
    let limpia: String = c.chars().filter(|c| !matches!(c, '(' | ')')).collect();
    limpia.split("||").any(|o| {
        o.split("&&")
            .all(|t| termino(t.trim(), valores).unwrap_or(true))
    })
}

fn termino(texto: &str, valores: &Map<String, Value>) -> Option<bool> {
    let (negado, texto) = match texto.strip_prefix('!') {
        Some(resto) if !resto.starts_with('=') => (true, resto.trim()),
        _ => (false, texto),
    };
    let (izquierda, op, derecha) = ["===", "!==", "==", "!=", ">=", "<=", ">", "<"]
        .iter()
        .find_map(|op| {
            texto
                .split_once(op)
                .map(|(a, b)| (a.trim(), Some(*op), b.trim()))
        })
        .unwrap_or((texto, None, ""));
    let clave = izquierda.strip_suffix(".value")?;
    let valor = valores.get(clave)?;
    let r = match op {
        None => match valor {
            Value::Bool(b) => *b,
            Value::Number(n) => n.as_f64() != Some(0.0),
            Value::String(s) => !s.is_empty(),
            _ => false,
        },
        Some(op) => {
            let literal = derecha.trim_matches(|c| c == '\'' || c == '"');
            let (a, b) = (en_texto(valor), literal.to_owned());
            let numeros = a.parse::<f64>().ok().zip(b.parse::<f64>().ok());
            match (op, numeros) {
                ("==" | "===", Some((x, y))) => (x - y).abs() < f64::EPSILON,
                ("!=" | "!==", Some((x, y))) => (x - y).abs() >= f64::EPSILON,
                ("==" | "===", None) => a == b,
                ("!=" | "!==", None) => a != b,
                (">", Some((x, y))) => x > y,
                ("<", Some((x, y))) => x < y,
                (">=", Some((x, y))) => x >= y,
                ("<=", Some((x, y))) => x <= y,
                _ => return None,
            }
        }
    };
    Some(r != negado)
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use serde_json::json;

    fn proyecto() -> Value {
        json!({"general": {"properties": {
            "color": {"type": "color", "text": "ui_browse_properties_scheme_color", "value": "0 0 0", "order": 2},
            "vel": {"type": "slider", "text": "<b>Velocidad</b>", "value": 1, "min": 0, "max": 2, "order": 1},
            "modo": {"type": "combo", "text": "Modo", "value": 0, "order": 3,
                     "options": [{"label": "Uno", "value": 0}, {"label": "Dos", "value": 1}]},
            "ver": {"type": "bool", "text": "Ver", "value": true, "order": 4, "condition": "modo.value == 1"},
            "titulo": {"type": "text", "text": "<h2>Sección</h2>", "order": 0}
        }}})
    }

    #[test]
    fn lee_en_orden_y_limpia_los_textos() {
        let p = de_proyecto(&proyecto());
        let claves: Vec<&str> = p.iter().map(|p| p.clave.as_str()).collect();
        assert_eq!(claves, ["titulo", "vel", "color", "modo", "ver"]);
        assert_eq!(
            (p[0].tipo.clone(), p[0].texto.as_str()),
            (Tipo::Rotulo, "Sección")
        );
        assert_eq!(p[1].texto, "Velocidad");
        assert_eq!(p[2].texto, "Color del tema");
        assert_eq!(p[4].condicion.as_deref(), Some("modo.value == 1"));
    }

    #[test]
    fn comprueba_cada_tipo() {
        let p = de_proyecto(&proyecto());
        let por = |c: &str| p.iter().find(|p| p.clave == c).unwrap();
        assert_eq!(interpretar(por("vel"), "1,5").unwrap(), json!(1.5));
        assert!(interpretar(por("vel"), "3").is_err());
        assert_eq!(
            interpretar(por("color"), "#ff0000").unwrap(),
            json!("1.0000 0.0000 0.0000")
        );
        assert!(interpretar(por("color"), "2 0 0").is_err());
        assert_eq!(interpretar(por("modo"), "dos").unwrap(), json!(1));
        assert!(interpretar(por("modo"), "tres").is_err());
        assert_eq!(interpretar(por("ver"), "no").unwrap(), json!(false));
        assert!(interpretar(por("titulo"), "x").is_err());
    }

    #[test]
    fn condiciones_como_las_de_los_fondos() {
        let v: Map<String, Value> = serde_json::from_value(json!({
            "a": true, "b": false, "modo": 1, "estilo": "gothic"
        }))
        .unwrap();
        assert!(visible(None, &v));
        assert!(visible(Some("a.value"), &v));
        assert!(!visible(Some("a.value && b.value"), &v));
        assert!(visible(Some("b.value || modo.value == 1"), &v));
        assert!(visible(Some("!b.value"), &v));
        assert!(visible(Some("(estilo.value == 'gothic')"), &v));
        assert!(!visible(Some("modo.value != 1"), &v));
        assert!(visible(Some("cosa rara"), &v));
    }

    #[test]
    fn guarda_y_borra_si_no_queda_nada() {
        let dir = std::env::temp_dir().join(format!("wallux-ajustes-{}", std::process::id()));
        let ruta = dir.join("1.json");
        let mut m = Map::new();
        m.insert("vel".into(), json!(2));
        guardar(&ruta, &m).unwrap();
        assert_eq!(cargar(&ruta), m);
        guardar(&ruta, &Map::new()).unwrap();
        assert!(!ruta.exists() && cargar(&ruta).is_empty());
        std::fs::remove_dir_all(dir).unwrap();
    }
}
