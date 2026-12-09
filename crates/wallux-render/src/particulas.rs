//! Partículas en la GPU: la simulación va en la CPU ([`escena::particulas`]) y cada cuadro se
//! sube un búfer de instancias (posición, tamaño, giro y color de cada una).

use escena::escena::{Mezcla, ObjetoParticulas};
use escena::particulas::Sistema;

use crate::geometria::Vista;
use crate::gpu::Gpu;

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Instancia {
    pos_tam: [f32; 4],
    color: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct UniformeVista {
    centro: [f32; 2],
    medio: [f32; 2],
    origen: [f32; 2],
    escala: [f32; 2],
    giro: [f32; 2],
    uv: [f32; 2],
}

pub struct ParticulasGpu {
    pub despues_de: usize,
    objeto: ObjetoParticulas,
    sistema: Sistema,
    instancias: wgpu::Buffer,
    vivas: u32,
    uniforme: wgpu::Buffer,
    grupo: wgpu::BindGroup,
    ultimo: Option<f32>,
}

pub const TAM_INSTANCIA: u64 = std::mem::size_of::<[f32; 8]>() as u64;

impl ParticulasGpu {
    pub fn nuevas(
        gpu: &Gpu,
        objeto: ObjetoParticulas,
        vista: &wgpu::TextureView,
        semilla: u32,
    ) -> Self {
        let sistema = Sistema::nuevo(objeto.definicion.clone(), semilla);
        let maximo = objeto.definicion.maximo.max(1) as u64;
        let instancias = gpu.dispositivo.create_buffer(&wgpu::BufferDescriptor {
            label: Some("partículas"),
            size: maximo * TAM_INSTANCIA,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let uniforme = gpu.dispositivo.create_buffer(&wgpu::BufferDescriptor {
            label: Some("partículas"),
            size: std::mem::size_of::<UniformeVista>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let grupo = gpu
            .dispositivo
            .create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("partículas"),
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
                        resource: wgpu::BindingResource::Sampler(&gpu.muestreo_sujeto),
                    },
                ],
            });
        Self {
            despues_de: objeto.despues_de,
            objeto,
            sistema,
            instancias,
            vivas: 0,
            uniforme,
            grupo,
            ultimo: None,
        }
    }

    /// Simula hasta el segundo `segundos` y sube las instancias y la vista.
    pub fn preparar(&mut self, gpu: &Gpu, vista: &Vista, segundos: f32) {
        let dt = self.ultimo.map_or(0.0, |u| (segundos - u).max(0.0));
        self.ultimo = Some(segundos);
        // Pasos de 1/30 s como mucho, para que la física no dependa de los FPS.
        let mut resto = dt;
        while resto > 0.0 {
            let paso = resto.min(1.0 / 30.0);
            self.sistema.avanzar(paso);
            resto -= paso;
        }
        let datos: Vec<Instancia> = self
            .sistema
            .particulas
            .iter()
            .map(|p| Instancia {
                pos_tam: [
                    p.posicion[0] + p.desplazamiento[0],
                    p.posicion[1] + p.desplazamiento[1],
                    p.tam,
                    p.giro,
                ],
                color: [p.color[0], p.color[1], p.color[2], p.alfa.clamp(0.0, 1.0)],
            })
            .collect();
        self.vivas = u32::try_from(datos.len()).unwrap_or(0);
        if !datos.is_empty() {
            gpu.cola
                .write_buffer(&self.instancias, 0, bytemuck::cast_slice(&datos));
        }
        let (seno, coseno) = self.objeto.angulo.sin_cos();
        let uv = self.objeto.definicion.textura.escala_uv();
        let u = UniformeVista {
            centro: vista.centro,
            medio: vista.medio,
            origen: self.objeto.origen,
            escala: self.objeto.escala,
            giro: [seno, coseno],
            uv,
        };
        gpu.cola
            .write_buffer(&self.uniforme, 0, bytemuck::bytes_of(&u));
    }

    pub fn mezcla(&self) -> Mezcla {
        self.objeto.definicion.mezcla
    }

    pub fn dibujar(&self, pase: &mut wgpu::RenderPass<'_>) {
        if self.vivas == 0 {
            return;
        }
        pase.set_bind_group(0, &self.grupo, &[]);
        pase.set_vertex_buffer(0, self.instancias.slice(..));
        pase.draw(0..6, 0..self.vivas);
    }
}
