//! Motor de Vulkan (por wgpu): sube una [`Escena`] a la GPU y la pinta en un lienzo.
//!
//! Un solo dispositivo para todas las pantallas; las texturas de la escena se suben una vez y se
//! comparten entre capas. Cada capa es un cuadrilátero con su propio uniforme.

use std::cell::RefCell;
use std::collections::{BTreeSet, HashMap};
use std::sync::Arc;

use escena::efecto::{Origen, Paso};
use escena::escena::{Capa, Clase, Colocacion, Escena, Mezcla};
use escena::marioneta::Marioneta;
use escena::particulas::Definicion;
use escena::tex::Textura;
use nucleo::estado::Encaje;
use wgpu::util::DeviceExt as _;

use crate::audio::{Audio, Espectro};
use crate::efectos::{self, EfectosGpu, Entorno, Salidas};
use crate::geometria::{Trozo, Vista, esquinas};
use crate::guiones::{Cambio, Guiones, Marco};
use crate::mips::{self, Mipmaps};
use crate::mundo::{self, MundoGpu};
use crate::particulas::ParticulasGpu;
use crate::raton::Raton;
use crate::trozos::Rejilla;
use crate::video::Video;
use escena::guion::Propiedad;

/// Formato del lienzo: RGBA de 8 bits sin sRGB, porque WE mezcla en espacio gamma.
pub const FORMATO: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;

#[derive(Debug)]
pub struct Error(pub String);

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Error {}

pub struct Gpu {
    pub dispositivo: wgpu::Device,
    pub cola: wgpu::Queue,
    pub nombre: String,
    /// Textura blanca de 1×1 para muestreadores sin textura.
    pub blanco: wgpu::TextureView,
    pub muestreo_repetido: wgpu::Sampler,
    pub muestreo_sujeto: wgpu::Sampler,
    /// Cuadrado a pantalla completa para los pases de efecto: posición y UV.
    pub cuadrado: wgpu::Buffer,
    pub(crate) disposicion: wgpu::BindGroupLayout,
    alfa: wgpu::RenderPipeline,
    aditiva: wgpu::RenderPipeline,
    pub(crate) particulas_alfa: wgpu::RenderPipeline,
    pub(crate) particulas_aditiva: wgpu::RenderPipeline,
    pub(crate) particulas_refractan: wgpu::RenderPipeline,
    malla_alfa: wgpu::RenderPipeline,
    malla_aditiva: wgpu::RenderPipeline,
    /// Mezclas de `colorBlendMode`: leen una copia de lo que hay debajo (grupo 1).
    fondo: wgpu::RenderPipeline,
    malla_fondo: wgpu::RenderPipeline,
    disposicion_fondo: wgpu::BindGroupLayout,
    /// Tuberías de efectos ya compiladas, por su código de vértice y fragmento.
    pub(crate) tuberias_efectos: RefCell<HashMap<(String, String), efectos::Tuberia>>,
    mipmaps: Mipmaps,
    /// La GPU admite texturas BC (DXT): las `.tex` comprimidas se suben tal cual.
    pub bc: bool,
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Uniforme {
    esquinas: [[f32; 4]; 4],
    color: [f32; 4],
    /// `colorBlendMode` en la primera.
    extra: [f32; 4],
}

impl Gpu {
    /// Abre el primer adaptador Vulkan (prefiere la GPU dedicada).
    pub fn nueva() -> Result<Self, Error> {
        let mut descripcion = wgpu::InstanceDescriptor::new_without_display_handle();
        descripcion.backends = wgpu::Backends::VULKAN;
        let instancia = wgpu::Instance::new(descripcion);
        let adaptador =
            pollster::block_on(instancia.request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::HighPerformance,
                force_fallback_adapter: false,
                compatible_surface: None,
                apply_limit_buckets: false,
            }))
            .map_err(|e| Error(format!("no hay GPU con Vulkan: {e}")))?;
        let nombre = adaptador.get_info().name;
        let bc = adaptador
            .features()
            .contains(wgpu::Features::TEXTURE_COMPRESSION_BC);
        // Algunos efectos pasan más variables del vértice al fragmento que lo garantizado.
        let limites = wgpu::Limits {
            max_inter_stage_shader_variables: adaptador.limits().max_inter_stage_shader_variables,
            ..wgpu::Limits::default()
        };
        let (dispositivo, cola) =
            pollster::block_on(adaptador.request_device(&wgpu::DeviceDescriptor {
                label: Some("wallux"),
                memory_hints: wgpu::MemoryHints::MemoryUsage,
                required_features: if bc {
                    wgpu::Features::TEXTURE_COMPRESSION_BC
                } else {
                    wgpu::Features::empty()
                },
                required_limits: limites,
                ..Default::default()
            }))
            .map_err(|e| Error(format!("no se pudo abrir la GPU: {e}")))?;

        // Un fallo de validación (p. ej. un shader de WE que no traduce bien) no debe tumbar el
        // proceso: se avisa y cada sitio que puede fallar lo comprueba con un alcance de errores.
        dispositivo.on_uncaptured_error(Arc::new(|e| eprintln!("wallux-render: GPU: {e}")));
        let disposicion = disposicion_de_capa(&dispositivo);
        let disposicion_fondo =
            dispositivo.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("fondo"),
                entries: &[wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                }],
            });
        let [
            alfa,
            aditiva,
            particulas_alfa,
            particulas_aditiva,
            particulas_refractan,
            malla_alfa,
            malla_aditiva,
            fondo,
            malla_fondo,
        ] = tuberias(&dispositivo, &disposicion, &disposicion_fondo);
        let (muestreo_repetido, muestreo_sujeto, cuadrado) = recursos_comunes(&dispositivo);
        let blanco = textura_rgba(&dispositivo, &cola, 1, 1, &[255; 4], None);
        let mipmaps = Mipmaps::nuevos(&dispositivo);
        Ok(Self {
            dispositivo,
            cola,
            nombre,
            blanco,
            muestreo_repetido,
            muestreo_sujeto,
            cuadrado,
            disposicion,
            alfa,
            aditiva,
            particulas_alfa,
            particulas_aditiva,
            particulas_refractan,
            malla_alfa,
            malla_aditiva,
            fondo,
            malla_fondo,
            disposicion_fondo,
            tuberias_efectos: RefCell::default(),
            mipmaps,
            bc,
        })
    }

    /// Sube todas las imágenes de una textura (una sola salvo en GIF largos). Si la textura viene
    /// en bloques DXT y la GPU los admite, se sube comprimida con sus propios mipmaps: ocupa 4 a
    /// 8 veces menos memoria de vídeo y no hay que generar niveles.
    pub fn subir_imagenes(&self, t: &Textura) -> Vec<wgpu::TextureView> {
        if self.bc
            && let Some(b) = &t.bloques
            && let Some(vista) = textura_bc(&self.dispositivo, &self.cola, [t.ancho, t.alto], b)
        {
            return vec![vista];
        }
        if t.video.is_some() {
            // Sin mipmaps: los cuadros del vídeo solo escriben el nivel 0.
            return vec![textura_rgba(
                &self.dispositivo,
                &self.cola,
                t.ancho,
                t.alto,
                &t.rgba,
                None,
            )];
        }
        std::iter::once(&t.rgba)
            .map(|rgba| ([t.ancho, t.alto], rgba))
            .chain(t.otras_imagenes.iter().map(|(tam, rgba)| (*tam, rgba)))
            .map(|([ancho, alto], rgba)| self.subir_rgba(ancho, alto, rgba))
            .collect()
    }

    fn uniforme_de_capa(&self) -> wgpu::Buffer {
        self.dispositivo.create_buffer(&wgpu::BufferDescriptor {
            label: Some("capa"),
            size: std::mem::size_of::<Uniforme>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        })
    }

    pub(crate) fn grupo_de_capa(
        &self,
        uniforme: &wgpu::Buffer,
        vista: &wgpu::TextureView,
        muestreo: &wgpu::Sampler,
    ) -> wgpu::BindGroup {
        self.dispositivo
            .create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("capa"),
                layout: &self.disposicion,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: uniforme.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::TextureView(vista),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: wgpu::BindingResource::Sampler(muestreo),
                    },
                ],
            })
    }

    pub(crate) fn subir_rgba(&self, ancho: u32, alto: u32, rgba: &[u8]) -> wgpu::TextureView {
        textura_rgba(
            &self.dispositivo,
            &self.cola,
            ancho,
            alto,
            rgba,
            Some(&self.mipmaps),
        )
    }
}

/// Sube una imagen RGBA; con `mipmaps`, también le genera los niveles reducidos.
fn textura_rgba(
    dispositivo: &wgpu::Device,
    cola: &wgpu::Queue,
    ancho: u32,
    alto: u32,
    rgba: &[u8],
    mipmaps: Option<&Mipmaps>,
) -> wgpu::TextureView {
    let niveles = if mipmaps.is_some() {
        mips::niveles(ancho, alto)
    } else {
        1
    };
    let tam = wgpu::Extent3d {
        width: ancho,
        height: alto,
        depth_or_array_layers: 1,
    };
    let textura = dispositivo.create_texture(&wgpu::TextureDescriptor {
        label: Some("capa"),
        size: tam,
        mip_level_count: niveles,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: FORMATO,
        // COPY_SRC: los pases «copy» de los efectos pueden copiar la imagen de la capa.
        // RENDER_ATTACHMENT: para pintar los mipmaps.
        usage: wgpu::TextureUsages::TEXTURE_BINDING
            | wgpu::TextureUsages::COPY_SRC
            | wgpu::TextureUsages::COPY_DST
            | wgpu::TextureUsages::RENDER_ATTACHMENT,
        view_formats: &[],
        texture_binding_view_dimension: None,
    });
    cola.write_texture(
        textura.as_image_copy(),
        rgba,
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(ancho * 4),
            rows_per_image: Some(alto),
        },
        tam,
    );
    if let Some(m) = mipmaps {
        m.generar(dispositivo, cola, &textura);
    }
    textura.create_view(&wgpu::TextureViewDescriptor::default())
}

/// Sube una textura comprimida por bloques con los mipmaps del archivo. `None` si la cadena de
/// mipmaps no cuadra con el tamaño (se usa entonces la versión RGBA).
fn textura_bc(
    dispositivo: &wgpu::Device,
    cola: &wgpu::Queue,
    tam: [u32; 2],
    b: &escena::tex::Bloques,
) -> Option<wgpu::TextureView> {
    use escena::tex::Formato;
    let formato = match b.formato {
        Formato::Dxt1 => wgpu::TextureFormat::Bc1RgbaUnorm,
        Formato::Dxt3 => wgpu::TextureFormat::Bc2RgbaUnorm,
        Formato::Dxt5 => wgpu::TextureFormat::Bc3RgbaUnorm,
        _ => return None,
    };
    let por_bloque = u32::try_from(b.formato.bytes_por_bloque()?).ok()?;
    // El nivel 0 tiene que ser múltiplo de 4 (tamaño de bloque) y medir lo que dice la textura.
    if !tam[0].is_multiple_of(4) || !tam[1].is_multiple_of(4) || b.mips.first()?.0 != tam {
        return None;
    }
    // Solo los niveles que siguen la cadena exacta (cada uno la mitad del anterior).
    let niveles = b
        .mips
        .iter()
        .enumerate()
        .take_while(|(i, (t, _))| *t == [(tam[0] >> i).max(1), (tam[1] >> i).max(1)])
        .count();
    let textura = dispositivo.create_texture(&wgpu::TextureDescriptor {
        label: Some("capa bc"),
        size: wgpu::Extent3d {
            width: tam[0],
            height: tam[1],
            depth_or_array_layers: 1,
        },
        mip_level_count: u32::try_from(niveles).ok()?,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: formato,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
        texture_binding_view_dimension: None,
    });
    for (nivel, ([w, h], datos)) in b.mips.iter().take(niveles).enumerate() {
        let (bx, by) = (w.div_ceil(4), h.div_ceil(4));
        cola.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &textura,
                mip_level: u32::try_from(nivel).ok()?,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            datos,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(bx * por_bloque),
                rows_per_image: Some(by),
            },
            // Tamaño físico: los niveles menores de 4×4 ocupan un bloque entero.
            wgpu::Extent3d {
                width: bx * 4,
                height: by * 4,
                depth_or_array_layers: 1,
            },
        );
    }
    Some(textura.create_view(&wgpu::TextureViewDescriptor::default()))
}

/// Tuberías de capas y de partículas, con mezcla por alfa y aditiva.
#[allow(clippy::too_many_lines)] // una tubería tras otra
fn tuberias(
    dispositivo: &wgpu::Device,
    disposicion: &wgpu::BindGroupLayout,
    disposicion_fondo: &wgpu::BindGroupLayout,
) -> [wgpu::RenderPipeline; 9] {
    let modulo = dispositivo.create_shader_module(wgpu::include_wgsl!("capa.wgsl"));
    let modulo_malla = dispositivo.create_shader_module(wgpu::include_wgsl!("malla.wgsl"));
    let vertices_malla = [Some(wgpu::VertexBufferLayout {
        array_stride: 16,
        step_mode: wgpu::VertexStepMode::Vertex,
        attributes: &wgpu::vertex_attr_array![0 => Float32x2, 1 => Float32x2],
    })];
    let layout = dispositivo.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("capa"),
        bind_group_layouts: &[Some(disposicion)],
        immediate_size: 0,
    });
    let modulo_particulas =
        dispositivo.create_shader_module(wgpu::include_wgsl!("particulas.wgsl"));
    let instancias = [Some(wgpu::VertexBufferLayout {
        array_stride: crate::particulas::TAM_INSTANCIA,
        step_mode: wgpu::VertexStepMode::Instance,
        attributes: &wgpu::vertex_attr_array![
            0 => Float32x4, 1 => Float32x4, 2 => Float32x4, 3 => Float32x4
        ],
    })];
    let layout_fondo = dispositivo.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("fondo"),
        bind_group_layouts: &[Some(disposicion), Some(disposicion_fondo)],
        immediate_size: 0,
    });
    let modulo_fondo = dispositivo.create_shader_module(wgpu::include_wgsl!("fondo.wgsl"));
    // Sin `mezcla`, la tubería de `colorBlendMode`: el shader ya devuelve el color mezclado.
    let tuberia_de = |modulo: &wgpu::ShaderModule,
                      bufers: &[Option<wgpu::VertexBufferLayout<'_>>],
                      mezcla: Option<wgpu::BlendState>| {
        let (layout, fragmento) = if mezcla.is_some() {
            (&layout, modulo)
        } else {
            (&layout_fondo, &modulo_fondo)
        };
        dispositivo.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("capa"),
            layout: Some(layout),
            vertex: wgpu::VertexState {
                module: modulo,
                entry_point: Some("vertice"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                buffers: bufers,
            },
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            fragment: Some(wgpu::FragmentState {
                module: fragmento,
                entry_point: Some("fragmento"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: FORMATO,
                    blend: mezcla,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        })
    };
    // El alfa del lienzo se queda en 1: el color se mezcla y el alfa se acumula como «encima».
    let alfa_encima = wgpu::BlendComponent {
        src_factor: wgpu::BlendFactor::One,
        dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha,
        operation: wgpu::BlendOperation::Add,
    };
    let tuberia = |mezcla| tuberia_de(&modulo, &[], Some(mezcla));
    let mezcla_alfa = wgpu::BlendState {
        color: wgpu::BlendComponent {
            src_factor: wgpu::BlendFactor::SrcAlpha,
            dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha,
            operation: wgpu::BlendOperation::Add,
        },
        alpha: alfa_encima,
    };
    let mezcla_aditiva = wgpu::BlendState {
        color: wgpu::BlendComponent {
            src_factor: wgpu::BlendFactor::SrcAlpha,
            dst_factor: wgpu::BlendFactor::One,
            operation: wgpu::BlendOperation::Add,
        },
        alpha: wgpu::BlendComponent {
            src_factor: wgpu::BlendFactor::Zero,
            dst_factor: wgpu::BlendFactor::One,
            operation: wgpu::BlendOperation::Add,
        },
    };
    let alfa = tuberia(mezcla_alfa);
    let aditiva = tuberia(mezcla_aditiva);
    // Tiñe lo que tiene detrás: color · fondo · alfa + fondo · (1 − alfa).
    let mezcla_refraccion = wgpu::BlendState {
        color: wgpu::BlendComponent {
            src_factor: wgpu::BlendFactor::Dst,
            dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha,
            operation: wgpu::BlendOperation::Add,
        },
        alpha: wgpu::BlendComponent::OVER,
    };
    let particulas_alfa = tuberia_de(&modulo_particulas, &instancias, Some(mezcla_alfa));
    let particulas_aditiva = tuberia_de(&modulo_particulas, &instancias, Some(mezcla_aditiva));
    let malla_alfa = tuberia_de(&modulo_malla, &vertices_malla, Some(mezcla_alfa));
    let malla_aditiva = tuberia_de(&modulo_malla, &vertices_malla, Some(mezcla_aditiva));
    [
        alfa,
        aditiva,
        particulas_alfa,
        particulas_aditiva,
        tuberia_de(&modulo_particulas, &instancias, Some(mezcla_refraccion)),
        malla_alfa,
        malla_aditiva,
        tuberia_de(&modulo, &[], None),
        tuberia_de(&modulo_malla, &vertices_malla, None),
    ]
}

/// Muestreos comunes (repetido y sujeto al borde) y el cuadrado de los pases de efecto.
fn recursos_comunes(dispositivo: &wgpu::Device) -> (wgpu::Sampler, wgpu::Sampler, wgpu::Buffer) {
    let muestreo = |borde| {
        dispositivo.create_sampler(&wgpu::SamplerDescriptor {
            address_mode_u: borde,
            address_mode_v: borde,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            // Partículas y texturas de efectos pequeñas en pantalla usan sus mipmaps.
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            ..Default::default()
        })
    };
    let muestreo_repetido = muestreo(wgpu::AddressMode::Repeat);
    let muestreo_sujeto = muestreo(wgpu::AddressMode::ClampToEdge);
    #[rustfmt::skip]
    let vertices: [f32; 32] = [
        -1.0, 1.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0,
        1.0, 1.0, 0.0, 1.0, 1.0, 0.0, 0.0, 1.0,
        -1.0, -1.0, 0.0, 1.0, 0.0, 1.0, 0.0, 1.0,
        1.0, -1.0, 0.0, 1.0, 1.0, 1.0, 0.0, 1.0,
    ];
    let cuadrado = dispositivo.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("cuadrado"),
        contents: bytemuck::cast_slice(&vertices),
        usage: wgpu::BufferUsages::VERTEX,
    });
    (muestreo_repetido, muestreo_sujeto, cuadrado)
}

/// Uniforme, textura y muestreo de una capa.
fn disposicion_de_capa(dispositivo: &wgpu::Device) -> wgpu::BindGroupLayout {
    dispositivo.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("capa"),
        entries: &[
            wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 1,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: true },
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 2,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                count: None,
            },
        ],
    })
}

struct CapaGpu {
    uniforme: wgpu::Buffer,
    /// Un grupo por imagen de la textura (varias solo en GIF largos).
    grupos: Vec<wgpu::BindGroup>,
    mezcla: Mezcla,
    efectos: Option<EfectosGpu>,
    /// Si es una marioneta: su malla, que se rehace en cada cuadro.
    malla: Option<MallaGpu>,
    /// Copia previa a los efectos: el fotograma que toca de un GIF, o lo ya pintado.
    previo: Option<Previo>,
    video: Option<(Video, wgpu::TextureView)>,
    /// Lo que pinta, por si otra capa lo usa.
    salida: wgpu::TextureView,
}

/// Textura que se rellena antes de los efectos de una capa.
struct Previo {
    destino: wgpu::TextureView,
    uniforme: wgpu::Buffer,
    /// Un grupo por imagen del GIF; vacío si copia lo ya pintado.
    grupos: Vec<wgpu::BindGroup>,
}

impl Previo {
    fn nuevo(gpu: &Gpu, tam: [u32; 2], imagenes: &[wgpu::TextureView]) -> Self {
        let uniforme = gpu.uniforme_de_capa();
        let grupos = imagenes
            .iter()
            .map(|v| gpu.grupo_de_capa(&uniforme, v, &gpu.muestreo_sujeto))
            .collect();
        Self {
            destino: efectos::textura_destino(gpu, tam),
            uniforme,
            grupos,
        }
    }

    /// Pinta en `destino` el cuadrilátero de UV `esquinas` de la textura del grupo.
    fn pintar(
        &self,
        gpu: &Gpu,
        codificador: &mut wgpu::CommandEncoder,
        grupo: &wgpu::BindGroup,
        uv: [[f32; 2]; 4],
    ) {
        let [a, b, c, d] = uv;
        let datos = Uniforme {
            esquinas: [
                [-1.0, 1.0, a[0], a[1]],
                [1.0, 1.0, b[0], b[1]],
                [-1.0, -1.0, c[0], c[1]],
                [1.0, -1.0, d[0], d[1]],
            ],
            color: [1.0; 4],
            extra: [0.0; 4],
        };
        gpu.cola
            .write_buffer(&self.uniforme, 0, bytemuck::bytes_of(&datos));
        let mut pase = pase_sobre(
            codificador,
            &self.destino,
            wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
        );
        pase.set_pipeline(&gpu.alfa);
        pase.set_bind_group(0, grupo, &[]);
        pase.draw(0..6, 0..1);
    }
}

pub(crate) fn pase_sobre<'a>(
    codificador: &'a mut wgpu::CommandEncoder,
    destino: &wgpu::TextureView,
    load: wgpu::LoadOp<wgpu::Color>,
) -> wgpu::RenderPass<'a> {
    codificador.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some("escena"),
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view: destino,
            depth_slice: None,
            resolve_target: None,
            ops: wgpu::Operations {
                load,
                store: wgpu::StoreOp::Store,
            },
        })],
        depth_stencil_attachment: None,
        timestamp_writes: None,
        occlusion_query_set: None,
        multiview_mask: None,
    })
}

/// Vértices (`[x, y, u, v]` en recorte) e índices de una marioneta.
struct MallaGpu {
    vertices: wgpu::Buffer,
    indices: wgpu::Buffer,
    cuantos: u32,
}

impl MallaGpu {
    fn nueva(gpu: &Gpu, m: &Marioneta) -> Option<Self> {
        if m.vertices.is_empty() || m.indices.is_empty() {
            return None;
        }
        // wgpu pide que lo que se copia sea múltiplo de 4 bytes.
        let mut indices = m.indices.clone();
        if indices.len() % 2 == 1 {
            indices.push(0);
        }
        Some(Self {
            vertices: gpu.dispositivo.create_buffer(&wgpu::BufferDescriptor {
                label: Some("malla"),
                size: (m.vertices.len() * 16) as u64,
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }),
            indices: gpu
                .dispositivo
                .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some("malla"),
                    contents: bytemuck::cast_slice(&indices),
                    usage: wgpu::BufferUsages::INDEX,
                }),
            cuantos: u32::try_from(m.indices.len()).ok()?,
        })
    }

    /// Deforma la malla por sus huesos en el segundo `t` y la sube en coordenadas de recorte.
    /// Devuelve qué parte de la textura usan los triángulos que caen dentro de la pantalla.
    fn preparar(
        &self,
        gpu: &Gpu,
        capa: &Capa,
        sitio: &Colocacion,
        vista: &Vista,
        t: f32,
    ) -> Option<efectos::Visible> {
        let m = capa.marioneta.as_ref()?;
        let puntos = m.deformar(&m.piel(&capa.animaciones, t));
        let (seno, coseno) = sitio.angulo.sin_cos();
        let datos: Vec<[f32; 4]> = puntos
            .iter()
            .zip(&m.vertices)
            .map(|(p, v)| {
                let (x, y) = (p.x * sitio.escala[0], p.y * sitio.escala[1]);
                let [cx, cy] = vista.a_recorte([
                    sitio.centro[0] + x * coseno - y * seno,
                    sitio.centro[1] + x * seno + y * coseno,
                ]);
                [cx, cy, v.uv.x, v.uv.y]
            })
            .collect();
        gpu.cola
            .write_buffer(&self.vertices, 0, bytemuck::cast_slice(&datos));
        let mut uvs = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
        let mut casillas = Rejilla::default();
        for triangulo in m.indices.as_chunks::<3>().0 {
            let Some(v) = triangulo
                .iter()
                .map(|&i| datos.get(usize::from(i)))
                .collect::<Option<Vec<_>>>()
            else {
                continue;
            };
            let fuera =
                (0..2).any(|k| v.iter().all(|p| p[k] < -1.0) || v.iter().all(|p| p[k] > 1.0));
            if fuera {
                continue;
            }
            let mut suyo = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
            for p in v {
                for k in 0..2 {
                    suyo[k] = suyo[k].min(p[k + 2]);
                    suyo[k + 2] = suyo[k + 2].max(p[k + 2]);
                }
            }
            casillas.marcar_uv(suyo);
            for k in 0..2 {
                uvs[k] = uvs[k].min(suyo[k]);
                uvs[k + 2] = uvs[k + 2].max(suyo[k + 2]);
            }
        }
        (uvs[0] <= uvs[2]).then_some(efectos::Visible {
            uv: uvs,
            casillas: Some(casillas),
        })
    }
}

/// Sube una capa: su textura (o la salida de sus efectos), su uniforme y sus grupos.
fn capa_gpu(
    gpu: &Gpu,
    capa: &Capa,
    vistas: &mut HashMap<*const Textura, Vec<wgpu::TextureView>>,
    salidas: &Salidas,
    fps: u32,
) -> CapaGpu {
    let mut vista = if capa.clase == Clase::Captura {
        Vec::new()
    } else {
        vistas
            .entry(Arc::as_ptr(&capa.textura))
            .or_insert_with(|| gpu.subir_imagenes(&capa.textura))
            .clone()
    };
    let mut previo = None;
    // De un GIF con efectos se pinta antes el fotograma que toca; los efectos ven solo ese.
    if vista.is_empty() || (capa.textura.animada() && !capa.efectos.is_empty()) {
        let t = &capa.textura;
        let p = Previo::nuevo(gpu, [t.ancho_imagen, t.alto_imagen], &vista);
        vista = vec![p.destino.clone()];
        previo = Some(p);
    }
    let video = capa.textura.video.as_ref().and_then(|datos| {
        match Video::nuevo(gpu, datos, [capa.textura.ancho, capa.textura.alto], fps) {
            Ok(v) => Some((v, vista[0].clone())),
            Err(e) => {
                eprintln!("wallux-render: vídeo de «{}»: {e}", capa.nombre);
                None
            }
        }
    });
    let efectos = if capa.efectos.is_empty() {
        None
    } else {
        // Los pases «copy» copian la imagen de la capa a texturas RGBA: si se subió comprimida,
        // los efectos trabajan sobre una copia RGBA.
        let base = if vista[0].texture().format() == FORMATO {
            vista[0].clone()
        } else {
            let t = &capa.textura;
            gpu.subir_rgba(t.ancho, t.alto, &t.rgba)
        };
        let fotograma;
        let textura = if previo.is_some() {
            fotograma = Textura {
                ancho: capa.textura.ancho_imagen,
                alto: capa.textura.alto_imagen,
                ancho_imagen: capa.textura.ancho_imagen,
                alto_imagen: capa.textura.alto_imagen,
                ..Textura::default()
            };
            &fotograma
        } else {
            &*capa.textura
        };
        let e = EfectosGpu::nuevos(gpu, textura, &base, &capa.efectos, vistas, salidas);
        vista = vec![e.salida().clone()];
        Some(e)
    };
    let filtro = if capa.textura.sin_interpolar() {
        wgpu::FilterMode::Nearest
    } else {
        wgpu::FilterMode::Linear
    };
    let borde = if capa.textura.sujetar_uv() {
        wgpu::AddressMode::ClampToEdge
    } else {
        wgpu::AddressMode::Repeat
    };
    // Pixel art: sin interpolar y sin mipmaps (siempre el nivel 0).
    let (mipmap_filter, lod_max_clamp) = if filtro == wgpu::FilterMode::Linear {
        (wgpu::MipmapFilterMode::Linear, 32.0)
    } else {
        (wgpu::MipmapFilterMode::Nearest, 0.0)
    };
    let muestreo = gpu.dispositivo.create_sampler(&wgpu::SamplerDescriptor {
        address_mode_u: borde,
        address_mode_v: borde,
        mag_filter: filtro,
        min_filter: filtro,
        mipmap_filter,
        lod_max_clamp,
        ..Default::default()
    });
    let uniforme = gpu.uniforme_de_capa();
    let grupos = vista
        .iter()
        .map(|vista| gpu.grupo_de_capa(&uniforme, vista, &muestreo))
        .collect();
    CapaGpu {
        uniforme,
        grupos,
        mezcla: capa.mezcla,
        efectos,
        malla: capa
            .marioneta
            .as_ref()
            .and_then(|m| MallaGpu::nueva(gpu, m)),
        previo,
        video,
        salida: vista[0].clone(),
    }
}

/// Modos de mezcla que se hacen con la tubería aditiva: sumar no necesita leer lo de debajo.
const MODOS_ADITIVOS: [u32; 2] = [9, 31];

/// Capas que usan los efectos de una, por `id`.
fn dependencias(capa: &Capa) -> impl Iterator<Item = i64> + '_ {
    use escena::efecto::{Origen, Paso};
    capa.efectos
        .iter()
        .flat_map(|e| &e.pases)
        .filter_map(|p| match p {
            Paso::Shader(p) => Some(p),
            Paso::Copia { .. } => None,
        })
        .flat_map(|p| p.texturas.values())
        .filter_map(|o| match o {
            Origen::Capa(id) => Some(*id),
            _ => None,
        })
}

/// Orden en que preparar las capas: cada una después de las que usan sus efectos.
fn orden_de_capas(capas: &[Capa]) -> Vec<usize> {
    fn visitar(
        i: usize,
        capas: &[Capa],
        indices: &HashMap<i64, usize>,
        vistas: &mut [bool],
        orden: &mut Vec<usize>,
    ) {
        if std::mem::replace(&mut vistas[i], true) {
            return;
        }
        for id in dependencias(&capas[i]) {
            if let Some(&d) = indices.get(&id) {
                visitar(d, capas, indices, vistas, orden);
            }
        }
        orden.push(i);
    }
    let indices = capas.iter().enumerate().map(|(i, c)| (c.id, i)).collect();
    let mut vistas = vec![false; capas.len()];
    let mut orden = Vec::with_capacity(capas.len());
    for i in 0..capas.len() {
        visitar(i, capas, &indices, &mut vistas, &mut orden);
    }
    orden
}

/// Texturas ya subidas a la GPU: la original (viva, para que nadie reutilice su dirección) y su
/// copia sin píxeles, que es la que se queda en la escena.
type Ligeras = HashMap<*const Textura, (Arc<Textura>, Arc<Textura>)>;

fn aligerar(textura: &mut Arc<Textura>, ligeras: &mut Ligeras) {
    let (_, ligera) = ligeras
        .entry(Arc::as_ptr(textura))
        .or_insert_with(|| (Arc::clone(textura), Arc::new(textura.sin_pixeles())));
    *textura = Arc::clone(ligera);
}

/// Sube las texturas de unas partículas y sus hijas y suelta sus píxeles de la memoria.
fn subir_y_aligerar(
    gpu: &Gpu,
    d: &mut Definicion,
    vistas: &mut HashMap<*const Textura, Vec<wgpu::TextureView>>,
    ligeras: &mut Ligeras,
) {
    let t = &mut d.material.textura;
    let vista = vistas
        .entry(Arc::as_ptr(t))
        .or_insert_with(|| gpu.subir_imagenes(t))
        .clone();
    aligerar(t, ligeras);
    vistas.insert(Arc::as_ptr(t), vista);
    for h in &mut d.hijos {
        subir_y_aligerar(gpu, &mut h.definicion, vistas, ligeras);
    }
}

/// Suelta de la memoria los píxeles que ya tiene la GPU. Las capas de texto se quedan los suyos:
/// se vuelven a montar cada vez que un guion cambia el texto.
fn aligerar_capas(capas: &mut [Capa], ligeras: &mut Ligeras) {
    for c in capas.iter_mut().filter(|c| c.texto.is_none()) {
        aligerar(&mut c.textura, ligeras);
        for paso in c.efectos.iter_mut().flat_map(|e| &mut e.pases) {
            let Paso::Shader(pase) = paso else { continue };
            for origen in pase.texturas.values_mut() {
                if let Origen::Archivo(t) = origen {
                    aligerar(t, ligeras);
                }
            }
        }
    }
}

/// Una escena ya subida a la GPU.
/// Capas seguidas que se pintan en un mismo pase, con las partículas de entre medias.
struct Tramo {
    rango: std::ops::Range<usize>,
    /// Con las partículas de antes de la primera capa.
    primeras: bool,
    /// Con las de después de la última.
    ultimas: bool,
}

pub struct EscenaGpu {
    pub escena: Escena,
    capas: Vec<CapaGpu>,
    /// Orden en que se pintan sus efectos.
    orden: Vec<usize>,
    /// Ids de capas que otras usan: sus efectos se pintan aunque estén ocultas.
    usadas: BTreeSet<i64>,
    salidas: Salidas,
    /// Copia de lo pintado, para `colorBlendMode`: textura y grupo.
    copia: Option<(wgpu::TextureView, wgpu::BindGroup)>,
    particulas: Vec<ParticulasGpu>,
    /// Se crea al pintar, cuando se sabe el tamaño de la salida.
    bloom: Option<crate::bloom::BloomGpu>,
    /// Modelos 3D.
    mundo: Option<MundoGpu>,
    guiones: Option<Guiones>,
    /// Espectro de audio compartido con la captura; `None` = silencio.
    audio: Option<Arc<Audio>>,
    /// Segundo del último cuadro, para el `frametime` de los guiones.
    ultimo: f32,
    /// Tamaño del último cuadro pintado; `None` = aún ninguno.
    pintada: Option<[u32; 2]>,
    /// Ratón global y esquina de esta pantalla en el escritorio.
    raton: Option<(Arc<Raton>, [i32; 2])>,
    /// Esta pantalla es solo una parte de un fondo extendido.
    trozo: Option<Trozo>,
    /// Ratón en la pantalla (0 a 1, `y` hacia abajo), suavizado; y el del cuadro anterior.
    puntero: [f32; 2],
    puntero_anterior: [f32; 2],
    /// Último punto conocido del ratón en esta pantalla: hacia donde va `puntero`.
    puntero_meta: [f32; 2],
}

impl EscenaGpu {
    pub fn subir(gpu: &Gpu, escena: Escena) -> Self {
        Self::subir_a(gpu, escena, 30)
    }

    /// Como [`Self::subir`], para una pantalla a `fps` cuadros por segundo.
    pub fn subir_a(gpu: &Gpu, mut escena: Escena, fps: u32) -> Self {
        let mut vistas: HashMap<*const Textura, Vec<wgpu::TextureView>> = HashMap::new();
        let orden = orden_de_capas(&escena.capas);
        let usadas: BTreeSet<i64> = escena.capas.iter().flat_map(dependencias).collect();
        let mut salidas = Salidas::new();
        let mut capas: Vec<Option<CapaGpu>> = escena.capas.iter().map(|_| None).collect();
        for &i in &orden {
            let capa = &escena.capas[i];
            let g = capa_gpu(gpu, capa, &mut vistas, &salidas, fps);
            if usadas.contains(&capa.id) {
                salidas.insert(
                    capa.id,
                    (g.salida.clone(), efectos::resolucion(&capa.textura)),
                );
            }
            capas[i] = Some(g);
        }
        let capas = capas.into_iter().flatten().collect();
        let mut ligeras = Ligeras::new();
        for p in &mut escena.particulas {
            subir_y_aligerar(gpu, &mut p.definicion, &mut vistas, &mut ligeras);
        }
        let particulas = escena
            .particulas
            .iter()
            .enumerate()
            .map(|(i, p)| {
                let mut subir = |d: &Definicion| {
                    let t = &d.material.textura;
                    vistas
                        .entry(Arc::as_ptr(t))
                        .or_insert_with(|| gpu.subir_imagenes(t))[0]
                        .clone()
                };
                ParticulasGpu::nuevas(
                    gpu,
                    p.clone(),
                    &mut subir,
                    0x9E37_79B9 ^ u32::try_from(i).unwrap_or(0),
                )
            })
            .collect();
        let mundo = MundoGpu::nuevo(gpu, &escena.mundo, &mut vistas);
        // Todo lo suyo está ya en la GPU.
        escena.mundo.objetos = Vec::new();
        aligerar_capas(&mut escena.capas, &mut ligeras);
        let guiones = Guiones::nuevos(&escena);
        if let Some(g) = &guiones {
            for aviso in &g.avisos {
                eprintln!("wallux-render: {aviso}");
            }
        }
        Self {
            escena,
            capas,
            orden,
            usadas,
            salidas,
            copia: None,
            particulas,
            bloom: None,
            mundo,
            guiones,
            audio: None,
            ultimo: 0.0,
            pintada: None,
            raton: None,
            trozo: None,
            puntero: [0.5, 0.5],
            puntero_anterior: [0.5, 0.5],
            puntero_meta: [0.5, 0.5],
        }
    }

    /// Los sonidos que los guiones arrancaron o pararon desde la última vez.
    pub fn sonidos_pedidos(&mut self) -> Vec<(String, bool)> {
        let guiones = self.guiones.as_mut();
        guiones.map_or_else(Vec::new, |g| std::mem::take(&mut g.sonidos))
    }

    /// ¿Cambia con el tiempo? Si no, basta con pintarla una vez.
    pub fn animada(&self) -> bool {
        self.continua() || self.guiones.is_some() || (self.raton.is_some() && self.usa_raton())
    }

    /// Cambia en cada cuadro (sin contar los guiones, que pueden quedarse quietos).
    fn continua(&self) -> bool {
        self.escena.capas.iter().any(|c| {
            c.textura.animada()
                || c.animadas.iter().any(|(_, a)| a.viva(self.ultimo))
                || c.marioneta
                    .as_ref()
                    .is_some_and(|m| m.animada(&c.animaciones))
        }) || self
            .capas
            .iter()
            .any(|c| c.efectos.as_ref().is_some_and(EfectosGpu::animados))
            || self.capas.iter().any(|c| c.video.is_some())
            || !self.particulas.is_empty()
            || self.escena.temblor.is_some()
            || self.mundo.is_some()
    }

    /// Toma el audio del equipo para las escenas que reaccionan al sonido.
    pub fn con_audio(&mut self, audio: Arc<Audio>) {
        self.audio = Some(audio);
    }

    /// Sigue al ratón (`raton` global; la pantalla empieza en `origen` del escritorio).
    pub fn con_raton(&mut self, raton: Arc<Raton>, origen: [i32; 2]) {
        self.raton = Some((raton, origen));
    }

    /// Pinta solo la parte de un fondo extendido que toca a esta pantalla. Las escenas en
    /// perspectiva no se reparten: su cámara se abre a cada pantalla.
    pub fn con_trozo(&mut self, trozo: Trozo) {
        self.trozo = self.escena.mundo.camara.is_none().then_some(trozo);
    }

    /// Si algo de la escena se mueve con el ratón.
    pub fn usa_raton(&self) -> bool {
        let parallax = self
            .escena
            .parallax
            .is_some_and(|p| p.cantidad * p.influencia != 0.0)
            && self
                .escena
                .capas
                .iter()
                .any(|c| c.profundidad != [0.0, 0.0]);
        parallax
            || self
                .capas
                .iter()
                .any(|c| c.efectos.as_ref().is_some_and(EfectosGpu::usa_raton))
            || self.guiones.is_some()
            || self.particulas.iter().any(ParticulasGpu::usa_raton)
    }

    /// Acerca el puntero suavizado al ratón. Devuelve `true` si se movió.
    fn seguir_raton(&mut self, tam: [u32; 2], dt: f32) -> bool {
        if let Some((raton, origen)) = &self.raton
            && let Some(p) = raton.en_pantalla(*origen, tam)
        {
            self.puntero_meta = p;
        }
        self.puntero_anterior = self.puntero;
        let retardo = self.escena.parallax.map_or(0.0, |p| p.retardo);
        let k = if retardo <= 0.0 {
            1.0
        } else {
            1.0 - (-dt / retardo).exp()
        };
        for i in 0..2 {
            self.puntero[i] += (self.puntero_meta[i] - self.puntero[i]) * k;
        }
        let [a, b] = self.puntero_anterior;
        (self.puntero[0] - a).abs() > 1e-4 || (self.puntero[1] - b).abs() > 1e-4
    }

    /// Sitio de la capa `i` con el parallax y el temblor de la cámara.
    fn colocar(&self, i: usize, segundos: f32) -> Colocacion {
        let mut sitio = self.escena.colocacion(i);
        let [x, y] = self.movimiento(sitio.profundidad, segundos);
        sitio.centro[0] += x;
        sitio.centro[1] += y;
        sitio
    }

    /// Cuánto mueven el parallax y el temblor a algo con esa profundidad.
    fn movimiento(&self, profundidad: [f32; 2], segundos: f32) -> [f32; 2] {
        let mut d = self.parallax(profundidad);
        if let Some(t) = self.escena.temblor {
            let [x, y] = t.en(segundos);
            d[0] += x * self.escena.ancho;
            d[1] += y * self.escena.alto;
        }
        d
    }

    /// Sube la posición, el color y (si es marioneta) la malla de cada capa.
    fn preparar_capas(&self, gpu: &Gpu, vista: &Vista, segundos: f32) -> Vec<CapaLista> {
        let mut listas = Vec::with_capacity(self.capas.len());
        for (i, (capa, g)) in self.escena.capas.iter().zip(&self.capas).enumerate() {
            let sitio = self.colocar(i, segundos);
            let (imagen, uv_imagen) = capa.textura.uv_en(segundos);
            // Con copia previa, la capa pinta esa copia entera.
            let uv = if g.previo.is_some() {
                [0.0, 0.0, 1.0, 1.0]
            } else {
                uv_imagen
            };
            let esquinas = esquinas(capa.tam, &sitio, vista, uv);
            let [r, v, a] = capa.color;
            #[allow(clippy::cast_precision_loss)] // opción pequeña
            let datos = Uniforme {
                esquinas,
                color: [r, v, a, capa.alfa],
                extra: [capa.modo_mezcla as f32, 0.0, 0.0, 0.0],
            };
            gpu.cola
                .write_buffer(&g.uniforme, 0, bytemuck::bytes_of(&datos));
            let parte = match &g.malla {
                Some(malla) => malla.preparar(gpu, capa, &sitio, vista, segundos),
                None => visible(&esquinas),
            };
            listas.push(CapaLista {
                imagen,
                uv_imagen,
                esquinas,
                parte,
                visible: sitio.visible && capa.alfa > 0.0 && capa.clase != Clase::Grupo,
            });
        }
        listas
    }

    /// Copia previa, vídeo y efectos de la capa `i`.
    fn efectos_de_capa(
        &self,
        gpu: &Gpu,
        codificador: &mut wgpu::CommandEncoder,
        i: usize,
        lista: &CapaLista,
        entorno: &Entorno<'_>,
        lienzo: Option<&wgpu::TextureView>,
    ) {
        let g = &self.capas[i];
        if let Some(p) = &g.previo {
            if let Some(lienzo) = lienzo {
                let grupo = gpu.grupo_de_capa(&p.uniforme, lienzo, &gpu.muestreo_sujeto);
                // De recorte a UV del lienzo.
                let uv = lista
                    .esquinas
                    .map(|[x, y, ..]| [x * 0.5 + 0.5, 0.5 - y * 0.5]);
                p.pintar(gpu, codificador, &grupo, uv);
            } else if let Some(grupo) = p.grupos.get(lista.imagen) {
                let [u0, v0, u1, v1] = lista.uv_imagen;
                let uv = [[u0, v0], [u1, v0], [u0, v1], [u1, v1]];
                p.pintar(gpu, codificador, grupo, uv);
            }
        }
        if let Some(e) = &g.efectos {
            let capa = &self.escena.capas[i];
            // Lo que otra capa usa hace falta entero.
            let visible = lista.parte.filter(|_| !self.usadas.contains(&capa.id));
            let quieta = g.previo.is_none()
                && g.video.is_none()
                && !capa.textura.animada()
                && dependencias(capa).next().is_none();
            e.pintar(gpu, codificador, entorno, visible, quieta);
        }
    }

    /// Desplazamiento de una capa por el parallax, en unidades de escena.
    fn parallax(&self, profundidad: [f32; 2]) -> [f32; 2] {
        let Some(p) = self.escena.parallax else {
            return [0.0, 0.0];
        };
        // Aproximación: con cantidad y profundidad 1, el ratón en un borde mueve la capa un 5 %
        // del tamaño de la escena hacia el lado contrario.
        let k = p.cantidad * p.influencia * 0.1;
        [
            -(self.puntero[0] - 0.5) * profundidad[0] * k * self.escena.ancho,
            (self.puntero[1] - 0.5) * profundidad[1] * k * self.escena.alto,
        ]
    }

    /// Si la escena reacciona al sonido (y hay que capturarlo).
    pub fn usa_audio(&self) -> bool {
        self.capas
            .iter()
            .any(|c| c.efectos.as_ref().is_some_and(EfectosGpu::usa_audio))
            || self.guiones.as_ref().is_some_and(Guiones::usa_audio)
    }

    /// Corre los guiones de SceneScript y aplica lo que cambien a las capas.
    /// Devuelve `true` si algo cambió.
    fn guiones(&mut self, gpu: &Gpu, tam: [u32; 2], segundos: f32, audio: &Espectro) -> bool {
        let dt = (segundos - self.ultimo).max(0.0);
        self.ultimo = segundos;
        let movido = self.seguir_raton(tam, dt);
        for capa in &mut self.escena.capas {
            for (propiedad, a) in capa.animadas.clone() {
                let v = a.en(segundos);
                let cambio = match (propiedad, v.as_slice()) {
                    (Propiedad::Alfa, [x, ..]) => Cambio::Numero(*x),
                    (_, [x, y, z, ..]) => Cambio::Vector([*x, *y, *z]),
                    _ => continue,
                };
                crate::guiones::aplicar(capa, propiedad, cambio);
            }
        }
        let Some(g) = &mut self.guiones else {
            return movido && self.usa_raton();
        };
        let cambios = g.cuadro(&Marco {
            segundos,
            dt,
            dia: hora_del_dia(),
            tam,
            escena: [self.escena.ancho, self.escena.alto],
            puntero: self.puntero,
            audio,
        });
        for aviso in g.avisos.drain(..) {
            eprintln!("wallux-render: {aviso}");
        }
        let mut rehacer = Vec::new();
        let mut cambio_algo = movido && self.usa_raton();
        for (i, propiedad, cambio) in cambios {
            if crate::guiones::aplicar(&mut self.escena.capas[i], propiedad, cambio) {
                cambio_algo = true;
                if propiedad == Propiedad::Texto {
                    rehacer.push(i);
                }
            }
        }
        rehacer.dedup();
        for i in rehacer {
            let capa = &mut self.escena.capas[i];
            let Some(vivo) = &capa.texto else { continue };
            match escena::texto::rasterizar(&vivo.ttf, &vivo.valor, &vivo.ajustes) {
                Ok(t) => {
                    #[allow(clippy::cast_precision_loss)] // tamaños de textura
                    let tam_texto = [t.ancho as f32, t.alto as f32];
                    capa.tam = tam_texto;
                    capa.textura = Arc::new(t);
                    self.capas[i] = capa_gpu(gpu, capa, &mut HashMap::new(), &self.salidas, 30);
                }
                Err(e) => eprintln!("wallux-render: texto de «{}»: {e}", capa.nombre),
            }
        }
        cambio_algo
    }

    /// Pinta la escena en `destino` (de tamaño `tam`) en el segundo `t`. No espera a la GPU.
    /// Devuelve `false` si no hizo falta pintar porque nada cambió desde el último cuadro.
    #[allow(clippy::too_many_lines)] // los pasos de un cuadro, en orden
    pub fn pintar(
        &mut self,
        gpu: &Gpu,
        destino: &wgpu::TextureView,
        tam: [u32; 2],
        encaje: Encaje,
        segundos: f32,
    ) -> bool {
        let audio = self.audio.as_ref().map(|a| a.leer()).unwrap_or_default();
        // Extendida, el ratón y los guiones ven el conjunto de pantallas como una sola.
        let total = self.trozo.map_or(tam, |t| t.total);
        let cambio = self.guiones(gpu, total, segundos, &audio);
        // Un reloj solo cambia una vez por minuto: si nada se movió, ni se pinta ni se envía.
        if !cambio && !self.continua() && self.pintada == Some(tam) {
            return false;
        }
        self.pintada = Some(tam);
        self.escena.mover_enganches(segundos);
        for (p, o) in self.particulas.iter_mut().zip(&self.escena.particulas) {
            p.objeto.enganche.clone_from(&o.enganche);
        }
        let e = &self.escena;
        // En perspectiva no hay bandas ni recortes: la cámara se abre a lo que mida la pantalla.
        let encaje = if e.mundo.camara.is_some() {
            Encaje::Estirar
        } else {
            encaje
        };
        let entera = Vista::nueva([e.ancho, e.alto], total, encaje);
        let vista = self.trozo.map_or(entera, |t| entera.trozo(t, tam));
        let cuadro = mundo::cuadro(&e.mundo, &vista, tam, segundos);
        #[allow(clippy::cast_precision_loss)] // tamaño de pantalla
        let camara = (e.mundo.camara.is_some())
            .then(|| (cuadro.vista(), tam[0] as f32 / tam[1].max(1) as f32));
        let listas = self.preparar_capas(gpu, &vista, segundos);
        let mut codificador =
            gpu.dispositivo
                .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                    label: Some("cuadro"),
                });
        let sitios: Vec<Colocacion> = self
            .particulas
            .iter()
            .map(|p| {
                let mut c = e.en_padre(
                    p.objeto.padre,
                    p.objeto.enganche.as_ref(),
                    p.objeto.colocacion(),
                );
                let [x, y] = self.movimiento(c.profundidad, segundos);
                c.centro[0] += x;
                c.centro[1] += y;
                c
            })
            .collect();
        let raton = [
            entera.centro[0] + (self.puntero[0] * 2.0 - 1.0) * entera.medio[0],
            entera.centro[1] - (self.puntero[1] * 2.0 - 1.0) * entera.medio[1],
        ];
        for (p, sitio) in self.particulas.iter_mut().zip(&sitios) {
            p.preparar(gpu, &vista, segundos, sitio, raton, camara);
        }
        for g in &mut self.capas {
            if let Some((video, destino)) = &mut g.video {
                video.subir(gpu, destino);
            }
        }
        let e = &self.escena;
        let entorno = Entorno {
            segundos,
            dia: hora_del_dia(),
            audio: &audio,
            puntero: self.puntero,
            puntero_anterior: self.puntero_anterior,
        };
        for &i in &self.orden {
            let capa = &e.capas[i];
            if capa.clase != Clase::Captura && (listas[i].visible || self.usadas.contains(&capa.id))
            {
                self.efectos_de_capa(gpu, &mut codificador, i, &listas[i], &entorno, None);
            }
        }
        if let Some(ajustes) = e.bloom
            && self.bloom.as_ref().is_none_or(|b| b.tam != tam)
        {
            self.bloom = Some(crate::bloom::BloomGpu::nuevo(gpu, ajustes, tam));
        }
        if e.capas.iter().any(lee_lo_de_debajo)
            && self.copia.as_ref().is_none_or(|(v, _)| {
                let t = v.texture();
                [t.width(), t.height()] != tam
            })
        {
            self.copia = Some(copia_de_lienzo(gpu, tam));
        }
        let lienzo = self.bloom.as_ref().map_or(destino, |b| b.escena());
        let [r, g, b] = e.fondo.map(f64::from);
        let mut load = wgpu::LoadOp::Clear(wgpu::Color { r, g, b, a: 1.0 });
        // La escena se pinta por tramos: una capa que lee lo de debajo obliga a cerrar el pase.
        let mut desde = 0;
        if let Some(m) = &mut self.mundo {
            let fondo = wgpu::Color { r, g, b, a: 1.0 };
            m.preparar(gpu, &mut codificador, &cuadro, tam, &entorno, fondo);
        }
        // Si faltan por pintar las partículas que van justo antes del tramo.
        let mut primeras = true;
        for i in 0..=e.capas.len() {
            if let Some(m) = self.mundo.as_ref().filter(|m| m.hay_en(i)) {
                // Los modelos van antes que las partículas de su mismo sitio.
                let tramo = Tramo {
                    rango: desde..i,
                    primeras: primeras && i > desde,
                    ultimas: false,
                };
                self.tramo(gpu, &mut codificador, lienzo, load, &listas, &tramo);
                m.pintar(&mut codificador, lienzo, i);
                load = wgpu::LoadOp::Load;
                desde = i;
                primeras = true;
            }
            if i == e.capas.len() {
                break;
            }
            let captura = e.capas[i].clase == Clase::Captura;
            let usada = self.usadas.contains(&e.capas[i].id);
            if !(listas[i].visible && lee_lo_de_debajo(&e.capas[i]) || captura && usada) {
                continue;
            }
            let tramo = Tramo {
                rango: desde..i,
                primeras,
                ultimas: true,
            };
            self.tramo(gpu, &mut codificador, lienzo, load, &listas, &tramo);
            load = wgpu::LoadOp::Load;
            desde = i;
            primeras = false;
            if captura {
                self.efectos_de_capa(gpu, &mut codificador, i, &listas[i], &entorno, Some(lienzo));
            }
            if con_mezcla(&e.capas[i])
                && let Some((copia, _)) = &self.copia
            {
                codificador.copy_texture_to_texture(
                    lienzo.texture().as_image_copy(),
                    copia.texture().as_image_copy(),
                    copia.texture().size(),
                );
            }
        }
        self.tramo(
            gpu,
            &mut codificador,
            lienzo,
            load,
            &listas,
            &Tramo {
                rango: desde..e.capas.len(),
                primeras,
                ultimas: true,
            },
        );
        if let Some(b) = &self.bloom {
            b.pintar(&mut codificador, destino);
        }
        gpu.cola.submit([codificador.finish()]);
        true
    }

    /// Pinta las capas de `rango` y las partículas que van tras cada una (y, en el primer tramo,
    /// las que van antes de todas).
    fn tramo(
        &self,
        gpu: &Gpu,
        codificador: &mut wgpu::CommandEncoder,
        lienzo: &wgpu::TextureView,
        load: wgpu::LoadOp<wgpu::Color>,
        listas: &[CapaLista],
        tramo: &Tramo,
    ) {
        let mut pase = pase_sobre(codificador, lienzo, load);
        let particulas = |pase: &mut wgpu::RenderPass<'_>, despues_de: usize| {
            for p in self
                .particulas
                .iter()
                .filter(|p| p.despues_de == despues_de)
            {
                p.dibujar(gpu, pase);
            }
        };
        if tramo.primeras {
            particulas(&mut pase, tramo.rango.start);
        }
        for i in tramo.rango.clone() {
            let (capa, g) = (&self.escena.capas[i], &self.capas[i]);
            if listas[i].visible {
                let imagen = listas[i].imagen.min(g.grupos.len().saturating_sub(1));
                pase.set_bind_group(0, &g.grupos[imagen], &[]);
                let fondo = self.copia.as_ref().filter(|_| con_mezcla(capa));
                if let Some((_, grupo)) = fondo {
                    pase.set_bind_group(1, grupo, &[]);
                }
                let aditiva =
                    g.mezcla == Mezcla::Aditiva || MODOS_ADITIVOS.contains(&capa.modo_mezcla);
                pase.set_pipeline(match (fondo.is_some(), g.malla.is_some(), aditiva) {
                    (true, false, _) => &gpu.fondo,
                    (true, true, _) => &gpu.malla_fondo,
                    (false, false, false) => &gpu.alfa,
                    (false, false, true) => &gpu.aditiva,
                    (false, true, false) => &gpu.malla_alfa,
                    (false, true, true) => &gpu.malla_aditiva,
                });
                if let Some(malla) = &g.malla {
                    pase.set_vertex_buffer(0, malla.vertices.slice(..));
                    pase.set_index_buffer(malla.indices.slice(..), wgpu::IndexFormat::Uint16);
                    pase.draw_indexed(0..malla.cuantos, 0, 0..1);
                } else {
                    pase.draw(0..6, 0..1);
                }
            }
            if tramo.ultimas || i + 1 < tramo.rango.end {
                particulas(&mut pase, i + 1);
            }
        }
    }
}

/// Lo que hace falta para pintar una capa en este cuadro.
struct CapaLista {
    /// Imagen de su textura (GIF de varias hojas) y la parte que toca.
    imagen: usize,
    uv_imagen: [f32; 4],
    esquinas: [[f32; 4]; 4],
    /// Parte de su textura que cae dentro de la pantalla.
    parte: Option<efectos::Visible>,
    visible: bool,
}

/// Parte de la textura de una capa que cae dentro de la pantalla, en UV, a partir de sus
/// `esquinas` (arriba izquierda, arriba derecha, abajo izquierda…) en recorte y UV.
fn visible(esquinas: &[[f32; 4]; 4]) -> Option<efectos::Visible> {
    let [origen, derecha, abajo, _] = *esquinas;
    let eje_x = [derecha[0] - origen[0], derecha[1] - origen[1]];
    let eje_y = [abajo[0] - origen[0], abajo[1] - origen[1]];
    let det = eje_x[0] * eje_y[1] - eje_x[1] * eje_y[0];
    if det.abs() < 1e-9 {
        return None;
    }
    let mut caja = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
    for [x, y] in [[-1.0, -1.0], [1.0, -1.0], [-1.0, 1.0], [1.0, 1.0]] {
        let (dx, dy) = (x - origen[0], y - origen[1]);
        let lado = (dx * eje_y[1] - dy * eje_y[0]) / det;
        let alto = (dy * eje_x[0] - dx * eje_x[1]) / det;
        for k in 0..2 {
            let uv = origen[k + 2]
                + lado * (derecha[k + 2] - origen[k + 2])
                + alto * (abajo[k + 2] - origen[k + 2]);
            caja[k] = caja[k].min(uv);
            caja[k + 2] = caja[k + 2].max(uv);
        }
    }
    Some(efectos::Visible {
        uv: caja,
        casillas: None,
    })
}

/// Si se mezcla con lo de debajo de una forma que la GPU no hace sola.
fn con_mezcla(capa: &Capa) -> bool {
    capa.modo_mezcla != 0 && !MODOS_ADITIVOS.contains(&capa.modo_mezcla)
}

fn lee_lo_de_debajo(capa: &Capa) -> bool {
    capa.clase == Clase::Captura || con_mezcla(capa)
}

/// Textura del tamaño del lienzo y su grupo para las mezclas.
fn copia_de_lienzo(gpu: &Gpu, tam: [u32; 2]) -> (wgpu::TextureView, wgpu::BindGroup) {
    let vista = efectos::textura_destino(gpu, tam);
    let grupo = gpu
        .dispositivo
        .create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("fondo"),
            layout: &gpu.disposicion_fondo,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(&vista),
            }],
        });
    (vista, grupo)
}

/// Fracción del día (0 a medianoche, 0.5 a mediodía) en UTC: los fondos que la usan la toman
/// como aproximada, y así no hace falta leer la zona horaria.
fn hora_del_dia() -> f32 {
    let segundos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() % 86_400);
    #[allow(clippy::cast_precision_loss)] // menos de 86 400
    let fraccion = segundos as f32 / 86_400.0;
    fraccion
}

/// Textura de destino que además se puede copiar a la CPU.
pub struct Lienzo {
    pub textura: wgpu::Texture,
    pub vista: wgpu::TextureView,
    pub tam: [u32; 2],
    /// Búfer de lectura reutilizado en cada cuadro, con filas alineadas a 256 bytes.
    lectura: wgpu::Buffer,
    fila_alineada: u32,
}

impl Lienzo {
    pub fn nuevo(gpu: &Gpu, tam: [u32; 2]) -> Self {
        let textura = gpu.dispositivo.create_texture(&wgpu::TextureDescriptor {
            label: Some("lienzo"),
            size: wgpu::Extent3d {
                width: tam[0],
                height: tam[1],
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: FORMATO,
            // Las capas de composición leen lo ya pintado.
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                | wgpu::TextureUsages::COPY_SRC
                | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        let vista = textura.create_view(&wgpu::TextureViewDescriptor::default());
        let fila_alineada = (tam[0] * 4).div_ceil(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT)
            * wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
        let lectura = gpu.dispositivo.create_buffer(&wgpu::BufferDescriptor {
            label: Some("lectura"),
            size: u64::from(fila_alineada) * u64::from(tam[1]),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        Self {
            textura,
            vista,
            tam,
            lectura,
            fila_alineada,
        }
    }

    /// Copia el lienzo a la CPU como RGBA compacto (sin relleno de filas). Espera a la GPU.
    pub fn leer(&self, gpu: &Gpu) -> Result<Vec<u8>, Error> {
        let [w, h] = self.tam;
        let fila = w * 4;
        let fila_alineada = self.fila_alineada;
        let bufer = &self.lectura;
        let mut codificador = gpu
            .dispositivo
            .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        codificador.copy_texture_to_buffer(
            self.textura.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: bufer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(fila_alineada),
                    rows_per_image: Some(h),
                },
            },
            wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
        );
        gpu.cola.submit([codificador.finish()]);
        let trozo = bufer.slice(..);
        trozo.map_async(wgpu::MapMode::Read, |_| {});
        gpu.dispositivo
            .poll(wgpu::PollType::wait_indefinitely())
            .map_err(|e| Error(format!("la GPU no terminó: {e}")))?;
        let mapeado = trozo
            .get_mapped_range()
            .map_err(|e| Error(format!("no se pudo leer el lienzo: {e}")))?;
        let mut salida = Vec::with_capacity((fila * h) as usize);
        for y in 0..h as usize {
            let inicio = y * fila_alineada as usize;
            salida.extend_from_slice(&mapeado[inicio..inicio + fila as usize]);
        }
        drop(mapeado);
        bufer.unmap();
        Ok(salida)
    }
}
