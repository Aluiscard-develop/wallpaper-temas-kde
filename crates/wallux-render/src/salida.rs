//! Envío de cuadros a Plasma por `PipeWire`: un nodo `Video/Source` por pantalla, en RGBA con
//! memoria compartida. El plugin puente (`PipeWireSourceItem` de `KPipeWire`) lo muestra.
//!
//! El flujo es «driver»: `PipeWire` no pide cuadros, se le dan con [`Salida::enviar`] o
//! [`Salida::refrescar`]. Así una escena quieta no gasta nada entre cuadro y cuadro.

use std::cell::RefCell;
use std::rc::Rc;

use pipewire as pw;
use pw::spa;
use spa::pod::{ChoiceValue, Object, Pod, Property, PropertyFlags, Value};
use spa::utils::{Choice, ChoiceEnum, ChoiceFlags};

struct Cuadro {
    tam: [u32; 2],
    rgba: Vec<u8>,
}

pub struct Salida {
    flujo: pw::stream::StreamRc,
    _escucha: pw::stream::StreamListener<()>,
    cuadro: Rc<RefCell<Cuadro>>,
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
        spa::pod::property!(
            FormatProperties::VideoFormat,
            Choice,
            Enum,
            Id,
            VideoFormat::RGBA,
            VideoFormat::RGBA,
            VideoFormat::RGBx
        ),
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

impl Salida {
    pub fn nueva(core: &pw::core::CoreRc, nombre: &str, tam: [u32; 2]) -> Result<Self, pw::Error> {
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
        let cuadro = Rc::new(RefCell::new(Cuadro {
            tam,
            rgba: Vec::new(),
        }));
        let para_enviar = Rc::clone(&cuadro);
        let escucha = flujo
            .add_local_listener_with_user_data(())
            .param_changed(move |flujo, (), id, pod| {
                if id != spa::sys::SPA_PARAM_Format || pod.is_none() {
                    return;
                }
                if let Ok(datos) = bufers(tam)
                    && let Some(pod) = Pod::from_bytes(&datos)
                {
                    let _ = flujo.update_params(&mut [pod]);
                }
            })
            .state_changed(|flujo, (), _antes, ahora| {
                if matches!(ahora, pw::stream::StreamState::Streaming) {
                    let _ = flujo.trigger_process();
                }
            })
            .process(move |flujo, ()| {
                let Some(mut bufer) = flujo.dequeue_buffer() else {
                    return;
                };
                let cuadro = para_enviar.borrow();
                let fila = cuadro.tam[0] as usize * 4;
                let datos = &mut bufer.datas_mut()[0];
                let mut escrito = 0;
                if let Some(destino) = datos.data()
                    && !cuadro.rgba.is_empty()
                {
                    let n = destino.len().min(cuadro.rgba.len());
                    destino[..n].copy_from_slice(&cuadro.rgba[..n]);
                    escrito = n;
                }
                let trozo = datos.chunk_mut();
                *trozo.offset_mut() = 0;
                *trozo.stride_mut() = entero(u32::try_from(fila).unwrap_or(0));
                *trozo.size_mut() = u32::try_from(escrito).unwrap_or(0);
            })
            .register()?;
        let datos = formato(tam)?;
        let pod = Pod::from_bytes(&datos).ok_or(pw::Error::CreationFailed)?;
        flujo.connect(
            spa::utils::Direction::Output,
            None,
            pw::stream::StreamFlags::DRIVER | pw::stream::StreamFlags::MAP_BUFFERS,
            &mut [pod],
        )?;
        Ok(Self {
            flujo,
            _escucha: escucha,
            cuadro,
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

    /// Cambia el cuadro y lo manda.
    pub fn enviar(&self, rgba: Vec<u8>) {
        self.cuadro.borrow_mut().rgba = rgba;
        self.refrescar();
    }

    /// Vuelve a mandar el último cuadro (para quien se acaba de conectar).
    pub fn refrescar(&self) {
        if matches!(self.flujo.state(), pw::stream::StreamState::Streaming) {
            let _ = self.flujo.trigger_process();
        }
    }
}
