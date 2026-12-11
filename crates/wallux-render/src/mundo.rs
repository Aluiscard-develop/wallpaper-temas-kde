//! Modelos 3D de una escena: cada pieza con el shader de su material, cámara en perspectiva,
//! luces, prueba de profundidad y reflejo en el suelo (`_rt_Reflection`).

use std::collections::HashMap;
use std::sync::Arc;

use escena::efecto::Origen;
use escena::glam::{Mat4, Vec3};
use escena::modelo::{Mezcla, Mirada, Mundo, Pieza, Vertice};
use escena::shader::{self, Tipo, Uniforme, enlace_muestreo, enlace_textura};
use escena::tex::Textura;
use wgpu::util::DeviceExt as _;

use crate::efectos::{self, Dinamico, Entorno};
use crate::geometria::Vista;
use crate::gpu::{FORMATO, Gpu};

const PROFUNDIDAD: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;
/// Tamaño del reflejo: se ve movido y desvaído, no hace falta más.
const REFLEJO: [u32; 2] = [1024, 576];
const PASO: u64 = std::mem::size_of::<Vertice>() as u64;

/// Lo que cambia cada cuadro y comparten todas las piezas.
#[derive(Clone, Copy)]
pub struct Cuadro {
    vista: Mat4,
    mirada: Mirada,
}

/// Una pieza en una de las dos pasadas (la normal y la del reflejo).
struct Pasada {
    uniforme: wgpu::Buffer,
    grupo: wgpu::BindGroup,
}

struct PiezaGpu {
    tuberia: wgpu::RenderPipeline,
    vertices: wgpu::Buffer,
    indices: wgpu::Buffer,
    cuantos: u32,
    bloque: Vec<u8>,
    dinamicos: Vec<(Uniforme, Dinamico)>,
    uniformes: Vec<Uniforme>,
    normal: Pasada,
    reflejo: Option<Pasada>,
}

struct ObjetoGpu {
    despues_de: usize,
    matriz: Mat4,
    piezas: Vec<PiezaGpu>,
}

pub struct MundoGpu {
    mundo: Mundo,
    objetos: Vec<ObjetoGpu>,
    reflejo: Option<[wgpu::TextureView; 2]>,
    profundidad: Option<wgpu::TextureView>,
}

fn textura_de_profundidad(gpu: &Gpu, tam: [u32; 2]) -> wgpu::TextureView {
    gpu.dispositivo
        .create_texture(&wgpu::TextureDescriptor {
            label: Some("profundidad"),
            size: wgpu::Extent3d {
                width: tam[0].max(1),
                height: tam[1].max(1),
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: PROFUNDIDAD,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
            texture_binding_view_dimension: None,
        })
        .create_view(&wgpu::TextureViewDescriptor::default())
}

/// Dónde va cada atributo en [`Vertice`], en bytes.
fn atributo(nombre: &str) -> u64 {
    match nombre {
        "a_Position" => 0,
        "a_Normal" => 12,
        "a_Tangent4" => 24,
        _ => 40,
    }
}

fn tuberia(
    gpu: &Gpu,
    pieza: &Pieza,
    disposicion: &wgpu::BindGroupLayout,
) -> Result<wgpu::RenderPipeline, String> {
    let t = &pieza.pase.shader;
    let vertice = efectos::modulo(gpu, &t.vertice, wgpu::naga::ShaderStage::Vertex)?;
    let fragmento = efectos::modulo(gpu, &t.fragmento, wgpu::naga::ShaderStage::Fragment)?;
    let layout = gpu
        .dispositivo
        .create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("modelo"),
            bind_group_layouts: &[Some(disposicion)],
            immediate_size: 0,
        });
    let atributos: Vec<wgpu::VertexAttribute> = t
        .atributos
        .iter()
        .map(|a| wgpu::VertexAttribute {
            format: match a.componentes {
                1 => wgpu::VertexFormat::Float32,
                2 => wgpu::VertexFormat::Float32x2,
                3 => wgpu::VertexFormat::Float32x3,
                _ => wgpu::VertexFormat::Float32x4,
            },
            offset: atributo(&a.nombre),
            shader_location: a.posicion,
        })
        .collect();
    let suma = |src_factor, dst_factor| wgpu::BlendComponent {
        src_factor,
        dst_factor,
        operation: wgpu::BlendOperation::Add,
    };
    let color = match pieza.mezcla {
        Mezcla::Opaca => None,
        Mezcla::Alfa => Some(suma(
            wgpu::BlendFactor::SrcAlpha,
            wgpu::BlendFactor::OneMinusSrcAlpha,
        )),
        Mezcla::Aditiva => Some(suma(wgpu::BlendFactor::SrcAlpha, wgpu::BlendFactor::One)),
    };
    Ok(gpu
        .dispositivo
        .create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("modelo"),
            layout: Some(&layout),
            vertex: wgpu::VertexState {
                module: &vertice,
                entry_point: Some("main"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: PASO,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &atributos,
                })],
            },
            primitive: wgpu::PrimitiveState {
                cull_mode: (!pieza.dos_caras).then_some(wgpu::Face::Back),
                ..Default::default()
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: PROFUNDIDAD,
                depth_write_enabled: Some(pieza.escribe_fondo),
                depth_compare: Some(if pieza.mira_fondo {
                    wgpu::CompareFunction::LessEqual
                } else {
                    wgpu::CompareFunction::Always
                }),
                stencil: wgpu::StencilState::default(),
                bias: wgpu::DepthBiasState::default(),
            }),
            multisample: wgpu::MultisampleState::default(),
            fragment: Some(wgpu::FragmentState {
                module: &fragmento,
                entry_point: Some("main"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: FORMATO,
                    blend: color.map(|color| wgpu::BlendState {
                        color,
                        alpha: wgpu::BlendComponent::OVER,
                    }),
                    // El alfa del lienzo se queda en 1.
                    write_mask: wgpu::ColorWrites::COLOR,
                })],
            }),
            multiview_mask: None,
            cache: None,
        }))
}

fn pieza_gpu(
    gpu: &Gpu,
    pieza: &Pieza,
    reflejado: bool,
    reflejo: Option<&wgpu::TextureView>,
    vistas: &mut HashMap<*const Textura, Vec<wgpu::TextureView>>,
) -> Result<PiezaGpu, String> {
    let alcance = gpu
        .dispositivo
        .push_error_scope(wgpu::ErrorFilter::Validation);
    let hecha = pieza_sin_comprobar(gpu, pieza, reflejado, reflejo, vistas);
    match pollster::block_on(alcance.pop()) {
        Some(e) => Err(hecha.err().unwrap_or_else(|| e.to_string())),
        None => hecha,
    }
}

fn pieza_sin_comprobar(
    gpu: &Gpu,
    pieza: &Pieza,
    reflejado: bool,
    reflejo: Option<&wgpu::TextureView>,
    vistas: &mut HashMap<*const Textura, Vec<wgpu::TextureView>>,
) -> Result<PiezaGpu, String> {
    let t = &pieza.pase.shader;
    let disposicion = efectos::disposicion_de_pase(gpu, t);
    let tuberia = tuberia(gpu, pieza, &disposicion)?;
    // (ranura, textura, si se repite)
    let mut entradas: HashMap<usize, (wgpu::TextureView, bool)> = HashMap::new();
    let mut resoluciones: HashMap<usize, [f32; 4]> = HashMap::new();
    for (ranura, origen) in &pieza.pase.texturas {
        match origen {
            Origen::Archivo(t) => {
                let v = vistas
                    .entry(Arc::as_ptr(t))
                    .or_insert_with(|| gpu.subir_imagenes(t));
                entradas.insert(*ranura, (v[0].clone(), !t.sujetar_uv()));
                resoluciones.insert(*ranura, efectos::resolucion(t));
            }
            Origen::Intermedia(n) if n == "_rt_Reflection" => {
                if let Some(v) = reflejo {
                    entradas.insert(*ranura, (v.clone(), false));
                }
            }
            _ => {}
        }
    }
    let mut bloque = vec![0u8; t.tam_bloque];
    let mut dinamicos = Vec::new();
    for u in &t.uniformes {
        if let Some(d) = efectos::dinamico(&u.nombre) {
            dinamicos.push((u.clone(), d));
        } else if let Some(v) = efectos::valor_fijo(&u.nombre, &resoluciones, [1.0; 2]) {
            shader::escribir(&mut bloque, u, &v);
        }
    }
    for (i, valor) in &pieza.pase.constantes {
        shader::escribir(&mut bloque, &t.uniformes[*i], valor);
    }
    let pasada = |con_reflejo: bool| {
        let uniforme = gpu.dispositivo.create_buffer(&wgpu::BufferDescriptor {
            label: Some("modelo"),
            size: t.tam_bloque as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let mut enlaces = vec![wgpu::BindGroupEntry {
            binding: 0,
            resource: uniforme.as_entire_binding(),
        }];
        for m in &t.muestreadores {
            // Dentro del reflejo no se puede leer el propio reflejo.
            let (vista, repetir) = entradas
                .get(&m.ranura)
                .filter(|(v, _)| con_reflejo || Some(v) != reflejo)
                .map_or((&gpu.blanco, true), |(v, r)| (v, *r));
            enlaces.push(wgpu::BindGroupEntry {
                binding: enlace_textura(m.ranura),
                resource: wgpu::BindingResource::TextureView(vista),
            });
            enlaces.push(wgpu::BindGroupEntry {
                binding: enlace_muestreo(m.ranura),
                resource: wgpu::BindingResource::Sampler(if repetir {
                    &gpu.muestreo_repetido
                } else {
                    &gpu.muestreo_sujeto
                }),
            });
        }
        let grupo = gpu
            .dispositivo
            .create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("modelo"),
                layout: &disposicion,
                entries: &enlaces,
            });
        Pasada { uniforme, grupo }
    };
    let bufer = |contents: &[u8], usage| {
        gpu.dispositivo
            .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("modelo"),
                contents,
                usage,
            })
    };
    // Los búferes miden un múltiplo de 4 bytes.
    let mut indices = pieza.malla.indices.clone();
    let cuantos = u32::try_from(indices.len()).map_err(|e| e.to_string())?;
    if !indices.len().is_multiple_of(2) {
        indices.push(0);
    }
    Ok(PiezaGpu {
        tuberia,
        vertices: bufer(
            bytemuck::cast_slice(&pieza.malla.vertices),
            wgpu::BufferUsages::VERTEX,
        ),
        indices: bufer(bytemuck::cast_slice(&indices), wgpu::BufferUsages::INDEX),
        cuantos,
        bloque,
        dinamicos,
        uniformes: t.uniformes.clone(),
        normal: pasada(true),
        reflejo: reflejado.then(|| pasada(false)),
    })
}

/// Una matriz como la espera un uniforme: entera o solo su giro y escala.
fn valores_de(m: Mat4, tipo: Tipo) -> Vec<f32> {
    if tipo == Tipo::Mat3 {
        [m.x_axis, m.y_axis, m.z_axis]
            .iter()
            .flat_map(|c| c.truncate().to_array())
            .collect()
    } else {
        m.to_cols_array().to_vec()
    }
}

/// Uniformes del sistema que dependen de la cámara y las luces.
fn uniforme_del_mundo(
    u: &Uniforme,
    mundo: &Mundo,
    vista: Mat4,
    mirada: &Mirada,
    modelo: Mat4,
    tam: [u32; 2],
) -> Option<Vec<f32>> {
    #[allow(clippy::cast_precision_loss)] // tamaño de pantalla
    let [w, h] = tam.map(|n| n as f32);
    let delante = (mirada.centro - mirada.ojo).normalize_or(Vec3::NEG_Z);
    let derecha = delante.cross(mirada.arriba).normalize_or(Vec3::X);
    let cuatro_luces = |dato: &dyn Fn(&escena::modelo::Luz) -> Vec<f32>, n: usize| {
        (0..4)
            .flat_map(|i| mundo.luces.get(i).map_or_else(|| vec![0.0; n], dato))
            .collect::<Vec<f32>>()
    };
    Some(match u.nombre.as_str() {
        "g_ModelMatrix" => valores_de(modelo, u.tipo),
        "g_ViewProjectionMatrix" => valores_de(vista, u.tipo),
        "g_ModelViewProjectionMatrix" => valores_de(vista * modelo, u.tipo),
        "g_ModelViewProjectionMatrixInverse" => valores_de((vista * modelo).inverse(), u.tipo),
        "g_EyePosition" => mirada.ojo.to_array().to_vec(),
        "g_ViewUp" => derecha.cross(delante).to_array().to_vec(),
        "g_ViewRight" => derecha.to_array().to_vec(),
        "g_TexelSize" => vec![1.0 / w, 1.0 / h],
        "g_TexelSizeHalf" => vec![0.5 / w, 0.5 / h],
        "g_Screen" => vec![w, h, w / h],
        "g_LightAmbientColor" => mundo.ambiente.to_vec(),
        "g_LightSkylightColor" => mundo.cielo.to_vec(),
        "g_LightsPosition" => cuatro_luces(&|l| l.posicion.to_array().to_vec(), 3),
        "g_LightsColorRadius" => {
            cuatro_luces(&|l| vec![l.color.x, l.color.y, l.color.z, l.radio], 4)
        }
        _ => return None,
    })
}

impl MundoGpu {
    /// `None` si la escena no tiene modelos.
    pub fn nuevo(
        gpu: &Gpu,
        mundo: &Mundo,
        vistas: &mut HashMap<*const Textura, Vec<wgpu::TextureView>>,
    ) -> Option<Self> {
        if mundo.objetos.is_empty() {
            return None;
        }
        let piezas = || mundo.objetos.iter().flat_map(|o| &o.piezas);
        let con_suelo = piezas().any(|p| {
            p.pase
                .texturas
                .values()
                .any(|o| matches!(o, Origen::Intermedia(n) if n == "_rt_Reflection"))
        });
        let reflejo = con_suelo.then(|| {
            [
                efectos::textura_destino(gpu, REFLEJO),
                textura_de_profundidad(gpu, REFLEJO),
            ]
        });
        let objetos = mundo
            .objetos
            .iter()
            .map(|o| ObjetoGpu {
                despues_de: o.despues_de,
                matriz: o.matriz,
                piezas: o
                    .piezas
                    .iter()
                    .filter_map(|p| {
                        let r = reflejo.as_ref().map(|[v, _]| v);
                        pieza_gpu(gpu, p, o.reflejado && con_suelo, r, vistas)
                            .inspect_err(|e| eprintln!("wallux-render: modelo: {e}; se salta"))
                            .ok()
                    })
                    .collect(),
            })
            .collect();
        Some(Self {
            // Las mallas ya están en la GPU.
            mundo: Mundo {
                objetos: Vec::new(),
                ..mundo.clone()
            },
            objetos,
            reflejo,
            profundidad: None,
        })
    }

    pub fn hay_en(&self, despues_de: usize) -> bool {
        self.objetos.iter().any(|o| o.despues_de == despues_de)
    }

    /// Sube los uniformes del cuadro y pinta el reflejo, si lo hay.
    pub fn preparar(
        &mut self,
        gpu: &Gpu,
        codificador: &mut wgpu::CommandEncoder,
        cuadro: &Cuadro,
        tam: [u32; 2],
        entorno: &Entorno<'_>,
        fondo: wgpu::Color,
    ) {
        #[allow(clippy::cast_sign_loss)] // tamaños
        if self.profundidad.as_ref().is_none_or(|v| {
            let t = v.texture();
            [t.width(), t.height()] != tam
        }) {
            self.profundidad = Some(textura_de_profundidad(gpu, tam));
        }
        // Vista desde debajo del suelo; además va del revés, como la leen los shaders.
        let del_reves = Mat4::from_scale(Vec3::new(1.0, -1.0, 1.0));
        let reflejada = del_reves * cuadro.vista * del_reves;
        for o in &self.objetos {
            for p in &o.piezas {
                for (pasada, vista) in [
                    (Some(&p.normal), cuadro.vista),
                    (p.reflejo.as_ref(), reflejada),
                ] {
                    let Some(pasada) = pasada else { continue };
                    let mut bloque = p.bloque.clone();
                    for u in &p.uniformes {
                        let v = uniforme_del_mundo(
                            u,
                            &self.mundo,
                            vista,
                            &cuadro.mirada,
                            o.matriz,
                            tam,
                        );
                        if let Some(v) = v {
                            shader::escribir(&mut bloque, u, &v);
                        }
                    }
                    for (u, d) in &p.dinamicos {
                        efectos::escribir_dinamico(&mut bloque, u, d, entorno);
                    }
                    gpu.cola.write_buffer(&pasada.uniforme, 0, &bloque);
                }
            }
        }
        if let Some([color, profundidad]) = &self.reflejo {
            let mut pase = pase(
                codificador,
                color,
                profundidad,
                wgpu::LoadOp::Clear(fondo),
                wgpu::LoadOp::Clear(1.0),
            );
            for p in self.objetos.iter().flat_map(|o| &o.piezas) {
                if let Some(r) = &p.reflejo {
                    p.dibujar(&mut pase, r);
                }
            }
        }
    }

    /// Pinta los modelos que van tras `despues_de` capas.
    pub fn pintar(
        &self,
        codificador: &mut wgpu::CommandEncoder,
        lienzo: &wgpu::TextureView,
        despues_de: usize,
    ) {
        let Some(profundidad) = &self.profundidad else {
            return;
        };
        let primero = self.objetos.iter().map(|o| o.despues_de).min() == Some(despues_de);
        let mut pase = pase(
            codificador,
            lienzo,
            profundidad,
            wgpu::LoadOp::Load,
            if primero {
                wgpu::LoadOp::Clear(1.0)
            } else {
                wgpu::LoadOp::Load
            },
        );
        for o in self.objetos.iter().filter(|o| o.despues_de == despues_de) {
            for p in &o.piezas {
                p.dibujar(&mut pase, &p.normal);
            }
        }
    }
}

impl PiezaGpu {
    fn dibujar(&self, pase: &mut wgpu::RenderPass<'_>, pasada: &Pasada) {
        pase.set_pipeline(&self.tuberia);
        pase.set_bind_group(0, &pasada.grupo, &[]);
        pase.set_vertex_buffer(0, self.vertices.slice(..));
        pase.set_index_buffer(self.indices.slice(..), wgpu::IndexFormat::Uint16);
        pase.draw_indexed(0..self.cuantos, 0, 0..1);
    }
}

fn pase<'a>(
    codificador: &'a mut wgpu::CommandEncoder,
    color: &wgpu::TextureView,
    profundidad: &wgpu::TextureView,
    load: wgpu::LoadOp<wgpu::Color>,
    load_profundidad: wgpu::LoadOp<f32>,
) -> wgpu::RenderPass<'a> {
    codificador.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some("modelos"),
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view: color,
            depth_slice: None,
            resolve_target: None,
            ops: wgpu::Operations {
                load,
                store: wgpu::StoreOp::Store,
            },
        })],
        depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
            view: profundidad,
            depth_ops: Some(wgpu::Operations {
                load: load_profundidad,
                store: wgpu::StoreOp::Store,
            }),
            stencil_ops: None,
        }),
        timestamp_writes: None,
        occlusion_query_set: None,
        multiview_mask: None,
    })
}

/// La cámara de este cuadro: la de la escena o, si es plana, la misma que usan las capas.
pub fn cuadro(mundo: &Mundo, vista: &Vista, tam: [u32; 2], segundos: f32) -> Cuadro {
    #[allow(clippy::cast_precision_loss)] // tamaño de pantalla
    let aspecto = tam[0].max(1) as f32 / tam[1].max(1) as f32;
    if let Some(c) = &mundo.camara {
        let (vista, mirada) = c.matriz(segundos, aspecto);
        return Cuadro { vista, mirada };
    }
    let ([x, y], [mx, my]) = (vista.centro, vista.medio);
    Cuadro {
        vista: Mat4::orthographic_rh(x - mx, x + mx, y - my, y + my, -10_000.0, 10_000.0),
        mirada: Mirada {
            ojo: Vec3::new(x, y, 1.0),
            centro: Vec3::new(x, y, 0.0),
            arriba: Vec3::Y,
            aumento: 1.0,
        },
    }
}

impl Cuadro {
    /// De coordenadas del mundo a las de recorte.
    pub fn vista(&self) -> Mat4 {
        self.vista
    }
}
