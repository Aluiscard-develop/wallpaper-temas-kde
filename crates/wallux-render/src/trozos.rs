//! Qué trozo de la capa cambia cada efecto. Muchos llevan una máscara y fuera de ella dejan la
//! imagen igual: pintar solo ese trozo ahorra casi toda la gráfica en capas grandes.
//!
//! No hay lista de efectos: se prueba en la GPU, al cargar la escena, que el shader no toca nada
//! con la máscara en su valor neutro ni fuera del trozo con la de verdad.

use escena::efecto::{Origen, Pase};
use escena::tex::Textura;

use crate::audio::{BANDAS, Espectro};
use crate::efectos::{self, EfectosGpu, Entorno};
use crate::gpu::{Gpu, Lienzo};

/// Casillas por lado en que se parte una capa; caben en los bits de un `u32`.
const LADO: usize = 32;

/// Más rectángulos que estos cuestan más de lo que ahorran: se parte la capa más grueso.
const MAX_RECTANGULOS: usize = 24;

/// Parte de la capa por encima de la cual no compensa: el trozo se pinta y luego se copia.
const MAX_PARTE: f32 = 0.45;

/// Lado de la imagen de prueba.
const PRUEBA: u32 = 256;

/// Casillas que cambian, una fila por elemento.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Rejilla([u32; LADO]);

impl Rejilla {
    fn marcar(&mut self, columna: usize, fila: usize) {
        self.0[fila.min(LADO - 1)] |= 1 << columna.min(LADO - 1);
    }

    fn tiene(&self, columna: usize, fila: usize) -> bool {
        self.0[fila] >> columna & 1 == 1
    }

    pub fn unir(&mut self, otra: &Self) {
        for (a, b) in self.0.iter_mut().zip(otra.0) {
            *a |= b;
        }
    }

    /// Marca lo que cubre un rectángulo UV, con un margen por los efectos que desplazan la imagen.
    pub fn marcar_uv(&mut self, uv: [f32; 4]) {
        const MARGEN: usize = 2;
        #[allow(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            clippy::cast_precision_loss
        )] // acotado a la rejilla
        let casilla = |x: f32| (x.clamp(0.0, 1.0) * LADO as f32) as usize;
        for f in casilla(uv[1]).saturating_sub(MARGEN)..=(casilla(uv[3]) + MARGEN).min(LADO - 1) {
            for c in casilla(uv[0]).saturating_sub(MARGEN)..=casilla(uv[2]) + MARGEN {
                self.marcar(c, f);
            }
        }
    }

    #[must_use]
    pub fn comun(&self, otra: &Self) -> Self {
        let mut r = *self;
        for (a, b) in r.0.iter_mut().zip(otra.0) {
            *a &= b;
        }
        r
    }

    fn parte(&self) -> f32 {
        #[allow(clippy::cast_precision_loss)] // 1024 casillas
        let parte =
            self.0.iter().map(|f| f.count_ones()).sum::<u32>() as f32 / (LADO * LADO) as f32;
        parte
    }

    /// La misma con las casillas agrupadas de `n` en `n`.
    fn gruesa(&self, n: usize) -> Self {
        let mut g = Self::default();
        for fila in 0..LADO {
            for columna in (0..LADO).filter(|c| self.tiene(*c, fila)) {
                let (c0, f0) = (columna / n * n, fila / n * n);
                for f in f0..f0 + n {
                    for c in c0..c0 + n {
                        g.marcar(c, f);
                    }
                }
            }
        }
        g
    }

    /// Rectángulos de casillas `[columna, fila, ancho, alto]` que cubren lo marcado sin pisarse.
    fn casillas(&self) -> Vec<[usize; 4]> {
        let mut resto = *self;
        let mut lista = Vec::new();
        for fila in 0..LADO {
            for columna in 0..LADO {
                if !resto.tiene(columna, fila) {
                    continue;
                }
                let ancho = (columna..LADO)
                    .take_while(|c| resto.tiene(*c, fila))
                    .count();
                let alto = (fila..LADO)
                    .take_while(|f| (columna..columna + ancho).all(|c| resto.tiene(c, *f)))
                    .count();
                for f in &mut resto.0[fila..fila + alto] {
                    for c in columna..columna + ancho {
                        *f &= !(1 << c);
                    }
                }
                lista.push([columna, fila, ancho, alto]);
            }
        }
        lista
    }

    /// Rectángulos en píxeles `[x, y, ancho, alto]` de una textura de `tam`.
    pub fn rectangulos(&self, tam: wgpu::Extent3d) -> Vec<[u32; 4]> {
        let mut casillas = self.casillas();
        for n in [2, 4, 8] {
            if casillas.len() <= MAX_RECTANGULOS {
                break;
            }
            casillas = self.gruesa(n).casillas();
        }
        // Bordes exactos: dos casillas vecinas comparten píxel y no se pisan ni dejan hueco.
        #[allow(clippy::cast_possible_truncation)] // como mucho 32
        let borde = |i: usize, n: u32| i as u32 * n / LADO as u32;
        casillas
            .into_iter()
            .map(|[c, f, ancho, alto]| {
                let (x, y) = (borde(c, tam.width), borde(f, tam.height));
                let (x1, y1) = (borde(c + ancho, tam.width), borde(f + alto, tam.height));
                [x, y, x1 - x, y1 - y]
            })
            .filter(|[_, _, w, h]| *w > 0 && *h > 0)
            .collect()
    }
}

/// Lo común de dos rectángulos `[x, y, ancho, alto]`; `None` si no se tocan.
pub fn comun(a: [u32; 4], b: [u32; 4]) -> Option<[u32; 4]> {
    let (x, y) = (a[0].max(b[0]), a[1].max(b[1]));
    let (x1, y1) = (
        (a[0] + a[2]).min(b[0] + b[2]),
        (a[1] + a[3]).min(b[1] + b[3]),
    );
    (x < x1 && y < y1).then(|| [x, y, x1 - x, y1 - y])
}

/// Valor de una máscara con el que su efecto no hace nada.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Neutro {
    /// Negro: máscaras de opacidad.
    Negro,
    /// Gris medio: mapas de dirección.
    Gris,
}

impl Neutro {
    fn pixeles(self) -> &'static [[u8; 4]] {
        match self {
            Self::Negro => &[[0, 0, 0, 0], [0, 0, 0, 255]],
            Self::Gris => &[[127; 4]],
        }
    }

    fn es(self, p: &[u8]) -> bool {
        match self {
            Self::Negro => p[..3] == [0, 0, 0],
            Self::Gris => p.iter().all(|c| c.abs_diff(127) <= 1),
        }
    }
}

/// Casillas de la capa donde la máscara no es neutra, con un margen por el filtrado.
fn de_mascara(t: &Textura, neutro: Neutro) -> Option<Rejilla> {
    let (ancho, alto) = (t.ancho as usize, t.alto as usize);
    if ancho == 0 || t.rgba.len() < ancho * alto * 4 || t.animada() || t.video.is_some() {
        return None;
    }
    let mut r = Rejilla::default();
    let margen = [(ancho / 200).max(2), (alto / 200).max(2)];
    // Si la máscara se repite, lo de un borde asoma por el contrario.
    let alrededor = |v: usize, margen: usize, n: usize| {
        if t.sujetar_uv() || n <= margen {
            [v.saturating_sub(margen), v + margen]
        } else {
            [(v + n - margen) % n, (v + margen) % n]
        }
    };
    for (i, p) in t.rgba[..ancho * alto * 4]
        .as_chunks::<4>()
        .0
        .iter()
        .enumerate()
    {
        if neutro.es(p) {
            continue;
        }
        let (x, y) = (i % ancho, i / ancho);
        // Según el shader, la capa abarca toda la textura de la máscara o solo su imagen.
        for [w, h] in [
            [ancho, alto],
            [t.ancho_imagen as usize, t.alto_imagen as usize],
        ] {
            let casilla = |v: usize, n: usize| (v * LADO / n.max(1)).min(LADO - 1);
            for y in alrededor(y, margen[1], h) {
                for x in alrededor(x, margen[0], w) {
                    r.marcar(casilla(x, w), casilla(y, h));
                }
            }
        }
    }
    Some(r)
}

/// Imagen de ruido (siempre la misma): cualquier cambio o desplazamiento se nota.
fn ruido() -> Vec<u8> {
    let mut x = 0x2545_f491_u32;
    (0..PRUEBA * PRUEBA * 4)
        .map(|_| {
            x ^= x << 13;
            x ^= x >> 17;
            x ^= x << 5;
            x.to_le_bytes()[1]
        })
        .collect()
}

/// Entrada de un pase: ranura, textura, resolución y si se repite.
pub(crate) type Entrada = (usize, wgpu::TextureView, [f32; 4], bool);

/// Si el pase con esas entradas deja igual el ruido (fuera de `salvo`) en distintos momentos, con
/// y sin sonido.
fn no_cambia(
    gpu: &Gpu,
    pase: &Pase,
    entradas: &[Entrada],
    destino: [f32; 2],
    ruido: &[u8],
    salvo: Option<&Rejilla>,
) -> bool {
    let Ok(listo) = EfectosGpu::pase(gpu, pase, entradas, destino, 0) else {
        return false;
    };
    let lienzo = Lienzo::nuevo(gpu, [PRUEBA, PRUEBA]);
    let (silencio, fuerte) = (
        Espectro::default(),
        Espectro {
            izquierda: [1.0; BANDAS],
            derecha: [1.0; BANDAS],
        },
    );
    for (i, segundos) in [0.0, 0.37, 1.13, 2.71, 4.4, 7.9].into_iter().enumerate() {
        let entorno = Entorno {
            segundos,
            dia: segundos / 8.0,
            audio: if i % 2 == 0 { &silencio } else { &fuerte },
            puntero: [0.3, 0.7],
            puntero_anterior: [0.5, 0.5],
        };
        let mut codificador = gpu
            .dispositivo
            .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        listo.preparar(gpu, &entorno);
        listo.dibujar(gpu, &mut codificador, &lienzo.vista, None);
        gpu.cola.submit([codificador.finish()]);
        let Ok(pintado) = lienzo.leer(gpu) else {
            return false;
        };
        let igual = pintado
            .as_chunks::<4>()
            .0
            .iter()
            .zip(ruido.as_chunks::<4>().0)
            .enumerate()
            .all(|(i, (a, b))| {
                let (x, y) = (i % PRUEBA as usize, i / PRUEBA as usize);
                let casilla = |v: usize| v * LADO / PRUEBA as usize;
                salvo.is_some_and(|r| r.tiene(casilla(x), casilla(y)))
                    || a.iter().zip(b.iter()).all(|(a, b)| a.abs_diff(*b) <= 2)
            });
        if !igual {
            return false;
        }
    }
    true
}

/// Casillas que puede cambiar un pase; `None` si hay que pintarlo entero.
pub(crate) fn de_pase(
    gpu: &Gpu,
    pase: &Pase,
    entradas: &[Entrada],
    destino: [f32; 2],
) -> Option<Rejilla> {
    let solo_archivos = pase
        .texturas
        .values()
        .all(|o| matches!(o, Origen::Anterior | Origen::Archivo(_)));
    if !solo_archivos {
        return None;
    }
    let ruido = ruido();
    let base = efectos::textura_destino(gpu, [PRUEBA, PRUEBA]);
    gpu.cola.write_texture(
        base.texture().as_image_copy(),
        &ruido,
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(PRUEBA * 4),
            rows_per_image: None,
        },
        base.texture().size(),
    );
    let mut entradas = entradas.to_vec();
    for e in &mut entradas {
        if matches!(pase.texturas.get(&e.0), Some(Origen::Anterior)) {
            e.1 = base.clone();
        }
    }
    for m in &pase.shader.muestreadores {
        let modo = m.anotacion.as_ref().and_then(|a| a.get("mode")?.as_str());
        let Some(Origen::Archivo(t)) = pase.texturas.get(&m.ranura) else {
            continue;
        };
        if !modo.is_some_and(|m| m.ends_with("mask")) {
            continue;
        }
        for neutro in [Neutro::Negro, Neutro::Gris] {
            let Some(r) = de_mascara(t, neutro).filter(|r| r.parte() <= MAX_PARTE) else {
                continue;
            };
            let inocua = neutro.pixeles().iter().all(|p| {
                let mut con_neutra = entradas.clone();
                for e in con_neutra.iter_mut().filter(|e| e.0 == m.ranura) {
                    e.1 = gpu.subir_rgba(1, 1, p);
                }
                no_cambia(gpu, pase, &con_neutra, destino, &ruido, None)
            });
            if inocua && no_cambia(gpu, pase, &entradas, destino, &ruido, Some(&r)) {
                return Some(r);
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    const TAM: wgpu::Extent3d = wgpu::Extent3d {
        width: 320,
        height: 64,
        depth_or_array_layers: 1,
    };

    #[test]
    fn marcar_uv_deja_margen() {
        let mut r = Rejilla::default();
        r.marcar_uv([0.5, 0.0, 0.5, 0.0]);
        assert_eq!(r.casillas(), vec![[14, 0, 5, 3]]);
        let mut otra = Rejilla::default();
        otra.marcar(14, 2);
        otra.marcar(0, 0);
        assert_eq!(r.comun(&otra).casillas(), vec![[14, 2, 1, 1]]);
    }

    #[test]
    fn los_rectangulos_cubren_lo_marcado() {
        let mut r = Rejilla::default();
        for (c, f) in [(1, 1), (2, 1), (1, 2), (2, 2), (31, 31)] {
            r.marcar(c, f);
        }
        assert_eq!(r.rectangulos(TAM), vec![[10, 2, 20, 4], [310, 62, 10, 2]]);
        assert!((r.parte() - 5.0 / 1024.0).abs() < 1e-6);
    }

    #[test]
    fn muchas_casillas_sueltas_se_agrupan() {
        let mut r = Rejilla::default();
        for f in (0..32).step_by(2) {
            for c in (0..32).step_by(2) {
                r.marcar(c, f);
            }
        }
        assert_eq!(r.rectangulos(TAM), vec![[0, 0, 320, 64]]);
    }

    #[test]
    fn la_mascara_marca_solo_donde_hace_algo() {
        let mut t = Textura {
            ancho: 320,
            alto: 320,
            ancho_imagen: 320,
            alto_imagen: 320,
            rgba: [0, 0, 0, 255].repeat(320 * 320),
            ..Textura::default()
        };
        assert_eq!(de_mascara(&t, Neutro::Negro), Some(Rejilla::default()));
        t.rgba[(165 * 320 + 25) * 4] = 9;
        let r = de_mascara(&t, Neutro::Negro).unwrap();
        assert_eq!(r.casillas(), vec![[2, 16, 1, 1]]);
        // Para un mapa de dirección, el negro sí mueve.
        assert!(de_mascara(&t, Neutro::Gris).unwrap().parte() > 0.99);
    }

    #[test]
    fn lo_comun_de_dos_rectangulos() {
        assert_eq!(comun([0, 0, 10, 10], [5, 8, 10, 10]), Some([5, 8, 5, 2]));
        assert_eq!(comun([0, 0, 10, 10], [10, 0, 5, 5]), None);
    }
}
