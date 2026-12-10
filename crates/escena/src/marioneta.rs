//! Marionetas (`.mdl` de Wallpaper Engine): una malla 2D con huesos y animaciones de esos huesos.
//!
//! El formato no está documentado. Lo que sigue sale de leer el lector con licencia MIT de
//! `KawaseDev/kabe` (`wpe-formats/src/mdl.rs`); el código es propio. Partes del archivo:
//!
//! - Cabecera `MDLVnnnn\0`, banderas, dos `u32`, ruta del material (cadena terminada en cero) y
//!   unos bytes reservados (4 hasta la versión 16, 28 después).
//! - Vértices: banderas de qué trae cada uno (en la 13 son fijas), largo en bytes y los datos.
//!   La posición está en píxeles respecto al origen del objeto, con `y` hacia arriba.
//! - Índices `u16` de triángulos.
//! - Trozos `MDLSnnnn\0` (huesos), `MDATnnnn\0` (anclajes), `MDLAnnnn\0` (animaciones) y
//!   `MDLEnnnn\0` (eventos), cada uno con el desplazamiento absoluto del siguiente.

use glam::{EulerRot, Mat3, Mat4, Quat, Vec2, Vec3};

use crate::lector::Lector;
use crate::{Error, Resultado};

const POSICION: u32 = 0x0000_0001;
const NORMAL: u32 = 0x0000_0002;
const TANGENTE: u32 = 0x0000_0004;
const UV: u32 = 0x0000_0008;
const POSICION_4: u32 = 0x0001_0000;
const INDICES_HUESO: u32 = 0x0080_0000;
const PESOS_HUESO: u32 = 0x0100_0000;

/// Posición, giro (Euler en radianes, orden X·Y·Z) y escala de un hueso respecto a su padre.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pose {
    pub posicion: Vec3,
    pub giro: Vec3,
    pub escala: Vec3,
}

impl Default for Pose {
    fn default() -> Self {
        Self {
            posicion: Vec3::ZERO,
            giro: Vec3::ZERO,
            escala: Vec3::ONE,
        }
    }
}

/// Diferencia de ángulo por el camino corto (de -π a π).
fn delta_angulo(desde: f32, hasta: f32) -> f32 {
    let mut d = (hasta - desde).rem_euclid(std::f32::consts::TAU);
    if d > std::f32::consts::PI {
        d -= std::f32::consts::TAU;
    }
    d
}

impl Pose {
    /// Descompone una matriz afín.
    pub fn de_matriz(m: Mat4) -> Self {
        let posicion = m.col(3).truncate();
        let mut ejes = [
            m.col(0).truncate(),
            m.col(1).truncate(),
            m.col(2).truncate(),
        ];
        let mut escala = Vec3::new(ejes[0].length(), ejes[1].length(), ejes[2].length());
        for (i, eje) in ejes.iter_mut().enumerate() {
            if escala[i] > 1e-8 {
                *eje /= escala[i];
            } else {
                *eje = Vec3::AXES[i];
                escala[i] = 0.0;
            }
        }
        let mut giro = Mat3::from_cols(ejes[0], ejes[1], ejes[2]);
        if giro.determinant() < 0.0 {
            escala.x = -escala.x;
            giro = Mat3::from_cols(-ejes[0], ejes[1], ejes[2]);
        }
        let (z, y, x) = Quat::from_mat3(&giro).to_euler(EulerRot::ZYX);
        Self {
            posicion,
            giro: Vec3::new(x, y, z),
            escala,
        }
    }

    pub fn matriz(&self) -> Mat4 {
        let q = Quat::from_euler(EulerRot::ZYX, self.giro.z, self.giro.y, self.giro.x);
        Mat4::from_scale_rotation_translation(self.escala, q, self.posicion)
    }

    pub fn mezclar(a: Self, b: Self, t: f32) -> Self {
        Self {
            posicion: a.posicion.lerp(b.posicion, t),
            giro: Vec3::new(
                a.giro.x + delta_angulo(a.giro.x, b.giro.x) * t,
                a.giro.y + delta_angulo(a.giro.y, b.giro.y) * t,
                a.giro.z + delta_angulo(a.giro.z, b.giro.z) * t,
            ),
            escala: a.escala.lerp(b.escala, t),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Vertice {
    /// En píxeles respecto al origen del objeto, `y` hacia arriba.
    pub posicion: Vec3,
    pub uv: Vec2,
    pub huesos: [u32; 4],
    pub pesos: [f32; 4],
}

#[derive(Debug, Clone)]
pub struct Hueso {
    pub nombre: String,
    /// Índice del padre; negativo = raíz.
    pub padre: i32,
    pub pose: Pose,
    /// Inversa de la matriz del hueso en reposo, en el espacio del objeto.
    pub inversa_reposo: Mat4,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Repeticion {
    Bucle,
    /// Ida y vuelta.
    Espejo,
    /// Una vez y se queda en el último cuadro.
    Una,
}

#[derive(Debug, Clone)]
pub struct Animacion {
    pub id: u32,
    pub nombre: String,
    pub repeticion: Repeticion,
    pub fps: f32,
    /// Intervalos entre cuadros clave (hay `largo + 1` cuadros).
    pub largo: u32,
    /// `pistas[hueso][cuadro]`.
    pub pistas: Vec<Vec<Pose>>,
}

impl Animacion {
    /// Pose del hueso en el segundo `t`.
    pub fn pose(&self, hueso: usize, t: f32) -> Option<Pose> {
        let pista = self.pistas.get(hueso)?;
        let primero = *pista.first()?;
        if pista.len() == 1 || self.largo == 0 || self.fps <= 0.0 {
            return Some(primero);
        }
        #[allow(clippy::cast_precision_loss)] // pocos cuadros
        let cuadros = self.largo as f32;
        let crudo = t * self.fps;
        let f = match self.repeticion {
            Repeticion::Bucle => crudo.rem_euclid(cuadros),
            Repeticion::Espejo => {
                let m = crudo.rem_euclid(cuadros * 2.0);
                if m <= cuadros { m } else { cuadros * 2.0 - m }
            }
            Repeticion::Una => crudo.clamp(0.0, cuadros),
        };
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // f >= 0
        let i0 = (f.floor() as usize).min(pista.len() - 1);
        let i1 = (i0 + 1).min(pista.len() - 1);
        Some(Pose::mezclar(pista[i0], pista[i1], f - f.floor()))
    }
}

/// Una capa de animación del objeto (`animationlayers`).
#[derive(Debug, Clone, PartialEq)]
pub struct CapaAnimacion {
    pub animacion: i32,
    pub ritmo: f32,
    pub mezcla: f32,
    pub aditiva: bool,
    pub visible: bool,
}

#[derive(Debug, Clone)]
pub struct Marioneta {
    pub version: u32,
    pub material: String,
    pub vertices: Vec<Vertice>,
    pub indices: Vec<u16>,
    pub huesos: Vec<Hueso>,
    pub animaciones: Vec<Animacion>,
    /// Puntos de enganche para otras capas: nombre, hueso y matriz respecto a él.
    pub anclajes: Vec<(String, usize, Mat4)>,
}

fn vec3(l: &mut Lector<'_>) -> Resultado<Vec3> {
    Ok(Vec3::new(l.f32()?, l.f32()?, l.f32()?))
}

fn mat4(l: &mut Lector<'_>) -> Resultado<Mat4> {
    let mut m = [0.0f32; 16];
    for v in &mut m {
        *v = l.f32()?;
    }
    Ok(Mat4::from_cols_array(&m))
}

/// Bytes de cada vértice según sus banderas.
fn tam_vertice(banderas: u32) -> usize {
    let mut n = 0;
    if banderas & POSICION_4 != 0 {
        n += 16;
    } else if banderas & POSICION != 0 {
        n += 12;
    }
    for (bandera, bytes) in [
        (NORMAL, 12),
        (TANGENTE, 16),
        (INDICES_HUESO, 16),
        (PESOS_HUESO, 16),
        (UV, 8),
    ] {
        if banderas & bandera != 0 {
            n += bytes;
        }
    }
    n
}

fn vertice(l: &mut Lector<'_>, banderas: u32) -> Resultado<Vertice> {
    let mut v = Vertice {
        posicion: Vec3::ZERO,
        uv: Vec2::ZERO,
        huesos: [0; 4],
        pesos: [1.0, 0.0, 0.0, 0.0],
    };
    if banderas & POSICION_4 != 0 {
        v.posicion = vec3(l)?;
        l.saltar(4);
    } else if banderas & POSICION != 0 {
        v.posicion = vec3(l)?;
    }
    if banderas & NORMAL != 0 {
        l.saltar(12);
    }
    if banderas & TANGENTE != 0 {
        l.saltar(16);
    }
    if banderas & INDICES_HUESO != 0 {
        v.huesos = [l.u32()?, l.u32()?, l.u32()?, l.u32()?];
    }
    if banderas & PESOS_HUESO != 0 {
        v.pesos = [l.f32()?, l.f32()?, l.f32()?, l.f32()?];
    }
    // Las UV van siempre al final.
    if banderas & UV != 0 {
        v.uv = Vec2::new(l.f32()?, l.f32()?);
    }
    Ok(v)
}

/// Cabecera de trozo en `pos`: etiqueta, versión y desplazamiento del siguiente.
fn trozo_en(datos: &[u8], pos: usize) -> Option<([u8; 4], u32, usize)> {
    let cabecera = datos.get(pos..pos + 13)?;
    let etiqueta: [u8; 4] = cabecera[..4].try_into().ok()?;
    if !matches!(&etiqueta, b"MDLS" | b"MDAT" | b"MDLA" | b"MDLE") || cabecera[8] != 0 {
        return None;
    }
    let version = std::str::from_utf8(&cabecera[4..8]).ok()?.parse().ok()?;
    let siguiente = u32::from_le_bytes(cabecera[9..13].try_into().ok()?) as usize;
    (siguiente > pos && siguiente <= datos.len()).then_some((etiqueta, version, siguiente))
}

impl Marioneta {
    pub fn leer(datos: &[u8]) -> Resultado<Self> {
        let mut l = Lector::new(datos);
        let magia = l.bytes(9)?;
        let version: u32 = magia
            .strip_prefix(b"MDLV")
            .and_then(|r| r.strip_suffix(b"\0"))
            .and_then(|v| std::str::from_utf8(v).ok())
            .and_then(|v| v.parse().ok())
            .ok_or_else(|| Error::formato("no es un .mdl (falta MDLV)"))?;
        l.saltar(12); // banderas y dos u32 sin uso conocido
        let material = l.cadena_larga()?;
        l.saltar(if version <= 16 { 4 } else { 28 });
        let banderas = if version == 13 {
            POSICION | INDICES_HUESO | PESOS_HUESO | UV
        } else {
            l.u32()?
        };
        let largo = l.u32()? as usize;
        let paso = tam_vertice(banderas);
        if paso == 0 || !largo.is_multiple_of(paso) {
            return Err(Error::formato(format!(
                ".mdl: vértices de {largo} bytes con paso {paso} (banderas {banderas:#x})"
            )));
        }
        let mut lv = Lector::new(l.bytes(largo)?);
        let vertices = (0..largo / paso)
            .map(|_| vertice(&mut lv, banderas))
            .collect::<Resultado<Vec<_>>>()?;
        let largo = l.u32()? as usize;
        let indices = l
            .bytes(largo - largo % 2)?
            .as_chunks::<2>()
            .0
            .iter()
            .map(|&b| u16::from_le_bytes(b))
            .collect();

        let mut m = Self {
            version,
            material,
            vertices,
            indices,
            huesos: Vec::new(),
            animaciones: Vec::new(),
            anclajes: Vec::new(),
        };
        // Los trozos empiezan donde acaban los índices (a veces tras unos bytes de relleno).
        let mut pos =
            (l.pos()..datos.len().saturating_sub(13)).find(|&i| trozo_en(datos, i).is_some());
        while let Some(p) = pos {
            let Some((etiqueta, version, siguiente)) = trozo_en(datos, p) else {
                break;
            };
            let cuerpo = &datos[p + 13..siguiente];
            match &etiqueta {
                b"MDLS" => m.huesos = huesos(cuerpo)?,
                b"MDAT" => m.anclajes = anclajes(cuerpo)?,
                b"MDLA" => m.animaciones = animaciones(cuerpo, version)?,
                _ => {}
            }
            pos = (siguiente + 13 <= datos.len()).then_some(siguiente);
        }
        Ok(m)
    }

    pub fn animacion(&self, id: i32) -> Option<&Animacion> {
        let id = u32::try_from(id).ok()?;
        self.animaciones.iter().find(|a| a.id == id)
    }

    /// Si se mueve: alguna capa visible con una animación de más de un cuadro.
    pub fn animada(&self, capas: &[CapaAnimacion]) -> bool {
        capas.iter().any(|c| {
            c.visible && c.mezcla != 0.0 && self.animacion(c.animacion).is_some_and(|a| a.largo > 0)
        })
    }

    /// Matrices de piel (`mundo · inversa_reposo`) de cada hueso en el segundo `t`.
    pub fn piel(&self, capas: &[CapaAnimacion], t: f32) -> Vec<Mat4> {
        let mut poses: Vec<Pose> = self.huesos.iter().map(|h| h.pose).collect();
        for c in capas.iter().filter(|c| c.visible && c.mezcla.abs() > 1e-6) {
            let Some(anim) = self.animacion(c.animacion) else {
                continue;
            };
            for (i, hueso) in self.huesos.iter().enumerate() {
                let Some(p) = anim.pose(i, t * c.ritmo) else {
                    continue;
                };
                if c.aditiva {
                    let r = hueso.pose;
                    let d = &mut poses[i];
                    d.posicion += (p.posicion - r.posicion) * c.mezcla;
                    for k in 0..3 {
                        d.giro[k] += delta_angulo(r.giro[k], p.giro[k]) * c.mezcla;
                    }
                    d.escala += (p.escala - r.escala) * c.mezcla;
                } else {
                    poses[i] = Pose::mezclar(poses[i], p, c.mezcla.clamp(0.0, 1.0));
                }
            }
        }
        let locales: Vec<Mat4> = poses.iter().map(Pose::matriz).collect();
        mundos(&self.huesos, &locales)
            .into_iter()
            .zip(&self.huesos)
            .map(|(m, h)| m * h.inversa_reposo)
            .collect()
    }

    /// Dónde está un punto de enganche en el segundo `t`, en el espacio del objeto.
    pub fn anclaje(&self, nombre: &str, capas: &[CapaAnimacion], t: f32) -> Option<Pose> {
        let (_, hueso, m) = self.anclajes.iter().find(|(n, ..)| n == nombre)?;
        let piel = self.piel(capas, t);
        let mundo = *piel.get(*hueso)? * self.huesos.get(*hueso)?.inversa_reposo.inverse();
        Some(Pose::de_matriz(mundo * *m))
    }

    /// Posiciones de los vértices deformadas por los huesos (`piel` de [`Self::piel`]).
    pub fn deformar(&self, piel: &[Mat4]) -> Vec<Vec2> {
        self.vertices
            .iter()
            .map(|v| {
                if piel.is_empty() {
                    return v.posicion.truncate();
                }
                let mut suma = Vec3::ZERO;
                let mut total = 0.0;
                for (&h, &w) in v.huesos.iter().zip(&v.pesos) {
                    if w > 1e-6 {
                        let m = piel[(h as usize).min(piel.len() - 1)];
                        suma += m.transform_point3(v.posicion) * w;
                        total += w;
                    }
                }
                if total > 1e-4 { suma } else { v.posicion }.truncate()
            })
            .collect()
    }
}

/// Matrices en el espacio del objeto, padre por padre. Un hueso en un ciclo (archivo roto) se
/// queda con su matriz local.
fn mundos(huesos: &[Hueso], locales: &[Mat4]) -> Vec<Mat4> {
    let mut mundo: Vec<Option<Mat4>> = vec![None; huesos.len()];
    // Cada vuelta resuelve al menos un nivel más de la jerarquía.
    for _ in 0..=huesos.len() {
        let mut avanzo = false;
        for (i, hueso) in huesos.iter().enumerate() {
            if mundo[i].is_some() {
                continue;
            }
            let padre = usize::try_from(hueso.padre)
                .ok()
                .filter(|&p| p < huesos.len() && p != i);
            match padre {
                None => mundo[i] = Some(locales[i]),
                Some(p) => {
                    if let Some(m) = mundo[p] {
                        mundo[i] = Some(m * locales[i]);
                    } else {
                        continue;
                    }
                }
            }
            avanzo = true;
        }
        if !avanzo {
            break;
        }
    }
    mundo
        .into_iter()
        .zip(locales)
        .map(|(m, l)| m.unwrap_or(*l))
        .collect()
}

fn huesos(cuerpo: &[u8]) -> Resultado<Vec<Hueso>> {
    let mut l = Lector::new(cuerpo);
    let n = l.u32()? as usize;
    let mut huesos = Vec::with_capacity(n.min(1024));
    for i in 0..n {
        let nombre = l.cadena_larga()?;
        let _banderas = l.u32()?;
        let padre = l.i32()?;
        if l.u32()? != 64 {
            return Err(Error::formato(format!(
                ".mdl: hueso {i} sin matriz de 64 bytes"
            )));
        }
        let local = mat4(&mut l)?;
        let _fisica = l.cadena_larga()?;
        huesos.push(Hueso {
            nombre,
            padre,
            pose: Pose::de_matriz(local),
            inversa_reposo: Mat4::IDENTITY,
        });
    }
    let locales: Vec<Mat4> = huesos.iter().map(|h| h.pose.matriz()).collect();
    let mundo = mundos(&huesos, &locales);
    for (h, m) in huesos.iter_mut().zip(mundo) {
        h.inversa_reposo = m.inverse();
    }
    Ok(huesos)
}

fn anclajes(cuerpo: &[u8]) -> Resultado<Vec<(String, usize, Mat4)>> {
    let mut l = Lector::new(cuerpo);
    let u16 = |l: &mut Lector<'_>| -> Resultado<usize> {
        Ok(usize::from(l.u8()?) | usize::from(l.u8()?) << 8)
    };
    let n = u16(&mut l)?;
    (0..n)
        .map(|_| {
            let hueso = u16(&mut l)?;
            Ok((l.cadena_larga()?, hueso, mat4(&mut l)?))
        })
        .collect()
}

/// Pistas seguidas de `[banderas=0, largo]` con `cuadros` elementos de `bytes` cada uno.
fn pistas<T>(
    l: &mut Lector<'_>,
    cuadros: usize,
    bytes: usize,
    mut leer: impl FnMut(&mut Lector<'_>) -> Resultado<T>,
) -> Resultado<Vec<Vec<T>>> {
    let mut salida = Vec::new();
    while l.quedan() >= 8 {
        let antes = l.pos();
        if l.u32()? != 0 || Some(l.u32()? as usize) != cuadros.checked_mul(bytes) {
            l.volver(antes);
            break;
        }
        salida.push(
            (0..cuadros)
                .map(|_| leer(l))
                .collect::<Resultado<Vec<T>>>()?,
        );
    }
    Ok(salida)
}

fn animaciones(cuerpo: &[u8], version: u32) -> Resultado<Vec<Animacion>> {
    let mut l = Lector::new(cuerpo);
    let n = l.u32()? as usize;
    let mut salida = Vec::with_capacity(n.min(256));
    for _ in 0..n {
        let id = l.u32()?;
        l.saltar(4);
        let nombre = l.cadena_larga()?;
        let repeticion = match l.cadena_larga()?.trim().to_ascii_lowercase().as_str() {
            "mirror" => Repeticion::Espejo,
            "single" => Repeticion::Una,
            _ => Repeticion::Bucle,
        };
        let fps = l.f32()?;
        let largo = l.u32()?;
        l.saltar(4);
        let _huesos = l.u32()?;
        let cuadros = largo as usize + 1;
        let pistas = pistas(&mut l, cuadros, 36, |l| {
            Ok(Pose {
                posicion: vec3(l)?,
                giro: vec3(l)?,
                escala: vec3(l)?,
            })
        })?;
        saltar_extras(&mut l, version, cuadros)?;
        salida.push(Animacion {
            id,
            nombre,
            repeticion,
            fps,
            largo,
            pistas,
        });
    }
    Ok(salida)
}

/// Lo que va tras las pistas de cada animación según la versión del trozo (eventos, alfa,
/// deformaciones…); aún no se usa, solo se salta.
fn saltar_extras(l: &mut Lector<'_>, version: u32, cuadros: usize) -> Resultado<()> {
    match version {
        3 => l.saltar(9),
        4 => l.saltar(10),
        v if v >= 6 && l.quedan() >= 5 => {
            let eventos = l.u32()?;
            for _ in 0..eventos {
                if l.quedan() < 5 {
                    break;
                }
                l.f32()?;
                l.cadena_larga()?;
            }
            if l.quedan() > 0 && l.u8()? == 1 {
                pistas(l, cuadros, 4, leer_f32)?;
            }
            if l.quedan() > 0 && l.u8()? == 1 && l.quedan() >= 4 {
                for _ in 0..l.u32()? {
                    if l.quedan() < 12 {
                        break;
                    }
                    l.saltar(8);
                    let n = l.u32()? as usize;
                    l.saltar(n);
                }
            }
            l.saltar(24);
            if l.quedan() > 0 && l.u8()? == 1 {
                pistas(l, cuadros, 4, leer_f32)?;
            }
            l.saltar(4);
        }
        _ => {}
    }
    Ok(())
}

fn leer_f32(l: &mut Lector<'_>) -> Resultado<f32> {
    l.f32()
}

fn u32_(d: &mut Vec<u8>, v: u32) {
    d.extend_from_slice(&v.to_le_bytes());
}

fn f32_(d: &mut Vec<u8>, v: f32) {
    d.extend_from_slice(&v.to_le_bytes());
}

fn cadena(d: &mut Vec<u8>, s: &str) {
    d.extend_from_slice(s.as_bytes());
    d.push(0);
}

/// Construye un `.mdl` (versión 23, trozos MDLS0004 y MDLA0006) para las pruebas.
#[doc(hidden)]
pub fn construir(
    material: &str,
    vertices: &[Vertice],
    indices: &[u16],
    huesos: &[(&str, i32, Mat4)],
    animaciones: &[(u32, &str, f32, Vec<Vec<Pose>>)],
) -> Vec<u8> {
    let mut d = Vec::new();
    d.extend_from_slice(b"MDLV0023\0");
    for _ in 0..3 {
        u32_(&mut d, 0);
    }
    cadena(&mut d, material);
    d.extend_from_slice(&[0; 28]);
    let banderas = POSICION | INDICES_HUESO | PESOS_HUESO | UV;
    u32_(&mut d, banderas);
    u32_(
        &mut d,
        u32::try_from(vertices.len() * tam_vertice(banderas)).unwrap_or(0),
    );
    for v in vertices {
        for c in v.posicion.to_array() {
            f32_(&mut d, c);
        }
        for h in v.huesos {
            u32_(&mut d, h);
        }
        for w in v.pesos {
            f32_(&mut d, w);
        }
        f32_(&mut d, v.uv.x);
        f32_(&mut d, v.uv.y);
    }
    u32_(&mut d, u32::try_from(indices.len() * 2).unwrap_or(0));
    for i in indices {
        d.extend_from_slice(&i.to_le_bytes());
    }
    // Un trozo: cabecera con el desplazamiento del siguiente, que se rellena al final.
    let trozo = |d: &mut Vec<u8>, etiqueta: &[u8; 9], cuerpo: &[u8]| {
        d.extend_from_slice(etiqueta);
        let siguiente = d.len() + 4 + cuerpo.len();
        d.extend_from_slice(&u32::try_from(siguiente).unwrap_or(0).to_le_bytes());
        d.extend_from_slice(cuerpo);
    };
    let mut c = Vec::new();
    u32_(&mut c, u32::try_from(huesos.len()).unwrap_or(0));
    for (nombre, padre, m) in huesos {
        cadena(&mut c, nombre);
        u32_(&mut c, 0);
        c.extend_from_slice(&padre.to_le_bytes());
        u32_(&mut c, 64);
        for v in m.to_cols_array() {
            f32_(&mut c, v);
        }
        cadena(&mut c, "");
    }
    c.extend_from_slice(&0u16.to_le_bytes());
    trozo(&mut d, b"MDLS0004\0", &c);
    let mut c = Vec::new();
    u32_(&mut c, u32::try_from(animaciones.len()).unwrap_or(0));
    for (id, nombre, fps, pistas) in animaciones {
        let cuadros = pistas.first().map_or(1, Vec::len);
        u32_(&mut c, *id);
        u32_(&mut c, 0);
        cadena(&mut c, nombre);
        cadena(&mut c, "loop");
        f32_(&mut c, *fps);
        u32_(&mut c, u32::try_from(cuadros - 1).unwrap_or(0));
        u32_(&mut c, 0);
        u32_(&mut c, u32::try_from(pistas.len()).unwrap_or(0));
        for pista in pistas {
            u32_(&mut c, 0);
            u32_(&mut c, u32::try_from(cuadros * 36).unwrap_or(0));
            for p in pista {
                for v in [p.posicion, p.giro, p.escala] {
                    for x in v.to_array() {
                        f32_(&mut c, x);
                    }
                }
            }
        }
        // Versión 6: sin eventos, alfa ni deformaciones; 24 reservados; sin extras; 4 finales.
        u32_(&mut c, 0);
        c.push(0);
        c.push(0);
        c.extend_from_slice(&[0; 24]);
        c.push(0);
        u32_(&mut c, 0);
    }
    trozo(&mut d, b"MDLA0006\0", &c);
    d
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn cuadrado() -> Vec<Vertice> {
        // Dos vértices de abajo en el hueso 0 y dos de arriba en el hueso 1.
        [
            ([-10.0, 0.0], [0.0, 1.0], 0),
            ([10.0, 0.0], [1.0, 1.0], 0),
            ([-10.0, 20.0], [0.0, 0.0], 1),
            ([10.0, 20.0], [1.0, 0.0], 1),
        ]
        .map(|([x, y], [u, v], h)| Vertice {
            posicion: Vec3::new(x, y, 0.0),
            uv: Vec2::new(u, v),
            huesos: [h, 0, 0, 0],
            pesos: [1.0, 0.0, 0.0, 0.0],
        })
        .to_vec()
    }

    fn marioneta() -> Marioneta {
        let arriba = Mat4::from_translation(Vec3::new(0.0, 10.0, 0.0));
        let reposo = Pose::de_matriz(arriba);
        let movida = Pose {
            posicion: Vec3::new(5.0, 10.0, 0.0),
            ..reposo
        };
        let datos = construir(
            "materials/chica.json",
            &cuadrado(),
            &[0, 1, 2, 2, 1, 3],
            &[("raiz", -1, Mat4::IDENTITY), ("cabeza", 0, arriba)],
            &[(
                7,
                "saludo",
                10.0,
                vec![vec![Pose::default(); 3], vec![reposo, movida, reposo]],
            )],
        );
        Marioneta::leer(&datos).unwrap()
    }

    #[test]
    fn lee_malla_huesos_y_animaciones() {
        let m = marioneta();
        assert_eq!(m.version, 23);
        assert_eq!(m.material, "materials/chica.json");
        assert_eq!(m.vertices, cuadrado());
        assert_eq!(m.indices, [0, 1, 2, 2, 1, 3]);
        assert_eq!(m.huesos.len(), 2);
        assert_eq!(m.huesos[1].nombre, "cabeza");
        assert_eq!(m.huesos[1].padre, 0);
        let a = m.animacion(7).unwrap();
        assert_eq!(
            (a.nombre.as_str(), a.largo, a.pistas.len()),
            ("saludo", 2, 2)
        );
    }

    #[test]
    fn los_huesos_deforman_la_malla() {
        let m = marioneta();
        let capas = [CapaAnimacion {
            animacion: 7,
            ritmo: 1.0,
            mezcla: 1.0,
            aditiva: false,
            visible: true,
        }];
        assert!(m.animada(&capas));
        // En reposo (t = 0) la malla queda igual.
        let reposo = m.deformar(&m.piel(&capas, 0.0));
        for (p, v) in reposo.iter().zip(&m.vertices) {
            assert!((*p - v.posicion.truncate()).length() < 1e-4, "{p} {v:?}");
        }
        // En el cuadro 1 (t = 0,1 s a 10 fps) la cabeza se corre 5 a la derecha.
        let movida = m.deformar(&m.piel(&capas, 0.1));
        assert!(
            (movida[2] - Vec2::new(-5.0, 20.0)).length() < 1e-3,
            "{}",
            movida[2]
        );
        assert!(
            (movida[0] - Vec2::new(-10.0, 0.0)).length() < 1e-3,
            "{}",
            movida[0]
        );
        // A medio camino entre cuadros, a medio camino.
        let medio = m.deformar(&m.piel(&capas, 0.05));
        assert!(
            (medio[3] - Vec2::new(12.5, 20.0)).length() < 1e-3,
            "{}",
            medio[3]
        );
        // Sin capas visibles no se mueve.
        let quieta = [CapaAnimacion {
            visible: false,
            ..capas[0].clone()
        }];
        assert!(!m.animada(&quieta));
    }

    #[test]
    fn rechaza_lo_que_no_es_un_mdl() {
        assert!(Marioneta::leer(b"MDLX0023\0").is_err());
        assert!(Marioneta::leer(b"MDLV0023\0").is_err());
    }
}
