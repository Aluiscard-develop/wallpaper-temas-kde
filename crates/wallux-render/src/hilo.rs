//! Hilo de pintado: tiene la GPU y las escenas, y pinta cada pantalla a sus FPS solo si la escena
//! se mueve y alguien la está mirando. Si nada se mueve, se queda bloqueado esperando órdenes.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicI32, Ordering};
use std::sync::{Arc, mpsc};
use std::time::{Duration, Instant};

use nucleo::estado::Encaje;

use crate::audio::Audio;
use crate::dmabuf;
use crate::geometria::Trozo;
use crate::gpu::{EscenaGpu, Gpu, Lienzo};
use crate::raton::Raton;
use crate::salida::{ANILLO, Plano};
use crate::sonido::Sonidos;

/// Lo que una pantalla pide: qué escena, a qué tamaño, con qué encaje y a cuántos FPS.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pedido {
    pub pantalla: i32,
    pub carpeta: PathBuf,
    pub archivo: String,
    pub tam: [u32; 2],
    pub encaje: Encaje,
    pub fps: u32,
    /// Volumen del sonido de la escena, de 0 a 100.
    pub volumen: u32,
    /// Esquina superior izquierda de la pantalla en el escritorio (para situar el ratón).
    pub origen: [i32; 2],
    /// Si el fondo se extiende por varias pantallas, la parte que toca a esta.
    pub trozo: Option<Trozo>,
    /// Ajustes del fondo que cambió la persona (`nucleo::ajustes_fondo`), tal cual el archivo.
    pub propias: String,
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
    /// `PipeWire` negoció el formato de la pantalla: `dmabuf` o memoria compartida.
    Modo {
        id: i64,
        dmabuf: bool,
    },
    /// Hay una imagen del anillo libre para el siguiente cuadro.
    Libre {
        id: i64,
    },
}

/// Lo que el hilo de pintado manda al de `PipeWire` para el escritorio `id`.
pub struct Cuadro {
    pub id: i64,
    pub envio: Envio,
}

pub enum Envio {
    /// Antes del primer cuadro, si la GPU exporta dmabuf: las imágenes del anillo.
    Anillo {
        planos: Vec<Plano>,
        libre: Arc<AtomicI32>,
    },
    /// Un cuadro por memoria compartida.
    Rgba(Vec<u8>),
    /// La imagen `k` del anillo tiene el cuadro nuevo.
    Listo(usize),
    /// Hay cuadro nuevo pero ninguna imagen libre: que `PipeWire` mire si ya devolvieron alguna.
    Pide,
}

/// Imágenes dmabuf de una pantalla.
struct Anillo {
    imagenes: Vec<dmabuf::Imagen>,
    /// Índice de la imagen que `PipeWire` nos deja llenar, o −1.
    libre: Arc<AtomicI32>,
    /// `PipeWire` negoció dmabuf (si no, se sigue por memoria aunque haya anillo).
    activo: bool,
    /// Hay un cuadro en el lienzo que no se pudo entregar por falta de imagen libre.
    atrasado: bool,
}

struct Activa {
    pedido: Pedido,
    escena: EscenaGpu,
    lienzo: Lienzo,
    sonidos: Option<Sonidos>,
    inicio: Instant,
    proximo: Instant,
    mirando: bool,
    anillo: Option<Anillo>,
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
    let mut hilo = Hilo {
        gpu: None,
        dmabuf: None,
        activas: BTreeMap::new(),
        enviar,
        assets,
        audio,
        raton,
    };
    loop {
        let quiere = hilo
            .activas
            .values()
            .any(|a| a.mirando && a.escena.usa_audio());
        audio.quiere.store(quiere, Ordering::Relaxed);
        let siguiente = hilo.activas.values().filter_map(Activa::pendiente).min();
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
        if let Some(orden) = orden
            && !hilo.atender(orden)
        {
            return;
        }
        if !hilo.pintar_pendientes() {
            return;
        }
    }
}

struct Hilo<'a> {
    gpu: Option<Gpu>,
    /// Si la GPU exporta dmabuf (se mira una vez, al abrirla).
    dmabuf: Option<bool>,
    activas: BTreeMap<i64, Activa>,
    enviar: &'a dyn Fn(Cuadro) -> bool,
    assets: &'a std::path::Path,
    audio: &'a Arc<Audio>,
    raton: &'a Arc<Raton>,
}

impl Hilo<'_> {
    /// Atiende una orden. `false` si el otro hilo ya no escucha.
    fn atender(&mut self, orden: Orden) -> bool {
        match orden {
            Orden::Poner { id, pedido } => return self.poner(id, pedido),
            Orden::Quitar { id } => {
                self.activas.remove(&id);
            }
            Orden::Mirando { id, si } => {
                if let Some(a) = self.activas.get_mut(&id) {
                    a.mirando = si;
                    if let Some(s) = &a.sonidos {
                        s.pausar(!si);
                    }
                    a.proximo = Instant::now();
                }
            }
            Orden::Modo { id, dmabuf } => {
                if let (Some(g), Some(a)) = (&self.gpu, self.activas.get_mut(&id))
                    && let Some(anillo) = &mut a.anillo
                {
                    anillo.activo = dmabuf;
                    eprintln!(
                        "wallux-render: pantalla {}: cuadros por {}",
                        a.pedido.pantalla,
                        if dmabuf {
                            "dmabuf"
                        } else {
                            "memoria compartida"
                        }
                    );
                    // El lienzo tiene el último cuadro: se vuelve a entregar por el camino nuevo.
                    anillo.atrasado = dmabuf;
                    if !dmabuf && let Some(envio) = entregar(g, a) {
                        return (self.enviar)(Cuadro { id, envio });
                    }
                }
            }
            Orden::Libre { id } => {
                if let (Some(g), Some(a)) = (&self.gpu, self.activas.get_mut(&id))
                    && a.anillo.as_ref().is_some_and(|x| x.activo && x.atrasado)
                    && let Some(envio) = entregar(g, a)
                {
                    return (self.enviar)(Cuadro { id, envio });
                }
            }
        }
        true
    }

    fn poner(&mut self, id: i64, pedido: Pedido) -> bool {
        self.activas.remove(&id);
        let (mut escena, lienzo, sonidos) = match preparar(&mut self.gpu, &pedido, self.assets) {
            Ok(x) => x,
            Err(e) => {
                eprintln!(
                    "wallux-render: pantalla {}: {}: {e}",
                    pedido.pantalla,
                    pedido.carpeta.display()
                );
                return true;
            }
        };
        let Some(g) = &self.gpu else { return true };
        escena.con_audio(Arc::clone(self.audio));
        let mut origen = pedido.origen;
        if let Some(trozo) = pedido.trozo {
            escena.con_trozo(trozo);
            for (o, d) in origen.iter_mut().zip(trozo.desfase) {
                *o -= i32::try_from(d).unwrap_or(0);
            }
        }
        escena.con_raton(Arc::clone(self.raton), origen);
        let usar_dmabuf = *self.dmabuf.get_or_insert_with(|| {
            let si =
                std::env::var("WALLUX_DMABUF").map_or(true, |v| v != "0") && dmabuf::disponible(g);
            eprintln!(
                "wallux-render: dmabuf {}",
                if si { "disponible" } else { "no disponible" }
            );
            si
        });
        let anillo = if usar_dmabuf {
            match crear_anillo(g, pedido.tam) {
                Ok(a) => Some(a),
                Err(e) => {
                    eprintln!("wallux-render: sin dmabuf: {e}");
                    None
                }
            }
        } else {
            None
        };
        if let Some(a) = &anillo {
            let planos = a
                .imagenes
                .iter()
                .filter_map(|i| {
                    Some(Plano {
                        fd: i.fd.try_clone().ok()?,
                        stride: i.stride,
                        offset: i.offset,
                        modificador: i.modificador,
                        tam: i.tam,
                    })
                })
                .collect::<Vec<_>>();
            if planos.len() == a.imagenes.len()
                && !(self.enviar)(Cuadro {
                    id,
                    envio: Envio::Anillo {
                        planos,
                        libre: Arc::clone(&a.libre),
                    },
                })
            {
                return false;
            }
        }
        let ahora = Instant::now();
        // Las partes de un mismo fondo extendido llevan el mismo reloj, para que casen.
        let inicio = self
            .activas
            .values()
            .find(|a| {
                a.pedido.trozo.is_some()
                    && pedido.trozo.is_some()
                    && a.pedido.carpeta == pedido.carpeta
            })
            .map_or(ahora, |a| a.inicio);
        let mut activa = Activa {
            pedido,
            escena,
            lienzo,
            sonidos,
            inicio,
            proximo: ahora,
            mirando: true,
            anillo,
        };
        // El primer cuadro siempre, aunque la escena no se mueva.
        if let Some(envio) = pintar(g, &mut activa)
            && !(self.enviar)(Cuadro { id, envio })
        {
            return false;
        }
        self.activas.insert(id, activa);
        true
    }

    /// Pinta las pantallas a las que les toca. `false` si el otro hilo ya no escucha.
    fn pintar_pendientes(&mut self) -> bool {
        let Some(g) = &self.gpu else { return true };
        let ahora = Instant::now();
        for (id, a) in &mut self.activas {
            if a.pendiente().is_some_and(|p| p <= ahora) {
                if let Some(envio) = pintar(g, a)
                    && !(self.enviar)(Cuadro { id: *id, envio })
                {
                    return false;
                }
                a.proximo += a.periodo();
                if a.proximo < ahora {
                    // Atrasado (GPU ocupada o equipo suspendido): no se recuperan cuadros perdidos.
                    a.proximo = ahora + a.periodo();
                }
            }
        }
        true
    }
}

fn crear_anillo(gpu: &Gpu, tam: [u32; 2]) -> Result<Anillo, String> {
    let imagenes = (0..ANILLO)
        .map(|_| dmabuf::crear(gpu, tam))
        .collect::<Result<Vec<_>, _>>()?;
    if imagenes
        .iter()
        .any(|i| i.modificador != imagenes[0].modificador || i.stride != imagenes[0].stride)
    {
        return Err("las imágenes del anillo no son iguales".into());
    }
    Ok(Anillo {
        imagenes,
        libre: Arc::new(AtomicI32::new(-1)),
        activo: false,
        atrasado: false,
    })
}

fn pintar(gpu: &Gpu, a: &mut Activa) -> Option<Envio> {
    let t = a.inicio.elapsed().as_secs_f32();
    let pintado = a
        .escena
        .pintar(gpu, &a.lienzo.vista, a.pedido.tam, a.pedido.encaje, t);
    for (nombre, suena) in a.escena.sonidos_pedidos() {
        if let Some(s) = &mut a.sonidos {
            s.pedir(&nombre, suena);
        }
    }
    if !pintado {
        return None;
    }
    entregar(gpu, a)
}

/// Saca el cuadro del lienzo: a una imagen libre del anillo (dmabuf) o a la CPU (memoria).
fn entregar(gpu: &Gpu, a: &mut Activa) -> Option<Envio> {
    if let Some(anillo) = &mut a.anillo
        && anillo.activo
    {
        let k = anillo.libre.swap(-1, Ordering::AcqRel);
        let Some(imagen) = usize::try_from(k).ok().and_then(|k| anillo.imagenes.get(k)) else {
            anillo.atrasado = true;
            return Some(Envio::Pide);
        };
        anillo.atrasado = false;
        dmabuf::copiar(gpu, &a.lienzo.textura, imagen);
        return usize::try_from(k).ok().map(Envio::Listo);
    }
    match a.lienzo.leer(gpu) {
        Ok(rgba) => Some(Envio::Rgba(rgba)),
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
) -> Result<(EscenaGpu, Lienzo, Option<Sonidos>), String> {
    let propias = serde_json::from_str::<serde_json::Value>(&pedido.propias)
        .ok()
        .and_then(|v| v.as_object().cloned())
        .unwrap_or_default();
    let fuente = escena::archivos::Fuente::abrir(&pedido.carpeta, Some(assets))
        .map_err(|e| e.to_string())?
        .con_propiedades(propias);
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
    #[allow(clippy::cast_precision_loss)] // de 0 a 100
    let volumen = pedido.volumen as f32 / 100.0;
    let sonidos = Sonidos::nuevos(&fuente, &escena.sonidos, volumen);
    let escena = EscenaGpu::subir_a(g, escena, pedido.fps);
    // Termina las subidas ya: así wgpu suelta sus copias intermedias y la escena anterior.
    g.cola.submit([]);
    let _ = g.dispositivo.poll(wgpu::PollType::wait_indefinitely());
    let lienzo = Lienzo::nuevo(g, pedido.tam);
    Ok((escena, lienzo, sonidos))
}
