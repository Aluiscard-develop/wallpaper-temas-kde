//! Hilo de pintado: tiene la GPU y las escenas, y pinta cada pantalla a sus FPS solo si la escena
//! se mueve y alguien la está mirando. Si nada se mueve, se queda bloqueado esperando órdenes.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::sync::{Arc, mpsc};
use std::time::{Duration, Instant};

use nucleo::estado::Encaje;

use crate::audio::Audio;
use crate::gpu::{EscenaGpu, Gpu, Lienzo};
use crate::raton::Raton;

/// Lo que una pantalla pide: qué escena, a qué tamaño, con qué encaje y a cuántos FPS.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pedido {
    pub pantalla: i32,
    pub carpeta: PathBuf,
    pub archivo: String,
    pub tam: [u32; 2],
    pub encaje: Encaje,
    pub fps: u32,
    /// Esquina superior izquierda de la pantalla en el escritorio (para situar el ratón).
    pub origen: [i32; 2],
}

pub enum Orden {
    Poner {
        id: i64,
        pedido: Pedido,
    },
    Quitar {
        id: i64,
    },
    /// Si alguien (el fondo de Plasma) está recibiendo los cuadros de esa pantalla.
    Mirando {
        id: i64,
        si: bool,
    },
}

/// Un cuadro pintado para el escritorio `id`.
pub struct Cuadro {
    pub id: i64,
    pub rgba: Vec<u8>,
}

struct Activa {
    pedido: Pedido,
    escena: EscenaGpu,
    lienzo: Lienzo,
    inicio: Instant,
    proximo: Instant,
    mirando: bool,
}

impl Activa {
    fn periodo(&self) -> Duration {
        Duration::from_secs_f64(1.0 / f64::from(self.pedido.fps.clamp(1, 240)))
    }

    fn pendiente(&self) -> Option<Instant> {
        (self.mirando && self.escena.animada()).then_some(self.proximo)
    }
}

/// Bucle del hilo. Termina cuando se cierra el canal de órdenes.
pub fn ejecutar(
    ordenes: &mpsc::Receiver<Orden>,
    enviar: &dyn Fn(Cuadro) -> bool,
    assets: &std::path::Path,
    audio: &Arc<Audio>,
    raton: &Arc<Raton>,
) {
    let mut gpu: Option<Gpu> = None;
    let mut activas: BTreeMap<i64, Activa> = BTreeMap::new();
    loop {
        let quiere = activas.values().any(|a| a.mirando && a.escena.usa_audio());
        audio.quiere.store(quiere, Ordering::Relaxed);
        let siguiente = activas.values().filter_map(Activa::pendiente).min();
        let orden = match siguiente {
            None => match ordenes.recv() {
                Ok(o) => Some(o),
                Err(_) => return,
            },
            Some(cuando) => {
                match ordenes.recv_timeout(cuando.saturating_duration_since(Instant::now())) {
                    Ok(o) => Some(o),
                    Err(mpsc::RecvTimeoutError::Timeout) => None,
                    Err(mpsc::RecvTimeoutError::Disconnected) => return,
                }
            }
        };
        match orden {
            Some(Orden::Poner { id, pedido }) => {
                activas.remove(&id);
                match preparar(&mut gpu, &pedido, assets) {
                    Ok((mut escena, lienzo)) => {
                        escena.con_audio(Arc::clone(audio));
                        escena.con_raton(Arc::clone(raton), pedido.origen);
                        let ahora = Instant::now();
                        let mut activa = Activa {
                            pedido,
                            escena,
                            lienzo,
                            inicio: ahora,
                            proximo: ahora,
                            mirando: true,
                        };
                        // El primer cuadro siempre, aunque la escena no se mueva.
                        if let Some(g) = &gpu
                            && let Some(rgba) = pintar(g, &mut activa)
                            && !enviar(Cuadro { id, rgba })
                        {
                            return;
                        }
                        activas.insert(id, activa);
                    }
                    Err(e) => eprintln!(
                        "wallux-render: pantalla {}: {}: {e}",
                        pedido.pantalla,
                        pedido.carpeta.display()
                    ),
                }
            }
            Some(Orden::Quitar { id }) => {
                activas.remove(&id);
            }
            Some(Orden::Mirando { id, si }) => {
                if let Some(a) = activas.get_mut(&id) {
                    a.mirando = si;
                    a.proximo = Instant::now();
                }
            }
            None => {}
        }
        let Some(g) = &gpu else { continue };
        let ahora = Instant::now();
        for (id, a) in &mut activas {
            if a.pendiente().is_some_and(|p| p <= ahora) {
                if let Some(rgba) = pintar(g, a)
                    && !enviar(Cuadro { id: *id, rgba })
                {
                    return;
                }
                a.proximo += a.periodo();
                if a.proximo < ahora {
                    // Atrasado (GPU ocupada o equipo suspendido): no se recuperan cuadros perdidos.
                    a.proximo = ahora + a.periodo();
                }
            }
        }
    }
}

fn pintar(gpu: &Gpu, a: &mut Activa) -> Option<Vec<u8>> {
    let t = a.inicio.elapsed().as_secs_f32();
    if !a
        .escena
        .pintar(gpu, &a.lienzo.vista, a.pedido.tam, a.pedido.encaje, t)
    {
        return None;
    }
    match a.lienzo.leer(gpu) {
        Ok(rgba) => Some(rgba),
        Err(e) => {
            eprintln!("wallux-render: {e}");
            None
        }
    }
}

fn preparar(
    gpu: &mut Option<Gpu>,
    pedido: &Pedido,
    assets: &std::path::Path,
) -> Result<(EscenaGpu, Lienzo), String> {
    let fuente = escena::archivos::Fuente::abrir(&pedido.carpeta, Some(assets))
        .map_err(|e| e.to_string())?;
    let escena = escena::escena::cargar(&fuente, &pedido.archivo).map_err(|e| e.to_string())?;
    if !escena.omitido.is_empty() {
        let lista: Vec<String> = escena
            .omitido
            .iter()
            .map(|(que, n)| format!("{que} ×{n}"))
            .collect();
        eprintln!(
            "wallux-render: pantalla {}: aún no se pinta: {}",
            pedido.pantalla,
            lista.join(", ")
        );
    }
    if gpu.is_none() {
        let nueva = Gpu::nueva().map_err(|e| e.to_string())?;
        eprintln!("wallux-render: GPU {}", nueva.nombre);
        *gpu = Some(nueva);
    }
    let g = gpu.as_ref().ok_or("sin GPU")?;
    let escena = EscenaGpu::subir(g, escena);
    let lienzo = Lienzo::nuevo(g, pedido.tam);
    Ok((escena, lienzo))
}
