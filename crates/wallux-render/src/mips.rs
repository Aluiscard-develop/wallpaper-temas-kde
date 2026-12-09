//! Mipmaps de las texturas de las capas: así una imagen 4K en una pantalla 1080p (o una partícula
//! pequeña) no parpadea ni se ve con dientes al reducirse.

use crate::gpu::FORMATO;

pub struct Mipmaps {
    tuberia: wgpu::RenderPipeline,
    disposicion: wgpu::BindGroupLayout,
    muestreo: wgpu::Sampler,
}

/// Niveles para una textura de `ancho`×`alto` (hasta 1×1).
pub fn niveles(ancho: u32, alto: u32) -> u32 {
    32 - ancho.max(alto).max(1).leading_zeros()
}

impl Mipmaps {
    pub fn nuevos(dispositivo: &wgpu::Device) -> Self {
        let modulo = dispositivo.create_shader_module(wgpu::include_wgsl!("mips.wgsl"));
        let disposicion = dispositivo.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("mips"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });
        let layout = dispositivo.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("mips"),
            bind_group_layouts: &[Some(&disposicion)],
            immediate_size: 0,
        });
        let tuberia = dispositivo.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("mips"),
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
                entry_point: Some("fragmento"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: FORMATO,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        });
        let muestreo = dispositivo.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("mips"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        Self {
            tuberia,
            disposicion,
            muestreo,
        }
    }

    /// Rellena los niveles 1.. de `textura` a partir del 0.
    pub fn generar(&self, dispositivo: &wgpu::Device, cola: &wgpu::Queue, textura: &wgpu::Texture) {
        let total = textura.mip_level_count();
        if total < 2 {
            return;
        }
        let vista = |nivel| {
            textura.create_view(&wgpu::TextureViewDescriptor {
                base_mip_level: nivel,
                mip_level_count: Some(1),
                ..Default::default()
            })
        };
        let mut codificador = dispositivo.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("mips"),
        });
        for nivel in 1..total {
            let origen = vista(nivel - 1);
            let destino = vista(nivel);
            let grupo = dispositivo.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("mips"),
                layout: &self.disposicion,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: wgpu::BindingResource::TextureView(&origen),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::Sampler(&self.muestreo),
                    },
                ],
            });
            let mut pase = codificador.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("mips"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &destino,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pase.set_pipeline(&self.tuberia);
            pase.set_bind_group(0, &grupo, &[]);
            pase.draw(0..3, 0..1);
        }
        cola.submit([codificador.finish()]);
    }
}

#[cfg(test)]
mod pruebas {
    #[test]
    fn cuenta_los_niveles() {
        assert_eq!(super::niveles(1, 1), 1);
        assert_eq!(super::niveles(2, 1), 2);
        assert_eq!(super::niveles(1920, 1080), 11);
        assert_eq!(super::niveles(4096, 4096), 13);
    }
}
