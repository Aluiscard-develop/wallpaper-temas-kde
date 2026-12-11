//! Núcleo del gestor: todo lo que no habla con el escritorio.
//!
//! Lee los archivos de Wallpaper Engine (solo lectura), filtra la biblioteca, decide el orden de
//! reproducción y guarda las playlists propias. Sin procesos, sin D-Bus, sin red.

pub mod agregar;
pub mod ajustes_fondo;
pub mod desinstalar;
pub mod error;
pub mod estado;
pub mod filtro;
pub mod propias;
pub mod protocolo;
pub mod reproductor;
pub mod rutas;
pub mod selector;
pub mod steam;
pub mod tema;
pub mod we;

pub use error::{Error, Resultado};

/// Escribe un archivo de forma atómica: temporal en la misma carpeta y renombrar.
pub fn escribir_atomico(ruta: &std::path::Path, contenido: &[u8]) -> Resultado<()> {
    let carpeta = ruta
        .parent()
        .ok_or_else(|| Error::sistema(format!("ruta sin carpeta: {}", ruta.display())))?;
    std::fs::create_dir_all(carpeta).map_err(|e| Error::io(carpeta, &e))?;
    let nombre = ruta
        .file_name()
        .map_or_else(Default::default, |n| n.to_string_lossy());
    let temporal = carpeta.join(format!(".{nombre}.tmp"));
    std::fs::write(&temporal, contenido).map_err(|e| Error::io(&temporal, &e))?;
    std::fs::rename(&temporal, ruta).map_err(|e| Error::io(ruta, &e))
}
