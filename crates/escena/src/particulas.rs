//! Sistemas de partículas de Wallpaper Engine (`objects[].particle` → `particles/*.json`):
//! definición (emisores, inicializadores, operadores) y simulación en la CPU. Pura y determinista
//! con la semilla dada, para poder probarla.
//!
//! Se simula en coordenadas de escena (`y` hacia arriba) relativas al origen del objeto.

use std::collections::BTreeMap;
use std::sync::Arc;

use serde_json::Value;

use crate::escena::Mezcla;
use crate::tex::Textura;
use crate::valores::{numero, vector_n};

#[derive(Debug, Clone, PartialEq)]
pub enum Emisor {
    /// Caja: posición al azar en ±`maximo` (sin entrar en ±`minimo`).
    Caja {
        tasa: f32,
        minimo: [f32; 3],
        maximo: [f32; 3],
        origen: [f32; 3],
    },
    /// Esfera: dirección al azar y radio entre `minimo` y `maximo`.
    Esfera {
        tasa: f32,
        minimo: f32,
        maximo: f32,
        origen: [f32; 3],
    },
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rango<const N: usize> {
    pub min: [f32; N],
    pub max: [f32; N],
}

#[derive(Debug, Clone, PartialEq)]
pub enum Operador {
    Movimiento {
        gravedad: [f32; 3],
        arrastre: f32,
    },
    /// Aparece y se desvanece: fracciones de la vida.
    Desvanecer {
        entrada: f32,
        salida: f32,
    },
    /// Escala del tamaño entre dos momentos de la vida.
    CambioTamano {
        desde: f32,
        hasta: f32,
        inicio: f32,
        fin: f32,
    },
    CambioAlfa {
        desde: f32,
        hasta: f32,
        inicio: f32,
        fin: f32,
    },
    CambioColor {
        desde: [f32; 3],
        hasta: [f32; 3],
        inicio: f32,
        fin: f32,
    },
    Giro,
    /// Oscila la posición: frecuencia (Hz) y amplitud por eje.
    Oscilar {
        frecuencia: Rango<1>,
        escala: Rango<1>,
        mascara: [f32; 3],
    },
}

#[derive(Debug, Clone)]
pub struct Definicion {
    pub maximo: usize,
    /// Segundos simulados de antemano (`starttime`), para no empezar vacío.
    pub precalentar: f32,
    pub emisores: Vec<Emisor>,
    pub vida: Rango<1>,
    pub tam: Rango<1>,
    pub velocidad: Rango<3>,
    /// Color de 0 a 1.
    pub color: Rango<3>,
    pub alfa: Rango<1>,
    pub giro: Rango<1>,
    pub velocidad_giro: Rango<1>,
    pub operadores: Vec<Operador>,
    pub textura: Arc<Textura>,
    pub mezcla: Mezcla,
    /// Lo que no se sabe simular aún (nombre → veces).
    pub omitido: BTreeMap<String, usize>,
}

fn rango1(v: &Value, defecto: [f32; 2]) -> Rango<1> {
    Rango {
        min: [numero(v.get("min"), defecto[0])],
        max: [numero(v.get("max"), defecto[1])],
    }
}

fn rango3(v: &Value, defecto: [f32; 3]) -> Rango<3> {
    Rango {
        min: vector_n(v.get("min"), defecto),
        max: vector_n(v.get("max"), defecto),
    }
}

fn emisor(e: &Value, omitir: &mut dyn FnMut(String)) -> Option<Emisor> {
    let tasa = numero(e.get("rate"), 5.0).max(0.0);
    let origen = vector_n(e.get("origin"), [0.0; 3]);
    match e.get("name").and_then(Value::as_str).unwrap_or("") {
        "boxrandom" => Some(Emisor::Caja {
            tasa,
            minimo: vector_n(e.get("distancemin"), [0.0; 3]),
            maximo: vector_n(e.get("distancemax"), [0.0; 3]),
            origen,
        }),
        "sphererandom" => Some(Emisor::Esfera {
            tasa,
            minimo: numero(e.get("distancemin"), 0.0),
            maximo: numero(e.get("distancemax"), 0.0),
            origen,
        }),
        otro => {
            omitir(format!("emisor {otro}"));
            None
        }
    }
}

fn operador(o: &Value, omitir: &mut dyn FnMut(String)) -> Option<Operador> {
    let tramo = |defecto_desde: f32, defecto_hasta: f32| {
        (
            numero(o.get("startvalue"), defecto_desde),
            numero(o.get("endvalue"), defecto_hasta),
            numero(o.get("starttime"), 0.0),
            numero(o.get("endtime"), 1.0),
        )
    };
    Some(match o.get("name").and_then(Value::as_str).unwrap_or("") {
        "movement" => Operador::Movimiento {
            gravedad: vector_n(o.get("gravity"), [0.0; 3]),
            arrastre: numero(o.get("drag"), 0.0),
        },
        "alphafade" => Operador::Desvanecer {
            entrada: numero(o.get("fadeintime"), 0.5),
            salida: numero(o.get("fadeouttime"), 0.5),
        },
        "sizechange" => {
            let (desde, hasta, inicio, fin) = tramo(1.0, 0.0);
            Operador::CambioTamano {
                desde,
                hasta,
                inicio,
                fin,
            }
        }
        "alphachange" => {
            let (desde, hasta, inicio, fin) = tramo(1.0, 0.0);
            Operador::CambioAlfa {
                desde,
                hasta,
                inicio,
                fin,
            }
        }
        "colorchange" => Operador::CambioColor {
            desde: vector_n(o.get("startvalue"), [1.0; 3]),
            hasta: vector_n(o.get("endvalue"), [1.0; 3]),
            inicio: numero(o.get("starttime"), 0.0),
            fin: numero(o.get("endtime"), 1.0),
        },
        "angularmovement" => Operador::Giro,
        "oscillateposition" => Operador::Oscilar {
            frecuencia: Rango {
                min: [numero(o.get("frequencymin"), 0.0)],
                max: [numero(o.get("frequencymax"), 1.0)],
            },
            escala: Rango {
                min: [numero(o.get("scalemin"), 0.0)],
                max: [numero(o.get("scalemax"), 1.0)],
            },
            mascara: vector_n(o.get("mask"), [1.0, 1.0, 0.0]),
        },
        otro => {
            omitir(format!("operador {otro}"));
            return None;
        }
    })
}

impl Definicion {
    /// Lee `particles/*.json` ya cargado; `textura` y `mezcla` salen de su material.
    pub fn leer(json: &Value, textura: Arc<Textura>, mezcla: Mezcla) -> Self {
        let lista = |clave: &str| {
            json.get(clave)
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default()
        };
        let mut omitido = BTreeMap::new();
        let mut omitir = |que: String| *omitido.entry(que).or_insert(0) += 1;
        let mut d = Definicion {
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            maximo: numero(json.get("maxcount"), 100.0).clamp(1.0, 20_000.0) as usize,
            precalentar: numero(json.get("starttime"), 0.0).clamp(0.0, 30.0),
            emisores: Vec::new(),
            vida: Rango {
                min: [1.0],
                max: [1.0],
            },
            tam: Rango {
                min: [20.0],
                max: [20.0],
            },
            velocidad: Rango {
                min: [0.0; 3],
                max: [0.0; 3],
            },
            color: Rango {
                min: [1.0; 3],
                max: [1.0; 3],
            },
            alfa: Rango {
                min: [1.0],
                max: [1.0],
            },
            giro: Rango {
                min: [0.0],
                max: [0.0],
            },
            velocidad_giro: Rango {
                min: [0.0],
                max: [0.0],
            },
            operadores: Vec::new(),
            textura,
            mezcla,
            omitido: BTreeMap::new(),
        };
        d.emisores = lista("emitter")
            .iter()
            .filter_map(|e| emisor(e, &mut omitir))
            .collect();
        for i in lista("initializer") {
            d.inicializar(&i, &mut omitir);
        }
        d.operadores = lista("operator")
            .iter()
            .filter_map(|o| operador(o, &mut omitir))
            .collect();
        for r in lista("renderer") {
            match r.get("name").and_then(Value::as_str).unwrap_or("") {
                "sprite" => {}
                otro => omitir(format!("dibujo {otro} (se pinta como sprite)")),
            }
        }
        d.omitido = omitido;
        d
    }

    fn inicializar(&mut self, i: &Value, omitir: &mut dyn FnMut(String)) {
        match i.get("name").and_then(Value::as_str).unwrap_or("") {
            "lifetimerandom" => self.vida = rango1(i, [1.0, 1.0]),
            "sizerandom" => self.tam = rango1(i, [20.0, 20.0]),
            "velocityrandom" => self.velocidad = rango3(i, [0.0; 3]),
            "colorrandom" => {
                let r = rango3(i, [255.0; 3]);
                self.color = Rango {
                    min: r.min.map(|c| c / 255.0),
                    max: r.max.map(|c| c / 255.0),
                };
            }
            "alpharandom" => self.alfa = rango1(i, [1.0, 1.0]),
            "rotationrandom" => {
                let r = rango3(i, [0.0; 3]);
                self.giro = Rango {
                    min: [r.min[2]],
                    max: [r.max[2]],
                };
            }
            "angularvelocityrandom" => {
                let r = rango3(i, [0.0; 3]);
                self.velocidad_giro = Rango {
                    min: [r.min[2]],
                    max: [r.max[2]],
                };
            }
            otro => omitir(format!("inicializador {otro}")),
        }
    }

    /// Aplica `instanceoverride` del objeto en la escena (multiplicadores).
    #[must_use]
    pub fn con_ajustes(mut self, ajustes: Option<&Value>) -> Self {
        let Some(a) = ajustes else { return self };
        let factor = |clave: &str| numero(a.get(clave), 1.0);
        #[allow(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            clippy::cast_precision_loss
        )]
        {
            self.maximo = ((self.maximo as f32) * factor("count")).clamp(1.0, 20_000.0) as usize;
        }
        let tasa = factor("rate") * factor("count");
        for e in &mut self.emisores {
            match e {
                Emisor::Caja { tasa: t, .. } | Emisor::Esfera { tasa: t, .. } => *t *= tasa,
            }
        }
        let escalar = |r: &mut Rango<1>, f: f32| {
            r.min[0] *= f;
            r.max[0] *= f;
        };
        escalar(&mut self.vida, factor("lifetime"));
        escalar(&mut self.tam, factor("size"));
        escalar(&mut self.alfa, factor("alpha"));
        let rapidez = factor("speed");
        for v in self
            .velocidad
            .min
            .iter_mut()
            .chain(self.velocidad.max.iter_mut())
        {
            *v *= rapidez;
        }
        let color = vector_n(a.get("color"), [1.0; 3]);
        for (c, f) in self.color.min.iter_mut().zip(color) {
            *c *= f;
        }
        for (c, f) in self.color.max.iter_mut().zip(color) {
            *c *= f;
        }
        self
    }
}

/// Una partícula viva.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Particula {
    pub posicion: [f32; 3],
    pub velocidad: [f32; 3],
    pub vida: f32,
    pub edad: f32,
    pub tam_inicial: f32,
    pub alfa_inicial: f32,
    pub color_inicial: [f32; 3],
    pub giro: f32,
    pub velocidad_giro: f32,
    /// Fase y parámetros de la oscilación, fijados al nacer.
    pub oscilacion: [f32; 3],
    // Valores ya calculados para pintar.
    pub tam: f32,
    pub alfa: f32,
    pub color: [f32; 3],
    pub desplazamiento: [f32; 3],
}

/// Generador pseudoaleatorio pequeño (xorshift32).
#[derive(Debug, Clone)]
pub struct Azar(u32);

impl Azar {
    pub fn nuevo(semilla: u32) -> Self {
        Self(semilla.max(1))
    }

    /// Entre 0 y 1.
    pub fn unidad(&mut self) -> f32 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.0 = x;
        #[allow(clippy::cast_precision_loss)]
        let v = (x >> 8) as f32 / (1u32 << 24) as f32;
        v
    }

    pub fn entre(&mut self, a: f32, b: f32) -> f32 {
        a + (b - a) * self.unidad()
    }
}

fn tramo(fraccion: f32, inicio: f32, fin: f32) -> f32 {
    if fin <= inicio {
        return if fraccion >= fin { 1.0 } else { 0.0 };
    }
    ((fraccion - inicio) / (fin - inicio)).clamp(0.0, 1.0)
}

/// Aplica un operador a una partícula (`fraccion` = edad / vida).
fn aplicar(o: &Operador, p: &mut Particula, fraccion: f32, dt: f32) {
    match *o {
        Operador::Movimiento { gravedad, arrastre } => {
            let frenado = (1.0 - arrastre * dt).max(0.0);
            for ((v, pos), g) in p.velocidad.iter_mut().zip(&mut p.posicion).zip(gravedad) {
                *v = (*v + g * dt) * frenado;
                *pos += *v * dt;
            }
        }
        Operador::Desvanecer { entrada, salida } => {
            let dentro = if entrada > 0.0 {
                (fraccion / entrada).min(1.0)
            } else {
                1.0
            };
            let fuera = if salida < 1.0 {
                ((1.0 - fraccion) / (1.0 - salida)).min(1.0)
            } else {
                1.0
            };
            p.alfa *= dentro.min(fuera).max(0.0);
        }
        Operador::CambioTamano {
            desde,
            hasta,
            inicio,
            fin,
        } => {
            p.tam *= desde + (hasta - desde) * tramo(fraccion, inicio, fin);
        }
        Operador::CambioAlfa {
            desde,
            hasta,
            inicio,
            fin,
        } => {
            p.alfa *= desde + (hasta - desde) * tramo(fraccion, inicio, fin);
        }
        Operador::CambioColor {
            desde,
            hasta,
            inicio,
            fin,
        } => {
            let f = tramo(fraccion, inicio, fin);
            for ((c, d), h) in p.color.iter_mut().zip(desde).zip(hasta) {
                *c *= d + (h - d) * f;
            }
        }
        Operador::Giro => p.giro += p.velocidad_giro * dt,
        Operador::Oscilar {
            frecuencia,
            escala,
            mascara,
        } => {
            let hz = frecuencia.min[0] + (frecuencia.max[0] - frecuencia.min[0]) * p.oscilacion[0];
            let amplitud = escala.min[0] + (escala.max[0] - escala.min[0]) * p.oscilacion[1];
            let onda = (p.edad * hz * std::f32::consts::TAU + p.oscilacion[2]).sin() * amplitud;
            for (d, m) in p.desplazamiento.iter_mut().zip(mascara) {
                *d += onda * m;
            }
        }
    }
}

#[derive(Debug, Clone)]
pub struct Sistema {
    pub definicion: Definicion,
    pub particulas: Vec<Particula>,
    acumulado: Vec<f32>,
    azar: Azar,
}

impl Sistema {
    pub fn nuevo(definicion: Definicion, semilla: u32) -> Self {
        let mut s = Self {
            acumulado: vec![0.0; definicion.emisores.len()],
            particulas: Vec::with_capacity(definicion.maximo),
            definicion,
            azar: Azar::nuevo(semilla),
        };
        let mut t = s.definicion.precalentar;
        while t > 0.0 {
            let paso = t.min(1.0 / 30.0);
            s.avanzar(paso);
            t -= paso;
        }
        s
    }

    fn nacer(&mut self, emisor: usize) {
        let d = &self.definicion;
        let a = &mut self.azar;
        let posicion = match d.emisores[emisor] {
            Emisor::Caja {
                minimo,
                maximo,
                origen,
                ..
            } => {
                let mut p = [0.0; 3];
                for i in 0..3 {
                    let lado = if a.unidad() < 0.5 { -1.0 } else { 1.0 };
                    p[i] = origen[i] + lado * a.entre(minimo[i].min(maximo[i]), maximo[i]);
                }
                p
            }
            Emisor::Esfera {
                minimo,
                maximo,
                origen,
                ..
            } => {
                let angulo = a.entre(0.0, std::f32::consts::TAU);
                let radio = a.entre(minimo, maximo);
                [
                    origen[0] + angulo.cos() * radio,
                    origen[1] + angulo.sin() * radio,
                    origen[2],
                ]
            }
        };
        let r3 = |a: &mut Azar, r: Rango<3>| {
            [
                a.entre(r.min[0], r.max[0]),
                a.entre(r.min[1], r.max[1]),
                a.entre(r.min[2], r.max[2]),
            ]
        };
        let vida = a.entre(d.vida.min[0], d.vida.max[0]).max(0.01);
        let tam = a.entre(d.tam.min[0], d.tam.max[0]);
        let alfa = a.entre(d.alfa.min[0], d.alfa.max[0]);
        let velocidad = r3(a, d.velocidad);
        let color = r3(a, d.color);
        let giro = a.entre(d.giro.min[0], d.giro.max[0]);
        let velocidad_giro = a.entre(d.velocidad_giro.min[0], d.velocidad_giro.max[0]);
        let oscilacion = [a.unidad(), a.unidad(), a.entre(0.0, std::f32::consts::TAU)];
        self.particulas.push(Particula {
            posicion,
            velocidad,
            vida,
            edad: 0.0,
            tam_inicial: tam,
            alfa_inicial: alfa,
            color_inicial: color,
            giro,
            velocidad_giro,
            oscilacion,
            tam,
            alfa,
            color,
            desplazamiento: [0.0; 3],
        });
    }

    /// Avanza `dt` segundos: mueve, envejece, quita las muertas y hace nacer las nuevas.
    pub fn avanzar(&mut self, dt: f32) {
        let dt = dt.clamp(0.0, 0.25);
        for p in &mut self.particulas {
            p.edad += dt;
        }
        self.particulas.retain(|p| p.edad < p.vida);
        for (i, emisor) in self.definicion.emisores.iter().enumerate() {
            let tasa = match emisor {
                Emisor::Caja { tasa, .. } | Emisor::Esfera { tasa, .. } => *tasa,
            };
            self.acumulado[i] += tasa * dt;
        }
        for i in 0..self.acumulado.len() {
            while self.acumulado[i] >= 1.0 {
                self.acumulado[i] -= 1.0;
                if self.particulas.len() < self.definicion.maximo {
                    self.nacer(i);
                }
            }
        }
        let operadores = &self.definicion.operadores;
        for p in &mut self.particulas {
            let fraccion = (p.edad / p.vida).clamp(0.0, 1.0);
            p.tam = p.tam_inicial;
            p.alfa = p.alfa_inicial;
            p.color = p.color_inicial;
            p.desplazamiento = [0.0; 3];
            for o in operadores {
                aplicar(o, p, fraccion, dt);
            }
        }
    }
}

#[cfg(test)]
#[allow(clippy::float_cmp)] // valores exactos de la definición
mod pruebas {
    use super::*;
    use crate::tex::Formato;
    use serde_json::json;

    fn textura() -> Arc<Textura> {
        Arc::new(Textura {
            formato: Formato::Rgba8888,
            banderas: 0,
            ancho: 1,
            alto: 1,
            ancho_imagen: 1,
            alto_imagen: 1,
            rgba: vec![255; 4],
            otras_imagenes: Vec::new(),
            bloques: None,
            fotogramas: Vec::new(),
        })
    }

    fn nieve() -> Value {
        json!({
            "maxcount": 50,
            "starttime": 2,
            "emitter": [{"name": "boxrandom", "rate": 20, "distancemax": "100 10 0",
                         "origin": "0 50 0"}],
            "initializer": [
                {"name": "lifetimerandom", "min": 3, "max": 3},
                {"name": "sizerandom", "min": 4, "max": 8},
                {"name": "velocityrandom", "min": "0 -20 0", "max": "0 -20 0"},
                {"name": "colorrandom", "min": "255 128 0", "max": "255 128 0"},
                {"name": "turbulentvelocityrandom"}
            ],
            "operator": [
                {"name": "movement", "gravity": "0 -10 0"},
                {"name": "alphafade", "fadeintime": 0.1, "fadeouttime": 0.9},
                {"name": "turbulence"}
            ],
            "renderer": [{"name": "sprite"}]
        })
    }

    #[test]
    fn lee_la_definicion_y_anota_lo_que_no_sabe() {
        let d = Definicion::leer(&nieve(), textura(), Mezcla::Aditiva);
        assert_eq!(d.maximo, 50);
        assert_eq!(d.emisores.len(), 1);
        assert_eq!(d.color.min, [1.0, 128.0 / 255.0, 0.0]);
        assert_eq!(d.operadores.len(), 2);
        let omitido: Vec<_> = d.omitido.keys().map(String::as_str).collect();
        assert_eq!(
            omitido,
            [
                "inicializador turbulentvelocityrandom",
                "operador turbulence"
            ]
        );
        let d = d.con_ajustes(Some(&json!({"count": 0.5, "size": 2})));
        assert_eq!(d.maximo, 25);
        assert_eq!(d.tam.max, [16.0]);
    }

    #[test]
    fn simula_nacer_caer_y_morir() {
        let d = Definicion::leer(&nieve(), textura(), Mezcla::Aditiva);
        // Precalentado 2 s a 20 por segundo: unas 40 vivas.
        let mut s = Sistema::nuevo(d, 7);
        assert!(
            (38..=41).contains(&s.particulas.len()),
            "{}",
            s.particulas.len()
        );
        for p in &s.particulas {
            assert!(p.posicion[0].abs() <= 100.0);
            // Cae: empieza en y≈50±10 y va hacia abajo.
            assert!(p.posicion[1] <= 60.0);
            assert!(p.alfa >= 0.0 && p.alfa <= 1.0);
        }
        for _ in 0..300 {
            s.avanzar(1.0 / 30.0);
        }
        // Vida de 3 s a 20 por segundo: no pasa del máximo de 50.
        assert_eq!(s.particulas.len(), 50);
        assert!(s.particulas.iter().all(|p| p.edad < p.vida));
    }
}
