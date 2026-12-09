//! Motor de Vulkan (por wgpu): sube una [`Escena`] a la GPU y la pinta en un lienzo.
//!
//! Un solo dispositivo para todas las pantallas; las texturas de la escena se suben una vez y se
//! comparten entre capas. Cada capa es un cuadrilátero con su propio uniforme.

use std::collections::HashMap;
use std::sync::Arc;

use escena::escena::{Capa, Escena, Mezcla};
use escena::marioneta::Marioneta;
use escena::tex::Textura;
use nucleo::estado::Encaje;
use wgpu::util::DeviceExt as _;

use crate::audio::{Audio, Espectro};
use crate::efectos::{EfectosGpu, Entorno};
use crate::geometria::{Vista, esquinas};
use crate::guiones::{Guiones, Marco};
use crate::mips::{self, Mipmaps};
use crate::particulas::ParticulasGpu;
use crate::raton::Raton;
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
    particulas_alfa: wgpu::RenderPipeline,
    particulas_aditiva: wgpu::RenderPipeline,
    malla_alfa: wgpu::RenderPipeline,
    malla_aditiva: wgpu::RenderPipeline,
    mipmaps: Mipmaps,
    /// La GPU admite texturas BC (DXT): las `.tex` comprimidas se suben tal cual.
    pub bc: bool,
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Uniforme {
    esquinas: [[f32; 4]; 4],
    color: [f32; 4],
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
        let (dispositivo, cola) =
            pollster::block_on(adaptador.request_device(&wgpu::DeviceDescriptor {
                label: Some("wallux"),
                memory_hints: wgpu::MemoryHints::MemoryUsage,
                required_features: if bc {
                    wgpu::Features::TEXTURE_COMPRESSION_BC
                } else {
                    wgpu::Features::empty()
                },
                ..Default::default()
            }))
            .map_err(|e| Error(format!("no se pudo abrir la GPU: {e}")))?;

        // Un fallo de validación (p. ej. un shader de WE que no traduce bien) no debe tumbar el
        // proceso: se avisa y cada sitio que puede fallar lo comprueba con un alcance de errores.
        dispositivo.on_uncaptured_error(Arc::new(|e| eprintln!("wallux-render: GPU: {e}")));
        let disposicion = disposicion_de_capa(&dispositivo);
        let [
            alfa,
            aditiva,
            particulas_alfa,
            particulas_aditiva,
            malla_alfa,
            malla_aditiva,
        ] = tuberias(&dispositivo, &disposicion);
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
            malla_alfa,
            malla_aditiva,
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
        std::iter::once(&t.rgba)
            .chain(&t.otras_imagenes)
            .map(|rgba| self.subir_rgba(t.ancho, t.alto, rgba))
            .collect()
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
fn tuberias(
    dispositivo: &wgpu::Device,
    disposicion: &wgpu::BindGroupLayout,
) -> [wgpu::RenderPipeline; 6] {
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
        attributes: &wgpu::vertex_attr_array![0 => Float32x4, 1 => Float32x4],
    })];
    let tuberia_de = |modulo: &wgpu::ShaderModule,
                      bufers: &[Option<wgpu::VertexBufferLayout<'_>>],
                      mezcla: wgpu::BlendState| {
        dispositivo.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("capa"),
            layout: Some(&layout),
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
                module: modulo,
                entry_point: Some("fragmento"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: FORMATO,
                    blend: Some(mezcla),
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
    let tuberia = |mezcla| tuberia_de(&modulo, &[], mezcla);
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
    let particulas_alfa = tuberia_de(&modulo_particulas, &instancias, mezcla_alfa);
    let particulas_aditiva = tuberia_de(&modulo_particulas, &instancias, mezcla_aditiva);
    let malla_alfa = tuberia_de(&modulo_malla, &vertices_malla, mezcla_alfa);
    let malla_aditiva = tuberia_de(&modulo_malla, &vertices_malla, mezcla_aditiva);
    [
        alfa,
        aditiva,
        particulas_alfa,
        particulas_aditiva,
        malla_alfa,
        malla_aditiva,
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
    fn preparar(&self, gpu: &Gpu, capa: &Capa, desplazamiento: [f32; 2], vista: &Vista, t: f32) {
        let Some(m) = &capa.marioneta else { return };
        let puntos = m.deformar(&m.piel(&capa.animaciones, t));
        let (seno, coseno) = capa.angulo.sin_cos();
        let datos: Vec<[f32; 4]> = puntos
            .iter()
            .zip(&m.vertices)
            .map(|(p, v)| {
                let (x, y) = (p.x * capa.escala[0], p.y * capa.escala[1]);
                let [cx, cy] = vista.a_recorte([
                    capa.centro[0] + desplazamiento[0] + x * coseno - y * seno,
                    capa.centro[1] + desplazamiento[1] + x * seno + y * coseno,
                ]);
                [cx, cy, v.uv.x, v.uv.y]
            })
            .collect();
        gpu.cola
            .write_buffer(&self.vertices, 0, bytemuck::cast_slice(&datos));
    }
}

/// Sube una capa: su textura (o la salida de sus efectos), su uniforme y sus grupos.
fn capa_gpu(
    gpu: &Gpu,
    capa: &Capa,
    vistas: &mut HashMap<*const Textura, Vec<wgpu::TextureView>>,
) -> CapaGpu {
    let mut vista = vistas
        .entry(Arc::as_ptr(&capa.textura))
        .or_insert_with(|| gpu.subir_imagenes(&capa.textura))
        .clone();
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
        match EfectosGpu::nuevos(gpu, &capa.textura, &base, &capa.efectos, vistas) {
            Ok(e) => {
                vista = vec![e.salida().clone()];
                Some(e)
            }
            Err(e) => {
                eprintln!(
                    "wallux-render: capa «{}»: {e}; se pinta sin efectos",
                    capa.nombre
                );
                None
            }
        }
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
    let uniforme = gpu.dispositivo.create_buffer(&wgpu::BufferDescriptor {
        label: Some("capa"),
        size: std::mem::size_of::<Uniforme>() as u64,
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let grupos = vista
        .iter()
        .map(|vista| {
            gpu.dispositivo
                .create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some("capa"),
                    layout: &gpu.disposicion,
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
                            resource: wgpu::BindingResource::Sampler(&muestreo),
                        },
                    ],
                })
        })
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
    }
}

/// Una escena ya subida a la GPU.
pub struct EscenaGpu {
    pub escena: Escena,
    capas: Vec<CapaGpu>,
    particulas: Vec<ParticulasGpu>,
    /// Se crea al pintar, cuando se sabe el tamaño de la salida.
    bloom: Option<crate::bloom::BloomGpu>,
    guiones: Option<Guiones>,
    /// Espectro de audio compartido con la captura; `None` = silencio.
    audio: Option<Arc<Audio>>,
    /// Segundo del último cuadro, para el `frametime` de los guiones.
    ultimo: f32,
    /// Tamaño del último cuadro pintado; `None` = aún ninguno.
    pintada: Option<[u32; 2]>,
    /// Ratón global y esquina de esta pantalla en el escritorio.
    raton: Option<(Arc<Raton>, [i32; 2])>,
    /// Ratón en la pantalla (0 a 1, `y` hacia abajo), suavizado; y el del cuadro anterior.
    puntero: [f32; 2],
    puntero_anterior: [f32; 2],
    /// Último punto conocido del ratón en esta pantalla: hacia donde va `puntero`.
    puntero_meta: [f32; 2],
}

impl EscenaGpu {
    pub fn subir(gpu: &Gpu, escena: Escena) -> Self {
        let mut vistas: HashMap<*const Textura, Vec<wgpu::TextureView>> = HashMap::new();
        let capas = escena
            .capas
            .iter()
            .map(|capa| capa_gpu(gpu, capa, &mut vistas))
            .collect();
        let particulas = escena
            .particulas
            .iter()
            .enumerate()
            .map(|(i, p)| {
                let vista = vistas
                    .entry(Arc::as_ptr(&p.definicion.textura))
                    .or_insert_with(|| gpu.subir_imagenes(&p.definicion.textura));
                ParticulasGpu::nuevas(
                    gpu,
                    p.clone(),
                    &vista[0],
                    0x9E37_79B9 ^ u32::try_from(i).unwrap_or(0),
                )
            })
            .collect();
        let guiones = Guiones::nuevos(&escena.capas);
        if let Some(g) = &guiones {
            for aviso in &g.avisos {
                eprintln!("wallux-render: {aviso}");
            }
        }
        Self {
            escena,
            capas,
            particulas,
            bloom: None,
            guiones,
            audio: None,
            ultimo: 0.0,
            pintada: None,
            raton: None,
            puntero: [0.5, 0.5],
            puntero_anterior: [0.5, 0.5],
            puntero_meta: [0.5, 0.5],
        }
    }

    /// ¿Cambia con el tiempo? Si no, basta con pintarla una vez.
    pub fn animada(&self) -> bool {
        self.continua() || self.guiones.is_some() || (self.raton.is_some() && self.usa_raton())
    }

    /// Cambia en cada cuadro (sin contar los guiones, que pueden quedarse quietos).
    fn continua(&self) -> bool {
        self.escena.capas.iter().any(|c| {
            c.textura.animada()
                || c.marioneta
                    .as_ref()
                    .is_some_and(|m| m.animada(&c.animaciones))
        }) || self
            .capas
            .iter()
            .any(|c| c.efectos.as_ref().is_some_and(EfectosGpu::animados))
            || !self.particulas.is_empty()
            || self.escena.temblor.is_some()
    }

    /// Toma el audio del equipo para las escenas que reaccionan al sonido.
    pub fn con_audio(&mut self, audio: Arc<Audio>) {
        self.audio = Some(audio);
    }

    /// Sigue al ratón (`raton` global; la pantalla empieza en `origen` del escritorio).
    pub fn con_raton(&mut self, raton: Arc<Raton>, origen: [i32; 2]) {
        self.raton = Some((raton, origen));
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

    /// Sube la posición, el color y (si es marioneta) la malla de cada capa. Devuelve qué imagen
    /// de su textura toca pintar en cada una.
    fn preparar_capas(&self, gpu: &Gpu, vista: &Vista, segundos: f32) -> Vec<usize> {
        let mut imagenes = Vec::with_capacity(self.capas.len());
        for (capa, g) in self.escena.capas.iter().zip(&self.capas) {
            let (imagen, uv) = capa.textura.uv_en(segundos);
            imagenes.push(imagen.min(g.grupos.len().saturating_sub(1)));
            let mut desplazamiento = self.parallax(capa);
            if let Some(t) = self.escena.temblor {
                let [x, y] = t.en(segundos);
                desplazamiento[0] += x * self.escena.ancho;
                desplazamiento[1] += y * self.escena.alto;
            }
            let datos = uniforme(capa, desplazamiento, vista, uv);
            gpu.cola
                .write_buffer(&g.uniforme, 0, bytemuck::bytes_of(&datos));
            if let Some(malla) = &g.malla {
                malla.preparar(gpu, capa, desplazamiento, vista, segundos);
            }
        }
        imagenes
    }

    /// Desplazamiento de una capa por el parallax, en unidades de escena.
    fn parallax(&self, capa: &Capa) -> [f32; 2] {
        let Some(p) = self.escena.parallax else {
            return [0.0, 0.0];
        };
        // Aproximación: con cantidad y profundidad 1, el ratón en un borde mueve la capa un 5 %
        // del tamaño de la escena hacia el lado contrario.
        let k = p.cantidad * p.influencia * 0.1;
        [
            -(self.puntero[0] - 0.5) * capa.profundidad[0] * k * self.escena.ancho,
            (self.puntero[1] - 0.5) * capa.profundidad[1] * k * self.escena.alto,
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
                    self.capas[i] = capa_gpu(gpu, capa, &mut HashMap::new());
                }
                Err(e) => eprintln!("wallux-render: texto de «{}»: {e}", capa.nombre),
            }
        }
        cambio_algo
    }

    /// Pinta la escena en `destino` (de tamaño `tam`) en el segundo `t`. No espera a la GPU.
    /// Devuelve `false` si no hizo falta pintar porque nada cambió desde el último cuadro.
    pub fn pintar(
        &mut self,
        gpu: &Gpu,
        destino: &wgpu::TextureView,
        tam: [u32; 2],
        encaje: Encaje,
        segundos: f32,
    ) -> bool {
        let audio = self.audio.as_ref().map(|a| a.leer()).unwrap_or_default();
        let cambio = self.guiones(gpu, tam, segundos, &audio);
        // Un reloj solo cambia una vez por minuto: si nada se movió, ni se pinta ni se envía.
        if !cambio && !self.continua() && self.pintada == Some(tam) {
            return false;
        }
        self.pintada = Some(tam);
        let e = &self.escena;
        let vista = Vista::nueva([e.ancho, e.alto], tam, encaje);
        let imagenes = self.preparar_capas(gpu, &vista, segundos);
        let mut codificador =
            gpu.dispositivo
                .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                    label: Some("cuadro"),
                });
        for p in &mut self.particulas {
            p.preparar(gpu, &vista, segundos);
        }
        let entorno = Entorno {
            segundos,
            dia: hora_del_dia(),
            audio: &audio,
            puntero: self.puntero,
            puntero_anterior: self.puntero_anterior,
        };
        for g in &self.capas {
            if let Some(efectos) = &g.efectos {
                efectos.pintar(gpu, &mut codificador, &entorno);
            }
        }
        if let Some(ajustes) = e.bloom
            && self.bloom.as_ref().is_none_or(|b| b.tam != tam)
        {
            self.bloom = Some(crate::bloom::BloomGpu::nuevo(gpu, ajustes, tam));
        }
        let lienzo = self.bloom.as_ref().map_or(destino, |b| b.escena());
        {
            let [r, g, b] = e.fondo.map(f64::from);
            let mut pase = codificador.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("escena"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: lienzo,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color { r, g, b, a: 1.0 }),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            let particulas = |pase: &mut wgpu::RenderPass<'_>, despues_de: usize| {
                for p in self
                    .particulas
                    .iter()
                    .filter(|p| p.despues_de == despues_de)
                {
                    pase.set_pipeline(match p.mezcla() {
                        Mezcla::Alfa => &gpu.particulas_alfa,
                        Mezcla::Aditiva => &gpu.particulas_aditiva,
                    });
                    p.dibujar(pase);
                }
            };
            particulas(&mut pase, 0);
            for (i, (g, imagen)) in self.capas.iter().zip(imagenes).enumerate() {
                if !e.capas[i].visible {
                    particulas(&mut pase, i + 1);
                    continue;
                }
                pase.set_bind_group(0, &g.grupos[imagen], &[]);
                if let Some(malla) = &g.malla {
                    pase.set_pipeline(match g.mezcla {
                        Mezcla::Alfa => &gpu.malla_alfa,
                        Mezcla::Aditiva => &gpu.malla_aditiva,
                    });
                    pase.set_vertex_buffer(0, malla.vertices.slice(..));
                    pase.set_index_buffer(malla.indices.slice(..), wgpu::IndexFormat::Uint16);
                    pase.draw_indexed(0..malla.cuantos, 0, 0..1);
                } else {
                    pase.set_pipeline(match g.mezcla {
                        Mezcla::Alfa => &gpu.alfa,
                        Mezcla::Aditiva => &gpu.aditiva,
                    });
                    pase.draw(0..6, 0..1);
                }
                particulas(&mut pase, i + 1);
            }
        }
        if let Some(b) = &self.bloom {
            b.pintar(&mut codificador, destino);
        }
        gpu.cola.submit([codificador.finish()]);
        true
    }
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

fn uniforme(capa: &Capa, desplazamiento: [f32; 2], vista: &Vista, uv: [f32; 4]) -> Uniforme {
    let [r, g, b] = capa.color;
    let mut esquinas = esquinas(capa, vista, uv);
    if desplazamiento != [0.0, 0.0] {
        // La vista es afín: mover el centro es sumar lo mismo a cada esquina en recorte.
        let [x0, y0] = vista.a_recorte(capa.centro);
        let [x1, y1] = vista.a_recorte([
            capa.centro[0] + desplazamiento[0],
            capa.centro[1] + desplazamiento[1],
        ]);
        for e in &mut esquinas {
            e[0] += x1 - x0;
            e[1] += y1 - y0;
        }
    }
    Uniforme {
        esquinas,
        color: [r, g, b, capa.alfa],
    }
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
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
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
