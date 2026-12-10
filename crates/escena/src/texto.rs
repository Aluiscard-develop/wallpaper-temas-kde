//! Capas de texto (`objects[].text`): el texto se rasteriza con la fuente del fondo (o una del
//! sistema) a una textura RGBA blanca cuyo alfa es la cobertura; el color lo pone la capa.

use std::path::Path;

use ab_glyph::{Font, FontRef, PxScale, ScaleFont};

use crate::tex::{Formato, Textura};
use crate::{Error, Resultado};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Alineacion {
    Inicio,
    Centro,
    Fin,
}

impl Alineacion {
    /// `left`/`top` → inicio, `right`/`bottom` → fin, el resto → centro.
    pub fn desde(texto: &str) -> Self {
        match texto {
            "left" | "top" => Self::Inicio,
            "right" | "bottom" => Self::Fin,
            _ => Self::Centro,
        }
    }

    fn desplazamiento(self, libre: f32) -> f32 {
        match self {
            Self::Inicio => 0.0,
            Self::Centro => libre / 2.0,
            Self::Fin => libre,
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Ajustes {
    /// Tamaño en puntos (`pointsize`).
    pub puntos: f32,
    pub horizontal: Alineacion,
    pub vertical: Alineacion,
    /// Margen alrededor del texto, en píxeles.
    pub relleno: f32,
    /// Tamaño fijo de la caja (`size`); `None` = lo que mida el texto.
    pub caja: Option<[f32; 2]>,
}

impl Ajustes {
    /// Del origen de la capa al centro de su textura de `tam`: el texto alineado a la izquierda
    /// empieza en el origen.
    #[must_use]
    pub fn ancla(&self, tam: [f32; 2]) -> [f32; 2] {
        let lado = |a: Alineacion, medida: f32| {
            let medio = medida / 2.0 - self.relleno;
            match a {
                Alineacion::Inicio => medio,
                Alineacion::Centro => 0.0,
                Alineacion::Fin => -medio,
            }
        };
        // En la escena la «y» va hacia arriba: alinear arriba baja el centro.
        [lado(self.horizontal, tam[0]), -lado(self.vertical, tam[1])]
    }
}

/// Fuentes del sistema que se prueban si el fondo no trae la suya, en orden.
pub const DEL_SISTEMA: [&str; 6] = [
    "/usr/share/fonts/noto/NotoSans-Regular.ttf",
    "/usr/share/fonts/truetype/noto/NotoSans-Regular.ttf",
    "/usr/share/fonts/TTF/DejaVuSans.ttf",
    "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
    "/usr/share/fonts/dejavu-sans-fonts/DejaVuSans.ttf",
    "/usr/share/fonts/liberation/LiberationSans-Regular.ttf",
];

/// La primera fuente del sistema que exista.
pub fn fuente_del_sistema() -> Option<Vec<u8>> {
    DEL_SISTEMA
        .iter()
        .find_map(|r| std::fs::read(Path::new(r)).ok())
}

/// Rasteriza `texto` (puede tener varias líneas) con la fuente `ttf`.
pub fn rasterizar(ttf: &[u8], texto: &str, a: &Ajustes) -> Resultado<Textura> {
    let fuente =
        FontRef::try_from_slice(ttf).map_err(|e| Error::formato(format!("fuente: {e}")))?;
    // Puntos → píxeles a 300 ppp, como Wallpaper Engine. `PxScale` mide de la línea más alta a la
    // más baja de la fuente, no el «em».
    let em = a.puntos.max(1.0) * 300.0 / 72.0;
    let por_em = fuente
        .units_per_em()
        .map_or(1.0, |u| fuente.height_unscaled() / u);
    let escalada = fuente.as_scaled(PxScale::from(em * por_em));
    let alto_linea = escalada.height() + escalada.line_gap();
    let lineas: Vec<&str> = texto.lines().collect();
    let ancho_de = |linea: &str| {
        let mut ancho = 0.0;
        let mut anterior = None;
        for c in linea.chars() {
            let id = escalada.glyph_id(c);
            if let Some(p) = anterior {
                ancho += escalada.kern(p, id);
            }
            ancho += escalada.h_advance(id);
            anterior = Some(id);
        }
        ancho
    };
    let anchos: Vec<f32> = lineas.iter().map(|l| ancho_de(l)).collect();
    #[allow(clippy::cast_precision_loss)] // pocas líneas
    let alto_texto = alto_linea * lineas.len().max(1) as f32;
    let ancho_texto = anchos.iter().copied().fold(0.0, f32::max);
    let [ancho, alto] = a
        .caja
        .unwrap_or([ancho_texto + 2.0 * a.relleno, alto_texto + 2.0 * a.relleno]);
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // tamaños positivos
    let (ancho_px, alto_px) = (ancho.ceil().max(1.0) as u32, alto.ceil().max(1.0) as u32);
    let mut rgba = [255u8, 255, 255, 0].repeat((ancho_px * alto_px) as usize);
    let arriba = a.vertical.desplazamiento(alto - alto_texto);
    for (n, (linea, ancho_linea)) in lineas.iter().zip(&anchos).enumerate() {
        #[allow(clippy::cast_precision_loss)]
        let base = arriba + alto_linea * n as f32 + escalada.ascent();
        let mut x = a.horizontal.desplazamiento(ancho - ancho_linea);
        let mut anterior = None;
        for c in linea.chars() {
            let id = escalada.glyph_id(c);
            if let Some(p) = anterior {
                x += escalada.kern(p, id);
            }
            let glifo = id.with_scale_and_position(escalada.scale(), ab_glyph::point(x, base));
            x += escalada.h_advance(id);
            anterior = Some(id);
            let Some(contorno) = fuente.outline_glyph(glifo) else {
                continue;
            };
            let caja = contorno.px_bounds();
            contorno.draw(|gx, gy, cobertura| {
                #[allow(clippy::cast_possible_truncation, clippy::cast_possible_wrap)]
                let (px, py) = (caja.min.x as i32 + gx as i32, caja.min.y as i32 + gy as i32);
                if px < 0 || py < 0 || px >= ancho_px.cast_signed() || py >= alto_px.cast_signed() {
                    return;
                }
                #[allow(clippy::cast_sign_loss)]
                let i = (py as usize * ancho_px as usize + px as usize) * 4 + 3;
                #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                let valor = (cobertura.clamp(0.0, 1.0) * 255.0).round() as u8;
                rgba[i] = rgba[i].max(valor);
            });
        }
    }
    Ok(Textura {
        formato: Formato::Rgba8888,
        banderas: 0,
        ancho: ancho_px,
        alto: alto_px,
        ancho_imagen: ancho_px,
        alto_imagen: alto_px,
        rgba,
        otras_imagenes: Vec::new(),
        bloques: None,
        fotogramas: Vec::new(),
        video: None,
    })
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn rasteriza_con_una_fuente_del_sistema() {
        let Some(ttf) = fuente_del_sistema() else {
            eprintln!("se omite: no hay fuentes del sistema");
            return;
        };
        let ajustes = Ajustes {
            puntos: 24.0,
            horizontal: Alineacion::Centro,
            vertical: Alineacion::Centro,
            relleno: 4.0,
            caja: None,
        };
        let una = rasterizar(&ttf, "Hola", &ajustes).unwrap();
        let dos = rasterizar(&ttf, "Hola\nHola", &ajustes).unwrap();
        assert!(
            una.ancho > 30 && una.alto > 20,
            "{}×{}",
            una.ancho,
            una.alto
        );
        assert!(dos.alto > una.alto + 20);
        // Hay tinta: algún píxel opaco.
        assert!(una.rgba.chunks(4).any(|p| p[3] > 200));
        let caja = rasterizar(
            &ttf,
            "x",
            &Ajustes {
                caja: Some([64.0, 32.0]),
                ..ajustes
            },
        )
        .unwrap();
        assert_eq!((caja.ancho, caja.alto), (64, 32));
    }
}
