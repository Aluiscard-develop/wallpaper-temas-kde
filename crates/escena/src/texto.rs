//! Capas de texto (`objects[].text`): el texto se rasteriza con la fuente del fondo (o una del
//! sistema) a una textura RGBA blanca cuyo alfa es la cobertura; el color lo pone la capa.

use std::path::Path;

use std::sync::OnceLock;

use ab_glyph::{Font, FontRef, GlyphId, PxScale, PxScaleFont, ScaleFont};

use crate::tex::{Formato, Textura};
use crate::{Error, Resultado};

/// Lado máximo, en píxeles, de la textura de un texto.
const LADO_MAXIMO: f32 = 8192.0;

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
    /// Ancho, en píxeles, a partir del que se pasa a otra línea (`maxwidth`).
    pub ancho_maximo: Option<f32>,
    /// Líneas que se pintan como mucho (`maxrows`).
    pub lineas_maximas: Option<usize>,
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

/// Fuentes con más letras (chinas, japonesas…), para lo que no trae la del fondo.
const DE_REPUESTO: [&str; 7] = [
    "/usr/share/fonts/noto/NotoSans-Regular.ttf",
    "/usr/share/fonts/noto-cjk/NotoSansCJK-Regular.ttc",
    "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc",
    "/usr/share/fonts/google-noto-sans-cjk-fonts/NotoSansCJK-Regular.ttc",
    "/usr/share/fonts/wenquanyi/wqy-zenhei/wqy-zenhei.ttc",
    "/usr/share/fonts/TTF/DejaVuSans.ttf",
    "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
];

/// La fuente de repuesto `i`; pesan mucho: solo se lee si hace falta, y una vez.
fn de_repuesto(i: usize) -> Option<FontRef<'static>> {
    static LEIDAS: [OnceLock<Vec<u8>>; DE_REPUESTO.len()] =
        [const { OnceLock::new() }; DE_REPUESTO.len()];
    let datos = LEIDAS[i].get_or_init(|| std::fs::read(DE_REPUESTO[i]).unwrap_or_default());
    FontRef::try_from_slice_and_index(datos, 0).ok()
}

/// Fuentes a un tamaño: la del texto y las de repuesto.
struct Fuentes<'a> {
    em: f32,
    lista: Vec<PxScaleFont<FontRef<'a>>>,
    /// Siguiente de [`DE_REPUESTO`] por probar.
    siguiente: usize,
}

impl<'a> Fuentes<'a> {
    fn nuevas(principal: FontRef<'a>, em: f32) -> Self {
        let mut f = Self {
            em,
            lista: Vec::new(),
            siguiente: 0,
        };
        f.anadir(principal);
        f
    }

    fn anadir(&mut self, fuente: FontRef<'a>) {
        // `PxScale` mide de la línea más alta a la más baja de la fuente, no el «em».
        let por_em = fuente
            .units_per_em()
            .map_or(1.0, |u| fuente.height_unscaled() / u);
        self.lista
            .push(fuente.into_scaled(PxScale::from(self.em * por_em)));
    }

    /// Fuente y dibujo de una letra; `None` si no la tiene ninguna.
    fn letra(&mut self, c: char) -> Option<(usize, GlyphId)> {
        let mut i = 0;
        loop {
            while i >= self.lista.len() {
                let otra = de_repuesto_desde(&mut self.siguiente)?;
                self.anadir(otra);
            }
            let id = self.lista[i].glyph_id(c);
            if id.0 != 0 {
                return Some((i, id));
            }
            i += 1;
        }
    }

    /// Las letras de una línea con la `x` de cada una, y lo que ocupan.
    fn componer(&mut self, linea: &str) -> (Vec<(usize, GlyphId, f32)>, f32) {
        let mut x = 0.0;
        let mut anterior = None;
        let mut letras = Vec::new();
        for c in linea.chars() {
            let Some((i, id)) = self.letra(c) else {
                continue;
            };
            let fuente = &self.lista[i];
            if let Some((j, p)) = anterior
                && i == j
            {
                x += fuente.kern(p, id);
            }
            letras.push((i, id, x));
            x += fuente.h_advance(id);
            anterior = Some((i, id));
        }
        (letras, x)
    }
}

fn de_repuesto_desde(siguiente: &mut usize) -> Option<FontRef<'static>> {
    while *siguiente < DE_REPUESTO.len() {
        *siguiente += 1;
        if let Some(f) = de_repuesto(*siguiente - 1) {
            return Some(f);
        }
    }
    None
}

/// Si se puede pasar de línea entre dos letras seguidas: chinas, japonesas…, que no llevan espacios.
fn sin_espacios(c: char) -> bool {
    matches!(u32::from(c), 0x2E80..=0x9FFF | 0xAC00..=0xD7AF | 0xF900..=0xFAFF | 0xFF00..=0xFFEF)
}

/// Parte una línea para que ninguna pase de `maximo`, sin cortar palabras si puede.
fn partir(linea: &str, maximo: f32, mut ancho: impl FnMut(&str) -> f32) -> Vec<String> {
    let mut lineas = Vec::new();
    let mut actual = String::new();
    let mut trozos: Vec<String> = Vec::new();
    for c in linea.chars() {
        match trozos.last_mut() {
            Some(t) if !(sin_espacios(c) || t.ends_with(|u: char| u == ' ' || sin_espacios(u))) => {
                t.push(c);
            }
            _ => trozos.push(c.to_string()),
        }
    }
    for trozo in trozos {
        let junto = format!("{actual}{trozo}");
        if !actual.is_empty() && ancho(junto.trim_end()) > maximo {
            lineas.push(actual.trim_end().to_owned());
            trozo.trim_start().clone_into(&mut actual);
        } else {
            actual = junto;
        }
    }
    lineas.push(actual.trim_end().to_owned());
    lineas.retain(|l| !l.is_empty());
    if lineas.is_empty() {
        lineas.push(String::new());
    }
    lineas
}

/// Rasteriza `texto` (puede tener varias líneas) con la fuente `ttf`.
pub fn rasterizar(ttf: &[u8], texto: &str, a: &Ajustes) -> Resultado<Textura> {
    let fuente =
        FontRef::try_from_slice(ttf).map_err(|e| Error::formato(format!("fuente: {e}")))?;
    // Puntos → píxeles a 300 ppp, como Wallpaper Engine.
    let em = a.puntos.max(1.0) * 300.0 / 72.0;
    let mut fuentes = Fuentes::nuevas(fuente, em);
    let partidas: Vec<String> = match a.ancho_maximo {
        Some(ancho) => texto
            .lines()
            .flat_map(|l| partir(l, ancho, |t| fuentes.componer(t).1))
            .collect(),
        None => texto.lines().map(str::to_owned).collect(),
    };
    let lineas: Vec<_> = partidas
        .iter()
        .take(a.lineas_maximas.unwrap_or(usize::MAX))
        .map(|l| fuentes.componer(l))
        .collect();
    let escalada = &fuentes.lista[0];
    let alto_linea = escalada.height() + escalada.line_gap();
    #[allow(clippy::cast_precision_loss)] // pocas líneas
    let alto_texto = alto_linea * lineas.len().max(1) as f32;
    let ancho_texto = lineas.iter().map(|(_, ancho)| *ancho).fold(0.0, f32::max);
    let [ancho, alto] = a
        .caja
        .unwrap_or([ancho_texto + 2.0 * a.relleno, alto_texto + 2.0 * a.relleno]);
    // El tamaño de letra y el relleno salen de la escena: se acota para no reservar gigas.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // positivos y acotados
    let (ancho_px, alto_px) = (
        ancho.ceil().clamp(1.0, LADO_MAXIMO) as u32,
        alto.ceil().clamp(1.0, LADO_MAXIMO) as u32,
    );
    let mut rgba = [255u8, 255, 255, 0].repeat(ancho_px as usize * alto_px as usize);
    // El margen se respeta también al alinear a un lado: si no, las letras se salen de su sitio.
    let hueco =
        |lado: Alineacion, libre: f32| a.relleno + lado.desplazamiento(libre - 2.0 * a.relleno);
    let arriba = hueco(a.vertical, alto - alto_texto);
    for (n, (letras, ancho_linea)) in lineas.iter().enumerate() {
        #[allow(clippy::cast_precision_loss)]
        let base = arriba + alto_linea * n as f32 + escalada.ascent();
        let inicio = hueco(a.horizontal, ancho - ancho_linea);
        for (i, id, x) in letras {
            let fuente = &fuentes.lista[*i];
            let sitio = ab_glyph::point(inicio + x, base);
            let glifo = id.with_scale_and_position(fuente.scale(), sitio);
            let Some(contorno) = fuente.font.outline_glyph(glifo) else {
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
    fn parte_las_lineas_largas() {
        #[allow(clippy::cast_precision_loss)] // textos cortos
        let p = |t: &str, n: f32| partir(t, n, |l| l.chars().count() as f32);
        assert_eq!(p("hola qué tal", 8.0), ["hola qué", "tal"]);
        assert_eq!(p("larguísima x", 4.0), ["larguísima", "x"]);
        assert_eq!(p("彷徨え 苦", 1.5), ["彷", "徨", "え", "苦"]);
        assert_eq!(p("", 4.0), [""]);
    }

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
            ancho_maximo: None,
            lineas_maximas: None,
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
        // Alineado a un lado, el margen sigue vacío.
        let abajo = rasterizar(
            &ttf,
            "Hola",
            &Ajustes {
                vertical: Alineacion::Fin,
                horizontal: Alineacion::Fin,
                ..ajustes
            },
        )
        .unwrap();
        assert_eq!(abajo.rgba, una.rgba);
    }
}
