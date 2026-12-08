//! Cliente del socket del rotador.

use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::time::Duration;

use nucleo::protocolo::{EstadoRotador, Mensaje, Peticion, Respuesta};
use nucleo::{Error, Resultado};

/// `Ok(None)` si el rotador no está en marcha.
pub fn pedir(socket: &Path, peticion: Peticion) -> Resultado<Option<EstadoRotador>> {
    let mut flujo = match UnixStream::connect(socket) {
        Ok(f) => f,
        Err(e)
            if matches!(
                e.kind(),
                std::io::ErrorKind::NotFound | std::io::ErrorKind::ConnectionRefused
            ) =>
        {
            return Ok(None);
        }
        Err(e) => return Err(Error::io(socket, &e)),
    };
    let tiempo = Some(Duration::from_secs(30));
    flujo
        .set_read_timeout(tiempo)
        .map_err(|e| Error::io(socket, &e))?;
    flujo
        .set_write_timeout(tiempo)
        .map_err(|e| Error::io(socket, &e))?;
    let mut linea = serde_json::to_string(&Mensaje { id: 1, peticion })
        .map_err(|e| Error::sistema(e.to_string()))?;
    linea.push('\n');
    flujo
        .write_all(linea.as_bytes())
        .map_err(|e| Error::io(socket, &e))?;
    let mut respuesta = String::new();
    BufReader::new(flujo)
        .read_line(&mut respuesta)
        .map_err(|e| Error::sistema(format!("el rotador no respondió: {e}")))?;
    let respuesta: Respuesta = serde_json::from_str(&respuesta)
        .map_err(|e| Error::sistema(format!("respuesta del rotador no válida: {e}")))?;
    respuesta.resultado().map(Some)
}
