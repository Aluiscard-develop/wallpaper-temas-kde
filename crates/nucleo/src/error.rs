use std::fmt;
use std::path::Path;

/// Un error de configuración del usuario y un fallo del sistema no se cuentan igual:
/// el primero dice qué hacer, el segundo qué falló.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    Usuario(String),
    Sistema(String),
}

pub type Resultado<T> = Result<T, Error>;

impl Error {
    pub fn usuario(texto: impl Into<String>) -> Self {
        Self::Usuario(texto.into())
    }

    pub fn sistema(texto: impl Into<String>) -> Self {
        Self::Sistema(texto.into())
    }

    pub fn io(ruta: &Path, error: &std::io::Error) -> Self {
        Self::Sistema(format!("{}: {error}", ruta.display()))
    }

    pub fn texto(&self) -> &str {
        match self {
            Self::Usuario(t) | Self::Sistema(t) => t,
        }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.texto())
    }
}

impl std::error::Error for Error {}
