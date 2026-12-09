//! Temas de color sacados de un fondo: la paleta (acento y fondos) a partir de sus píxeles y el
//! esquema de color de KDE que la usa. Lógica pura: los píxeles los da quien llama y el esquema se
//! devuelve como texto; aplicarlo es cosa de `kde`.

// h, s, l, r, g, b, c, x, m: los nombres de las fórmulas de color; con nombres largos no se leen.
#![allow(clippy::many_single_char_names)]

use std::fmt::Write as _;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::{Error, Resultado, escribir_atomico};

/// Prefijo de los esquemas que crea Wallux; se alternan dos nombres porque Plasma no vuelve a
/// aplicar un esquema que ya está puesto aunque su archivo haya cambiado.
pub const PREFIJO: &str = "Wallux";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rgb(pub u8, pub u8, pub u8);

impl Rgb {
    fn kde(self) -> String {
        format!("{},{},{}", self.0, self.1, self.2)
    }

    fn a_hsl(self) -> (f32, f32, f32) {
        let r = f32::from(self.0) / 255.0;
        let g = f32::from(self.1) / 255.0;
        let b = f32::from(self.2) / 255.0;
        let max = r.max(g).max(b);
        let min = r.min(g).min(b);
        let l = f32::midpoint(max, min);
        let d = max - min;
        if d < f32::EPSILON {
            return (0.0, 0.0, l);
        }
        let s = d / (1.0 - (2.0 * l - 1.0).abs());
        let h = if (max - r).abs() < f32::EPSILON {
            ((g - b) / d).rem_euclid(6.0)
        } else if (max - g).abs() < f32::EPSILON {
            (b - r) / d + 2.0
        } else {
            (r - g) / d + 4.0
        } * 60.0;
        (h, s, l)
    }

    fn de_hsl(h: f32, s: f32, l: f32) -> Self {
        let c = (1.0 - (2.0 * l - 1.0).abs()) * s;
        let x = c * (1.0 - ((h / 60.0).rem_euclid(2.0) - 1.0).abs());
        let m = l - c / 2.0;
        let (r, g, b) = match h.rem_euclid(360.0) {
            h if h < 60.0 => (c, x, 0.0),
            h if h < 120.0 => (x, c, 0.0),
            h if h < 180.0 => (0.0, c, x),
            h if h < 240.0 => (0.0, x, c),
            h if h < 300.0 => (x, 0.0, c),
            _ => (c, 0.0, x),
        };
        let canal = |v: f32| {
            // Acotado a 0..=255 antes de convertir.
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let v = ((v + m) * 255.0).round().clamp(0.0, 255.0) as u8;
            v
        };
        Rgb(canal(r), canal(g), canal(b))
    }
}

/// Colores de un tema.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Paleta {
    pub oscuro: bool,
    /// El color con más presencia entre los vivos del fondo, con la luz ajustada para que se lea.
    pub acento: Rgb,
    /// Ventanas.
    pub ventana: Rgb,
    /// Listas, campos y áreas de contenido.
    pub vista: Rgb,
    /// Botones y cabeceras.
    pub boton: Rgb,
    pub texto: Rgb,
    pub texto_tenue: Rgb,
}

/// Saca la paleta de los píxeles de un fondo (basta una miniatura de unos 64×64).
///
/// El acento es el tono (en 24 sectores) con más peso entre los píxeles con color, pesando más
/// los más saturados; si el fondo es casi gris, un azul neutro. Los fondos de ventana llevan ese
/// mismo tono muy apagado.
pub fn paleta(pixeles: impl IntoIterator<Item = [u8; 3]>, oscuro: bool) -> Paleta {
    const SECTORES: usize = 24;
    const GRADOS_POR_SECTOR: f32 = 15.0;
    let mut peso = [0.0f32; SECTORES];
    let mut suma = [(0.0f32, 0.0f32, 0.0f32); SECTORES];
    for [r, g, b] in pixeles {
        let (h, s, l) = Rgb(r, g, b).a_hsl();
        if s < 0.2 || !(0.12..=0.88).contains(&l) {
            continue;
        }
        // h está en 0..360: el sector cabe en 0..SECTORES.
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let i = ((h / GRADOS_POR_SECTOR) as usize).min(SECTORES - 1);
        let w = s * s * (1.0 - (l - 0.5).abs());
        peso[i] += w;
        suma[i].0 += h * w;
        suma[i].1 += s * w;
        suma[i].2 += l * w;
    }
    let (mejor, &w) = peso
        .iter()
        .enumerate()
        .max_by(|a, b| a.1.total_cmp(b.1))
        .unwrap_or((0, &0.0));
    let (h, s) = if w > 0.0 {
        (suma[mejor].0 / w, suma[mejor].1 / w)
    } else {
        (215.0, 0.5)
    };
    let s = s.clamp(0.45, 0.85);
    let gris = |l: f32, sat: f32| Rgb::de_hsl(h, sat, l);
    if oscuro {
        Paleta {
            oscuro,
            acento: Rgb::de_hsl(h, s, 0.62),
            ventana: gris(0.13, 0.16),
            vista: gris(0.10, 0.16),
            boton: gris(0.18, 0.14),
            texto: gris(0.93, 0.08),
            texto_tenue: gris(0.65, 0.08),
        }
    } else {
        Paleta {
            oscuro,
            acento: Rgb::de_hsl(h, s, 0.42),
            ventana: gris(0.94, 0.18),
            vista: gris(0.98, 0.15),
            boton: gris(0.90, 0.16),
            texto: gris(0.12, 0.10),
            texto_tenue: gris(0.40, 0.08),
        }
    }
}

/// Esquema de color de KDE (`.colors`) con la paleta. `nombre` es el que verá Plasma.
pub fn esquema_kde(p: &Paleta, nombre: &str) -> String {
    let negativo = Rgb(218, 68, 83);
    let neutro = Rgb(246, 116, 0);
    let positivo = Rgb(39, 174, 96);
    let enlace = Rgb::de_hsl(p.acento.a_hsl().0, 0.7, if p.oscuro { 0.7 } else { 0.4 });
    let visitado = Rgb(155, 89, 182);
    let mut texto = String::new();
    let seccion = |texto: &mut String, nombre: &str, fondo: Rgb, alterno: Rgb, letra: Rgb| {
        let _ = writeln!(texto, "[Colors:{nombre}]");
        for (clave, color) in [
            ("BackgroundAlternate", alterno),
            ("BackgroundNormal", fondo),
            ("DecorationFocus", p.acento),
            ("DecorationHover", p.acento),
            ("ForegroundActive", p.acento),
            ("ForegroundInactive", p.texto_tenue),
            ("ForegroundLink", enlace),
            ("ForegroundNegative", negativo),
            ("ForegroundNeutral", neutro),
            ("ForegroundNormal", letra),
            ("ForegroundPositive", positivo),
            ("ForegroundVisited", visitado),
        ] {
            let _ = writeln!(texto, "{clave}={}", color.kde());
        }
        texto.push('\n');
    };
    let sobre_acento = if p.oscuro {
        Rgb(16, 16, 16)
    } else {
        Rgb(252, 252, 252)
    };
    seccion(&mut texto, "Button", p.boton, p.ventana, p.texto);
    seccion(&mut texto, "Complementary", p.vista, p.ventana, p.texto);
    seccion(&mut texto, "Header", p.ventana, p.boton, p.texto);
    seccion(&mut texto, "Selection", p.acento, p.acento, sobre_acento);
    seccion(&mut texto, "Tooltip", p.boton, p.ventana, p.texto);
    seccion(&mut texto, "View", p.vista, p.ventana, p.texto);
    seccion(&mut texto, "Window", p.ventana, p.boton, p.texto);
    let _ = writeln!(
        texto,
        "[General]\nColorScheme={nombre}\nName={nombre}\nshadeSortColumn=true\n\n\
         [KDE]\ncontrast=4\n\n\
         [WM]\nactiveBackground={v}\nactiveBlend={v}\nactiveForeground={t}\n\
         inactiveBackground={v}\ninactiveBlend={v}\ninactiveForeground={tt}",
        v = p.ventana.kde(),
        t = p.texto.kde(),
        tt = p.texto_tenue.kde(),
    );
    texto
}

/// Si un esquema lo creó Wallux.
pub fn es_de_wallux(nombre: &str) -> bool {
    nombre.starts_with(PREFIJO)
}

/// Nombre para el próximo esquema: el que no está puesto de los dos de Wallux.
pub fn siguiente_nombre(actual: Option<&str>) -> String {
    let a = format!("{PREFIJO}A");
    if actual == Some(a.as_str()) {
        format!("{PREFIJO}B")
    } else {
        a
    }
}

/// El esquema de color que había antes del primer tema de Wallux; `restaurar` lo devuelve.
#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RespaldoTema {
    pub esquema: String,
}

impl RespaldoTema {
    /// `None` si no hay respaldo (no se ha puesto ningún tema o ya se restauró).
    pub fn leer(ruta: &Path) -> Resultado<Option<Self>> {
        match std::fs::read_to_string(ruta) {
            Ok(texto) => toml::from_str(&texto)
                .map(Some)
                .map_err(|e| Error::usuario(format!("{} no es válido: {e}", ruta.display()))),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(Error::io(ruta, &e)),
        }
    }

    pub fn guardar(&self, ruta: &Path) -> Resultado<()> {
        let texto = toml::to_string_pretty(self).map_err(|e| {
            Error::sistema(format!("no se pudo escribir el respaldo del tema: {e}"))
        })?;
        escribir_atomico(ruta, texto.as_bytes())
    }

    pub fn borrar(ruta: &Path) -> Resultado<()> {
        match std::fs::remove_file(ruta) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(Error::io(ruta, &e)),
            _ => Ok(()),
        }
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn el_acento_es_el_color_dominante() {
        // Mucho azul, algo de naranja y grises que no cuentan.
        let mut pixeles = vec![[30, 80, 200]; 60];
        pixeles.extend([[230, 120, 20]; 20]);
        pixeles.extend([[128, 128, 128]; 200]);
        let p = paleta(pixeles, true);
        let (h, _, l) = p.acento.a_hsl();
        assert!((200.0..240.0).contains(&h), "tono {h}");
        assert!((0.55..0.7).contains(&l), "luz {l}");
        assert!(p.ventana.a_hsl().2 < 0.2, "ventana oscura");
        assert!(p.texto.a_hsl().2 > 0.85, "texto claro");

        let claro = paleta([[230, 120, 20]; 10], false);
        let (h, _, l) = claro.acento.a_hsl();
        assert!((20.0..40.0).contains(&h), "tono {h}");
        assert!(l < 0.5);
        assert!(claro.ventana.a_hsl().2 > 0.9);
    }

    #[test]
    fn fondo_gris_da_acento_neutro() {
        let p = paleta([[90, 90, 90]; 50], true);
        let (h, _, _) = p.acento.a_hsl();
        assert!((205.0..225.0).contains(&h));
    }

    #[test]
    fn hsl_ida_y_vuelta() {
        for c in [
            Rgb(255, 0, 0),
            Rgb(12, 200, 99),
            Rgb(40, 40, 40),
            Rgb(250, 240, 10),
        ] {
            let (h, s, l) = c.a_hsl();
            let d = Rgb::de_hsl(h, s, l);
            assert!(
                (i16::from(c.0) - i16::from(d.0)).abs() <= 1
                    && (i16::from(c.1) - i16::from(d.1)).abs() <= 1
                    && (i16::from(c.2) - i16::from(d.2)).abs() <= 1,
                "{c:?} → {d:?}"
            );
        }
    }

    #[test]
    fn esquema_con_todas_las_secciones() {
        let p = paleta([[30, 80, 200]; 4], true);
        let e = esquema_kde(&p, "WalluxA");
        for s in [
            "[Colors:Button]",
            "[Colors:Complementary]",
            "[Colors:Header]",
            "[Colors:Selection]",
            "[Colors:Tooltip]",
            "[Colors:View]",
            "[Colors:Window]",
            "[General]",
            "[WM]",
        ] {
            assert!(e.contains(s), "falta {s}");
        }
        assert!(e.contains("Name=WalluxA"));
        assert!(e.contains(&format!("DecorationFocus={}", p.acento.kde())));
    }

    #[test]
    fn alterna_nombres() {
        assert_eq!(siguiente_nombre(None), "WalluxA");
        assert_eq!(siguiente_nombre(Some("BreezeDark")), "WalluxA");
        assert_eq!(siguiente_nombre(Some("WalluxA")), "WalluxB");
        assert_eq!(siguiente_nombre(Some("WalluxB")), "WalluxA");
        assert!(es_de_wallux("WalluxB") && !es_de_wallux("BreezeDark"));
    }

    #[test]
    fn respaldo_guarda_lee_y_borra() {
        let dir = std::env::temp_dir().join(format!("wallux-tema-{}", std::process::id()));
        let ruta = dir.join("tema.toml");
        assert_eq!(RespaldoTema::leer(&ruta).unwrap(), None);
        let r = RespaldoTema {
            esquema: "BreezeDark".into(),
        };
        r.guardar(&ruta).unwrap();
        assert_eq!(RespaldoTema::leer(&ruta).unwrap(), Some(r));
        RespaldoTema::borrar(&ruta).unwrap();
        RespaldoTema::borrar(&ruta).unwrap();
        assert_eq!(RespaldoTema::leer(&ruta).unwrap(), None);
        let _ = std::fs::remove_dir_all(dir);
    }
}
