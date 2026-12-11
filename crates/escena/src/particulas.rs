//! Sistemas de partículas de Wallpaper Engine (`objects[].particle` → `particles/*.json`):
//! definición (emisores, inicializadores, operadores, hijos) y simulación en la CPU. Pura y
//! determinista con la semilla dada, para poder probarla.
//!
//! Se simula en coordenadas de escena (`y` hacia arriba) relativas al origen del objeto.

use std::collections::BTreeMap;
use std::f32::consts::{PI, TAU};
use std::sync::Arc;

use serde_json::Value;

use crate::escena::Mezcla;
use crate::tex::Textura;
use crate::valores::{crudo, numero, vector_n};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Forma {
    /// Posición al azar en ±`maximo` (sin entrar en ±`minimo`).
    Caja,
    /// Dirección al azar y radio entre `minimo` y `maximo`.
    Esfera,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Emisor {
    pub forma: Forma,
    /// Partículas por segundo.
    pub tasa: f32,
    /// Las que nacen de golpe al empezar.
    pub instantaneas: usize,
    /// Segundos que emite; 0 = siempre.
    pub duracion: f32,
    pub minimo: [f32; 3],
    pub maximo: [f32; 3],
    /// Cuánto cuenta cada eje.
    pub direcciones: [f32; 3],
    /// Distinto de 0: solo ese lado del eje.
    pub signo: [f32; 3],
    pub origen: [f32; 3],
    /// Velocidad de salida, alejándose del centro.
    pub rapidez: [f32; 2],
    /// Punto de control del que sale.
    pub control: usize,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rango<const N: usize> {
    pub min: [f32; N],
    pub max: [f32; N],
    /// Reparto: mayor que 1 = más cerca del mínimo.
    pub exponente: f32,
}

impl<const N: usize> Rango<N> {
    const fn fijo(v: f32) -> Self {
        Self {
            min: [v; N],
            max: [v; N],
            exponente: 1.0,
        }
    }

    fn azar(&self, a: &mut Azar) -> [f32; N] {
        std::array::from_fn(|i| {
            let x = a.unidad();
            let x = if (self.exponente - 1.0).abs() < 1e-6 {
                x
            } else {
                x.powf(self.exponente)
            };
            self.min[i] + (self.max[i] - self.min[i]) * x
        })
    }
}

/// `turbulentvelocityrandom`: velocidad inicial que cambia poco a poco de dirección.
#[derive(Debug, Clone, PartialEq)]
pub struct VelocidadTurbulenta {
    pub rapidez: [f32; 2],
    pub escala: f32,
    pub desvio: f32,
    pub tiempo: f32,
    pub fase: [f32; 2],
    pub adelante: [f32; 3],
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
    Giro {
        fuerza: f32,
        arrastre: f32,
    },
    /// Oscila la posición: frecuencia (Hz) y amplitud por eje.
    Oscilar {
        frecuencia: [f32; 2],
        escala: [f32; 2],
        mascara: [f32; 3],
    },
    OscilarAlfa {
        frecuencia: [f32; 2],
        escala: [f32; 2],
    },
    OscilarTamano {
        frecuencia: [f32; 2],
        escala: [f32; 2],
    },
    /// Empujones que cambian con el sitio y el tiempo.
    Turbulencia {
        rapidez: [f32; 2],
        escala: f32,
        tiempo: f32,
        mascara: [f32; 3],
    },
    /// Hacia un punto de control (o lejos, con `fuerza` negativa).
    Atraer {
        control: usize,
        origen: [f32; 3],
        fuerza: f32,
        umbral: f32,
    },
    Remolino {
        control: usize,
        origen: [f32; 3],
        eje: [f32; 3],
        distancias: [f32; 2],
        rapidez: [f32; 2],
    },
}

/// Cómo se pinta cada partícula.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Dibujo {
    Sprite,
    /// Alargada según su velocidad.
    Estela {
        longitud: f32,
        minima: f32,
        maxima: f32,
    },
    /// Una cinta que une todas en orden de nacimiento.
    Cuerda,
}

/// Qué fotograma de la textura se ve.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fotogramas {
    /// Se recorren a lo largo de la vida.
    Secuencia,
    /// Uno al azar, fijo.
    AlAzar,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PuntoDeControl {
    pub posicion: [f32; 3],
    /// Sigue al ratón.
    pub raton: bool,
}

/// Cuándo emite un sistema hijo.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TipoHijo {
    Fijo,
    /// Desde cada partícula viva del padre.
    Sigue,
    AlNacer,
    AlMorir,
}

#[derive(Debug, Clone)]
pub struct Hijo {
    pub tipo: TipoHijo,
    pub origen: [f32; 3],
    pub escala: f32,
    pub probabilidad: f32,
    pub definicion: Definicion,
}

/// Lo que sale del material de las partículas.
#[derive(Debug, Clone)]
pub struct Material {
    pub textura: Arc<Textura>,
    pub mezcla: Mezcla,
    /// `ui_editor_properties_overbright`.
    pub brillo: f32,
    /// Tiñe lo que tiene detrás, como un cristal.
    pub refracta: bool,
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
    pub turbulenta: Option<VelocidadTurbulenta>,
    /// Color de 0 a 1.
    pub color: Rango<3>,
    pub alfa: Rango<1>,
    pub giro: Rango<1>,
    pub velocidad_giro: Rango<1>,
    /// Reparte las partículas en fila entre los dos primeros puntos de control: cuántas.
    pub en_fila: Option<usize>,
    pub operadores: Vec<Operador>,
    pub controles: Vec<PuntoDeControl>,
    pub dibujo: Dibujo,
    pub fotogramas: Fotogramas,
    pub repeticiones: f32,
    pub material: Material,
    pub hijos: Vec<Hijo>,
    /// Lo que no se sabe simular aún (nombre → veces).
    pub omitido: BTreeMap<String, usize>,
}

fn rango<const N: usize>(v: &Value, defecto: [f32; 2]) -> Rango<N> {
    Rango {
        min: vector_n(v.get("min"), [defecto[0]; N]),
        max: vector_n(v.get("max"), [defecto[1]; N]),
        exponente: numero(v.get("exponent"), 1.0).max(0.01),
    }
}

/// `clavemin` y `clavemax`.
fn pareja(v: &Value, clave: &str, defecto: [f32; 2]) -> [f32; 2] {
    [
        numero(v.get(format!("{clave}min")), defecto[0]),
        numero(v.get(format!("{clave}max")), defecto[1]),
    ]
}

/// Entero no negativo pequeño.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn indice(v: Option<&Value>) -> usize {
    numero(v, 0.0).clamp(0.0, 100_000.0) as usize
}

fn nombre(v: &Value) -> &str {
    v.get("name").and_then(Value::as_str).unwrap_or("")
}

/// Vector en el que un número suelto vale para los tres ejes.
fn repetido(v: Option<&Value>) -> [f32; 3] {
    match v.map(crudo) {
        Some(Value::Number(_)) => [numero(v, 0.0); 3],
        _ => vector_n(v, [0.0; 3]),
    }
}

fn emisor(e: &Value, omitir: &mut dyn FnMut(String)) -> Option<Emisor> {
    let forma = match nombre(e) {
        "boxrandom" => Forma::Caja,
        "sphererandom" => Forma::Esfera,
        otro => {
            omitir(format!("emisor {otro}"));
            return None;
        }
    };
    Some(Emisor {
        forma,
        tasa: numero(e.get("rate"), 5.0).max(0.0),
        instantaneas: indice(e.get("instantaneous")),
        duracion: numero(e.get("duration"), 0.0),
        minimo: repetido(e.get("distancemin")),
        maximo: repetido(e.get("distancemax")),
        direcciones: vector_n(e.get("directions"), [1.0, 1.0, 0.0]),
        signo: vector_n(e.get("sign"), [0.0; 3]),
        origen: vector_n(e.get("origin"), [0.0; 3]),
        rapidez: pareja(e, "speed", [0.0, 0.0]),
        control: indice(e.get("controlpoint")),
    })
}

fn operador(o: &Value, omitir: &mut dyn FnMut(String)) -> Option<Operador> {
    let numero_de = |clave: &str, defecto: f32| numero(o.get(clave), defecto);
    let (desde, hasta) = (numero_de("startvalue", 1.0), numero_de("endvalue", 0.0));
    let (inicio, fin) = (numero_de("starttime", 0.0), numero_de("endtime", 1.0));
    Some(match nombre(o) {
        "movement" => Operador::Movimiento {
            gravedad: vector_n(o.get("gravity"), [0.0; 3]),
            arrastre: numero_de("drag", 0.0),
        },
        "alphafade" => Operador::Desvanecer {
            entrada: numero_de("fadeintime", 0.5),
            salida: numero_de("fadeouttime", 0.5),
        },
        "sizechange" => Operador::CambioTamano {
            desde,
            hasta,
            inicio,
            fin,
        },
        "alphachange" => Operador::CambioAlfa {
            desde,
            hasta,
            inicio,
            fin,
        },
        "colorchange" => Operador::CambioColor {
            desde: vector_n(o.get("startvalue"), [1.0; 3]),
            hasta: vector_n(o.get("endvalue"), [1.0; 3]),
            inicio,
            fin,
        },
        "angularmovement" => Operador::Giro {
            fuerza: vector_n(o.get("force"), [0.0; 3])[2],
            arrastre: numero_de("drag", 0.0),
        },
        "oscillateposition" => Operador::Oscilar {
            frecuencia: pareja(o, "frequency", [0.0, 5.0]),
            escala: pareja(o, "scale", [0.0, 10.0]),
            mascara: vector_n(o.get("mask"), [1.0, 1.0, 0.0]),
        },
        "oscillatealpha" => Operador::OscilarAlfa {
            frecuencia: pareja(o, "frequency", [0.0, 10.0]),
            escala: pareja(o, "scale", [0.0, 1.0]),
        },
        "oscillatesize" => Operador::OscilarTamano {
            frecuencia: pareja(o, "frequency", [0.0, 10.0]),
            escala: pareja(o, "scale", [0.8, 1.2]),
        },
        "turbulence" => Operador::Turbulencia {
            rapidez: pareja(o, "speed", [500.0, 1000.0]),
            escala: numero_de("scale", 0.01),
            tiempo: numero_de("timescale", 1.0),
            mascara: vector_n(o.get("mask"), [1.0, 1.0, 0.0]),
        },
        "controlpointattract" => Operador::Atraer {
            control: indice(o.get("controlpoint")),
            origen: vector_n(o.get("origin"), [0.0; 3]),
            fuerza: numero_de("scale", 512.0),
            umbral: numero_de("threshold", 512.0),
        },
        "vortex" | "vortex_v2" => Operador::Remolino {
            control: indice(o.get("controlpoint")),
            origen: vector_n(o.get("offset"), [0.0; 3]),
            eje: vector_n(o.get("axis"), [0.0, 0.0, 1.0]),
            distancias: [
                numero_de("distanceinner", 500.0),
                numero_de("distanceouter", 650.0),
            ],
            rapidez: [
                numero_de("speedinner", 2500.0),
                numero_de("speedouter", 0.0),
            ],
        },
        otro => {
            omitir(format!("operador {otro}"));
            return None;
        }
    })
}

fn dibujo(r: &Value, omitir: &mut dyn FnMut(String)) -> Dibujo {
    match nombre(r) {
        "sprite" => Dibujo::Sprite,
        tipo @ ("spritetrail" | "ropetrail") => Dibujo::Estela {
            // La estela de cuerda dura `length` segundos de recorrido.
            longitud: numero(
                r.get("length"),
                if tipo == "ropetrail" { 0.5 } else { 0.05 },
            ),
            minima: numero(r.get("minlength"), 0.0),
            maxima: if tipo == "ropetrail" {
                f32::MAX
            } else {
                numero(r.get("maxlength"), 10.0)
            },
        },
        "rope" => Dibujo::Cuerda,
        otro => {
            omitir(format!("dibujo {otro} (se pinta como sprite)"));
            Dibujo::Sprite
        }
    }
}

impl Definicion {
    /// Lee `particles/*.json` ya cargado (sin los hijos).
    pub fn leer(json: &Value, material: Material) -> Self {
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
            vida: Rango::fijo(1.0),
            tam: Rango::fijo(20.0),
            velocidad: Rango::fijo(0.0),
            turbulenta: None,
            color: Rango::fijo(1.0),
            alfa: Rango::fijo(1.0),
            giro: Rango::fijo(0.0),
            velocidad_giro: Rango::fijo(0.0),
            en_fila: None,
            operadores: Vec::new(),
            controles: lista("controlpoint")
                .iter()
                .map(|c| PuntoDeControl {
                    posicion: vector_n(c.get("offset"), [0.0; 3]),
                    raton: indice(c.get("flags")) & 1 != 0,
                })
                .collect(),
            dibujo: Dibujo::Sprite,
            fotogramas: match json.get("animationmode").and_then(Value::as_str) {
                Some("randomframe") => Fotogramas::AlAzar,
                _ => Fotogramas::Secuencia,
            },
            repeticiones: numero(json.get("sequencemultiplier"), 1.0),
            material,
            hijos: Vec::new(),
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
        if let Some(r) = lista("renderer").first() {
            d.dibujo = dibujo(r, &mut omitir);
        }
        d.omitido = omitido;
        d
    }

    fn inicializar(&mut self, i: &Value, omitir: &mut dyn FnMut(String)) {
        match nombre(i) {
            "lifetimerandom" => self.vida = rango(i, [0.0, 1.0]),
            "sizerandom" => self.tam = rango(i, [0.0, 20.0]),
            "velocityrandom" => {
                self.velocidad = rango(i, [0.0, 0.0]);
            }
            "turbulentvelocityrandom" => {
                self.turbulenta = Some(VelocidadTurbulenta {
                    rapidez: pareja(i, "speed", [100.0, 250.0]),
                    escala: numero(i.get("scale"), 1.0),
                    desvio: numero(i.get("offset"), 0.0),
                    tiempo: numero(i.get("timescale"), 1.0),
                    fase: pareja(i, "phase", [0.0, 0.1]),
                    adelante: vector_n(i.get("forward"), [0.0, 1.0, 0.0]),
                });
            }
            "colorrandom" => {
                let r: Rango<3> = rango(i, [0.0, 255.0]);
                self.color = Rango {
                    min: r.min.map(|c| c / 255.0),
                    max: r.max.map(|c| c / 255.0),
                    exponente: r.exponente,
                };
            }
            "alpharandom" => self.alfa = rango(i, [0.05, 1.0]),
            "rotationrandom" => {
                let r: Rango<3> = Rango {
                    min: vector_n(i.get("min"), [0.0; 3]),
                    max: vector_n(i.get("max"), [0.0, 0.0, TAU]),
                    exponente: 1.0,
                };
                self.giro = Rango {
                    min: [r.min[2]],
                    max: [r.max[2]],
                    exponente: 1.0,
                };
            }
            "angularvelocityrandom" => {
                self.velocidad_giro = Rango {
                    min: [vector_n(i.get("min"), [0.0, 0.0, -5.0])[2]],
                    max: [vector_n(i.get("max"), [0.0, 0.0, 5.0])[2]],
                    exponente: 1.0,
                };
            }
            "mapsequencebetweencontrolpoints" => {
                self.en_fila = Some(indice(i.get("count")).max(2));
            }
            otro => omitir(format!("inicializador {otro}")),
        }
    }

    /// Aplica `instanceoverride` del objeto en la escena (multiplicadores), también a los hijos.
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
        let rapidez = factor("speed");
        for e in &mut self.emisores {
            e.tasa *= tasa;
            e.rapidez = e.rapidez.map(|v| v * rapidez);
        }
        let escalar = |r: &mut Rango<1>, f: f32| {
            r.min[0] *= f;
            r.max[0] *= f;
        };
        escalar(&mut self.vida, factor("lifetime"));
        escalar(&mut self.tam, factor("size"));
        escalar(&mut self.alfa, factor("alpha"));
        for v in self.velocidad.min.iter_mut().chain(&mut self.velocidad.max) {
            *v *= rapidez;
        }
        if let Some(t) = &mut self.turbulenta {
            t.rapidez = t.rapidez.map(|v| v * rapidez);
        }
        self.material.brillo *= factor("brightness");
        // El color no se multiplica: sustituye al de la partícula. `colorn` va de 0 a 1; `color`,
        // de 0 a 255 en las escenas viejas.
        if let Some(v) = a.get("colorn").or_else(|| a.get("color")) {
            let mut color = vector_n(Some(v), [1.0; 3]);
            if color.iter().any(|c| *c > 1.0) {
                color = color.map(|c| c / 255.0);
            }
            self.color.min = color;
            self.color.max = color;
        }
        for h in &mut self.hijos {
            h.definicion = h.definicion.clone().con_ajustes(ajustes);
        }
        self
    }

    /// Dónde está un punto de control; el ratón, en coordenadas del objeto.
    fn control(&self, i: usize, raton: Option<[f32; 2]>) -> [f32; 3] {
        let Some(c) = self.controles.get(i) else {
            return [0.0; 3];
        };
        match raton.filter(|_| c.raton) {
            Some([x, y]) => [x + c.posicion[0], y + c.posicion[1], c.posicion[2]],
            None => c.posicion,
        }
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
    /// Números al azar fijados al nacer (oscilaciones, fotograma…): dos de 0 a 1 y un ángulo.
    pub azar: [f32; 3],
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

/// Ruido suave entre −1 y 1, aproximado con senos que no cuadran entre sí.
fn ruido(x: f32) -> f32 {
    ((x * 1.7).sin() + (x * 2.9 + 1.3).sin() * 0.6 + (x * 0.63 + 4.1).sin()) / 2.6
}

fn mezclar([a, b]: [f32; 2], f: f32) -> f32 {
    a + (b - a) * f
}

fn tramo(fraccion: f32, inicio: f32, fin: f32) -> f32 {
    if fin <= inicio {
        return if fraccion >= fin { 1.0 } else { 0.0 };
    }
    ((fraccion - inicio) / (fin - inicio)).clamp(0.0, 1.0)
}

/// Lo que necesita un operador además de la partícula.
struct Paso<'a> {
    definicion: &'a Definicion,
    raton: Option<[f32; 2]>,
    /// Edad / vida.
    fraccion: f32,
    tiempo: f32,
    dt: f32,
}

impl Paso<'_> {
    /// Vector de `p` al punto de control más `origen`, y su largo.
    fn hacia(&self, p: &Particula, control: usize, origen: [f32; 3]) -> ([f32; 3], f32) {
        let c = self.definicion.control(control, self.raton);
        let d: [f32; 3] = std::array::from_fn(|i| c[i] + origen[i] - p.posicion[i]);
        let largo = d.iter().map(|x| x * x).sum::<f32>().sqrt();
        (d, largo)
    }

    /// Aplica un operador a una partícula.
    // Un caso por operador, con las letras de las cuentas de siempre.
    #[allow(clippy::too_many_lines, clippy::many_single_char_names)]
    fn aplicar(&self, o: &Operador, p: &mut Particula) {
        let (fraccion, dt) = (self.fraccion, self.dt);
        let onda = |frecuencia: [f32; 2]| {
            (p.edad * mezclar(frecuencia, p.azar[0]) * TAU + p.azar[2]).sin()
        };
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
            } => p.tam *= mezclar([desde, hasta], tramo(fraccion, inicio, fin)),
            Operador::CambioAlfa {
                desde,
                hasta,
                inicio,
                fin,
            } => p.alfa *= mezclar([desde, hasta], tramo(fraccion, inicio, fin)),
            Operador::CambioColor {
                desde,
                hasta,
                inicio,
                fin,
            } => {
                let f = tramo(fraccion, inicio, fin);
                for ((c, d), h) in p.color.iter_mut().zip(desde).zip(hasta) {
                    *c *= mezclar([d, h], f);
                }
            }
            Operador::Giro { fuerza, arrastre } => {
                p.velocidad_giro =
                    (p.velocidad_giro + fuerza * dt) * (1.0 - arrastre * dt).max(0.0);
                p.giro += p.velocidad_giro * dt;
            }
            Operador::Oscilar {
                frecuencia,
                escala,
                mascara,
            } => {
                let d = onda(frecuencia) * mezclar(escala, p.azar[1]);
                for (x, m) in p.desplazamiento.iter_mut().zip(mascara) {
                    *x += d * m;
                }
            }
            Operador::OscilarAlfa { frecuencia, escala } => {
                p.alfa *= mezclar(escala, onda(frecuencia) * 0.5 + 0.5);
            }
            Operador::OscilarTamano { frecuencia, escala } => {
                p.tam *= mezclar(escala, onda(frecuencia) * 0.5 + 0.5);
            }
            Operador::Turbulencia {
                rapidez,
                escala,
                tiempo,
                mascara,
            } => {
                let fuerza = mezclar(rapidez, p.azar[1]) * dt;
                let [x, y, _] = p.posicion.map(|c| c * escala);
                let t = self.tiempo * tiempo * 0.1;
                // Derivadas cruzadas de un potencial, para que no se amontonen.
                let empuje = [
                    ruido(y * 2.0 + t) + ruido(x + y - t),
                    ruido(x * 2.0 - t + 5.0) + ruido(x - y + t + 9.0),
                    0.0,
                ];
                for ((v, e), m) in p.velocidad.iter_mut().zip(empuje).zip(mascara) {
                    *v += e * m * fuerza;
                }
            }
            Operador::Atraer {
                control,
                origen,
                fuerza,
                umbral,
            } => {
                let (d, largo) = self.hacia(p, control, origen);
                if largo < umbral && largo > 1e-3 {
                    for (v, d) in p.velocidad.iter_mut().zip(d) {
                        *v += d / largo * fuerza * dt;
                    }
                }
            }
            Operador::Remolino {
                control,
                origen,
                eje,
                distancias,
                rapidez,
            } => {
                let (d, largo) = self.hacia(p, control, origen);
                if largo < 1e-3 {
                    return;
                }
                let f = tramo(largo, distancias[0], distancias[1]);
                let fuerza = mezclar(rapidez, f) * dt / largo;
                let empuje = [
                    eje[2] * d[1] - eje[1] * d[2],
                    eje[0] * d[2] - eje[2] * d[0],
                    eje[1] * d[0] - eje[0] * d[1],
                ];
                for (v, e) in p.velocidad.iter_mut().zip(empuje) {
                    *v += e * fuerza;
                }
            }
        }
    }
}

/// Desde dónde emite un sistema en un paso.
#[derive(Debug, Clone, Copy)]
pub enum Salidas<'a> {
    /// Desde su origen.
    Propia,
    /// A la vez desde todos estos sitios.
    Desde(&'a [[f32; 3]]),
    /// De golpe, una vez en cada uno.
    DeGolpe(&'a [[f32; 3]]),
}

#[derive(Debug, Clone)]
pub struct Sistema {
    pub definicion: Definicion,
    pub particulas: Vec<Particula>,
    /// Dónde nacieron y murieron partículas en el último paso (para los hijos).
    pub nacidas: Vec<[f32; 3]>,
    pub muertas: Vec<[f32; 3]>,
    /// El ratón en coordenadas del objeto.
    pub raton: Option<[f32; 2]>,
    acumulado: Vec<f32>,
    tiempo: f32,
    contador: usize,
    azar: Azar,
}

impl Sistema {
    pub fn nuevo(definicion: Definicion, semilla: u32) -> Self {
        Self {
            acumulado: vec![0.0; definicion.emisores.len()],
            particulas: Vec::with_capacity(definicion.maximo),
            nacidas: Vec::new(),
            muertas: Vec::new(),
            raton: None,
            definicion,
            tiempo: 0.0,
            contador: 0,
            azar: Azar::nuevo(semilla),
        }
    }

    /// Simula de antemano lo que pide la definición.
    pub fn precalentar(&mut self) {
        let mut t = self.definicion.precalentar;
        while t > 0.0 {
            let paso = t.min(1.0 / 30.0);
            self.avanzar(paso, Salidas::Propia);
            t -= paso;
        }
    }

    /// Sitio (relativo al punto de salida) y dirección en que nace una partícula.
    #[allow(clippy::many_single_char_names)] // cuentas con vectores
    fn lugar(&mut self, emisor: usize) -> ([f32; 3], [f32; 3]) {
        let d = &self.definicion;
        let a = &mut self.azar;
        let e = &d.emisores[emisor];
        let mut p = match e.forma {
            Forma::Caja => std::array::from_fn(|i| {
                let lado = if a.unidad() < 0.5 { -1.0 } else { 1.0 };
                lado * a.entre(e.minimo[i].min(e.maximo[i]), e.maximo[i]) * e.direcciones[i]
            }),
            Forma::Esfera => {
                let angulo = a.entre(0.0, TAU);
                let radio = a.entre(e.minimo[0], e.maximo[0]);
                [
                    angulo.cos() * radio * e.direcciones[0],
                    angulo.sin() * radio * e.direcciones[1],
                    0.0,
                ]
            }
        };
        for (x, s) in p.iter_mut().zip(e.signo) {
            if s != 0.0 {
                *x = x.abs() * s.signum();
            }
        }
        let largo = p.iter().map(|x| x * x).sum::<f32>().sqrt();
        let direccion = if largo > 1e-3 {
            p.map(|x| x / largo)
        } else {
            let angulo = a.entre(0.0, TAU);
            [angulo.cos(), angulo.sin(), 0.0]
        };
        // El punto de control 0 es el propio objeto.
        let control = if e.control == 0 {
            [0.0; 3]
        } else {
            d.control(e.control, self.raton)
        };
        if let Some(n) = d.en_fila {
            let (c0, c1) = (d.control(0, self.raton), d.control(1, self.raton));
            #[allow(clippy::cast_precision_loss)] // pocas
            let f = (self.contador % n) as f32 / (n - 1) as f32;
            p = std::array::from_fn(|i| p[i] + mezclar([c0[i], c1[i]], f));
        }
        (
            std::array::from_fn(|i| p[i] + e.origen[i] + control[i]),
            direccion,
        )
    }

    fn nacer(&mut self, emisor: usize, desde: [f32; 3]) {
        if self.particulas.len() >= self.definicion.maximo {
            return;
        }
        let (lugar, direccion) = self.lugar(emisor);
        self.contador += 1;
        let d = &self.definicion;
        let a = &mut self.azar;
        let posicion = std::array::from_fn(|i| lugar[i] + desde[i]);
        let mut velocidad = d.velocidad.azar(a);
        let rapidez = d.emisores[emisor].rapidez;
        let rapidez = a.entre(rapidez[0], rapidez[1]);
        for (v, x) in velocidad.iter_mut().zip(direccion) {
            *v += x * rapidez;
        }
        if let Some(t) = &d.turbulenta {
            let fase = a.entre(t.fase[0], t.fase[1]) * TAU;
            let angulo = t.desvio + ruido(self.tiempo * t.tiempo + fase) * t.escala * PI;
            let (seno, coseno) = angulo.sin_cos();
            let rapidez = a.entre(t.rapidez[0], t.rapidez[1]);
            let [x, y, _] = t.adelante;
            velocidad[0] += (x * coseno - y * seno) * rapidez;
            velocidad[1] += (x * seno + y * coseno) * rapidez;
        }
        let vida = d.vida.azar(a)[0].max(0.01);
        let [tam] = d.tam.azar(a);
        let [alfa] = d.alfa.azar(a);
        // El mismo azar para los tres, para quedarse entre los dos colores.
        let x = a.unidad().powf(d.color.exponente);
        let color = std::array::from_fn(|i| mezclar([d.color.min[i], d.color.max[i]], x));
        let [giro] = d.giro.azar(a);
        let [velocidad_giro] = d.velocidad_giro.azar(a);
        let azar = [a.unidad(), a.unidad(), a.entre(0.0, TAU)];
        self.nacidas.push(posicion);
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
            azar,
            tam,
            alfa,
            color,
            desplazamiento: [0.0; 3],
        });
    }

    /// Avanza `dt` segundos: mueve, envejece, quita las muertas y hace nacer las nuevas.
    pub fn avanzar(&mut self, dt: f32, salidas: Salidas<'_>) {
        let dt = dt.clamp(0.0, 0.25);
        let empieza = self.tiempo == 0.0;
        self.tiempo += dt;
        self.nacidas.clear();
        self.muertas.clear();
        let muertas = &mut self.muertas;
        self.particulas.retain_mut(|p| {
            p.edad += dt;
            if p.edad >= p.vida {
                muertas.push(p.posicion);
            }
            p.edad < p.vida
        });
        for i in 0..self.acumulado.len() {
            let e = &self.definicion.emisores[i];
            let (tasa, golpe) = (e.tasa, e.instantaneas);
            let acabado = e.duracion > 0.0 && self.tiempo > e.duracion;
            match salidas {
                Salidas::Propia => {
                    if empieza {
                        for _ in 0..golpe {
                            self.nacer(i, [0.0; 3]);
                        }
                    }
                    if !acabado {
                        self.emitir(i, tasa * dt, &[[0.0; 3]]);
                    }
                }
                Salidas::Desde(sitios) => self.emitir(i, tasa * dt, sitios),
                Salidas::DeGolpe(sitios) => {
                    for &s in sitios {
                        for _ in 0..golpe.max(1) {
                            self.nacer(i, s);
                        }
                    }
                }
            }
        }
        for p in &mut self.particulas {
            p.tam = p.tam_inicial;
            p.alfa = p.alfa_inicial;
            p.color = p.color_inicial;
            p.desplazamiento = [0.0; 3];
            let paso = Paso {
                definicion: &self.definicion,
                raton: self.raton,
                fraccion: (p.edad / p.vida).clamp(0.0, 1.0),
                tiempo: self.tiempo,
                dt,
            };
            for o in &self.definicion.operadores {
                paso.aplicar(o, p);
            }
        }
    }

    /// Suma `cuantas` (puede ser menos de una) al emisor y hace nacer las enteras en cada sitio.
    fn emitir(&mut self, emisor: usize, cuantas: f32, sitios: &[[f32; 3]]) {
        // Con más de las que caben no hace falta ni intentarlo.
        #[allow(clippy::cast_precision_loss)]
        let tope = self.definicion.maximo as f32;
        self.acumulado[emisor] = (self.acumulado[emisor] + cuantas).min(tope);
        while self.acumulado[emisor] >= 1.0 {
            self.acumulado[emisor] -= 1.0;
            for &s in sitios {
                self.nacer(emisor, s);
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
            video: None,
        })
    }

    fn material() -> Material {
        Material {
            textura: textura(),
            mezcla: Mezcla::Aditiva,
            brillo: 1.0,
            refracta: false,
        }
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
                {"name": "inventado"}
            ],
            "operator": [
                {"name": "movement", "gravity": "0 -10 0"},
                {"name": "alphafade", "fadeintime": 0.1, "fadeouttime": 0.9},
                {"name": "inventado"}
            ],
            "renderer": [{"name": "sprite"}]
        })
    }

    #[test]
    fn lee_la_definicion_y_anota_lo_que_no_sabe() {
        let d = Definicion::leer(&nieve(), material());
        assert_eq!(d.maximo, 50);
        assert_eq!(d.emisores.len(), 1);
        assert_eq!(d.color.min, [1.0, 128.0 / 255.0, 0.0]);
        assert_eq!(d.operadores.len(), 2);
        let omitido: Vec<_> = d.omitido.keys().map(String::as_str).collect();
        assert_eq!(omitido, ["inicializador inventado", "operador inventado"]);
        let d = d.con_ajustes(Some(&json!({"count": 0.5, "size": 2, "colorn": "0 0.5 1"})));
        assert_eq!(
            (d.color.min, d.color.max),
            ([0.0, 0.5, 1.0], [0.0, 0.5, 1.0])
        );
        assert_eq!(d.maximo, 25);
        assert_eq!(d.tam.max, [16.0]);
    }

    #[test]
    fn simula_nacer_caer_y_morir() {
        let d = Definicion::leer(&nieve(), material());
        // Precalentado 2 s a 20 por segundo: unas 40 vivas.
        let mut s = Sistema::nuevo(d, 7);
        s.precalentar();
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
            s.avanzar(1.0 / 30.0, Salidas::Propia);
        }
        // Vida de 3 s a 20 por segundo: no pasa del máximo de 50.
        assert_eq!(s.particulas.len(), 50);
        assert!(s.particulas.iter().all(|p| p.edad < p.vida));
    }

    #[test]
    fn los_hijos_salen_de_donde_mueren_las_del_padre() {
        let json = json!({
            "emitter": [{"name": "sphererandom", "rate": 0, "instantaneous": 3}],
            "initializer": [{"name": "velocityrandom", "min": "5 0 0", "max": "5 0 0"}]
        });
        let mut s = Sistema::nuevo(Definicion::leer(&json, material()), 3);
        s.avanzar(0.1, Salidas::Propia);
        assert_eq!((s.particulas.len(), s.nacidas.len()), (3, 3));
        s.avanzar(0.1, Salidas::Propia);
        assert_eq!(s.nacidas, [] as [[f32; 3]; 0]);
        let sitios = [[10.0, 20.0, 0.0], [-10.0, 0.0, 0.0]];
        s.particulas.clear();
        s.avanzar(0.1, Salidas::DeGolpe(&sitios));
        assert_eq!(s.particulas.len(), 6);
        assert_eq!(s.particulas[0].posicion, sitios[0]);
    }

    #[test]
    fn el_punto_de_control_atrae() {
        let json = json!({
            "emitter": [{"name": "sphererandom", "rate": 0, "instantaneous": 1}],
            "initializer": [{"name": "lifetimerandom", "min": 9, "max": 9}],
            "controlpoint": [{"offset": "0 0 0"}, {"offset": "0 0 0", "flags": 1}],
            "operator": [
                {"name": "controlpointattract", "controlpoint": 1, "scale": 100, "threshold": 500},
                {"name": "movement"}
            ]
        });
        let mut s = Sistema::nuevo(Definicion::leer(&json, material()), 3);
        s.raton = Some([100.0, 0.0]);
        for _ in 0..10 {
            s.avanzar(0.1, Salidas::Propia);
        }
        let [x, y, _] = s.particulas[0].posicion;
        assert!(x > 20.0 && y.abs() < 1e-3, "{x} {y}");
    }
}
