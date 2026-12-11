//! Envío de cuadros a Plasma por `PipeWire`: un nodo `Video/Source` por pantalla. El plugin
//! puente (`PipeWireSourceItem` de `KPipeWire`) lo muestra.
//!
//! El flujo es «driver»: `PipeWire` no pide cuadros, se le dan con [`Salida::enviar`],
//! [`Salida::listo`] o [`Salida::refrescar`]. Así una escena quieta no gasta nada entre cuadros.
//!
//! Dos caminos:
//! - **dmabuf** (si la GPU exporta y el fondo lo acepta): los búferes son las imágenes del anillo
//!   de la pantalla ([`crate::dmabuf`]); el hilo de pintado copia a la que le dejamos libre y
//!   aquí solo se pasa el búfer. Cero copias por la CPU.
//! - **memoria compartida**: el cuadro llega en RGBA y se copia al búfer. Es la vuelta segura:
//!   se ofrecen los dos formatos y `PipeWire` elige el que el fondo entienda.

// Los búferes del anillo se manejan crudos (`pw_buffer`, `spa_data`, memfd): pipewire-rs no
// tiene envoltorio seguro para búferes propios (`ALLOC_BUFFERS`).
#![allow(unsafe_code)]

use std::cell::RefCell;
use std::os::fd::{AsRawFd as _, FromRawFd as _, OwnedFd};
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicI32, Ordering};

use pipewire as pw;
use pw::spa;
use spa::pod::{ChoiceValue, Object, Pod, Property, PropertyFlags, Value};
use spa::utils::{Choice, ChoiceEnum, ChoiceFlags};

/// Búferes del anillo dmabuf de cada pantalla.
pub const ANILLO: usize = 3;

/// Un dmabuf del anillo tal como se le da a `PipeWire`.
#[derive(Debug)]
pub struct Plano {
    pub fd: OwnedFd,
    pub stride: u32,
    pub offset: u32,
    /// Disposición en memoria (`DRM_FORMAT_MOD_…`).
    pub modificador: u64,
    pub tam: u32,
}

/// Lo que la salida le cuenta al hilo de pintado.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Aviso {
    /// Se negoció el formato: `true` si va por dmabuf.
    Modo(bool),
    /// Hay una imagen del anillo libre (su índice está en el `libre` compartido).
    Libre,
}

/// Un búfer que `PipeWire` nos dio para llenar.
struct Bufer {
    pw: *mut pw::sys::pw_buffer,
    /// Imagen del anillo (modo dmabuf).
    indice: usize,
    /// Memoria compartida propia (modo memoria con `ALLOC_BUFFERS`): puntero y tamaño mapeados.
    mapa: Option<(*mut libc::c_void, usize, OwnedFd)>,
}

struct Estado {
    tam: [u32; 2],
    rgba: Vec<u8>,
    planos: Vec<Plano>,
    libre: Arc<AtomicI32>,
    dmabuf: bool,
    bufers: Vec<Bufer>,
    /// Búfer que tenemos sacado y cuya imagen le dejamos al hilo de pintado.
    en_mano: Option<*mut pw::sys::pw_buffer>,
    /// Imagen que el hilo de pintado ya llenó y falta entregar.
    listo: Option<usize>,
    avisar: Box<dyn Fn(Aviso)>,
}

pub struct Salida {
    flujo: pw::stream::StreamRc,
    _escucha: pw::stream::StreamListener<()>,
    estado: Rc<RefCell<Estado>>,
}

fn serializar(valor: &Value) -> Result<Vec<u8>, pw::Error> {
    Ok(
        spa::pod::serialize::PodSerializer::serialize(std::io::Cursor::new(Vec::new()), valor)
            .map_err(|_| pw::Error::CreationFailed)?
            .0
            .into_inner(),
    )
}

fn formato(tam: [u32; 2]) -> Result<Vec<u8>, pw::Error> {
    use spa::param::format::{FormatProperties, MediaSubtype, MediaType};
    use spa::param::video::VideoFormat;
    let objeto = spa::pod::object!(
        spa::utils::SpaTypes::ObjectParamFormat,
        spa::param::ParamType::EnumFormat,
        spa::pod::property!(FormatProperties::MediaType, Id, MediaType::Video),
        spa::pod::property!(FormatProperties::MediaSubtype, Id, MediaSubtype::Raw),
        // El mismo que por dmabuf, y ninguno más: Plasma ofrece los formatos en un orden que cambia
        // cada vez que arranca, y con otro aquí a veces se elegía la memoria pudiendo ir por dmabuf.
        spa::pod::property!(FormatProperties::VideoFormat, Id, VideoFormat::RGBA),
        spa::pod::property!(
            FormatProperties::VideoSize,
            Rectangle,
            spa::utils::Rectangle {
                width: tam[0],
                height: tam[1]
            }
        ),
        spa::pod::property!(
            FormatProperties::VideoFramerate,
            Fraction,
            spa::utils::Fraction { num: 0, denom: 1 }
        ),
    );
    serializar(&Value::Object(objeto))
}

fn entero(n: u32) -> i32 {
    i32::try_from(n).unwrap_or(i32::MAX)
}

/// Búferes: uno por bloque, del tamaño de un cuadro, en memoria compartida.
fn bufers(tam: [u32; 2]) -> Result<Vec<u8>, pw::Error> {
    let fila = tam[0] * 4;
    let tipos = (1 << spa::sys::SPA_DATA_MemFd) | (1 << spa::sys::SPA_DATA_MemPtr);
    let propiedad = |clave: u32, value: Value| Property {
        key: clave,
        flags: PropertyFlags::empty(),
        value,
    };
    let objeto = Object {
        type_: spa::sys::SPA_TYPE_OBJECT_ParamBuffers,
        id: spa::sys::SPA_PARAM_Buffers,
        properties: vec![
            propiedad(
                spa::sys::SPA_PARAM_BUFFERS_buffers,
                Value::Choice(ChoiceValue::Int(Choice(
                    ChoiceFlags::empty(),
                    ChoiceEnum::Range {
                        default: 3,
                        min: 2,
                        max: 8,
                    },
                ))),
            ),
            propiedad(spa::sys::SPA_PARAM_BUFFERS_blocks, Value::Int(1)),
            propiedad(
                spa::sys::SPA_PARAM_BUFFERS_size,
                Value::Int(entero(fila * tam[1])),
            ),
            propiedad(spa::sys::SPA_PARAM_BUFFERS_stride, Value::Int(entero(fila))),
            propiedad(
                spa::sys::SPA_PARAM_BUFFERS_dataType,
                Value::Choice(ChoiceValue::Int(Choice(
                    ChoiceFlags::empty(),
                    ChoiceEnum::Flags {
                        default: tipos,
                        flags: vec![tipos],
                    },
                ))),
            ),
        ],
    };
    serializar(&Value::Object(objeto))
}

fn formato_dmabuf(tam: [u32; 2], modificador: u64) -> Result<Vec<u8>, pw::Error> {
    use spa::param::format::{FormatProperties, MediaSubtype, MediaType};
    use spa::param::video::VideoFormat;
    let propiedad = |clave: FormatProperties, flags: PropertyFlags, value: Value| Property {
        key: clave.as_raw(),
        flags,
        value,
    };
    let nada = PropertyFlags::empty();
    let objeto = Object {
        type_: spa::utils::SpaTypes::ObjectParamFormat.as_raw(),
        id: spa::param::ParamType::EnumFormat.as_raw(),
        properties: vec![
            propiedad(
                FormatProperties::MediaType,
                nada,
                Value::Id(spa::utils::Id(MediaType::Video.as_raw())),
            ),
            propiedad(
                FormatProperties::MediaSubtype,
                nada,
                Value::Id(spa::utils::Id(MediaSubtype::Raw.as_raw())),
            ),
            propiedad(
                FormatProperties::VideoFormat,
                nada,
                Value::Id(spa::utils::Id(VideoFormat::RGBA.as_raw())),
            ),
            // Un solo modificador: el de las imágenes del anillo. Obligatorio, así solo casa con quien acepta dmabuf.
            propiedad(
                FormatProperties::VideoModifier,
                PropertyFlags::MANDATORY,
                Value::Long(modificador.cast_signed()),
            ),
            propiedad(
                FormatProperties::VideoSize,
                nada,
                Value::Rectangle(spa::utils::Rectangle {
                    width: tam[0],
                    height: tam[1],
                }),
            ),
            propiedad(
                FormatProperties::VideoFramerate,
                nada,
                Value::Fraction(spa::utils::Fraction { num: 0, denom: 1 }),
            ),
        ],
    };
    serializar(&Value::Object(objeto))
}

/// Búferes del modo dmabuf: exactamente los del anillo.
fn bufers_dmabuf(plano: &Plano, cuantos: usize) -> Result<Vec<u8>, pw::Error> {
    let propiedad = |clave: u32, value: Value| Property {
        key: clave,
        flags: PropertyFlags::empty(),
        value,
    };
    let objeto = Object {
        type_: spa::sys::SPA_TYPE_OBJECT_ParamBuffers,
        id: spa::sys::SPA_PARAM_Buffers,
        properties: vec![
            propiedad(
                spa::sys::SPA_PARAM_BUFFERS_buffers,
                Value::Int(i32::try_from(cuantos).unwrap_or(1)),
            ),
            propiedad(spa::sys::SPA_PARAM_BUFFERS_blocks, Value::Int(1)),
            propiedad(
                spa::sys::SPA_PARAM_BUFFERS_size,
                Value::Int(entero(plano.tam)),
            ),
            propiedad(
                spa::sys::SPA_PARAM_BUFFERS_stride,
                Value::Int(entero(plano.stride)),
            ),
            propiedad(
                spa::sys::SPA_PARAM_BUFFERS_dataType,
                Value::Choice(ChoiceValue::Int(Choice(
                    ChoiceFlags::empty(),
                    ChoiceEnum::Flags {
                        default: 1 << spa::sys::SPA_DATA_DmaBuf,
                        flags: vec![1 << spa::sys::SPA_DATA_DmaBuf],
                    },
                ))),
            ),
        ],
    };
    serializar(&Value::Object(objeto))
}

/// Primer `spa_data` de un búfer.
///
/// # Safety
/// `b` tiene que ser un búfer vivo de este flujo.
unsafe fn primer_dato<'a>(b: *mut pw::sys::pw_buffer) -> Option<&'a mut spa::sys::spa_data> {
    // SAFETY: lo garantiza quien llama; se comprueba que haya al menos un dato.
    unsafe {
        let bufer = (*b).buffer;
        if bufer.is_null() || (*bufer).n_datas == 0 || (*bufer).datas.is_null() {
            return None;
        }
        Some(&mut *(*bufer).datas)
    }
}

/// Memoria compartida propia de `tam` bytes, mapeada para escribir.
fn memfd(tam: usize) -> Option<(*mut libc::c_void, usize, OwnedFd)> {
    // SAFETY: llamadas al sistema con argumentos válidos; el fd pasa a `OwnedFd` en cuanto existe
    // y el mapa se deshace en `remove_buffer` o al soltar la salida.
    unsafe {
        let fd = libc::memfd_create(c"wallux-cuadro".as_ptr(), libc::MFD_CLOEXEC);
        if fd < 0 {
            return None;
        }
        let fd = OwnedFd::from_raw_fd(fd);
        if libc::ftruncate(fd.as_raw_fd(), libc::off_t::try_from(tam).ok()?) != 0 {
            return None;
        }
        let p = libc::mmap(
            std::ptr::null_mut(),
            tam,
            libc::PROT_READ | libc::PROT_WRITE,
            libc::MAP_SHARED,
            fd.as_raw_fd(),
            0,
        );
        (p != libc::MAP_FAILED).then_some((p, tam, fd))
    }
}

fn desmapear(b: &Bufer) {
    if let Some((p, tam, _)) = &b.mapa {
        // SAFETY: es el mapa creado en `memfd` y no se usa más.
        unsafe { libc::munmap(*p, *tam) };
    }
}

impl Estado {
    /// `add_buffer`: en modo dmabuf el búfer apunta a una imagen del anillo; en modo memoria con
    /// búferes propios, a un memfd nuevo.
    fn agregar(&mut self, b: *mut pw::sys::pw_buffer) {
        // SAFETY: `PipeWire` nos da un búfer vivo.
        let Some(dato) = (unsafe { primer_dato(b) }) else {
            return;
        };
        let indice = (0..self.planos.len())
            .find(|i| self.bufers.iter().all(|x| x.indice != *i))
            .unwrap_or(usize::MAX);
        let mut mapa = None;
        if self.dmabuf {
            let Some(plano) = self.planos.get(indice) else {
                return;
            };
            dato.type_ = spa::sys::SPA_DATA_DmaBuf;
            dato.flags = spa::sys::SPA_DATA_FLAG_READABLE;
            dato.fd = i64::from(plano.fd.as_raw_fd());
            dato.mapoffset = 0;
            dato.maxsize = plano.tam;
            dato.data = std::ptr::null_mut();
        } else {
            let tam = self.tam[0] as usize * 4 * self.tam[1] as usize;
            let Some((p, tam, fd)) = memfd(tam) else {
                return;
            };
            dato.type_ = spa::sys::SPA_DATA_MemFd;
            dato.flags = spa::sys::SPA_DATA_FLAG_READWRITE | spa::sys::SPA_DATA_FLAG_MAPPABLE;
            dato.fd = i64::from(fd.as_raw_fd());
            dato.mapoffset = 0;
            dato.maxsize = u32::try_from(tam).unwrap_or(u32::MAX);
            dato.data = p;
            mapa = Some((p, tam, fd));
        }
        self.bufers.push(Bufer {
            pw: b,
            indice,
            mapa,
        });
    }

    fn quitar(&mut self, b: *mut pw::sys::pw_buffer) {
        if self.en_mano == Some(b) {
            self.en_mano = None;
            self.libre.store(-1, Ordering::Release);
        }
        if let Some(i) = self.bufers.iter().position(|x| x.pw == b) {
            desmapear(&self.bufers.remove(i));
        }
    }

    fn indice(&self, b: *mut pw::sys::pw_buffer) -> Option<usize> {
        self.bufers.iter().find(|x| x.pw == b).map(|x| x.indice)
    }
}

/// `process` en modo dmabuf: entrega la imagen lista y saca otro búfer para el siguiente cuadro.
fn proceso_dmabuf(flujo: &pw::stream::Stream, e: &mut Estado) -> bool {
    if let Some(k) = e.listo.take()
        && let Some(b) = e.en_mano
        && e.indice(b) == Some(k)
        && let Some(plano) = e.planos.get(k)
    {
        // SAFETY: `b` lo sacamos de este flujo y sigue vivo (si no, `quitar` lo habría soltado).
        unsafe {
            if let Some(dato) = primer_dato(b) {
                let trozo = &mut *dato.chunk;
                trozo.offset = plano.offset;
                trozo.stride = entero(plano.stride);
                trozo.size = plano.stride * e.tam[1];
                trozo.flags = 0;
            }
            flujo.queue_raw_buffer(b);
        }
        e.en_mano = None;
    }
    if e.en_mano.is_none() {
        // SAFETY: si no es nulo, es un búfer de este flujo; queda en `en_mano` hasta devolverlo.
        let b = unsafe { flujo.dequeue_raw_buffer() };
        if !b.is_null() {
            e.en_mano = Some(b);
            if let Some(k) = e.indice(b) {
                e.libre
                    .store(i32::try_from(k).unwrap_or(-1), Ordering::Release);
                return true;
            }
        }
    }
    false
}

/// `process` en modo memoria: copia el último cuadro RGBA a un búfer y lo entrega.
fn proceso_memoria(flujo: &pw::stream::Stream, e: &Estado) {
    let Some(mut bufer) = flujo.dequeue_buffer() else {
        return;
    };
    let fila = e.tam[0] as usize * 4;
    let datos = &mut bufer.datas_mut()[0];
    let mut escrito = 0;
    if let Some(destino) = datos.data()
        && !e.rgba.is_empty()
    {
        let n = destino.len().min(e.rgba.len());
        destino[..n].copy_from_slice(&e.rgba[..n]);
        escrito = n;
    }
    let trozo = datos.chunk_mut();
    *trozo.offset_mut() = 0;
    *trozo.stride_mut() = entero(u32::try_from(fila).unwrap_or(0));
    *trozo.size_mut() = u32::try_from(escrito).unwrap_or(0);
}

impl Salida {
    /// Con `planos` vacío, solo memoria compartida. Con planos, ofrece dmabuf y memoria; `libre`
    /// es donde se deja el índice de la imagen libre y `avisar` cuenta al hilo de pintado.
    pub fn nueva(
        core: &pw::core::CoreRc,
        nombre: &str,
        tam: [u32; 2],
        planos: Vec<Plano>,
        libre: Arc<AtomicI32>,
        avisar: Box<dyn Fn(Aviso)>,
    ) -> Result<Self, pw::Error> {
        let flujo = pw::stream::StreamRc::new(
            core.clone(),
            nombre,
            pw::properties::properties! {
                *pw::keys::MEDIA_TYPE => "Video",
                *pw::keys::MEDIA_CATEGORY => "Capture",
                *pw::keys::MEDIA_ROLE => "Screen",
                *pw::keys::MEDIA_CLASS => "Video/Source",
                *pw::keys::NODE_NAME => nombre,
                *pw::keys::NODE_DESCRIPTION => "Fondo de Wallux",
            },
        )?;
        let modificador = planos.first().map(|p| p.modificador);
        let estado = Rc::new(RefCell::new(Estado {
            tam,
            rgba: Vec::new(),
            planos,
            libre,
            dmabuf: false,
            bufers: Vec::new(),
            en_mano: None,
            listo: None,
            avisar,
        }));
        let (e1, e2, e3, e4) = (
            Rc::clone(&estado),
            Rc::clone(&estado),
            Rc::clone(&estado),
            Rc::clone(&estado),
        );
        let escucha = flujo
            .add_local_listener_with_user_data(())
            .param_changed(move |flujo, (), id, pod| {
                let Some(pod) = pod else { return };
                if id != spa::sys::SPA_PARAM_Format {
                    return;
                }
                let modificador = pod.as_object().is_ok_and(|o| {
                    o.find_prop(spa::utils::Id(spa::sys::SPA_FORMAT_VIDEO_modifier))
                        .is_some()
                });
                let mut e = e1.borrow_mut();
                e.dmabuf = modificador && !e.planos.is_empty();
                e.listo = None;
                e.libre.store(-1, Ordering::Release);
                let datos = match e.planos.first() {
                    Some(p) if e.dmabuf => bufers_dmabuf(p, e.planos.len()),
                    _ => bufers(tam),
                };
                let modo = e.dmabuf;
                (e.avisar)(Aviso::Modo(modo));
                drop(e);
                if let Ok(datos) = datos
                    && let Some(pod) = Pod::from_bytes(&datos)
                {
                    let _ = flujo.update_params(&mut [pod]);
                }
            })
            .add_buffer(move |_, (), b| e2.borrow_mut().agregar(b))
            .remove_buffer(move |_, (), b| e3.borrow_mut().quitar(b))
            .state_changed(|flujo, (), _antes, ahora| {
                if matches!(ahora, pw::stream::StreamState::Streaming) {
                    let _ = flujo.trigger_process();
                }
            })
            .process(move |flujo, ()| {
                let mut e = e4.borrow_mut();
                if e.dmabuf {
                    if proceso_dmabuf(flujo, &mut e) {
                        (e.avisar)(Aviso::Libre);
                    }
                } else {
                    proceso_memoria(flujo, &e);
                }
            })
            .register()?;
        let mut formatos = Vec::new();
        if let Some(m) = modificador {
            formatos.push(formato_dmabuf(tam, m)?);
        }
        formatos.push(formato(tam)?);
        let mut pods: Vec<&Pod> = formatos
            .iter()
            .map(|d| Pod::from_bytes(d).ok_or(pw::Error::CreationFailed))
            .collect::<Result<_, _>>()?;
        let mut banderas = pw::stream::StreamFlags::DRIVER | pw::stream::StreamFlags::MAP_BUFFERS;
        if modificador.is_some() {
            banderas |= pw::stream::StreamFlags::ALLOC_BUFFERS;
        }
        flujo.connect(spa::utils::Direction::Output, None, banderas, &mut pods)?;
        Ok(Self {
            flujo,
            _escucha: escucha,
            estado,
        })
    }

    /// Nodo de `PipeWire`, o `None` mientras `PipeWire` aún no lo ha asignado.
    pub fn nodo(&self) -> Option<u32> {
        let id = self.flujo.node_id();
        (id != spa::sys::SPA_ID_INVALID && id != 0).then_some(id)
    }

    /// Si hay alguien conectado recibiendo cuadros.
    pub fn recibiendo(&self) -> bool {
        matches!(self.flujo.state(), pw::stream::StreamState::Streaming)
    }

    /// Cambia el cuadro (RGBA) y lo manda.
    pub fn enviar(&self, rgba: Vec<u8>) {
        self.estado.borrow_mut().rgba = rgba;
        self.refrescar();
    }

    /// El hilo de pintado terminó de llenar la imagen `k` del anillo.
    pub fn listo(&self, k: usize) {
        self.estado.borrow_mut().listo = Some(k);
        self.refrescar();
    }

    /// Vuelve a mandar el último cuadro (para quien se acaba de conectar) o, en dmabuf, intenta
    /// sacar un búfer libre.
    pub fn refrescar(&self) {
        if matches!(self.flujo.state(), pw::stream::StreamState::Streaming) {
            let _ = self.flujo.trigger_process();
        }
    }
}

impl Drop for Salida {
    fn drop(&mut self) {
        let _ = self.flujo.disconnect();
        for b in self.estado.borrow_mut().bufers.drain(..) {
            desmapear(&b);
        }
    }
}
