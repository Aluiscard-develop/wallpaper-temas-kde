//! El proceso residente: espera al próximo cambio o a un mensaje del socket, lo que llegue antes.
//!
//! Un hilo acepta conexiones y pasa cada petición al hilo principal, que es el único que toca el
//! servicio. Sin runtime async: dos hilos dormidos casi todo el tiempo.

use std::io::{BufRead, BufReader, Write};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::time::{Duration, SystemTime};

use kde::Shell;
use nucleo::protocolo::{Mensaje, Respuesta};
use nucleo::{Error, Resultado};

use crate::{Servicio, segundos_monotonos};

/// Cada cuánto se mira si `appletsrc` cambió (solo un `stat`).
const VIGILANCIA_S: u64 = 5;

type Pedido = (Mensaje, Sender<Respuesta>);

/// Crea el socket; falla si ya hay otro rotador escuchando.
pub fn abrir_socket(ruta: &Path) -> Resultado<UnixListener> {
    if UnixStream::connect(ruta).is_ok() {
        return Err(Error::usuario(format!(
            "ya hay un rotador en marcha ({})",
            ruta.display()
        )));
    }
    let _ = std::fs::remove_file(ruta);
    if let Some(carpeta) = ruta.parent() {
        std::fs::create_dir_all(carpeta).map_err(|e| Error::io(carpeta, &e))?;
    }
    let escucha = UnixListener::bind(ruta).map_err(|e| Error::io(ruta, &e))?;
    std::fs::set_permissions(ruta, std::fs::Permissions::from_mode(0o600))
        .map_err(|e| Error::io(ruta, &e))?;
    Ok(escucha)
}

fn atender_conexion(flujo: UnixStream, pedidos: &Sender<Pedido>) {
    let _ = flujo.set_read_timeout(Some(Duration::from_secs(30)));
    let Ok(mut escritura) = flujo.try_clone() else {
        return;
    };
    for linea in BufReader::new(flujo).lines() {
        let Ok(linea) = linea else {
            return;
        };
        if linea.trim().is_empty() {
            continue;
        }
        let respuesta = match serde_json::from_str::<Mensaje>(&linea) {
            Ok(mensaje) => {
                let (responder, recibir) = mpsc::channel();
                if pedidos.send((mensaje, responder)).is_err() {
                    return;
                }
                match recibir.recv() {
                    Ok(r) => r,
                    Err(_) => return,
                }
            }
            Err(e) => Respuesta::desde(0, Err(Error::usuario(format!("mensaje no válido: {e}")))),
        };
        let Ok(mut texto) = serde_json::to_string(&respuesta) else {
            return;
        };
        texto.push('\n');
        if escritura.write_all(texto.as_bytes()).is_err() {
            return;
        }
    }
}

fn escuchar(escucha: &UnixListener, pedidos: &Sender<Pedido>) {
    for flujo in escucha.incoming().flatten() {
        atender_conexion(flujo, pedidos);
    }
}

fn modificado(ruta: &PathBuf) -> Option<SystemTime> {
    std::fs::metadata(ruta).and_then(|m| m.modified()).ok()
}

/// Bucle principal. No vuelve salvo error al arrancar.
pub fn ejecutar<S: Shell>(mut servicio: Servicio<S>, escucha: UnixListener) -> Resultado<()> {
    let (enviar, pedidos): (Sender<Pedido>, Receiver<Pedido>) = mpsc::channel();
    std::thread::Builder::new()
        .name("socket".into())
        .stack_size(64 * 1024)
        .spawn(move || escuchar(&escucha, &enviar))
        .map_err(|e| Error::sistema(format!("no se pudo crear el hilo del socket: {e}")))?;

    if let Err(e) = servicio.reanudar(segundos_monotonos()) {
        eprintln!("no se pudo retomar la playlist: {e}");
    }
    for aviso in servicio.tomar_avisos() {
        eprintln!("aviso: {aviso}");
    }
    let appletsrc = servicio.rutas().appletsrc();
    let mut visto = modificado(&appletsrc);
    let _ = servicio.comprobar_externo();

    loop {
        let ahora = segundos_monotonos();
        let espera = servicio.espera(ahora).unwrap_or(u64::MAX).min(VIGILANCIA_S);
        match pedidos.recv_timeout(Duration::from_secs(espera.max(1))) {
            Ok((mensaje, responder)) => {
                let resultado = servicio.atender(mensaje.peticion, segundos_monotonos());
                let _ = responder.send(Respuesta::desde(mensaje.id, resultado));
                for aviso in servicio.tomar_avisos() {
                    eprintln!("aviso: {aviso}");
                }
                visto = modificado(&appletsrc);
            }
            Err(RecvTimeoutError::Timeout) => {
                if let Err(e) = servicio.tick(segundos_monotonos()) {
                    eprintln!("no se pudo cambiar el fondo (se reintenta en 1 min): {e}");
                }
                let ahora_mod = modificado(&appletsrc);
                if ahora_mod != visto {
                    visto = ahora_mod;
                    if let Err(e) = servicio.comprobar_externo() {
                        eprintln!("no se pudo leer el fondo actual: {e}");
                    }
                }
            }
            Err(RecvTimeoutError::Disconnected) => {
                return Err(Error::sistema("el hilo del socket terminó"));
            }
        }
    }
}
