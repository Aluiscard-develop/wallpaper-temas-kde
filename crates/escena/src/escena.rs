//! `scene.json` → [`Escena`]: tamaño, color de fondo y capas de imagen en orden de pintado.
//!
//! Coordenadas de escena como en Wallpaper Engine: origen abajo a la izquierda, `y` hacia arriba,
//! `origin` es el centro del objeto y `angles` va en radianes.
//!
//! Capas de imagen y de texto, efectos y partículas. Lo que aún no se pinta (sonido,
//! luces, modelos 3D, marionetas) se anota en [`Escena::omitido`] para medir cuánto falta.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::Arc;

use serde_json::Value;

use crate::animacion::Animacion;
use crate::archivos::Fuente;
use crate::efecto::{self, Efecto};
use crate::guion::{self, Guion, Propiedad};
use crate::marioneta::{CapaAnimacion, Marioneta, Pose};
use crate::modelo::{self, Camara, Luz, Mundo, Objeto, Pieza};
use crate::particulas::{Definicion, Hijo, Material, TipoHijo};
use crate::tex::{self, Textura};
use crate::texto;
use crate::valores::{booleano, crudo, numero, poner_propiedades, vector_n};
use crate::{Error, Resultado};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Mezcla {
    /// Mezcla por alfa (`translucent`, `normal`).
    #[default]
    Alfa,
    /// Suma (`additive`).
    Aditiva,
}

impl Mezcla {
    fn desde(texto: &str) -> Self {
        if texto.eq_ignore_ascii_case("additive") {
            Self::Aditiva
        } else {
            Self::Alfa
        }
    }
}

/// De dónde sale lo que pinta una capa.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Clase {
    /// Su textura.
    #[default]
    Imagen,
    /// Nada: solo mueve a sus hijas.
    Grupo,
    /// Lo que ya hay pintado debajo (capas de composición y a pantalla completa).
    Captura,
}

/// Sitio de una capa en la escena, ya sumado el de sus padres.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Colocacion {
    pub centro: [f32; 2],
    pub escala: [f32; 2],
    pub angulo: f32,
    /// Falso si ella o algún padre está oculto.
    pub visible: bool,
    /// Parallax: el del padre más alto manda sobre sus hijas.
    pub profundidad: [f32; 2],
}

#[derive(Debug, Clone, Default)]
pub struct Capa {
    pub nombre: String,
    pub textura: Arc<Textura>,
    /// Centro en coordenadas de escena.
    pub centro: [f32; 2],
    /// Tamaño antes de escalar.
    pub tam: [f32; 2],
    pub escala: [f32; 2],
    /// Giro en el plano, en radianes.
    pub angulo: f32,
    pub color: [f32; 3],
    pub alfa: f32,
    pub mezcla: Mezcla,
    /// Efectos en orden; la imagen pasa por todos antes de pintarse.
    pub efectos: Vec<Efecto>,
    /// Falso solo si un guion la oculta (las ocultas sin guion ni se cargan).
    pub visible: bool,
    /// Propiedades que cambia un guion de SceneScript en cada cuadro.
    pub guiones: Vec<Guion>,
    /// Propiedades animadas con fotogramas clave.
    pub animadas: Vec<(Propiedad, Animacion)>,
    /// Si es de texto: cómo volver a rasterizarlo cuando un guion lo cambia.
    pub texto: Option<TextoVivo>,
    /// Cuánto se mueve con el parallax (`parallaxDepth`); 0 = fija.
    pub profundidad: [f32; 2],
    /// Malla con huesos (`puppet` del modelo) y sus capas de animación; `None` = cuadro simple.
    pub marioneta: Option<Arc<Marioneta>>,
    pub animaciones: Vec<CapaAnimacion>,
    pub id: i64,
    /// Si va cogida a un punto de la marioneta del padre: cuál y dónde está ahora.
    pub enganche: Option<(String, Pose)>,
    /// Índice de la capa padre en [`Escena::capas`]: `centro`, `escala` y `angulo` son relativos.
    pub padre: Option<usize>,
    pub clase: Clase,
    /// `colorBlendMode` de WE: cómo se mezcla con lo de debajo (0 = normal).
    pub modo_mezcla: u32,
    /// Del origen al centro, antes de escalar (texto alineado a un lado).
    pub ancla: [f32; 2],
}

/// Lo necesario para volver a rasterizar una capa de texto.
#[derive(Debug, Clone)]
pub struct TextoVivo {
    pub ttf: Arc<Vec<u8>>,
    pub ajustes: texto::Ajustes,
    pub valor: String,
}

/// Un objeto de partículas de la escena.
#[derive(Debug, Clone)]
pub struct ObjetoParticulas {
    pub nombre: String,
    /// Se pinta tras las primeras `despues_de` capas de imagen.
    pub despues_de: usize,
    /// Si va cogida a un punto de la marioneta del padre: cuál y dónde está ahora.
    pub enganche: Option<(String, Pose)>,
    /// Índice de la capa padre.
    pub padre: Option<usize>,
    pub origen: [f32; 2],
    pub escala: [f32; 2],
    pub angulo: f32,
    /// Sitio en el mundo, para las escenas en 3D.
    pub matriz: glam::Mat4,
    /// `parallaxDepth`.
    pub profundidad: [f32; 2],
    pub definicion: Definicion,
}

impl ObjetoParticulas {
    /// Sitio relativo a su padre.
    #[must_use]
    pub fn colocacion(&self) -> Colocacion {
        Colocacion {
            centro: self.origen,
            escala: self.escala,
            angulo: self.angulo,
            visible: true,
            profundidad: self.profundidad,
        }
    }
}

/// Resplandor de la escena entera (`general.bloom`): lo que pasa de `umbral` se difumina y se suma
/// con `fuerza`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Bloom {
    pub fuerza: f32,
    pub umbral: f32,
}

/// Parallax de la cámara con el ratón (`general.cameraparallax…`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Parallax {
    pub cantidad: f32,
    /// Segundos que tarda en seguir al ratón (suavizado).
    pub retardo: f32,
    pub influencia: f32,
}

/// Temblor de la cámara (`general.camerashake…`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Temblor {
    pub amplitud: f32,
    /// 0 = suave; más alto añade sacudidas rápidas.
    pub aspereza: f32,
    pub velocidad: f32,
}

impl Temblor {
    /// Desplazamiento de la cámara a los `t` segundos, en fracción del tamaño de la escena.
    /// Suma de senos de frecuencias no múltiplas: parece aleatorio y es continuo.
    #[must_use]
    pub fn en(&self, t: f32) -> [f32; 2] {
        let f = t * self.velocidad;
        let lento = |a: f32, b: f32| (f * a).sin() * 0.6 + (f * b + 1.3).sin() * 0.4;
        let rapido = |a: f32| (f * a + 0.7).sin() * self.aspereza.clamp(0.0, 1.0) * 0.5;
        [
            (lento(1.0, 2.3) + rapido(5.7)) * self.amplitud * 0.02,
            (lento(1.3, 2.9) + rapido(6.1)) * self.amplitud * 0.02,
        ]
    }
}

/// Un objeto de sonido: una o varias pistas de la escena.
#[derive(Debug, Clone, PartialEq)]
pub struct Sonido {
    pub nombre: String,
    pub pistas: Vec<String>,
    pub repetir: bool,
    /// En orden al azar.
    pub azar: bool,
    /// De 0 a 1.
    pub volumen: f32,
    /// No suena hasta que un guion lo pida.
    pub callado: bool,
}

impl Sonido {
    fn leer(objeto: &Value) -> Option<Self> {
        let pistas: Vec<String> = objeto
            .get("sound")?
            .as_array()?
            .iter()
            .filter_map(|s| Some(s.as_str()?.to_owned()))
            .collect();
        let modo = objeto.get("playbackmode").and_then(Value::as_str);
        Some(Self {
            nombre: nombre_de(objeto),
            pistas,
            repetir: modo != Some("single"),
            azar: modo == Some("random"),
            volumen: numero(objeto.get("volume"), 1.0).clamp(0.0, 1.0),
            callado: booleano(objeto.get("startsilent"), false)
                || !booleano(objeto.get("visible"), true),
        })
    }
}

/// `attachment`: a qué punto de la marioneta de su padre va cogido.
fn enganche(objeto: &Value) -> Option<(String, Pose)> {
    let nombre = objeto.get("attachment")?.as_str()?;
    Some((nombre.to_owned(), Pose::default()))
}

fn nombre_de(objeto: &Value) -> String {
    let nombre = objeto.get("name").and_then(Value::as_str);
    nombre.unwrap_or("").to_owned()
}

/// Valores de las propiedades de usuario de `project.json`, con los que cambió la persona encima.
pub(crate) fn propiedades(fuente: &Fuente) -> serde_json::Map<String, Value> {
    let mut valores = de_proyecto(fuente);
    for (k, v) in fuente.propias() {
        valores.insert(k.clone(), v.clone());
    }
    valores
}

fn de_proyecto(fuente: &Fuente) -> serde_json::Map<String, Value> {
    let Ok(json) = fuente.leer_json("project.json") else {
        return serde_json::Map::new();
    };
    json.get("general")
        .and_then(|g| g.get("properties"))
        .and_then(Value::as_object)
        .map(|p| {
            p.iter()
                .filter_map(|(k, v)| Some((k.clone(), v.get("value")?.clone())))
                .collect()
        })
        .unwrap_or_default()
}

#[derive(Debug, Clone, Default)]
pub struct Escena {
    pub ancho: f32,
    pub alto: f32,
    pub fondo: [f32; 3],
    pub bloom: Option<Bloom>,
    pub parallax: Option<Parallax>,
    pub temblor: Option<Temblor>,
    pub capas: Vec<Capa>,
    /// Sistemas de partículas, cada uno con su sitio entre las capas.
    pub particulas: Vec<ObjetoParticulas>,
    pub sonidos: Vec<Sonido>,
    /// Modelos 3D y la cámara en perspectiva.
    pub mundo: Mundo,
    /// Los demás objetos con nombre, que los guiones pueden buscar.
    pub otros: Vec<String>,
    /// Propiedades de usuario del fondo (`project.json`): nombre → valor.
    pub propiedades: serde_json::Map<String, Value>,
    /// Qué se ha dejado sin pintar y cuántas veces (p. ej. `"partículas" → 3`).
    pub omitido: BTreeMap<String, usize>,
    /// Detalle de los fallos (efectos que no cargan…), para el diario.
    pub avisos: Vec<String>,
}

impl Escena {
    /// Sitio de la capa `i` en la escena.
    #[must_use]
    pub fn colocacion(&self, i: usize) -> Colocacion {
        let c = &self.capas[i];
        self.en_padre(
            c.padre,
            c.enganche.as_ref(),
            Colocacion {
                centro: c.centro,
                escala: c.escala,
                angulo: c.angulo,
                visible: c.visible,
                profundidad: c.profundidad,
            },
        )
        .con_ancla(c.ancla)
    }

    /// Pasa una colocación relativa al padre a coordenadas de escena.
    #[must_use]
    pub fn en_padre(
        &self,
        padre: Option<usize>,
        enganche: Option<&(String, Pose)>,
        mut l: Colocacion,
    ) -> Colocacion {
        let (mut siguiente, mut enganche) = (padre, enganche);
        // El tope corta los ciclos de un archivo mal hecho.
        for _ in 0..32 {
            let Some(p) = siguiente.and_then(|i| self.capas.get(i)) else {
                break;
            };
            if let Some((_, e)) = enganche {
                l.dentro_de(
                    e.posicion.truncate().into(),
                    e.escala.truncate().into(),
                    e.giro.z,
                );
            }
            l.dentro_de(p.centro, p.escala, p.angulo);
            l.visible &= p.visible;
            l.profundidad = p.profundidad;
            (siguiente, enganche) = (p.padre, p.enganche.as_ref());
        }
        l
    }

    /// Pone en su sitio los enganches a marionetas en el segundo `t`.
    pub fn mover_enganches(&mut self, t: f32) {
        let donde = |capas: &[Capa], padre: Option<usize>, nombre: &str| {
            let p = capas.get(padre?)?;
            p.marioneta.as_ref()?.anclaje(nombre, &p.animaciones, t)
        };
        for i in 0..self.capas.len() {
            if let Some((nombre, _)) = &self.capas[i].enganche
                && let Some(pose) = donde(&self.capas, self.capas[i].padre, nombre)
                && let Some((_, vieja)) = &mut self.capas[i].enganche
            {
                *vieja = pose;
            }
        }
        for p in &mut self.particulas {
            if let Some((nombre, vieja)) = &mut p.enganche
                && let Some(pose) = donde(&self.capas, p.padre, nombre)
            {
                *vieja = pose;
            }
        }
    }
}

impl Colocacion {
    /// Pasa de relativa a algo a estar donde ese algo.
    fn dentro_de(&mut self, centro: [f32; 2], escala: [f32; 2], angulo: f32) {
        let (seno, coseno) = angulo.sin_cos();
        let [x, y] = [self.centro[0] * escala[0], self.centro[1] * escala[1]];
        self.centro = [
            centro[0] + x * coseno - y * seno,
            centro[1] + x * seno + y * coseno,
        ];
        self.escala = [self.escala[0] * escala[0], self.escala[1] * escala[1]];
        self.angulo += angulo;
    }

    fn con_ancla(mut self, ancla: [f32; 2]) -> Self {
        let (seno, coseno) = self.angulo.sin_cos();
        let [x, y] = [ancla[0] * self.escala[0], ancla[1] * self.escala[1]];
        self.centro[0] += x * coseno - y * seno;
        self.centro[1] += x * seno + y * coseno;
        self
    }
}

/// Ids de capas que otras necesitan aunque estén ocultas: padres, `dependencies` y texturas
/// `_rt_imageLayerComposite_…`. `None` = todas (un guion las busca por nombre).
fn capas_necesarias(objetos: &[Value]) -> Option<BTreeSet<i64>> {
    fn recorrer(v: &Value, ids: &mut BTreeSet<i64>, todas: &mut bool) {
        match v {
            Value::Object(o) => {
                for (k, v) in o {
                    if k == "script" && v.as_str().is_some_and(|s| s.contains("thisScene.")) {
                        *todas = true;
                    }
                    recorrer(v, ids, todas);
                }
            }
            Value::Array(l) => l.iter().for_each(|v| recorrer(v, ids, todas)),
            Value::String(s) => ids.extend(efecto::capa_compuesta(s)),
            _ => {}
        }
    }
    let mut ids = BTreeSet::new();
    let mut todas = false;
    for o in objetos {
        ids.extend(o.get("parent").and_then(Value::as_i64));
        if let Some(d) = o.get("dependencies").and_then(Value::as_array) {
            ids.extend(d.iter().filter_map(Value::as_i64));
        }
        recorrer(o, &mut ids, &mut todas);
    }
    (!todas).then_some(ids)
}

/// Textura lisa de `tam` píxeles.
fn lisa(tam: [u32; 2], color: [u8; 4]) -> Arc<Textura> {
    let [ancho, alto] = tam;
    Arc::new(Textura {
        banderas: tex::banderas::SUJETAR_UV,
        ancho,
        alto,
        ancho_imagen: ancho,
        alto_imagen: alto,
        rgba: color.repeat(ancho as usize * alto as usize),
        ..Textura::default()
    })
}

/// Lado mayor de las texturas de las capas de composición y de color liso.
const LADO_MAXIMO: f32 = 2048.0;

/// Tamaño en píxeles para una capa de `tam` unidades, sin pasar de [`LADO_MAXIMO`].
fn en_pixeles(tam: [f32; 2]) -> [u32; 2] {
    let k = (LADO_MAXIMO / tam[0].max(tam[1]).max(1.0)).min(1.0);
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // positivo y acotado
    tam.map(|t| (t * k).round().max(1.0) as u32)
}

/// Carga la escena `archivo` (normalmente `scene.json`) de una fuente.
pub fn cargar(fuente: &Fuente, archivo: &str) -> Resultado<Escena> {
    Cargador {
        fuente,
        texturas: HashMap::new(),
        omitido: BTreeMap::new(),
        avisos: Vec::new(),
        mundo: Mundo::default(),
    }
    .cargar(archivo)
}

struct Cargador<'a> {
    fuente: &'a Fuente,
    texturas: HashMap<String, Arc<Textura>>,
    omitido: BTreeMap<String, usize>,
    avisos: Vec<String>,
    mundo: Mundo,
}

impl Cargador<'_> {
    fn omitir(&mut self, que: &str) {
        *self.omitido.entry(que.to_owned()).or_default() += 1;
    }

    #[allow(clippy::too_many_lines)] // los ajustes de la escena y luego sus objetos
    fn cargar(mut self, archivo: &str) -> Resultado<Escena> {
        let mut json = self.fuente.leer_json(archivo)?;
        poner_propiedades(&mut json, &propiedades(self.fuente));
        let general = json.get("general").unwrap_or(&Value::Null);
        let proyeccion = general.get("orthogonalprojection");
        let (mut ancho, mut alto) = (
            numero(proyeccion.and_then(|p| p.get("width")), 0.0),
            numero(proyeccion.and_then(|p| p.get("height")), 0.0),
        );
        let color = |k: &str| vector_n(general.get(k), [0.3; 3]);
        self.mundo.ambiente = color("ambientcolor");
        self.mundo.cielo = color("skylightcolor");
        if proyeccion.is_none_or(Value::is_null) {
            self.mundo.camara = Camara::leer(&json, |r| self.fuente.leer_json(r).ok());
            if self.mundo.camara.is_some() {
                // Las capas de una escena en perspectiva llenan la pantalla, mida lo que mida.
                [ancho, alto] = [1920.0, 1080.0];
            }
        }
        let fondo = vector_n(general.get("clearcolor"), [0.0, 0.0, 0.0]);
        let bloom = booleano(general.get("bloom"), false).then(|| Bloom {
            fuerza: numero(general.get("bloomstrength"), 2.0),
            umbral: numero(general.get("bloomthreshold"), 0.65),
        });
        let parallax = booleano(general.get("cameraparallax"), false).then(|| Parallax {
            cantidad: numero(general.get("cameraparallaxamount"), 0.5),
            retardo: numero(general.get("cameraparallaxdelay"), 0.1).max(0.0),
            influencia: numero(general.get("cameraparallaxmouseinfluence"), 1.0),
        });
        let temblor = booleano(general.get("camerashake"), false).then(|| Temblor {
            amplitud: numero(general.get("camerashakeamplitude"), 0.5),
            aspereza: numero(general.get("camerashakeroughness"), 1.0),
            velocidad: numero(general.get("camerashakespeed"), 3.0),
        });
        let objetos = json
            .get("objects")
            .and_then(Value::as_array)
            .map_or(&[][..], Vec::as_slice);

        let mut capas = Vec::new();
        let mut particulas: Vec<ObjetoParticulas> = Vec::new();
        let necesarias = capas_necesarias(objetos);
        let mut padres_capas: Vec<Option<i64>> = Vec::new();
        let mut padres_particulas: Vec<Option<i64>> = Vec::new();
        for objeto in objetos {
            let con_guion = objeto
                .get("visible")
                .and_then(|v| v.get("script"))
                .is_some();
            let id = objeto.get("id").and_then(Value::as_i64).unwrap_or(-1);
            let padre = objeto.get("parent").and_then(Value::as_i64);
            let oculta = !con_guion && !booleano(objeto.get("visible"), true);
            if oculta && necesarias.as_ref().is_some_and(|n| !n.contains(&id)) {
                continue;
            }
            // Las capas de esta vuelta heredan el id y el padre del objeto.
            padres_capas.resize(capas.len(), None);
            padres_particulas.resize(particulas.len(), None);
            let antes = (capas.len(), particulas.len());
            self.objeto(objeto, [ancho, alto], &mut capas, &mut particulas);
            if capas.len() > antes.0 {
                let c = &mut capas[antes.0];
                c.id = id;
                c.visible &= !oculta;
                c.enganche = enganche(objeto);
                padres_capas.push(padre);
            } else if particulas.len() > antes.1 {
                if oculta {
                    particulas.pop();
                } else {
                    particulas[antes.1].enganche = enganche(objeto);
                    padres_particulas.push(padre);
                }
            }
            // Un objeto que no pinta nada también puede mover a sus hijas.
            let es_padre = objetos
                .iter()
                .any(|o| o.get("parent").and_then(Value::as_i64) == Some(id));
            let con_guiones = !guion::de_objeto(objeto).is_empty();
            if (es_padre || con_guiones) && capas.len() == antes.0 && particulas.len() == antes.1 {
                capas.push(grupo(objeto, id, !oculta));
                padres_capas.push(padre);
            }
        }
        let capas_por_id: HashMap<i64, usize> =
            capas.iter().enumerate().map(|(i, c)| (c.id, i)).collect();
        let indice = |id: Option<i64>| capas_por_id.get(&id?).copied();
        let padres_capas: Vec<Option<usize>> = padres_capas.into_iter().map(indice).collect();
        for (c, p) in capas.iter_mut().zip(padres_capas) {
            c.padre = p;
        }
        for (x, p) in particulas.iter_mut().zip(padres_particulas) {
            x.padre = indice(p);
        }
        if ancho <= 0.0 || alto <= 0.0 {
            // Proyección automática: el tamaño de la primera capa, o 1920×1080.
            [ancho, alto] = capas.first().map_or([1920.0, 1080.0], |c| {
                [c.tam[0] * c.escala[0], c.tam[1] * c.escala[1]]
            });
        }
        if let Some(camara) = &self.mundo.camara {
            modelo::ordenar(&mut self.mundo.objetos, camara.en(0.0).ojo);
        }
        let mut escena = Escena {
            ancho,
            alto,
            fondo,
            bloom,
            parallax,
            temblor,
            capas,
            particulas,
            sonidos: objetos.iter().filter_map(Sonido::leer).collect(),
            otros: objetos.iter().map(nombre_de).collect(),
            propiedades: propiedades(self.fuente),
            mundo: self.mundo,
            omitido: self.omitido,
            avisos: self.avisos,
        };
        escena.mover_enganches(0.0);
        Ok(escena)
    }

    /// Añade a `capas` o `particulas` lo que pinte un objeto de la escena (como mucho una cosa).
    fn objeto(
        &mut self,
        objeto: &Value,
        escena: [f32; 2],
        capas: &mut Vec<Capa>,
        particulas: &mut Vec<ObjetoParticulas>,
    ) {
        if let Some(archivo) = objeto.get("particle").and_then(Value::as_str) {
            match self.particulas(objeto, archivo, capas.len()) {
                Ok(p) => particulas.push(p),
                Err(Error::Falta(que)) => self.omitir(&format!("falta {que}")),
                Err(e) => {
                    self.omitir("partículas");
                    self.avisos.push(format!("partículas {archivo}: {e}"));
                }
            }
            return;
        }
        if objeto.get("text").is_some() {
            match self.texto(objeto) {
                Ok(capa) => capas.push(capa),
                Err(e) => {
                    self.omitir("texto");
                    self.avisos.push(format!("texto: {e}"));
                }
            }
            return;
        }
        if objeto.get("light").is_some_and(Value::is_string) {
            self.mundo.luces.push(Luz::leer(objeto));
            return;
        }
        let es_mdl = |m: &&str| m.to_ascii_lowercase().ends_with(".mdl");
        if let Some(ruta) = objeto.get("model").and_then(Value::as_str).filter(es_mdl) {
            match self.modelo(objeto, ruta, capas.len()) {
                Ok(o) => self.mundo.objetos.push(o),
                Err(e) => {
                    self.omitir("modelos 3D");
                    self.avisos.push(format!("modelo {ruta}: {e}"));
                }
            }
            return;
        }
        let imagen = ["image", "model"]
            .into_iter()
            .find_map(|k| objeto.get(k).and_then(Value::as_str))
            .filter(|s| !s.is_empty());
        let Some(imagen) = imagen else {
            if objeto.get("sound").is_none() {
                self.omitir("objeto desconocido");
            }
            return;
        };
        match self.capa(objeto, imagen, escena) {
            Ok(Some(capa)) => capas.push(capa),
            Ok(None) => {}
            Err(Error::Falta(que)) => self.omitir(&format!("falta {que}")),
            Err(e) => {
                self.omitir("capas que no se pudieron leer");
                self.avisos.push(format!("{imagen}: {e}"));
            }
        }
    }

    /// Un modelo 3D con el material de cada malla.
    fn modelo(&mut self, objeto: &Value, ruta: &str, despues_de: usize) -> Resultado<Objeto> {
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // índice pequeño
        let piel = numero(objeto.get("skin"), 0.0).max(0.0) as usize;
        let mut piezas = Vec::new();
        for malla in modelo::leer(&self.fuente.leer(ruta)?)? {
            let material = malla.materiales.get(piel).unwrap_or(&malla.materiales[0]);
            let json = self.fuente.leer_json(material)?;
            let pase = self.cargador_de_efectos(|c| c.pieza(material))?;
            let primero = json.pointer("/passes/0").unwrap_or(&Value::Null);
            piezas.push(Pieza::nueva(Arc::new(malla), pase, primero));
        }
        Ok(Objeto {
            despues_de,
            matriz: modelo::matriz(objeto),
            reflejado: booleano(objeto.get("reflected"), false),
            piezas,
        })
    }

    /// Una capa de texto: la textura sale de rasterizar el texto.
    fn texto(&mut self, objeto: &Value) -> Resultado<Capa> {
        let campo = objeto.get("text").unwrap_or(&Value::Null);
        let texto = crudo(campo).as_str().unwrap_or("").to_owned();
        let ttf = match objeto.get("font").and_then(Value::as_str) {
            Some(ruta) if !ruta.starts_with("systemfont") => self.fuente.leer(ruta).ok(),
            _ => None,
        }
        .or_else(texto::fuente_del_sistema)
        .ok_or_else(|| Error::Falta("una fuente para el texto".into()))?;
        let ajustes = texto::Ajustes {
            puntos: numero(objeto.get("pointsize"), 32.0),
            horizontal: texto::Alineacion::desde(
                crudo(objeto.get("horizontalalign").unwrap_or(&Value::Null))
                    .as_str()
                    .unwrap_or("center"),
            ),
            vertical: texto::Alineacion::desde(
                crudo(objeto.get("verticalalign").unwrap_or(&Value::Null))
                    .as_str()
                    .unwrap_or("center"),
            ),
            relleno: numero(objeto.get("padding"), 0.0),
            // `size` es lo que medía el texto al guardar la escena: si cambia, no vale.
            caja: None,
            ancho_maximo: booleano(objeto.get("limitwidth"), false)
                .then(|| numero(objeto.get("maxwidth"), 0.0))
                .filter(|&n| n > 0.0),
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // pocas líneas
            lineas_maximas: booleano(objeto.get("limitrows"), false)
                .then(|| numero(objeto.get("maxrows"), 1.0).max(1.0) as usize),
        };
        let textura = Arc::new(texto::rasterizar(&ttf, &texto, &ajustes)?);
        let vivo = TextoVivo {
            ttf: Arc::new(ttf),
            ajustes,
            valor: texto,
        };
        #[allow(clippy::cast_precision_loss)] // tamaños de textura
        let tam = [textura.ancho as f32, textura.alto as f32];
        let origen = vector_n(objeto.get("origin"), [0.0; 3]);
        let escala = vector_n(objeto.get("scale"), [1.0, 1.0, 1.0]);
        let angulos = vector_n(objeto.get("angles"), [0.0, 0.0, 0.0]);
        let brillo = numero(objeto.get("brightness"), 1.0);
        Ok(Capa {
            nombre: objeto
                .get("name")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_owned(),
            textura,
            centro: [origen[0], origen[1]],
            tam,
            escala: [escala[0], escala[1]],
            angulo: angulos[2],
            color: vector_n(objeto.get("color"), [1.0, 1.0, 1.0]).map(|c| c * brillo),
            alfa: numero(objeto.get("alpha"), 1.0).clamp(0.0, 1.0),
            mezcla: Mezcla::Alfa,
            efectos: self.efectos(objeto),
            visible: booleano(objeto.get("visible"), true),
            guiones: guion::de_objeto(objeto),
            animadas: guion::animaciones(objeto),
            texto: Some(vivo),
            profundidad: vector_n(objeto.get("parallaxDepth"), [1.0, 1.0]),
            modo_mezcla: modo_mezcla(objeto),
            ancla: ajustes.ancla(tam),
            ..Capa::default()
        })
    }

    #[allow(clippy::too_many_lines)] // una rama por clase de capa
    fn capa(&mut self, objeto: &Value, imagen: &str, escena: [f32; 2]) -> Resultado<Option<Capa>> {
        let modelo = self.fuente.leer_json(imagen)?;
        let marioneta = match modelo.get("puppet").and_then(Value::as_str) {
            Some(ruta) => match self.fuente.leer(ruta).and_then(|d| Marioneta::leer(&d)) {
                Ok(m) => Some(Arc::new(m)),
                Err(e) => {
                    self.omitir("marionetas que no se pudieron leer");
                    self.avisos.push(format!("marioneta {ruta}: {e}"));
                    None
                }
            },
            None => None,
        };
        let efectos = self.efectos(objeto);
        let animaciones = capas_de_animacion(objeto);
        let material_ruta = modelo
            .get("material")
            .and_then(Value::as_str)
            .ok_or_else(|| Error::formato(format!("{imagen} sin material")))?;
        let material = self.fuente.leer_json(material_ruta)?;
        let pase = material
            .get("passes")
            .and_then(Value::as_array)
            .and_then(|p| p.first())
            .ok_or_else(|| Error::formato(format!("{material_ruta} sin pases")))?;
        let nombre_tex = pase
            .get("textures")
            .and_then(Value::as_array)
            .and_then(|t| t.first())
            .and_then(Value::as_str);
        let shader = pase.get("shader").and_then(Value::as_str).unwrap_or("");
        let tam_objeto = objeto
            .get("size")
            .map(|v| vector_n(Some(v), [0.0, 0.0]))
            .filter(|t| t[0] > 0.0 && t[1] > 0.0);
        let completa = booleano(modelo.get("fullscreen"), false);
        // «passthrough»: pinta lo que ya hay debajo, pasado por sus efectos.
        let captura = booleano(modelo.get("passthrough"), false)
            || nombre_tex.is_some_and(|n| n.starts_with("_rt_"));
        let clase = if captura {
            Clase::Captura
        } else {
            Clase::Imagen
        };
        let mut efectos = efectos;
        // Un material con shader propio se pinta como un efecto más, el primero.
        let comun = shader.starts_with("genericimage")
            || ["", "flat", "passthrough", "composelayer"].contains(&shader);
        if !comun {
            match self.cargador_de_efectos(|c| c.material(material_ruta)) {
                Ok(e) => efectos.insert(0, e),
                Err(e) => {
                    self.omitir(&format!("shader {shader}"));
                    self.avisos.push(format!("shader {shader}: {e}"));
                }
            }
        }
        let textura = if captura {
            if efectos.is_empty() && modo_mezcla(objeto) == 0 {
                // Sin efectos dejaría lo de debajo igual.
                return Ok(None);
            }
            let t = if completa {
                escena
            } else {
                tam_objeto.unwrap_or(escena)
            };
            let [ancho, alto] = en_pixeles(t);
            Arc::new(Textura {
                banderas: tex::banderas::SUJETAR_UV,
                ancho,
                alto,
                ancho_imagen: ancho,
                alto_imagen: alto,
                ..Textura::default()
            })
        } else if let Some(n) = nombre_tex {
            self.textura(n)?
        } else if efectos.is_empty() && shader == "flat" {
            lisa([1, 1], [255; 4])
        } else {
            lisa(en_pixeles(tam_objeto.unwrap_or(escena)), [255; 4])
        };
        let mezcla = Mezcla::desde(pase.get("blending").and_then(Value::as_str).unwrap_or(""));

        #[allow(clippy::cast_precision_loss)] // tamaños de textura
        let tam_textura = [textura.ancho_imagen as f32, textura.alto_imagen as f32];
        let (centro, tam) = if completa {
            ([escena[0] / 2.0, escena[1] / 2.0], escena)
        } else {
            // «autosize»: el tamaño del modelo es el de su textura.
            let tam_modelo = if booleano(modelo.get("autosize"), false) {
                tam_textura
            } else {
                [
                    numero(modelo.get("width"), tam_textura[0]),
                    numero(modelo.get("height"), tam_textura[1]),
                ]
            };
            let origen = vector_n(
                objeto.get("origin"),
                [escena[0] / 2.0, escena[1] / 2.0, 0.0],
            );
            (
                [origen[0], origen[1]],
                vector_n(objeto.get("size"), tam_modelo),
            )
        };
        let escala = vector_n(objeto.get("scale"), [1.0, 1.0, 1.0]);
        let angulos = vector_n(objeto.get("angles"), [0.0, 0.0, 0.0]);
        let brillo = numero(objeto.get("brightness"), 1.0);
        let color = vector_n(objeto.get("color"), [1.0, 1.0, 1.0]).map(|c| c * brillo);
        Ok(Some(Capa {
            nombre: objeto
                .get("name")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_owned(),
            textura,
            centro,
            tam,
            escala: [escala[0], escala[1]],
            angulo: angulos[2],
            color,
            alfa: numero(objeto.get("alpha"), 1.0).clamp(0.0, 1.0),
            mezcla,
            efectos,
            visible: booleano(objeto.get("visible"), true),
            guiones: guion::de_objeto(objeto)
                .into_iter()
                .filter(|g| g.propiedad != Propiedad::Texto)
                .collect(),
            animadas: guion::animaciones(objeto),
            texto: None,
            profundidad: vector_n(objeto.get("parallaxDepth"), [1.0, 1.0]),
            marioneta,
            animaciones,
            modo_mezcla: modo_mezcla(objeto),
            ancla: alineacion(objeto, tam),
            clase,
            ..Capa::default()
        }))
    }

    /// Llama a `hacer` con un cargador de efectos que comparte las texturas de la escena.
    fn cargador_de_efectos<R>(&mut self, hacer: impl FnOnce(&mut efecto::Cargador<'_>) -> R) -> R {
        let fuente = self.fuente;
        let texturas = &mut self.texturas;
        let mut cargar_textura = |n: &str| -> Resultado<Arc<Textura>> {
            if let Some(t) = texturas.get(n) {
                return Ok(Arc::clone(t));
            }
            let t = Arc::new(efecto::leer_textura(fuente, n)?);
            texturas.insert(n.to_owned(), Arc::clone(&t));
            Ok(t)
        };
        hacer(&mut efecto::Cargador {
            fuente,
            texturas: &mut cargar_textura,
        })
    }

    /// Efectos del objeto; los que no cargan se anotan como omitidos.
    fn efectos(&mut self, objeto: &Value) -> Vec<Efecto> {
        let mut efectos = Vec::new();
        for efecto in objeto
            .get("effects")
            .and_then(Value::as_array)
            .map_or(&[][..], Vec::as_slice)
        {
            // «effects/waterwaves/effect.json» → «waterwaves».
            let archivo = efecto.get("file").and_then(Value::as_str).unwrap_or("");
            let nombre = archivo
                .trim_end_matches("/effect.json")
                .rsplit('/')
                .next()
                .filter(|n| !n.is_empty())
                .unwrap_or("?")
                .to_owned();
            match self.cargador_de_efectos(|c| c.cargar(efecto)) {
                Ok(Some(e)) => efectos.push(e),
                Ok(None) => {}
                Err(e) => {
                    self.omitir(&format!("efecto {nombre}"));
                    self.avisos.push(format!("efecto {nombre}: {e}"));
                }
            }
        }
        efectos
    }

    fn particulas(
        &mut self,
        objeto: &Value,
        archivo: &str,
        despues_de: usize,
    ) -> Resultado<ObjetoParticulas> {
        let definicion = self
            .definicion_de_particulas(archivo, 0)?
            .con_ajustes(objeto.get("instanceoverride"));
        for (que, n) in &definicion.omitido {
            *self
                .omitido
                .entry(format!("partículas: {que}"))
                .or_default() += n;
        }
        let origen = vector_n(objeto.get("origin"), [0.0; 3]);
        let escala = vector_n(objeto.get("scale"), [1.0; 3]);
        Ok(ObjetoParticulas {
            enganche: None,
            nombre: objeto
                .get("name")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_owned(),
            despues_de,
            padre: None,
            origen: [origen[0], origen[1]],
            escala: [escala[0], escala[1]],
            angulo: vector_n(objeto.get("angles"), [0.0; 3])[2],
            matriz: modelo::matriz(objeto),
            profundidad: vector_n(objeto.get("parallaxDepth"), [1.0, 1.0]),
            definicion,
        })
    }

    /// Lee un sistema de partículas con su material y sus hijos.
    fn definicion_de_particulas(&mut self, archivo: &str, nivel: usize) -> Resultado<Definicion> {
        let json = self.fuente.leer_json(archivo)?;
        let ruta_material = json
            .get("material")
            .and_then(Value::as_str)
            .ok_or_else(|| Error::formato(format!("{archivo} sin material")))?;
        let material = self.fuente.leer_json(ruta_material)?;
        let pase = material
            .get("passes")
            .and_then(Value::as_array)
            .and_then(|p| p.first())
            .ok_or_else(|| Error::formato(format!("{ruta_material} sin pases")))?;
        let nombre_tex = pase
            .get("textures")
            .and_then(Value::as_array)
            .and_then(|t| t.first())
            .and_then(Value::as_str)
            .ok_or_else(|| Error::formato(format!("{ruta_material} sin textura")))?;
        let textura = self.textura(nombre_tex)?;
        let mezcla = Mezcla::desde(pase.get("blending").and_then(Value::as_str).unwrap_or(""));
        let constante = |clave: &str, defecto: f32| {
            numero(
                pase.get("constantshadervalues").and_then(|c| c.get(clave)),
                defecto,
            )
        };
        let material = Material {
            textura,
            mezcla,
            brillo: constante("ui_editor_properties_overbright", 1.0),
            refracta: numero(pase.get("combos").and_then(|c| c.get("REFRACT")), 0.0) != 0.0,
        };
        let mut definicion = Definicion::leer(&json, material);
        // Los hijos pueden tener hijos; con tope por si se llaman en círculo.
        let hijos = json.get("children").and_then(Value::as_array);
        for h in hijos.into_iter().flatten().filter(|_| nivel < 4) {
            let Some(archivo) = h.get("name").and_then(Value::as_str) else {
                continue;
            };
            match self.definicion_de_particulas(archivo, nivel + 1) {
                Ok(d) => definicion.hijos.push(Hijo {
                    tipo: match h.get("type").and_then(Value::as_str) {
                        Some("eventfollow") => TipoHijo::Sigue,
                        Some("eventspawn") => TipoHijo::AlNacer,
                        Some("eventdeath") => TipoHijo::AlMorir,
                        _ => TipoHijo::Fijo,
                    },
                    origen: vector_n(h.get("origin"), [0.0; 3]),
                    escala: vector_n(h.get("scale"), [1.0; 3])[0],
                    probabilidad: numero(h.get("probability"), 1.0),
                    definicion: d,
                }),
                Err(e) => {
                    *self
                        .omitido
                        .entry(format!("partículas hijas: {e}"))
                        .or_default() += 1;
                }
            }
        }
        Ok(definicion)
    }

    fn textura(&mut self, nombre: &str) -> Resultado<Arc<Textura>> {
        if let Some(t) = self.texturas.get(nombre) {
            return Ok(Arc::clone(t));
        }
        let datos = self.fuente.leer(&format!("materials/{nombre}.tex"))?;
        let textura = Arc::new(tex::leer(&datos)?);
        self.texturas
            .insert(nombre.to_owned(), Arc::clone(&textura));
        Ok(textura)
    }
}

/// `colorBlendMode` de un objeto.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // opción pequeña
fn modo_mezcla(objeto: &Value) -> u32 {
    numero(objeto.get("colorBlendMode"), 0.0).max(0.0) as u32
}

/// `alignment` de una imagen: qué punto suyo cae en el origen, como desplazamiento al centro.
fn alineacion(objeto: &Value, tam: [f32; 2]) -> [f32; 2] {
    let a = objeto
        .get("alignment")
        .and_then(Value::as_str)
        .unwrap_or("center");
    let x = f32::from(a.contains("left")) - f32::from(a.contains("right"));
    let y = f32::from(a.contains("bottom")) - f32::from(a.contains("top"));
    [x * tam[0] / 2.0, y * tam[1] / 2.0]
}

/// Capa que no pinta nada y solo coloca a sus hijas.
fn grupo(objeto: &Value, id: i64, visible: bool) -> Capa {
    let origen = vector_n(objeto.get("origin"), [0.0; 3]);
    let escala = vector_n(objeto.get("scale"), [1.0; 3]);
    Capa {
        nombre: objeto
            .get("name")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_owned(),
        textura: lisa([1, 1], [0; 4]),
        centro: [origen[0], origen[1]],
        tam: [1.0, 1.0],
        escala: [escala[0], escala[1]],
        angulo: vector_n(objeto.get("angles"), [0.0; 3])[2],
        color: [1.0; 3],
        alfa: 1.0,
        visible,
        animadas: guion::animaciones(objeto),
        guiones: guion::de_objeto(objeto),
        profundidad: vector_n(objeto.get("parallaxDepth"), [1.0, 1.0]),
        id,
        clase: Clase::Grupo,
        ..Capa::default()
    }
}

/// `animationlayers` de un objeto.
fn capas_de_animacion(objeto: &Value) -> Vec<CapaAnimacion> {
    objeto
        .get("animationlayers")
        .and_then(Value::as_array)
        .map_or(&[][..], Vec::as_slice)
        .iter()
        .map(|c| CapaAnimacion {
            #[allow(clippy::cast_possible_truncation)] // ids pequeños
            animacion: numero(c.get("animation"), -1.0) as i32,
            ritmo: numero(c.get("rate"), 1.0),
            mezcla: numero(c.get("blend"), 1.0),
            aditiva: booleano(c.get("additive"), false),
            visible: booleano(c.get("visible"), true),
        })
        .collect()
}

#[cfg(test)]
#[allow(clippy::float_cmp)] // se comparan valores leídos tal cual, sin cuentas
mod pruebas {
    use super::*;
    use crate::pkg::{Paquete, construir};
    use serde_json::json;
    use std::path::Path;

    fn fuente(escena: &Value) -> Fuente {
        let texto = escena.to_string();
        let modelo = json!({"material": "materials/fondo.json"}).to_string();
        let modelo_pc = json!({"material": "materials/fondo.json", "fullscreen": true}).to_string();
        let material = json!({"passes": [{"blending": "translucent", "shader": "genericimage2",
                                          "textures": ["fondo"]}]})
        .to_string();
        let aditivo =
            json!({"passes": [{"blending": "additive", "textures": ["fondo"]}]}).to_string();
        let modelo_aditivo = json!({"material": "materials/brillo.json"}).to_string();
        let rt = json!({"passes": [{"textures": ["_rt_FullFrameBuffer"]}]}).to_string();
        let modelo_rt = json!({"material": "materials/rt.json"}).to_string();
        let pix = vec![200u8; 8 * 4 * 4];
        let textura = tex::construir(3, 0, (8, 4), (6, 4), -1, false, &pix);
        let datos = construir(&[
            ("scene.json", texto.as_bytes()),
            ("models/fondo.json", modelo.as_bytes()),
            ("models/pc.json", modelo_pc.as_bytes()),
            ("models/brillo.json", modelo_aditivo.as_bytes()),
            ("models/rt.json", modelo_rt.as_bytes()),
            ("materials/fondo.json", material.as_bytes()),
            ("materials/brillo.json", aditivo.as_bytes()),
            ("materials/rt.json", rt.as_bytes()),
            ("materials/fondo.tex", &textura),
        ]);
        Fuente::desde_paquete(Paquete::leer(datos).unwrap(), Path::new("/no-existe"))
    }

    #[test]
    fn convierte_el_texto_en_una_capa() {
        if texto::fuente_del_sistema().is_none() {
            eprintln!("se omite: no hay fuentes del sistema");
            return;
        }
        let f = fuente(&json!({
            "general": {"orthogonalprojection": {"width": 100, "height": 100}},
            "objects": [{"name": "reloj", "text": {"value": "12:00", "script": "…"},
                         "font": "systemfont_arial", "pointsize": 20, "origin": "10 20 0",
                         "color": "1 0 0"}]
        }));
        let e = cargar(&f, "scene.json").unwrap();
        let c = &e.capas[0];
        assert_eq!(c.nombre, "reloj");
        assert_eq!(c.centro, [10.0, 20.0]);
        assert_eq!(c.color, [1.0, 0.0, 0.0]);
        assert!(c.tam[0] > c.tam[1] && c.tam[1] > 15.0, "{:?}", c.tam);
        assert_eq!(c.guiones.len(), 1);
        assert_eq!(c.texto.as_ref().unwrap().valor, "12:00");
    }

    #[test]
    fn carga_capas_de_imagen_y_anota_lo_omitido() {
        let f = fuente(&json!({
            "general": {"clearcolor": "0.1 0.2 0.3", "bloom": true, "bloomthreshold": 0.5,
                        "cameraparallax": true, "cameraparallaxamount": 2,
                        "camerashake": true, "camerashakeamplitude": 1,
                        "orthogonalprojection": {"width": 1920, "height": 1080}},
            "objects": [
                {"name": "cielo", "image": "models/pc.json"},
                {"name": "chica", "image": "models/fondo.json", "origin": "100 200 0",
                 "parallaxDepth": "0.5 0.25",
                 "scale": "2 3 1", "angles": "0 0 1.5", "alpha": 0.5, "color": "1 0.5 0",
                 "effects": [{"file": "effects/shake/effect.json"}]},
                {"name": "luz", "image": "models/brillo.json", "size": "10 20",
                 "visible": {"user": "x", "value": true}},
                {"name": "oculta", "image": "models/fondo.json", "visible": false},
                {"name": "rt", "image": "models/rt.json"},
                {"name": "nieve", "particle": "particles/nieve.json"},
                {"name": "musica", "sound": ["sounds/a.mp3"]},
                {"name": "falta", "image": "models/nada.json"},
            ]
        }));
        let e = cargar(&f, "scene.json").unwrap();
        assert_eq!((e.ancho, e.alto), (1920.0, 1080.0));
        assert_eq!(e.fondo, [0.1, 0.2, 0.3]);
        assert_eq!(
            e.bloom,
            Some(Bloom {
                fuerza: 2.0,
                umbral: 0.5
            })
        );
        let nombres: Vec<_> = e.capas.iter().map(|c| c.nombre.as_str()).collect();
        assert_eq!(nombres, ["cielo", "chica", "luz"]);
        // Temblor: acotado por la amplitud y continuo.
        let t = e.temblor.unwrap();
        let mut antes = t.en(0.0);
        for i in 1..300 {
            #[allow(clippy::cast_precision_loss)] // i < 300
            let ahora = t.en(i as f32 * 0.01);
            assert!(ahora.iter().all(|v| v.abs() <= 0.03), "{ahora:?}");
            assert!((ahora[0] - antes[0]).abs() < 0.005);
            antes = ahora;
        }

        let cielo = &e.capas[0];
        assert_eq!(
            (cielo.centro, cielo.tam),
            ([960.0, 540.0], [1920.0, 1080.0])
        );
        let chica = &e.capas[1];
        assert_eq!((chica.centro, chica.tam), ([100.0, 200.0], [6.0, 4.0]));
        assert_eq!(
            (chica.escala, chica.angulo, chica.alfa),
            ([2.0, 3.0], 1.5, 0.5)
        );
        assert_eq!(chica.color, [1.0, 0.5, 0.0]);
        assert_eq!(chica.profundidad, [0.5, 0.25]);
        assert_eq!(e.parallax.map(|p| p.cantidad), Some(2.0));
        assert_eq!(chica.mezcla, Mezcla::Alfa);
        assert!(
            Arc::ptr_eq(&cielo.textura, &chica.textura),
            "la textura se comparte"
        );
        let luz = &e.capas[2];
        assert_eq!((luz.tam, luz.mezcla), ([10.0, 20.0], Mezcla::Aditiva));

        let omitido: Vec<_> = e.omitido.keys().map(String::as_str).collect();
        assert_eq!(
            omitido,
            [
                "efecto shake",
                "falta models/nada.json",
                "falta particles/nieve.json"
            ]
        );
    }

    #[test]
    fn proyeccion_automatica_toma_la_primera_capa() {
        let f = fuente(&json!({
            "general": {"orthogonalprojection": {"auto": true}},
            "objects": [{"image": "models/fondo.json", "scale": "100 100 1"}]
        }));
        let e = cargar(&f, "scene.json").unwrap();
        assert_eq!((e.ancho, e.alto), (600.0, 400.0));
    }
}
