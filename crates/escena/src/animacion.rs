//! Animaciones por fotogramas clave de una propiedad (`{"animation": {"c0": […], "options": …}}`):
//! una curva por componente, con tiradores de Bézier entre fotogramas.

use serde_json::Value;

use crate::valores::{booleano, numero, vector};

#[derive(Debug, Clone, Copy, PartialEq)]
struct Clave {
    fotograma: f32,
    valor: f32,
    /// Tirador hacia el fotograma anterior y hacia el siguiente, relativos a este.
    atras: Option<[f32; 2]>,
    delante: Option<[f32; 2]>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Modo {
    Bucle,
    /// Ida y vuelta.
    Espejo,
    Una,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Animacion {
    canales: Vec<Vec<Clave>>,
    fps: f32,
    /// Duración en fotogramas.
    largo: f32,
    modo: Modo,
    /// No arranca hasta que un guion lo pida: se queda en el principio.
    parada: bool,
    /// Del último fotograma se vuelve al primero sin salto.
    cierra: bool,
    /// Lo que se suma a las curvas (`relative`).
    base: Vec<f32>,
}

fn clave(v: &Value) -> Option<Clave> {
    let tirador = |que: &str| {
        let t = v.get(que)?;
        booleano(t.get("enabled"), false)
            .then(|| [numero(t.get("x"), 0.0), numero(t.get("y"), 0.0)])
    };
    Some(Clave {
        fotograma: v
            .get("frame")
            .filter(|f| f.is_number())
            .map(|f| numero(Some(f), 0.0))?,
        valor: numero(v.get("value"), 0.0),
        atras: tirador("back"),
        delante: tirador("front"),
    })
}

impl Animacion {
    /// La animación de una propiedad de `scene.json`, si la tiene.
    pub fn leer(propiedad: &Value) -> Option<Self> {
        let a = propiedad.get("animation")?;
        let opciones = a.get("options")?;
        let canales: Vec<Vec<Clave>> = (0..4)
            .map_while(|i| a.get(format!("c{i}"))?.as_array())
            .map(|c| {
                let mut c: Vec<Clave> = c.iter().filter_map(clave).collect();
                c.sort_by(|a, b| a.fotograma.total_cmp(&b.fotograma));
                c
            })
            .collect();
        if canales.is_empty() || canales.iter().any(Vec::is_empty) {
            return None;
        }
        Some(Self {
            canales,
            fps: numero(opciones.get("fps"), 30.0).max(0.01),
            largo: numero(opciones.get("length"), 1.0).max(1.0),
            modo: match opciones.get("mode").and_then(Value::as_str) {
                Some("single") => Modo::Una,
                Some("mirror") => Modo::Espejo,
                _ => Modo::Bucle,
            },
            parada: booleano(opciones.get("startpaused"), false),
            cierra: booleano(opciones.get("wraploop"), false),
            base: if booleano(a.get("relative"), false) {
                vector(propiedad)
            } else {
                Vec::new()
            },
        })
    }

    /// Si todavía cambia a los `segundos`.
    pub fn viva(&self, segundos: f32) -> bool {
        !self.parada && (self.modo != Modo::Una || segundos * self.fps <= self.largo + 1.0)
    }

    /// Valor de cada componente a los `segundos`.
    pub fn en(&self, segundos: f32) -> Vec<f32> {
        let f = if self.parada {
            0.0
        } else {
            segundos * self.fps
        };
        let f = match self.modo {
            Modo::Una => f.min(self.largo),
            Modo::Bucle => f % self.largo,
            Modo::Espejo => {
                let x = f % (2.0 * self.largo);
                x.min(2.0 * self.largo - x)
            }
        };
        self.canales
            .iter()
            .enumerate()
            .map(|(i, c)| self.curva(c, f) + self.base.get(i).copied().unwrap_or(0.0))
            .collect()
    }

    fn curva(&self, claves: &[Clave], f: f32) -> f32 {
        let (primera, ultima) = (claves[0], claves[claves.len() - 1]);
        let corrida = |c: Clave, d: f32| Clave {
            fotograma: c.fotograma + d,
            ..c
        };
        match claves.iter().position(|c| c.fotograma > f) {
            Some(0) if self.cierra => entre(corrida(ultima, -self.largo), primera, f),
            Some(0) => primera.valor,
            Some(i) => entre(claves[i - 1], claves[i], f),
            None if self.cierra => entre(ultima, corrida(primera, self.largo), f),
            None => ultima.valor,
        }
    }
}

/// Valor de la curva entre dos fotogramas clave.
fn entre(a: Clave, b: Clave, f: f32) -> f32 {
    let tramo = b.fotograma - a.fotograma;
    if tramo <= 0.0 {
        return b.valor;
    }
    let [dx, dy] = a.delante.unwrap_or([0.0, 0.0]);
    let [ax, ay] = b.atras.unwrap_or([0.0, 0.0]);
    let (x1, y1) = (dx.clamp(0.0, tramo), a.valor + dy);
    let (x2, y2) = (tramo + ax.clamp(-tramo, 0.0), b.valor + ay);
    let bezier = |p: [f32; 4], t: f32| {
        let u = 1.0 - t;
        p[0] * u * u * u + 3.0 * p[1] * u * u * t + 3.0 * p[2] * u * t * t + p[3] * t * t * t
    };
    // `x` crece siempre con `t`: se busca por mitades.
    let (mut menor, mut mayor) = (0.0, 1.0);
    for _ in 0..20 {
        let t = f32::midpoint(menor, mayor);
        if bezier([0.0, x1, x2, tramo], t) < f - a.fotograma {
            menor = t;
        } else {
            mayor = t;
        }
    }
    bezier([a.valor, y1, y2, b.valor], f32::midpoint(menor, mayor))
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use serde_json::json;

    fn cerca(a: f32, b: f32) -> bool {
        (a - b).abs() < 0.02
    }

    #[test]
    fn sigue_los_fotogramas_clave() {
        let mut json = json!({
            "value": "10",
            "animation": {
                "c0": [{"frame": 0, "value": 0}, {"frame": 10, "value": 1}],
                "options": {"fps": 10, "length": 20, "mode": "single"}
            }
        });
        let a = Animacion::leer(&json).unwrap();
        assert!(cerca(a.en(0.0)[0], 0.0) && cerca(a.en(0.5)[0], 0.5));
        assert!(cerca(a.en(9.0)[0], 1.0) && a.viva(1.0) && !a.viva(9.0));
        json["animation"]["options"]["mode"] = json!("loop");
        json["animation"]["options"]["wraploop"] = json!(true);
        json["animation"]["relative"] = json!(true);
        let a = Animacion::leer(&json).unwrap();
        // Con cierre, del fotograma 10 al 20 vuelve a 0; y se suma el valor de base.
        assert!(cerca(a.en(1.5)[0], 10.5) && cerca(a.en(2.5)[0], 10.5));
        assert!(Animacion::leer(&json!({"value": 1})).is_none());
    }
}
