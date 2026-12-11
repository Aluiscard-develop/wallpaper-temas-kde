//! Fondos en 3D: modelos `.mdl` con su material, cámara en perspectiva con recorridos y luces.
//!
//! Un `.mdl` sin huesos es: `MDLVnnnn\0`, banderas de lo que trae cada vértice, cuántas pieles
//! (materiales a elegir) y cuántas mallas; por malla, la ruta de cada material, 4 bytes, (desde la
//! versión 17) la caja que la contiene y sus banderas, y los vértices e índices con su largo.

use std::sync::Arc;

use glam::{EulerRot, Mat4, Quat, Vec3};
use serde_json::Value;

use crate::efecto::Pase;
use crate::lector::Lector;
use crate::valores::{numero, vector_n};
use crate::{Error, Resultado};

/// Vértice tal como va a la GPU: posición, normal, tangente (con signo) y dos pares de UV.
pub type Vertice = [f32; 14];

#[derive(Debug, Clone)]
pub struct Malla {
    /// Un material por piel.
    pub materiales: Vec<String>,
    pub vertices: Vec<Vertice>,
    pub indices: Vec<u16>,
}

/// Banderas y, por orden en el archivo, dónde va cada dato en [`Vertice`].
const DATOS: [(u32, usize, usize); 5] = [
    (0x01, 0, 3),
    (0x02, 3, 3),
    (0x04, 6, 4),
    (0x08, 10, 2),
    (0x20, 10, 4),
];

/// Lee las mallas de un modelo 3D.
pub fn leer(datos: &[u8]) -> Resultado<Vec<Malla>> {
    let mut l = Lector::new(datos);
    let version: u32 = l
        .cadena_terminada()?
        .strip_prefix("MDLV")
        .and_then(|v| v.parse().ok())
        .ok_or_else(|| Error::formato("no es un .mdl (falta MDLV)"))?;
    let comunes = l.u32()?;
    let pieles = l.u32()?.clamp(1, 64);
    let cuantas = l.u32()?.clamp(1, 1024);
    (0..cuantas)
        .map(|n| {
            // Desde la versión 17 hay unos ceros entre una malla y la siguiente.
            if n > 0 && version > 16 {
                let mut antes = l.pos();
                while l.u8()? == 0 {
                    antes = l.pos();
                }
                l.volver(antes);
            }
            malla(&mut l, version, comunes, pieles)
        })
        .collect()
}

fn malla(l: &mut Lector<'_>, version: u32, comunes: u32, pieles: u32) -> Resultado<Malla> {
    let materiales = (0..pieles)
        .map(|_| l.cadena_larga())
        .collect::<Resultado<Vec<_>>>()?;
    let banderas = if version > 16 {
        l.saltar(28);
        l.u32()?
    } else {
        l.saltar(4);
        comunes
    };
    let datos: Vec<_> = DATOS.iter().filter(|(b, ..)| banderas & b != 0).collect();
    let paso = datos.iter().map(|(.., n)| n * 4).sum::<usize>();
    let largo = l.tam()?;
    if paso == 0 || !largo.is_multiple_of(paso) {
        return Err(Error::formato(format!(
            ".mdl: vértices de {largo} bytes con paso {paso} (banderas {banderas:#x})"
        )));
    }
    let mut vertices = Vec::with_capacity(largo / paso);
    let mut lv = Lector::new(l.bytes(largo)?);
    for _ in 0..largo / paso {
        let mut v: Vertice = [0.0; 14];
        for (_, desde, n) in &datos {
            for x in &mut v[*desde..desde + n] {
                *x = lv.f32()?;
            }
        }
        vertices.push(v);
    }
    let largo = l.tam()?;
    let indices: Vec<u16> = l
        .bytes(largo - largo % 2)?
        .as_chunks::<2>()
        .0
        .iter()
        .map(|&b| u16::from_le_bytes(b))
        .collect();
    if indices.iter().any(|&i| usize::from(i) >= vertices.len()) {
        return Err(Error::formato(".mdl: índice fuera de los vértices"));
    }
    Ok(Malla {
        materiales,
        vertices,
        indices,
    })
}

/// Cómo se junta una pieza con lo ya pintado.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Mezcla {
    Opaca,
    Alfa,
    Aditiva,
}

/// Una malla con su material.
#[derive(Debug, Clone)]
pub struct Pieza {
    pub malla: Arc<Malla>,
    pub pase: Pase,
    pub mezcla: Mezcla,
    pub dos_caras: bool,
    /// Se tapa con lo que tiene delante.
    pub mira_fondo: bool,
    /// Tapa lo que tiene detrás.
    pub escribe_fondo: bool,
}

impl Pieza {
    /// `material` es el primer pase del material.
    pub fn nueva(malla: Arc<Malla>, pase: Pase, material: &Value) -> Self {
        let texto = |k: &str| material.get(k).and_then(Value::as_str).unwrap_or("");
        Self {
            malla,
            pase,
            mezcla: match texto("blending") {
                "additive" => Mezcla::Aditiva,
                "translucent" => Mezcla::Alfa,
                _ => Mezcla::Opaca,
            },
            dos_caras: texto("cullmode") == "nocull",
            mira_fondo: ![texto("depthtest"), texto("depthtesting")].contains(&"disabled"),
            escribe_fondo: ![texto("depthwrite"), texto("depthwriting")].contains(&"disabled"),
        }
    }
}

#[derive(Debug, Clone)]
pub struct Objeto {
    /// Se pinta tras las primeras `despues_de` capas de imagen.
    pub despues_de: usize,
    pub matriz: Mat4,
    /// Se ve en los suelos que reflejan (`_rt_Reflection`).
    pub reflejado: bool,
    pub piezas: Vec<Pieza>,
}

/// Pone los translúcidos de lejos a cerca de `ojo`, en los huecos que ya ocupaban: así el de
/// delante no tapa con su profundidad al de detrás.
pub fn ordenar(objetos: &mut [Objeto], ojo: Vec3) {
    let huecos: Vec<usize> = (0..objetos.len())
        .filter(|&i| objetos[i].piezas.iter().all(|p| p.mezcla == Mezcla::Alfa))
        .collect();
    let mut puestos: Vec<Objeto> = huecos.iter().map(|&i| objetos[i].clone()).collect();
    let lejos = |o: &Objeto| o.matriz.w_axis.truncate().distance(ojo);
    puestos.sort_by(|a, b| lejos(b).total_cmp(&lejos(a)));
    for (i, mut o) in huecos.into_iter().zip(puestos) {
        o.despues_de = objetos[i].despues_de;
        objetos[i] = o;
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Luz {
    pub posicion: Vec3,
    /// Ya multiplicado por la intensidad.
    pub color: Vec3,
    pub radio: f32,
}

impl Luz {
    pub fn leer(objeto: &Value) -> Self {
        Self {
            posicion: Vec3::from(vector_n(objeto.get("origin"), [0.0; 3])),
            color: Vec3::from(vector_n(objeto.get("color"), [1.0; 3]))
                * numero(objeto.get("intensity"), 1.0),
            radio: numero(objeto.get("radius"), 1.0),
        }
    }
}

/// Dónde está y a dónde mira la cámara.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Mirada {
    pub ojo: Vec3,
    pub centro: Vec3,
    pub arriba: Vec3,
    pub aumento: f32,
}

impl Mirada {
    fn leer(v: &Value) -> Self {
        let punto = |k: &str, d: [f32; 3]| Vec3::from(vector_n(v.get(k), d));
        Self {
            ojo: punto("eye", [0.0, 0.0, 1.0]),
            centro: punto("center", [0.0; 3]),
            arriba: punto("up", [0.0, 1.0, 0.0]),
            aumento: numero(v.get("zoom"), 1.0).max(0.01),
        }
    }

    fn mezclar(a: &Self, b: &Self, k: f32) -> Self {
        Self {
            ojo: a.ojo.lerp(b.ojo, k),
            centro: a.centro.lerp(b.centro, k),
            arriba: a.arriba.lerp(b.arriba, k),
            aumento: a.aumento + (b.aumento - a.aumento) * k,
        }
    }
}

/// Un tramo de película de la cámara: lo que dura y por dónde pasa en cada segundo.
#[derive(Debug, Clone)]
struct Recorrido {
    dura: f32,
    puntos: Vec<(f32, Mirada)>,
}

impl Recorrido {
    fn leer(v: &Value) -> Option<Self> {
        let puntos: Vec<(f32, Mirada)> = v
            .get("transforms")?
            .as_array()?
            .iter()
            .map(|t| (numero(t.get("timestamp"), 0.0), Mirada::leer(t)))
            .collect();
        let ultimo = puntos.last()?.0;
        // Algunos dicen durar mucho más de lo que se mueven: se pasa al siguiente al acabar.
        let dura = numero(v.get("duration"), ultimo);
        let dura = if ultimo > 0.0 { dura.min(ultimo) } else { dura };
        Some(Self {
            dura: dura.max(0.1),
            puntos,
        })
    }

    fn en(&self, t: f32) -> Mirada {
        for par in self.puntos.windows(2) {
            let [(ta, a), (tb, b)] = par else { continue };
            if t < *tb {
                let k = ((t - ta) / (tb - ta).max(1e-3)).clamp(0.0, 1.0);
                return Mirada::mezclar(a, b, k);
            }
        }
        self.puntos[self.puntos.len() - 1].1
    }
}

/// Cámara en perspectiva.
#[derive(Debug, Clone)]
pub struct Camara {
    mirada: Mirada,
    /// Ángulo de visión vertical, en grados.
    vision: f32,
    recorridos: Vec<Recorrido>,
}

impl Camara {
    /// `leer_json` abre los archivos de recorridos.
    pub fn leer(escena: &Value, mut leer_json: impl FnMut(&str) -> Option<Value>) -> Option<Self> {
        let camara = escena.get("camera")?;
        camara.get("eye")?;
        let rutas = camara.get("paths").and_then(Value::as_array);
        let recorridos = rutas
            .into_iter()
            .flatten()
            .filter_map(|r| leer_json(r.as_str()?))
            .filter_map(|j| Some(j.get("paths")?.as_array()?.clone()))
            .flatten()
            .filter_map(|r| Recorrido::leer(&r))
            .collect();
        Some(Self {
            mirada: Mirada::leer(camara),
            vision: numero(escena.get("general").and_then(|g| g.get("fov")), 50.0)
                .clamp(1.0, 170.0),
            recorridos,
        })
    }

    pub fn se_mueve(&self) -> bool {
        self.recorridos.len() > 1 || self.recorridos.iter().any(|r| r.puntos.len() > 1)
    }

    pub fn en(&self, t: f32) -> Mirada {
        let total: f32 = self.recorridos.iter().map(|r| r.dura).sum();
        if total <= 0.0 {
            return self.mirada;
        }
        let mut t = t.rem_euclid(total);
        for r in &self.recorridos {
            if t < r.dura {
                return r.en(t);
            }
            t -= r.dura;
        }
        self.mirada
    }

    /// De coordenadas del mundo a las de recorte, y la mirada usada.
    pub fn matriz(&self, t: f32, aspecto: f32) -> (Mat4, Mirada) {
        let m = self.en(t);
        let vision = (self.vision.to_radians() / m.aumento).clamp(0.01, 3.0);
        let proyeccion = Mat4::perspective_rh(vision, aspecto, 0.01, 1000.0);
        (proyeccion * Mat4::look_at_rh(m.ojo, m.centro, m.arriba), m)
    }
}

/// Lo que hay en 3D en una escena.
#[derive(Debug, Clone, Default)]
pub struct Mundo {
    /// `None` = proyección plana, como las capas.
    pub camara: Option<Camara>,
    pub objetos: Vec<Objeto>,
    pub luces: Vec<Luz>,
    pub ambiente: [f32; 3],
    pub cielo: [f32; 3],
}

/// Sitio de un objeto en el mundo.
pub fn matriz(objeto: &Value) -> Mat4 {
    let [x, y, z] = vector_n(objeto.get("angles"), [0.0; 3]);
    Mat4::from_scale_rotation_translation(
        Vec3::from(vector_n(objeto.get("scale"), [1.0; 3])),
        Quat::from_euler(EulerRot::ZYX, z, y, x),
        Vec3::from(vector_n(objeto.get("origin"), [0.0; 3])),
    )
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use serde_json::json;

    #[test]
    fn lee_mallas_con_pieles() {
        let mut d = b"MDLV0004\0".to_vec();
        for n in [9u32, 2, 1] {
            d.extend(n.to_le_bytes());
        }
        d.extend(b"a.json\0b.json\0\0\0\0\0");
        d.extend(60u32.to_le_bytes());
        for n in 0..15u8 {
            d.extend(f32::from(n).to_le_bytes());
        }
        d.extend(6u32.to_le_bytes());
        for i in [0u16, 1, 2] {
            d.extend(i.to_le_bytes());
        }
        let m = leer(&d).expect("se lee");
        assert_eq!(m[0].materiales, ["a.json", "b.json"]);
        assert_eq!(m[0].vertices[1][..3], [5.0, 6.0, 7.0]);
        assert_eq!(m[0].vertices[1][10..12], [8.0, 9.0]);
        assert_eq!(m[0].indices, [0, 1, 2]);
        // Un índice que no existe.
        let fin = d.len();
        d[fin - 2] = 9;
        assert!(leer(&d).is_err());
    }

    #[test]
    fn la_camara_sigue_su_recorrido() {
        let escena = json!({"camera": {"eye": "0 0 1", "center": "0 0 0", "paths": ["r"]}});
        let recorrido = json!({"paths": [{"duration": 300, "transforms": [
            {"timestamp": 0, "eye": "0 0 2", "center": "0 0 0"},
            {"timestamp": 10, "eye": "0 0 4", "center": "0 0 0"}]}]});
        let c = Camara::leer(&escena, |_| Some(recorrido.clone())).expect("hay cámara");
        assert!((c.en(5.0).ojo.z - 3.0).abs() < 1e-5);
        assert!((c.en(12.5).ojo.z - 2.5).abs() < 1e-5);
        let (m, _) = c.matriz(0.0, 1.0);
        let p = m.project_point3(Vec3::ZERO);
        assert!(p.x.abs() < 1e-5 && (0.0..1.0).contains(&p.z));
    }
}
