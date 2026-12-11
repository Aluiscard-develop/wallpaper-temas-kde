//! SceneScript: ejecuta los guiones de JavaScript de la escena con QuickJS. Cada guion es un
//! módulo con `update(valor)` (y quizá `init`) ligado a una propiedad de una capa; en cada cuadro
//! se llaman todos y se devuelven los valores nuevos. Un guion que falla o tarda demasiado se
//! apaga solo, sin parar la escena.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant};

use escena::escena::{Capa, Escena};
use escena::guion::{Guion, Propiedad};

use crate::audio::Espectro;
use rquickjs::function::This;
use rquickjs::loader::{BuiltinLoader, BuiltinResolver};
use rquickjs::{Array, Context, Ctx, Function, Module, Object, Runtime, Value};

const PRELUDIO: &str = include_str!("guiones/preludio.js");
const MODULOS: [(&str, &str); 3] = [
    ("WEMath", include_str!("guiones/WEMath.js")),
    ("WEVector", include_str!("guiones/WEVector.js")),
    ("WEColor", include_str!("guiones/WEColor.js")),
];
/// Tiempo máximo de JavaScript por cuadro antes de cortar el guion que esté corriendo.
const LIMITE: Duration = Duration::from_millis(100);
const MEMORIA: usize = 64 << 20;
const PILA: usize = 256 << 10;

/// Valor nuevo de una propiedad.
#[derive(Debug, Clone, PartialEq)]
pub enum Cambio {
    Texto(String),
    Numero(f32),
    Booleano(bool),
    Vector([f32; 3]),
}

/// Lo que ven los guiones en un cuadro.
#[derive(Debug, Clone, Copy)]
pub struct Marco<'a> {
    pub segundos: f32,
    /// Segundos desde el cuadro anterior.
    pub dt: f32,
    pub dia: f32,
    /// Pantalla en píxeles.
    pub tam: [u32; 2],
    /// Tamaño de la escena.
    pub escena: [f32; 2],
    /// Ratón en la pantalla, de 0 a 1 con `y` hacia abajo.
    pub puntero: [f32; 2],
    pub audio: &'a Espectro,
}

pub struct Guiones {
    // El contexto se suelta antes que el runtime (orden de declaración).
    contexto: Context,
    _runtime: Runtime,
    inicio: Instant,
    /// Nanosegundos desde `inicio` en que se corta el JavaScript; 0 = sin límite.
    fin: Arc<AtomicU64>,
    cortado: Arc<AtomicBool>,
    /// Fallos al cargar o ejecutar, para el diario.
    pub avisos: Vec<String>,
    /// Algún guion pidió el audio (`engine.registerAudioBuffers`).
    usa_audio: bool,
    /// Sonidos que los guiones arrancaron o pararon desde la última vez.
    pub sonidos: Vec<(String, bool)>,
}

fn mensaje(ctx: &Ctx<'_>, e: &rquickjs::Error) -> String {
    if matches!(e, rquickjs::Error::Exception) {
        let v = ctx.catch();
        if let Some(ex) = v.as_exception() {
            return format!(
                "{} {}",
                ex.message().unwrap_or_default(),
                ex.stack().unwrap_or_default()
            );
        }
        return format!("{v:?}");
    }
    e.to_string()
}

/// Lo que ven los guiones de una capa, en JSON (los vectores como `[x, y, z]`; ángulos en grados).
fn capa_en_json(c: &Capa) -> serde_json::Value {
    serde_json::json!({
        "nombre": c.nombre,
        "tam": c.tam,
        "text": c.texto.as_ref().map_or("", |t| t.valor.as_str()),
        "origin": [c.centro[0], c.centro[1], 0.0],
        "scale": [c.escala[0], c.escala[1], 1.0],
        "angles": [0.0, 0.0, c.angulo.to_degrees()],
        "alpha": c.alfa,
        "color": c.color,
        "visible": c.visible,
    })
}

impl Guiones {
    /// Carga los guiones de las capas. `None` si no hay ninguno.
    pub fn nuevos(escena: &Escena) -> Option<Self> {
        if escena.capas.iter().all(|c| c.guiones.is_empty()) {
            return None;
        }
        let runtime = Runtime::new().ok()?;
        runtime.set_memory_limit(MEMORIA);
        // Un guion con recursión sin fin se corta con un error de JavaScript, no tumbando el hilo.
        runtime.set_max_stack_size(PILA);
        let mut resolver = BuiltinResolver::default();
        let mut cargador = BuiltinLoader::default();
        for (nombre, codigo) in MODULOS {
            resolver.add_module(nombre);
            cargador.add_module(nombre, codigo);
        }
        runtime.set_loader(resolver, cargador);
        let inicio = Instant::now();
        let fin = Arc::new(AtomicU64::new(0));
        let cortado = Arc::new(AtomicBool::new(false));
        {
            let (fin, cortado) = (Arc::clone(&fin), Arc::clone(&cortado));
            runtime.set_interrupt_handler(Some(Box::new(move || {
                let limite = fin.load(Ordering::Relaxed);
                #[allow(clippy::cast_possible_truncation)] // más de 500 años
                let ahora = inicio.elapsed().as_nanos() as u64;
                let cortar = limite != 0 && ahora > limite;
                if cortar {
                    cortado.store(true, Ordering::Relaxed);
                }
                cortar
            })));
        }
        let contexto = Context::full(&runtime).ok()?;
        let mut guiones = Self {
            contexto,
            _runtime: runtime,
            inicio,
            fin,
            cortado,
            avisos: Vec::new(),
            usa_audio: false,
            sonidos: Vec::new(),
        };
        guiones.cargar(escena);
        Some(guiones)
    }

    fn limitar(&self) {
        #[allow(clippy::cast_possible_truncation)] // más de 500 años
        let fin = (self.inicio.elapsed() + LIMITE).as_nanos() as u64;
        self.fin.store(fin, Ordering::Relaxed);
    }

    fn cargar(&mut self, escena: &Escena) {
        self.limitar();
        let contexto = self.contexto.clone();
        contexto.with(|ctx| {
            if let Err(e) = ctx.eval::<(), _>(PRELUDIO) {
                let m = mensaje(&ctx, &e);
                self.avisos.push(format!("preludio de SceneScript: {m}"));
                return;
            }
            if let Err(e) = presentar(&ctx, escena) {
                let m = mensaje(&ctx, &e);
                self.avisos.push(format!("SceneScript: {m}"));
                return;
            }
            let mut n = 0;
            for (i, capa) in escena.capas.iter().enumerate() {
                for g in &capa.guiones {
                    n += 1;
                    if let Err(e) = registrar(&ctx, n, i, g) {
                        let m = mensaje(&ctx, &e);
                        self.avisos.push(format!(
                            "guion de «{}» ({}): {m}",
                            capa.nombre,
                            g.propiedad.clave()
                        ));
                    }
                }
            }
            self.usa_audio = ctx
                .globals()
                .get::<_, Object>("__wallux")
                .and_then(|w| w.get::<_, bool>("usaAudio"))
                .unwrap_or(false);
        });
        self.fin.store(0, Ordering::Relaxed);
    }

    pub fn usa_audio(&self) -> bool {
        self.usa_audio
    }

    /// Avanza un cuadro y devuelve los cambios: `(capa, propiedad, valor)`.
    pub fn cuadro(&mut self, m: &Marco<'_>) -> Vec<(usize, Propiedad, Cambio)> {
        self.limitar();
        self.cortado.store(false, Ordering::Relaxed);
        let contexto = self.contexto.clone();
        let mut cambios = Vec::new();
        contexto.with(|ctx| {
            let resultado: rquickjs::Result<Object> = (|| {
                let wallux: Object = ctx.globals().get("__wallux")?;
                let cuadro: Function = wallux.get("cuadro")?;
                let (izquierda, derecha) = if self.usa_audio {
                    (m.audio.izquierda.to_vec(), m.audio.derecha.to_vec())
                } else {
                    (Vec::new(), Vec::new())
                };
                let tiempo = [m.segundos, m.dt, m.dia];
                #[allow(clippy::cast_precision_loss)] // tamaños de pantalla
                let medidas = [
                    m.tam[0] as f32,
                    m.tam[1] as f32,
                    m.escena[0],
                    m.escena[1],
                    m.puntero[0],
                    m.puntero[1],
                ];
                cuadro.call((
                    This(wallux),
                    tiempo.to_vec(),
                    medidas.to_vec(),
                    izquierda,
                    derecha,
                ))
            })();
            let cuadro = match resultado {
                Ok(l) => l,
                Err(e) => {
                    let m = mensaje(&ctx, &e);
                    self.avisos.push(format!("SceneScript: {m}"));
                    return;
                }
            };
            let lista: Vec<Array> = cuadro.get("cambios").unwrap_or_default();
            for c in lista {
                let (Ok(capa), Ok(p), Ok(v)) = (c.get(0), c.get::<usize>(1), c.get(2)) else {
                    continue;
                };
                if let (Some(&propiedad), Some(v)) = (Propiedad::TODAS.get(p), convertir(&v)) {
                    cambios.push((capa, propiedad, v));
                }
            }
            let fallos: Vec<String> = cuadro.get("fallos").unwrap_or_default();
            let fallos = fallos.into_iter().map(|f| format!("guion {f}"));
            self.avisos.extend(fallos);
            let sonidos: Vec<Array> = cuadro.get("sonidos").unwrap_or_default();
            let sonidos = sonidos
                .iter()
                .filter_map(|s| Some((s.get(0).ok()?, s.get(1).ok()?)));
            self.sonidos.extend(sonidos);
        });
        self.fin.store(0, Ordering::Relaxed);
        cambios
    }
}

/// Enseña a los guiones lo que hay en la escena.
fn presentar(ctx: &Ctx<'_>, escena: &Escena) -> rquickjs::Result<()> {
    let wallux: Object = ctx.globals().get("__wallux")?;
    let presentar: Function = wallux.get("escena")?;
    let json = |v: serde_json::Value| ctx.json_parse(v.to_string());
    presentar.call::<_, ()>((
        json(escena.propiedades.clone().into())?,
        json(escena.capas.iter().map(capa_en_json).collect())?,
        escena.otros.clone(),
    ))
}

fn registrar(ctx: &Ctx<'_>, n: usize, capa: usize, g: &Guion) -> rquickjs::Result<()> {
    let (modulo, promesa) =
        Module::declare(ctx.clone(), format!("guion{n}"), g.codigo.as_str())?.eval()?;
    promesa.finish::<()>()?;
    let ns = modulo.namespace()?;
    let ajustes = ctx.json_parse(g.ajustes.to_string())?;
    let wallux: Object = ctx.globals().get("__wallux")?;
    let registrar: Function = wallux.get("registrar")?;
    registrar.call::<_, ()>((ns, g.propiedad.clave(), capa, ajustes))
}

#[allow(clippy::cast_possible_truncation)] // valores de escena: f32 basta
fn convertir(v: &Value<'_>) -> Option<Cambio> {
    if let Some(t) = v.as_string() {
        return Some(Cambio::Texto(t.to_string().ok()?));
    }
    if let Some(b) = v.as_bool() {
        return Some(Cambio::Booleano(b));
    }
    if let Some(n) = v.as_number() {
        return Some(Cambio::Numero(n as f32));
    }
    let mut x = [0.0f32; 3];
    for (x, n) in x.iter_mut().zip(v.as_array()?.iter::<f64>()) {
        *x = n.ok().filter(|n| n.is_finite())? as f32;
    }
    Some(Cambio::Vector(x))
}

/// Aplica un cambio a la capa. Devuelve `true` si algo cambió (en el texto, hay que volver a
/// rasterizarlo).
pub fn aplicar(capa: &mut Capa, propiedad: Propiedad, cambio: Cambio) -> bool {
    fn poner<T: PartialEq>(campo: &mut T, valor: T) -> bool {
        let distinto = *campo != valor;
        *campo = valor;
        distinto
    }
    match (propiedad, cambio) {
        (Propiedad::Texto, Cambio::Texto(t)) => capa
            .texto
            .as_mut()
            .is_some_and(|vivo| poner(&mut vivo.valor, t)),
        (Propiedad::Origen, Cambio::Vector([x, y, _])) => poner(&mut capa.centro, [x, y]),
        (Propiedad::Escala, Cambio::Vector([x, y, _])) => poner(&mut capa.escala, [x, y]),
        (Propiedad::Angulos, Cambio::Vector([_, _, z])) => poner(&mut capa.angulo, z.to_radians()),
        (Propiedad::Color, Cambio::Vector(c)) => poner(&mut capa.color, c),
        (Propiedad::Alfa, Cambio::Numero(a)) => poner(&mut capa.alfa, a.clamp(0.0, 1.0)),
        (Propiedad::Visible, Cambio::Booleano(v)) => poner(&mut capa.visible, v),
        _ => false,
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use escena::escena::{Mezcla, TextoVivo};
    use escena::tex::{Formato, Textura};
    use escena::texto::{Ajustes, Alineacion};
    use serde_json::json;

    fn capa(nombre: &str, guiones: Vec<Guion>) -> Capa {
        Capa {
            nombre: nombre.into(),
            textura: Arc::new(Textura {
                formato: Formato::Rgba8888,
                banderas: 0,
                ancho: 1,
                alto: 1,
                ancho_imagen: 1,
                alto_imagen: 1,
                rgba: vec![0; 4],
                otras_imagenes: Vec::new(),
                bloques: None,
                fotogramas: Vec::new(),
                ..Textura::default()
            }),
            centro: [10.0, 20.0],
            tam: [1.0, 1.0],
            escala: [1.0, 1.0],
            angulo: 0.0,
            color: [1.0; 3],
            alfa: 1.0,
            mezcla: Mezcla::Alfa,
            efectos: Vec::new(),
            visible: true,
            guiones,
            texto: Some(TextoVivo {
                ttf: Arc::new(Vec::new()),
                ajustes: Ajustes {
                    puntos: 10.0,
                    horizontal: Alineacion::Centro,
                    vertical: Alineacion::Centro,
                    relleno: 0.0,
                    caja: None,
                    ancho_maximo: None,
                    lineas_maximas: None,
                },
                valor: "--:--".into(),
            }),
            profundidad: [0.0, 0.0],
            marioneta: None,
            animaciones: Vec::new(),
            ..Capa::default()
        }
    }

    fn escena(capas: &[Capa]) -> Escena {
        Escena {
            capas: capas.to_vec(),
            otros: vec!["música".into()],
            ..Escena::default()
        }
    }

    #[test]
    fn los_guiones_buscan_otras_capas_y_arrancan_sonidos() {
        let codigo = "export function init() {
                thisScene.getLayer('otra').visible = false;
                thisScene.getLayer('música').play();
            }
            export function update(v) {
                return localStorage.get('nada', localStorage.LOCATION_SCREEN) === undefined ? 0.5 : 0;
            }";
        let capas = [
            capa("una", vec![guion(Propiedad::Alfa, codigo, json!(null))]),
            capa("otra", Vec::new()),
        ];
        let mut g = Guiones::nuevos(&escena(&capas)).unwrap();
        let cambios = g.cuadro(&marco(0.0, &Espectro::default()));
        assert_eq!(
            cambios,
            [
                (0, Propiedad::Alfa, Cambio::Numero(0.5)),
                (1, Propiedad::Visible, Cambio::Booleano(false)),
            ]
        );
        assert_eq!(g.sonidos, [("música".to_owned(), true)]);
        assert_eq!(g.avisos, Vec::<String>::new());
    }

    fn marco(segundos: f32, audio: &Espectro) -> Marco<'_> {
        Marco {
            segundos,
            dt: 0.1,
            dia: 0.5,
            tam: [1920, 1080],
            escena: [1920.0, 1080.0],
            puntero: [0.25, 0.5],
            audio,
        }
    }

    fn guion(propiedad: Propiedad, codigo: &str, ajustes: serde_json::Value) -> Guion {
        Guion {
            propiedad,
            codigo: codigo.into(),
            ajustes,
            valor: serde_json::Value::Null,
        }
    }

    #[test]
    fn corre_los_guiones_y_devuelve_los_cambios() {
        let capas = vec![capa(
            "reloj",
            vec![
                guion(
                    Propiedad::Texto,
                    "import * as WEMath from 'WEMath';
                     export var scriptProperties = createScriptProperties()
                         .addCheckbox({name: 'prefijo', label: 'p', value: 'A'}).finish();
                     export function update(value) {
                         return scriptProperties.prefijo + WEMath.clamp(engine.runtime, 0, 5);
                     }",
                    json!({"prefijo": {"value": "T"}}),
                ),
                guion(
                    Propiedad::Origen,
                    "export function update(value) { value.x += 1; return value; }",
                    json!(null),
                ),
                guion(
                    Propiedad::Angulos,
                    "export function update(value) { return new Vec3(0, 0, 90); }",
                    json!(null),
                ),
                guion(
                    Propiedad::Alfa,
                    "export function update(v) { throw new Error('roto'); }",
                    json!(null),
                ),
                guion(Propiedad::Visible, "esto no es JavaScript (", json!(null)),
            ],
        )];
        let mut g = Guiones::nuevos(&escena(&capas)).unwrap();
        assert_eq!(g.avisos.len(), 1, "{:?}", g.avisos);
        let cambios = g.cuadro(&marco(7.0, &Espectro::default()));
        assert!(cambios.contains(&(0, Propiedad::Texto, Cambio::Texto("T5".into()))));
        assert!(cambios.contains(&(0, Propiedad::Origen, Cambio::Vector([11.0, 20.0, 0.0]))));
        assert!(cambios.contains(&(0, Propiedad::Angulos, Cambio::Vector([0.0, 0.0, 90.0]))));
        assert!(
            g.avisos.iter().any(|a| a.contains("roto")),
            "{:?}",
            g.avisos
        );
        // El origen sigue avanzando desde su último valor; el guion roto ya no corre.
        g.avisos.clear();
        let cambios = g.cuadro(&marco(7.1, &Espectro::default()));
        assert!(cambios.contains(&(0, Propiedad::Origen, Cambio::Vector([12.0, 20.0, 0.0]))));
        assert_eq!(g.avisos, Vec::<String>::new());

        let mut c = capas[0].clone();
        assert!(aplicar(
            &mut c,
            Propiedad::Texto,
            Cambio::Texto("T5".into())
        ));
        assert!(!aplicar(
            &mut c,
            Propiedad::Texto,
            Cambio::Texto("T5".into())
        ));
        aplicar(
            &mut c,
            Propiedad::Angulos,
            Cambio::Vector([0.0, 0.0, 180.0]),
        );
        assert!((c.angulo - std::f32::consts::PI).abs() < 1e-5);
    }

    #[test]
    fn los_guiones_reciben_el_audio() {
        let capas = vec![capa(
            "barras",
            vec![guion(
                Propiedad::Alfa,
                "const audio = engine.registerAudioBuffers(16);
                 export function update(v) { return audio.average[0]; }",
                json!(null),
            )],
        )];
        let mut g = Guiones::nuevos(&escena(&capas)).unwrap();
        assert!(g.usa_audio());
        let mut e = Espectro::default();
        e.izquierda[..4].copy_from_slice(&[1.0; 4]);
        let cambios = g.cuadro(&marco(0.0, &e));
        assert_eq!(cambios, [(0, Propiedad::Alfa, Cambio::Numero(0.5))]);
    }

    #[test]
    fn los_guiones_ven_el_raton() {
        let capas = vec![capa(
            "sigue",
            vec![guion(
                Propiedad::Origen,
                "export function update(v) { return input.cursorWorldPosition; }",
                json!(null),
            )],
        )];
        let mut g = Guiones::nuevos(&escena(&capas)).unwrap();
        let cambios = g.cuadro(&marco(0.0, &Espectro::default()));
        // Puntero en (0.25, 0.5) de una escena de 1920×1080, con `y` hacia arriba.
        assert_eq!(
            cambios,
            [(0, Propiedad::Origen, Cambio::Vector([480.0, 540.0, 0.0]))]
        );
    }

    #[test]
    fn corta_un_guion_que_no_termina() {
        let capas = vec![capa(
            "bucle",
            vec![guion(
                Propiedad::Alfa,
                "export function update(v) { while (true) {} }",
                json!(null),
            )],
        )];
        let mut g = Guiones::nuevos(&escena(&capas)).unwrap();
        let antes = Instant::now();
        let cambios = g.cuadro(&marco(0.0, &Espectro::default()));
        assert!(antes.elapsed() < Duration::from_secs(2));
        assert_eq!(cambios, Vec::new());
        assert_eq!(g.avisos.len(), 1, "{:?}", g.avisos);
    }

    #[test]
    fn corta_un_guion_con_recursion_sin_fin() {
        let capas = vec![capa(
            "pozo",
            vec![guion(
                Propiedad::Alfa,
                "function f(n) { return f(n + 1) + 1; }
                 export function update(v) { return f(0); }",
                json!(null),
            )],
        )];
        let mut g = Guiones::nuevos(&escena(&capas)).unwrap();
        let cambios = g.cuadro(&marco(0.0, &Espectro::default()));
        assert_eq!(cambios, Vec::new());
        assert_eq!(g.avisos.len(), 1, "{:?}", g.avisos);
    }
}
