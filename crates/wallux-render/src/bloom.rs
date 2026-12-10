//! Resplandor (`general.bloom`) de la escena entera: la escena se pinta en una textura propia, lo
//! que pasa del umbral se difumina a media resolución y se suma al pintar en el destino.

use escena::escena::Bloom;

use crate::gpu::{FORMATO, Gpu};

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Ajustes {
    paso: [f32; 2],
    umbral: f32,
    fuerza: f32,
}

struct Pase {
    tuberia: usize,
    grupo: wgpu::BindGroup,
    destino: Option<usize>,
}

pub struct BloomGpu {
    pub tam: [u32; 2],
    /// 0 = la escena (tamaño completo); 1 y 2 = ida y vuelta a media resolución.
    texturas: [wgpu::TextureView; 3],
    tuberias: [wgpu::RenderPipeline; 3],
    pases: Vec<Pase>,
}

fn textura(gpu: &Gpu, tam: [u32; 2]) -> wgpu::TextureView {
    gpu.dispositivo
        .create_texture(&wgpu::TextureDescriptor {
            label: Some("bloom"),
            size: wgpu::Extent3d {
                width: tam[0].max(1),
                height: tam[1].max(1),
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: FORMATO,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                | wgpu::TextureUsages::TEXTURE_BINDING
                | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
            texture_binding_view_dimension: None,
        })
        .create_view(&wgpu::TextureViewDescriptor::default())
}

fn disposicion(gpu: &Gpu) -> wgpu::BindGroupLayout {
    let textura = |binding| wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::FRAGMENT,
        ty: wgpu::BindingType::Texture {
            sample_type: wgpu::TextureSampleType::Float { filterable: true },
            view_dimension: wgpu::TextureViewDimension::D2,
            multisampled: false,
        },
        count: None,
    };
    gpu.dispositivo
        .create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("bloom"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                textura(1),
                textura(2),
                wgpu::BindGroupLayoutEntry {
                    binding: 3,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        })
}

fn tuberias(gpu: &Gpu, disposicion: &wgpu::BindGroupLayout) -> [wgpu::RenderPipeline; 3] {
    let modulo = gpu
        .dispositivo
        .create_shader_module(wgpu::include_wgsl!("bloom.wgsl"));
    let layout = gpu
        .dispositivo
        .create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("bloom"),
            bind_group_layouts: &[Some(disposicion)],
            immediate_size: 0,
        });
    ["umbral", "desenfoque", "componer"].map(|entrada| {
        gpu.dispositivo
            .create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("bloom"),
                layout: Some(&layout),
                vertex: wgpu::VertexState {
                    module: &modulo,
                    entry_point: Some("vertice"),
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                    buffers: &[],
                },
                primitive: wgpu::PrimitiveState::default(),
                depth_stencil: None,
                multisample: wgpu::MultisampleState::default(),
                fragment: Some(wgpu::FragmentState {
                    module: &modulo,
                    entry_point: Some(entrada),
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format: FORMATO,
                        blend: None,
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                multiview_mask: None,
                cache: None,
            })
    })
}

impl BloomGpu {
    pub fn nuevo(gpu: &Gpu, ajustes: Bloom, tam: [u32; 2]) -> Self {
        let medio = [tam[0].div_ceil(2), tam[1].div_ceil(2)];
        let texturas = [textura(gpu, tam), textura(gpu, medio), textura(gpu, medio)];
        let disposicion = disposicion(gpu);
        let tuberias = tuberias(gpu, &disposicion);
        #[allow(clippy::cast_precision_loss)] // tamaños de pantalla
        let texel = [1.0 / medio[0].max(1) as f32, 1.0 / medio[1].max(1) as f32];
        let grupo = |paso: [f32; 2], t0: usize, t1: usize| {
            let uniforme = wgpu::util::DeviceExt::create_buffer_init(
                &gpu.dispositivo,
                &wgpu::util::BufferInitDescriptor {
                    label: Some("bloom"),
                    contents: bytemuck::bytes_of(&Ajustes {
                        paso,
                        umbral: ajustes.umbral,
                        fuerza: ajustes.fuerza,
                    }),
                    usage: wgpu::BufferUsages::UNIFORM,
                },
            );
            gpu.dispositivo
                .create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some("bloom"),
                    layout: &disposicion,
                    entries: &[
                        wgpu::BindGroupEntry {
                            binding: 0,
                            resource: uniforme.as_entire_binding(),
                        },
                        wgpu::BindGroupEntry {
                            binding: 1,
                            resource: wgpu::BindingResource::TextureView(&texturas[t0]),
                        },
                        wgpu::BindGroupEntry {
                            binding: 2,
                            resource: wgpu::BindingResource::TextureView(&texturas[t1]),
                        },
                        wgpu::BindGroupEntry {
                            binding: 3,
                            resource: wgpu::BindingResource::Sampler(&gpu.muestreo_sujeto),
                        },
                    ],
                })
        };
        let pases = vec![
            Pase {
                tuberia: 0,
                // La segunda textura no se lee, pero no puede ser el destino.
                grupo: grupo([0.0; 2], 0, 2),
                destino: Some(1),
            },
            Pase {
                tuberia: 1,
                grupo: grupo([texel[0], 0.0], 1, 0),
                destino: Some(2),
            },
            Pase {
                tuberia: 1,
                grupo: grupo([0.0, texel[1]], 2, 0),
                destino: Some(1),
            },
            Pase {
                tuberia: 2,
                grupo: grupo([0.0; 2], 0, 1),
                destino: None,
            },
        ];
        Self {
            tam,
            texturas,
            tuberias,
            pases,
        }
    }

    /// Dónde pintar la escena antes del resplandor.
    pub fn escena(&self) -> &wgpu::TextureView {
        &self.texturas[0]
    }

    /// Añade los pases del resplandor; el resultado queda en `destino`.
    pub fn pintar(&self, codificador: &mut wgpu::CommandEncoder, destino: &wgpu::TextureView) {
        for pase in &self.pases {
            let vista = pase.destino.map_or(destino, |i| &self.texturas[i]);
            let mut p = codificador.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("bloom"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: vista,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            p.set_pipeline(&self.tuberias[pase.tuberia]);
            p.set_bind_group(0, &pase.grupo, &[]);
            p.draw(0..3, 0..1);
        }
    }
}
