//! Lectura de fondos de escena de Wallpaper Engine (solo lectura, sin GPU ni procesos).
//!
//! - [`pkg`]: el contenedor `scene.pkg` (`PKGV`).
//! - [`tex`]: texturas `.tex` (`TEXV`/`TEXI`/`TEXB`) a RGBA.
//! - [`archivos`]: busca cada archivo en el paquete, en la carpeta del fondo o en `assets/` de WE.
//! - [`escena`]: `scene.json` → lista de capas listas para pintar.
//!
//! El formato se reimplementa a partir de su descripción pública; no se copia código de otros
//! proyectos (ver `doc/adr/0003-renderizador-propio.md`).

pub mod animacion;
pub mod archivos;
pub mod efecto;
pub mod escena;
pub mod guion;
pub use glam;
mod lector;
pub mod marioneta;
pub mod modelo;
pub mod particulas;
pub mod pkg;
pub mod preproceso;
pub mod shader;
pub mod tex;
pub mod texto;
mod tipado;
pub mod valores;

use std::fmt;

#[derive(Debug)]
pub enum Error {
    /// El archivo no sigue el formato esperado.
    Formato(String),
    /// Falta un archivo que la escena necesita.
    Falta(String),
    Io(std::io::Error),
}

impl Error {
    pub(crate) fn formato(texto: impl Into<String>) -> Self {
        Self::Formato(texto.into())
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Formato(t) => write!(f, "formato no válido: {t}"),
            Self::Falta(t) => write!(f, "no se encuentra {t}"),
            Self::Io(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for Error {}

impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Self {
        Self::Io(e)
    }
}

pub type Resultado<T> = std::result::Result<T, Error>;
