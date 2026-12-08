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

/// Recorta la imagen al tamaño pedido y deja transparente lo que queda fuera del paralelogramo
/// inclinado hacia la derecha, con el borde suavizado.
pub fn inclinar(imagen: &image::DynamicImage, (ancho, alto): (u32, u32)) -> RgbaImage {
    let mut salida = imagen
        .resize_to_fill(ancho, alto, FilterType::Triangle)
        .to_rgba8();
    #[allow(clippy::cast_precision_loss)] // tamaños de unos cientos de píxeles
    let (w, h) = (ancho as f32, alto as f32);
    let desplazamiento = INCLINACION * h;
    for (x, y, pixel) in salida.enumerate_pixels_mut() {
        #[allow(clippy::cast_precision_loss)]
        let (cx, cy) = (x as f32 + 0.5, y as f32 + 0.5);
        let izquierda = desplazamiento * (1.0 - cy / h);
        let derecha = w - desplazamiento * cy / h;
        let cobertura =
            (cx - izquierda + 0.5).clamp(0.0, 1.0) * (derecha - cx + 0.5).clamp(0.0, 1.0);
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // 0..=255
        let alfa = (f32::from(pixel[3]) * cobertura).round() as u8;
        pixel[3] = alfa;
    }
    salida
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
    generar(cache, id, vista_previa, |i| {
        i.resize_to_fill(LADO, LADO, FilterType::Triangle)
            .to_rgba8()
    })
}

/// Tarjeta lateral inclinada del selector, de la caché (`cache_inclinadas`) o generándola.
pub fn inclinada(cache: &Path, id: &str, vista_previa: &Path) -> Option<RgbaImage> {
    generar(&cache_inclinadas(cache), id, vista_previa, |i| {
        inclinar(i, CHICA)
    })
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
        let dir = std::env::temp_dir().join(format!("wegestor-mini-{}", std::process::id()));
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
}
