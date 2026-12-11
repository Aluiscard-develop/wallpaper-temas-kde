//! Efectos de una capa (`objects[].effects` de `scene.json`): cada uno es una lista de pases con
//! un shader de WE (traducido con [`crate::shader`]), sus texturas, sus constantes y, si las hay,
//! texturas intermedias (`fbos`).

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use serde_json::Value;

use crate::animacion::Animacion;
use crate::archivos::Fuente;
use crate::shader::{self, Traducido};
use crate::tex::{self, Textura};
use crate::valores::{booleano, vector};
use crate::{Error, Resultado};

/// De dónde sale la textura de una ranura.
#[derive(Debug, Clone)]
pub enum Origen {
    /// Lo que dejó el pase anterior (o la imagen de la capa en el primero).
    Anterior,
    /// Una textura intermedia del efecto.
    Intermedia(String),
    Archivo(Arc<Textura>),
    /// Lo que pinta otra capa de la escena (su `id`), con sus efectos.
    Capa(i64),
}

#[derive(Debug, Clone)]
pub struct Pase {
    pub shader: Traducido,
    /// Valores de los uniformes que no son del sistema: índice en `shader.uniformes` y valor.
    pub constantes: Vec<(usize, Vec<f32>)>,
    /// Las constantes que cambian con el tiempo: índice en `shader.uniformes`.
    pub animadas: Vec<(usize, Animacion)>,
    pub texturas: BTreeMap<usize, Origen>,
    /// Textura intermedia donde escribe; `None` = la salida del efecto.
    pub destino: Option<String>,
}

/// Un paso de un efecto: un pase con shader o una copia entre texturas (`"command": "copy"`).
#[derive(Debug, Clone)]
pub enum Paso {
    Shader(Pase),
    /// Copia `origen` (`None` = lo que dejó el pase anterior) en la intermedia `destino`.
    Copia {
        origen: Option<String>,
        destino: String,
    },
}

#[derive(Debug, Clone)]
pub struct Intermedia {
    pub nombre: String,
    /// Divisor del tamaño de la capa (1 = mismo tamaño).
    pub escala: u32,
}

#[derive(Debug, Clone)]
pub struct Efecto {
    pub nombre: String,
    pub pases: Vec<Paso>,
    pub intermedias: Vec<Intermedia>,
}

/// Uniformes que pone el renderizador en cada cuadro; el resto sale del material.
pub const DEL_SISTEMA: [&str; 23] = [
    "g_Time",
    "g_Daytime",
    "g_PointerPosition",
    "g_PointerPositionLast",
    "g_TexelSize",
    "g_TexelSizeHalf",
    "g_ModelViewProjectionMatrix",
    "g_ModelViewProjectionMatrixInverse",
    "g_EffectTextureProjectionMatrix",
    "g_EffectTextureProjectionMatrixInverse",
    "g_ModelMatrix",
    "g_ViewProjectionMatrix",
    "g_Screen",
    "g_ParallaxPosition",
    "g_Brightness",
    "g_UserAlpha",
    "g_EyePosition",
    "g_ViewUp",
    "g_ViewRight",
    "g_LightsPosition",
    "g_LightsColorRadius",
    "g_LightAmbientColor",
    "g_LightSkylightColor",
];

fn es_del_sistema(nombre: &str) -> bool {
    DEL_SISTEMA.contains(&nombre)
        || (nombre.starts_with("g_Texture") && nombre.ends_with("Resolution"))
        || nombre.starts_with("g_AudioSpectrum")
}

pub struct Cargador<'a> {
    pub fuente: &'a Fuente,
    pub texturas: &'a mut dyn FnMut(&str) -> Resultado<Arc<Textura>>,
}

/// Id de la capa en `_rt_imageLayerComposite_<id>_a` (o `_b`).
pub fn capa_compuesta(nombre: &str) -> Option<i64> {
    let resto = nombre.strip_prefix("_rt_imageLayerComposite_")?;
    resto.split('_').next()?.parse().ok()
}

/// Un pase `command`: hoy solo `copy` (el único que usan los efectos de WE).
fn copia(efecto: &str, orden: &Value, pase: &Value) -> Resultado<Paso> {
    if orden.as_str() != Some("copy") {
        return Err(Error::formato(format!(
            "efecto {efecto}: orden {orden} desconocida"
        )));
    }
    let destino = pase
        .get("target")
        .and_then(Value::as_str)
        .ok_or_else(|| Error::formato(format!("efecto {efecto}: copia sin «target»")))?
        .to_owned();
    let origen = match pase.get("source").and_then(Value::as_str) {
        None | Some("previous" | "_rt_FullFrameBuffer") => None,
        Some(o) => Some(o.to_owned()),
    };
    Ok(Paso::Copia { origen, destino })
}

impl Cargador<'_> {
    /// Carga el efecto `objeto_efecto` (una entrada de `effects`). `None` si está oculto.
    pub fn cargar(&mut self, objeto_efecto: &Value) -> Resultado<Option<Efecto>> {
        if !booleano(objeto_efecto.get("visible"), true) {
            return Ok(None);
        }
        let archivo = objeto_efecto
            .get("file")
            .and_then(Value::as_str)
            .ok_or_else(|| Error::formato("efecto sin «file»"))?;
        let json = self.fuente.leer_json(archivo)?;
        let nombre = archivo
            .trim_end_matches("/effect.json")
            .rsplit('/')
            .next()
            .unwrap_or(archivo)
            .to_owned();
        let intermedias: Vec<Intermedia> = json
            .get("fbos")
            .and_then(Value::as_array)
            .map_or(&[][..], Vec::as_slice)
            .iter()
            .filter_map(|f| {
                Some(Intermedia {
                    nombre: f.get("name")?.as_str()?.to_owned(),
                    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                    escala: f
                        .get("scale")
                        .and_then(Value::as_f64)
                        .unwrap_or(1.0)
                        .max(1.0) as u32,
                })
            })
            .collect();
        let ajustes_pases = objeto_efecto
            .get("passes")
            .and_then(Value::as_array)
            .map_or(&[][..], Vec::as_slice);
        let mut pases = Vec::new();
        for (i, pase) in json
            .get("passes")
            .and_then(Value::as_array)
            .map_or(&[][..], Vec::as_slice)
            .iter()
            .enumerate()
        {
            if let Some(orden) = pase.get("command") {
                pases.push(copia(&nombre, orden, pase)?);
            } else {
                pases.push(Paso::Shader(self.pase(
                    pase,
                    ajustes_pases.get(i),
                    &intermedias,
                )?));
            }
        }
        if pases.is_empty() {
            return Err(Error::formato(format!("efecto {nombre} sin pases")));
        }
        Ok(Some(Efecto {
            nombre,
            pases,
            intermedias,
        }))
    }

    /// El material de una pieza de un modelo 3D, con el formato de sus texturas en los combos
    /// (`TEX1FORMAT`…) como hace WE.
    pub fn pieza(&mut self, ruta: &str) -> Resultado<Pase> {
        let material = self.fuente.leer_json(ruta)?;
        let mut combos = serde_json::Map::new();
        let texturas = material.pointer("/passes/0/textures");
        for (i, t) in texturas
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .enumerate()
        {
            if let Some(n) = t.as_str().filter(|n| !n.starts_with("_rt_")) {
                let formato = match (self.texturas)(n)?.formato {
                    tex::Formato::Rgba8888 => 0,
                    tex::Formato::Dxt5 => 4,
                    tex::Formato::Dxt3 => 6,
                    tex::Formato::Dxt1 => 7,
                    tex::Formato::Rg88 => 8,
                    tex::Formato::R8 => 9,
                };
                combos.insert(format!("TEX{i}FORMAT"), formato.into());
            }
        }
        self.pase(
            &serde_json::json!({ "material": ruta }),
            Some(&serde_json::json!({ "combos": combos })),
            &[],
        )
    }

    /// El material de una capa como si fuera un efecto de un pase, para los materiales que traen
    /// su propio shader.
    pub fn material(&mut self, ruta: &str) -> Resultado<Efecto> {
        let pase = self.pase(&serde_json::json!({ "material": ruta }), None, &[])?;
        Ok(Efecto {
            nombre: ruta.to_owned(),
            pases: vec![Paso::Shader(pase)],
            intermedias: Vec::new(),
        })
    }

    fn pase(
        &mut self,
        pase: &Value,
        ajustes: Option<&Value>,
        intermedias: &[Intermedia],
    ) -> Resultado<Pase> {
        let ruta_material = pase
            .get("material")
            .and_then(Value::as_str)
            .ok_or_else(|| Error::formato("pase de efecto sin material"))?;
        let material = self.fuente.leer_json(ruta_material)?;
        let pase_material = material
            .get("passes")
            .and_then(Value::as_array)
            .and_then(|p| p.first())
            .ok_or_else(|| Error::formato(format!("{ruta_material} sin pases")))?;
        let nombre_shader = pase_material
            .get("shader")
            .and_then(Value::as_str)
            .ok_or_else(|| Error::formato(format!("{ruta_material} sin shader")))?;

        let nombres = nombres_de_texturas(pase, pase_material, ajustes);

        let combos = combos_de(pase_material, ajustes);
        let mut leer = |n: &str| -> Resultado<String> {
            let datos = self.fuente.leer(&format!("shaders/{n}"))?;
            Ok(String::from_utf8_lossy(&datos).into_owned())
        };
        let vertice =
            shader::expandir_includes(&leer(&format!("{nombre_shader}.vert"))?, &mut leer)?;
        let fragmento =
            shader::expandir_includes(&leer(&format!("{nombre_shader}.frag"))?, &mut leer)?;
        // Ranuras con textura: las dadas y la 0 (siempre la anterior).
        let con_textura: BTreeSet<usize> = nombres.keys().copied().chain([0]).collect();
        let traducido = shader::traducir(&vertice, &fragmento, &combos, &con_textura)?;

        let mut texturas = BTreeMap::new();
        for m in &traducido.muestreadores {
            let nombre = nombres.get(&m.ranura).cloned().or_else(|| {
                // Sin textura dada: la de por defecto de la anotación, salvo en la ranura 0.
                (m.ranura != 0)
                    .then(|| {
                        m.anotacion
                            .as_ref()?
                            .get("default")?
                            .as_str()
                            .map(str::to_owned)
                    })
                    .flatten()
            });
            let origen = match nombre.as_deref() {
                None | Some("previous" | "_rt_FullFrameBuffer") => Origen::Anterior,
                Some(n) if capa_compuesta(n).is_some() => {
                    capa_compuesta(n).map_or(Origen::Anterior, Origen::Capa)
                }
                Some(n) if n.starts_with("_rt_") || intermedias.iter().any(|i| i.nombre == n) => {
                    Origen::Intermedia(n.to_owned())
                }
                Some(n) => Origen::Archivo((self.texturas)(n)?),
            };
            texturas.insert(m.ranura, origen);
        }

        let valores = self.valores(pase_material, ajustes);
        let constantes = traducido
            .uniformes
            .iter()
            .enumerate()
            .filter(|(_, u)| !es_del_sistema(&u.nombre))
            .filter_map(|(i, u)| {
                let a = u.anotacion.as_ref();
                let clave = a.and_then(|a| a.get("material")).and_then(Value::as_str);
                let valor = clave
                    .and_then(|c| valores.get(c))
                    .or_else(|| a.and_then(|a| a.get("default")))?;
                Some((i, vector(valor)))
            })
            .collect();

        let animadas = traducido
            .uniformes
            .iter()
            .enumerate()
            .filter_map(|(i, u)| {
                let clave = u.anotacion.as_ref()?.get("material")?.as_str()?;
                Some((i, Animacion::leer(valores.get(clave)?)?))
            })
            .collect();

        Ok(Pase {
            shader: traducido,
            constantes,
            animadas,
            texturas,
            destino: pase
                .get("target")
                .and_then(Value::as_str)
                .map(str::to_owned),
        })
    }

    /// Constantes de un pase: las del material, luego las de la escena y por último las que manda
    /// una propiedad del fondo.
    fn valores(&self, pase_material: &Value, ajustes: Option<&Value>) -> BTreeMap<String, Value> {
        let mut valores: BTreeMap<String, Value> = BTreeMap::new();
        for fuente in [Some(pase_material), ajustes].into_iter().flatten() {
            if let Some(c) = fuente
                .get("constantshadervalues")
                .and_then(Value::as_object)
            {
                for (k, v) in c {
                    valores.insert(k.clone(), v.clone());
                }
            }
        }
        // Las que manda una propiedad del fondo (`usershadervalues`: propiedad → constante).
        if let Some(mandan) = pase_material
            .get("usershadervalues")
            .and_then(Value::as_object)
        {
            let propiedades = crate::escena::propiedades(self.fuente);
            for (propiedad, constante) in mandan {
                if let (Some(v), Some(c)) = (propiedades.get(propiedad), constante.as_str()) {
                    valores.insert(c.to_owned(), v.clone());
                }
            }
        }
        valores
    }
}

/// Nombre de textura de cada ranura: las del objeto en la escena mandan sobre las del material, y
/// los `bind` del efecto sobre ambas.
fn nombres_de_texturas(
    pase: &Value,
    pase_material: &Value,
    ajustes: Option<&Value>,
) -> BTreeMap<usize, String> {
    let lista = |v: Option<&Value>| -> Vec<Option<String>> {
        v.and_then(|p| p.get("textures"))
            .and_then(Value::as_array)
            .map(|t| t.iter().map(|x| x.as_str().map(str::to_owned)).collect())
            .unwrap_or_default()
    };
    let de_material = lista(Some(pase_material));
    let de_escena = lista(ajustes);
    let mut nombres: BTreeMap<usize, String> = BTreeMap::new();
    for ranura in 0..de_material.len().max(de_escena.len()) {
        let elegido = de_escena
            .get(ranura)
            .cloned()
            .flatten()
            .or_else(|| de_material.get(ranura).cloned().flatten());
        if let Some(n) = elegido {
            nombres.insert(ranura, n);
        }
    }
    for enlace in pase
        .get("bind")
        .and_then(Value::as_array)
        .map_or(&[][..], Vec::as_slice)
    {
        if let (Some(n), Some(i)) = (
            enlace.get("name").and_then(Value::as_str),
            enlace.get("index").and_then(Value::as_u64),
        ) {
            nombres.insert(usize::try_from(i).unwrap_or(0), n.to_owned());
        }
    }
    nombres
}

/// Combos del material y luego los de la escena.
fn combos_de(pase_material: &Value, ajustes: Option<&Value>) -> BTreeMap<String, i64> {
    let mut combos = BTreeMap::new();
    for fuente in [Some(pase_material), ajustes].into_iter().flatten() {
        if let Some(c) = fuente.get("combos").and_then(Value::as_object) {
            for (k, v) in c {
                #[allow(clippy::cast_possible_truncation)] // opciones pequeñas
                if let Some(n) = v.as_i64().or_else(|| v.as_f64().map(|f| f.round() as i64)) {
                    combos.insert(k.to_uppercase(), n);
                }
            }
        }
    }
    combos
}

/// Lee una textura por su nombre de material (`util/noise` → `materials/util/noise.tex`).
pub fn leer_textura(fuente: &Fuente, nombre: &str) -> Resultado<Textura> {
    tex::leer(&fuente.leer(&format!("materials/{nombre}.tex"))?)
}
