//! Miniaturas de las vistas previas: primer fotograma, recortado a un cuadrado y guardado en caché
//! como PNG para no decodificar gifs grandes en cada arranque.

use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use image::imageops::FilterType;
use image::{ImageFormat, RgbaImage};

pub const LADO: u32 = 192;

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

/// Devuelve la miniatura de un fondo, de la caché o generándola. `None` si no hay imagen usable.
pub fn miniatura(cache: &Path, id: &str, vista_previa: &Path) -> Option<RgbaImage> {
    let guardada = ruta_en_cache(cache, id, vista_previa);
    if let Ok(imagen) = image::open(&guardada) {
        return Some(imagen.to_rgba8());
    }
    // `image::open` da el primer fotograma de un gif.
    let original = image::open(vista_previa).ok()?;
    let reducida = original
        .resize_to_fill(LADO, LADO, FilterType::Triangle)
        .to_rgba8();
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
}
