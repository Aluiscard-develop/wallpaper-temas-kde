//! Miniaturas de las vistas previas: primer fotograma, recortado a un cuadrado (ventana) o a una
//! tarjeta inclinada (selector) y guardado en caché como PNG para no decodificar gifs grandes en
//! cada arranque.

use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use image::imageops::FilterType;
use image::{ImageFormat, RgbaImage};

pub const LADO: u32 = 192;

/// Desplazamiento horizontal del borde de arriba respecto al de abajo, en fracción del alto. El
/// selector (`selector.slint`) usa el mismo valor para colocar las tarjetas.
pub const INCLINACION: f32 = 0.2;
/// Tarjeta lateral del selector (proporción fija: ver `ancho-chico` y `alto-chico`).
pub const CHICA: (u32, u32) = (206, 416);
/// Tarjeta central del selector (16:9).
pub const GRANDE: (u32, u32) = (860, 484);

/// Tarjeta 16:9 sin recortar en forma: profundidad, abanico, rueda y pila.
pub const PLANA: (u32, u32) = (384, 216);

/// Forma de las tarjetas de cada modo del selector; cada una con su caché.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Forma {
    /// Cuadrada (`LADO`), la de la ventana y la rejilla.
    Cuadrada,
    /// Paralelogramo inclinado (`CHICA`), el carrusel.
    Inclinada,
    /// 16:9 (`PLANA`).
    Plana,
    /// Hexágono con una punta arriba (`LADO`), el panal.
    Hexagono,
}

impl Forma {
    /// Carpeta de la caché de esta forma, aparte para que la limpieza de una no borre otra.
    pub fn cache(self, cache: &Path) -> PathBuf {
        match self {
            Forma::Cuadrada => cache.to_path_buf(),
            Forma::Inclinada => cache_inclinadas(cache),
            Forma::Plana => cache.join("planas"),
            Forma::Hexagono => cache.join("hexagonos"),
        }
    }

    fn hacer(self, imagen: &image::DynamicImage) -> RgbaImage {
        match self {
            Forma::Cuadrada => imagen
                .resize_to_fill(LADO, LADO, FilterType::Triangle)
                .to_rgba8(),
            Forma::Inclinada => inclinar(imagen, CHICA),
            Forma::Plana => imagen
                .resize_to_fill(PLANA.0, PLANA.1, FilterType::Triangle)
                .to_rgba8(),
            Forma::Hexagono => {
                let mut salida = imagen
                    .resize_to_fill(LADO, LADO, FilterType::Triangle)
                    .to_rgba8();
                recortar_hexagono(&mut salida);
                salida
            }
        }
    }
}

/// Recorta la imagen al tamaño pedido y deja transparente lo que queda fuera del paralelogramo
/// inclinado hacia la derecha, con el borde suavizado.
pub fn inclinar(imagen: &image::DynamicImage, (ancho, alto): (u32, u32)) -> RgbaImage {
    let mut salida = imagen
        .resize_to_fill(ancho, alto, FilterType::Triangle)
        .to_rgba8();
    recortar_inclinada(&mut salida);
    salida
}

/// Deja transparente lo que queda fuera del paralelogramo inclinado (también para los cuadros de
/// la vista previa animada).
pub fn recortar_inclinada(salida: &mut RgbaImage) {
    #[allow(clippy::cast_precision_loss)] // tamaños de unos cientos de píxeles
    let (w, h) = (salida.width() as f32, salida.height() as f32);
    let desplazamiento = INCLINACION * h;
    for (x, y, pixel) in salida.enumerate_pixels_mut() {
        #[allow(clippy::cast_precision_loss)]
        let (cx, cy) = (x as f32 + 0.5, y as f32 + 0.5);
        let izquierda = desplazamiento * (1.0 - cy / h);
        let derecha = w - desplazamiento * cy / h;
        let cobertura =
            (cx - izquierda + 0.5).clamp(0.0, 1.0) * (derecha - cx + 0.5).clamp(0.0, 1.0);
        if cobertura < 1.0 {
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // 0..=255
            let alfa = (f32::from(pixel[3]) * cobertura).round() as u8;
            pixel[3] = alfa;
        }
    }
}

/// Deja transparente lo que queda fuera del hexágono con una punta arriba que cabe en la imagen
/// (de alto completo y ancho √3/2 del alto), con el borde suavizado.
pub fn recortar_hexagono(salida: &mut RgbaImage) {
    #[allow(clippy::cast_precision_loss)]
    let (w, h) = (salida.width() as f32, salida.height() as f32);
    let r = (h / 2.0).min(w / 3f32.sqrt());
    let medio = 3f32.sqrt() / 2.0;
    for (x, y, pixel) in salida.enumerate_pixels_mut() {
        #[allow(clippy::cast_precision_loss)]
        let (dx, dy) = (
            (x as f32 + 0.5 - w / 2.0).abs(),
            (y as f32 + 0.5 - h / 2.0).abs(),
        );
        // Distancia con signo al borde más cercano (positiva dentro).
        let lado = r * medio - dx;
        let inclinado = (r - dx / 3f32.sqrt() - dy) * medio;
        let cobertura = (lado.min(inclinado) + 0.5).clamp(0.0, 1.0);
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // 0..=255
        let alfa = (f32::from(pixel[3]) * cobertura).round() as u8;
        pixel[3] = alfa;
    }
}

fn ruta_en_cache(cache: &Path, id: &str, vista_previa: &Path) -> PathBuf {
    let marca = std::fs::metadata(vista_previa)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_secs());
    cache.join(format!("{id}-{marca}.png"))
}

/// La miniatura si ya está en caché (no genera nada).
pub fn en_cache(cache: &Path, id: &str, vista_previa: &Path) -> Option<RgbaImage> {
    image::open(ruta_en_cache(cache, id, vista_previa))
        .ok()
        .map(|i| i.to_rgba8())
}

/// Carpeta de la caché de tarjetas inclinadas, aparte para que la limpieza de una no borre la otra.
pub fn cache_inclinadas(cache: &Path) -> PathBuf {
    cache.join("inclinadas")
}

/// Devuelve la miniatura de un fondo, de la caché o generándola. `None` si no hay imagen usable.
pub fn miniatura(cache: &Path, id: &str, vista_previa: &Path) -> Option<RgbaImage> {
    con_forma(cache, Forma::Cuadrada, id, vista_previa)
}

/// Tarjeta del selector en la forma pedida, de su caché (`Forma::cache`) o generándola.
pub fn con_forma(cache: &Path, forma: Forma, id: &str, vista_previa: &Path) -> Option<RgbaImage> {
    generar(&forma.cache(cache), id, vista_previa, |i| forma.hacer(i))
}

fn generar(
    cache: &Path,
    id: &str,
    vista_previa: &Path,
    forma: impl FnOnce(&image::DynamicImage) -> RgbaImage,
) -> Option<RgbaImage> {
    let guardada = ruta_en_cache(cache, id, vista_previa);
    if let Ok(imagen) = image::open(&guardada) {
        return Some(imagen.to_rgba8());
    }
    // `image::open` da el primer fotograma de un gif.
    let original = image::open(vista_previa).ok()?;
    let reducida = forma(&original);
    if std::fs::create_dir_all(cache).is_ok() {
        // Se borran las miniaturas viejas del mismo fondo antes de guardar la nueva.
        if let Ok(entradas) = std::fs::read_dir(cache) {
            let prefijo = format!("{id}-");
            for e in entradas.flatten() {
                if e.file_name().to_string_lossy().starts_with(&prefijo) {
                    let _ = std::fs::remove_file(e.path());
                }
            }
        }
        let _ = reducida.save_with_format(&guardada, ImageFormat::Png);
    }
    Some(reducida)
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn genera_y_reutiliza_la_cache() {
        let dir = std::env::temp_dir().join(format!("wallux-mini-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let previa = dir.join("p.png");
        RgbaImage::from_pixel(400, 200, image::Rgba([200, 10, 10, 255]))
            .save(&previa)
            .unwrap();
        let cache = dir.join("cache");
        let a = miniatura(&cache, "7", &previa).unwrap();
        assert_eq!(a.dimensions(), (LADO, LADO));
        assert_eq!(std::fs::read_dir(&cache).unwrap().count(), 1);
        let b = miniatura(&cache, "7", &previa).unwrap();
        assert_eq!(a, b);
        assert!(miniatura(&cache, "8", &dir.join("no.png")).is_none());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn la_tarjeta_inclinada_deja_las_esquinas_transparentes() {
        let original = image::DynamicImage::ImageRgba8(RgbaImage::from_pixel(
            100,
            100,
            image::Rgba([0, 0, 255, 255]),
        ));
        let t = inclinar(&original, (100, 50));
        let alfa = |x, y| t.get_pixel(x, y)[3];
        assert_eq!(t.dimensions(), (100, 50));
        assert_eq!(alfa(0, 0), 0, "arriba a la izquierda queda fuera");
        assert_eq!(alfa(99, 49), 0, "abajo a la derecha queda fuera");
        assert_eq!(alfa(50, 25), 255);
        assert!(alfa(99, 0) > 200, "arriba a la derecha queda dentro");
        assert!(alfa(0, 49) > 200, "abajo a la izquierda queda dentro");
        // El borde izquierdo a media altura está en x = 0.2 * 50 / 2 = 5.
        assert_eq!(alfa(3, 25), 0);
        assert_eq!(alfa(7, 25), 255);
    }

    #[test]
    fn el_hexagono_deja_las_esquinas_transparentes() {
        let original = image::DynamicImage::ImageRgba8(RgbaImage::from_pixel(
            50,
            50,
            image::Rgba([0, 255, 0, 255]),
        ));
        let t = Forma::Hexagono.hacer(&original);
        let alfa = |x, y| t.get_pixel(x, y)[3];
        assert_eq!(t.dimensions(), (LADO, LADO));
        let c = LADO / 2;
        assert_eq!(alfa(c, c), 255);
        assert!(alfa(c, 1) > 0, "la punta de arriba queda dentro");
        assert_eq!(alfa(2, 2), 0, "las esquinas quedan fuera");
        assert_eq!(alfa(LADO - 3, LADO - 3), 0);
        assert_eq!(alfa(4, c), 0, "los lados quedan un poco hacia dentro");
        assert_eq!(Forma::Plana.hacer(&original).dimensions(), PLANA);
    }
}
