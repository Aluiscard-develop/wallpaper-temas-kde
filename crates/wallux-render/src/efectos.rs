//! Efectos de Wallpaper Engine en la GPU: cada pase es un cuadrado a pantalla completa sobre una
//! textura del tamaño de la capa, con el shader de WE traducido. Las entradas y salidas de cada
//! pase se deciden al subir la escena (ida y vuelta entre dos texturas), así los grupos de enlace
//! no cambian de un cuadro a otro.

use std::borrow::Cow;
use std::cell::Cell;
use std::collections::HashMap;
use std::sync::Arc;

use escena::animacion::Animacion;
use escena::efecto::{Efecto, Origen, Pase, Paso};
use escena::shader::{self, Uniforme, enlace_muestreo, enlace_textura};
use escena::tex::Textura;

use crate::audio::Espectro;
use crate::gpu::{FORMATO, Gpu, pase_sobre};
use crate::trozos::{self, Entrada, Rejilla};

/// Tubería de un pase y su disposición de enlaces, o por qué no se pudo compilar.
pub type Tuberia = Result<(wgpu::RenderPipeline, wgpu::BindGroupLayout), String>;

/// Lo que pinta cada capa (por `id`), para los efectos de otras que la usan.
pub type Salidas = HashMap<i64, (wgpu::TextureView, [f32; 4])>;

/// Uniformes que cambian en cada cuadro.
#[derive(Debug, Clone)]
pub(crate) enum Dinamico {
    /// Constante con fotogramas clave.
    Animacion(Animacion),
    Tiempo,
    HoraDelDia,
    /// `g_AudioSpectrum{n}{Left,Right}`.
    Audio {
        bandas: usize,
        derecha: bool,
    },
    /// `g_PointerPosition` (y la del cuadro anterior): el ratón en la pantalla, de 0 a 1.
    Puntero {
        anterior: bool,
    },
}

/// Lo que cambia de un cuadro a otro y leen los efectos.
#[derive(Debug, Clone, Copy)]
pub struct Entorno<'a> {
    /// Desde que se puso el fondo.
    pub segundos: f32,
    /// Fracción del día, de 0 a 1.
    pub dia: f32,
    pub audio: &'a Espectro,
    /// Ratón en la pantalla, de 0 a 1 con `y` hacia abajo; y el del cuadro anterior.
    pub puntero: [f32; 2],
    pub puntero_anterior: [f32; 2],
}

pub(crate) struct PaseGpu {
    tuberia: wgpu::RenderPipeline,
    uniforme: wgpu::Buffer,
    bloque: Vec<u8>,
    dinamicos: Vec<(Uniforme, Dinamico)>,
    grupo: wgpu::BindGroup,
    destino: usize,
    /// Si solo cambia un trozo de la imagen: cuál.
    trozo: Option<Trozo>,
}

/// Lo único que cambia un pase: se pinta en `destino` y se copia sobre `origen`, que sigue siendo
/// la imagen de la capa.
struct Trozo {
    origen: usize,
    cambia: Rejilla,
}

impl PaseGpu {
    /// Sube sus uniformes.
    pub(crate) fn preparar(&self, gpu: &Gpu, entorno: &Entorno<'_>) {
        if self.dinamicos.is_empty() {
            gpu.cola.write_buffer(&self.uniforme, 0, &self.bloque);
        } else {
            let mut bloque = self.bloque.clone();
            for (u, d) in &self.dinamicos {
                escribir_dinamico(&mut bloque, u, d, entorno);
            }
            gpu.cola.write_buffer(&self.uniforme, 0, &bloque);
        }
    }

    /// Pinta en `destino` solo esos rectángulos, o todo.
    pub(crate) fn dibujar(
        &self,
        gpu: &Gpu,
        codificador: &mut wgpu::CommandEncoder,
        destino: &wgpu::TextureView,
        rectangulos: Option<&[[u32; 4]]>,
    ) {
        let load = if rectangulos.is_some() {
            wgpu::LoadOp::Load
        } else {
            wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT)
        };
        let mut p = pase_sobre(codificador, destino, load);
        p.set_pipeline(&self.tuberia);
        p.set_bind_group(0, &self.grupo, &[]);
        p.set_vertex_buffer(0, gpu.cuadrado.slice(..));
        match rectangulos {
            None => p.draw(0..4, 0..1),
            Some(lista) => {
                for [x, y, w, h] in lista {
                    p.set_scissor_rect(*x, *y, *w, *h);
                    p.draw(0..4, 0..1);
                }
            }
        }
    }
}

/// Copia esos rectángulos (o todo) de una textura a otra del mismo tamaño.
fn copiar(
    codificador: &mut wgpu::CommandEncoder,
    origen: &wgpu::Texture,
    destino: &wgpu::Texture,
    rectangulos: Option<&[[u32; 4]]>,
) {
    let tam = origen.size();
    let todo = [[0, 0, tam.width, tam.height]];
    for &[x, y, width, height] in rectangulos.unwrap_or(&todo) {
        let sitio = |texture| wgpu::TexelCopyTextureInfo {
            origin: wgpu::Origin3d { x, y, z: 0 },
            ..wgpu::Texture::as_image_copy(texture)
        };
        codificador.copy_texture_to_texture(
            sitio(origen),
            sitio(destino),
            wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
        );
    }
}

enum PasoGpu {
    Shader(PaseGpu),
    /// Copia de una textura de destino a otra del mismo tamaño.
    Copia {
        origen: usize,
        destino: usize,
    },
    /// Vuelve a dejar la imagen de la capa en `destino`, en lo que cambian los pases que siguen;
    /// `None` = entera, porque alguno la pinta entera.
    Reponer {
        origen: usize,
        destino: usize,
        cambia: Option<Rejilla>,
    },
}

/// Los efectos de una capa, listos para pintar.
pub struct EfectosGpu {
    pases: Vec<PasoGpu>,
    objetivos: Vec<wgpu::TextureView>,
    salida: usize,
    /// Todos sus efectos miran solo cerca de cada punto: se puede pintar solo lo que se ve.
    locales: bool,
    /// Ya se pintó entera alguna vez.
    pintada: Cell<bool>,
}

/// Parte de la capa que se ve.
#[derive(Debug, Clone, Copy)]
pub struct Visible {
    /// En UV: `[u0, v0, u1, v1]`.
    pub uv: [f32; 4],
    /// Si es una marioneta, las casillas de su textura que usa lo que se ve.
    pub casillas: Option<Rejilla>,
}

/// Cuánto se pinta alrededor de lo visible (en UV), por los efectos que desplazan la imagen.
const MARGEN: f32 = 0.1;

/// Efectos que toman puntos de lejos: con ellos hay que pintar la capa entera.
const DE_LEJOS: [&str; 16] = [
    "scroll",
    "spin",
    "swing",
    "transform",
    "skew",
    "perspective",
    "reflection",
    "shine",
    "godrays",
    "lightshafts",
    "shadow",
    "fisheye",
    "twirl",
    "radial",
    "repeat",
    "motionblur",
];

fn de_lejos(e: &Efecto) -> bool {
    DE_LEJOS.iter().any(|n| e.nombre.contains(n))
}

/// Rectángulo en píxeles de una textura de `tam` que cubre `visible` con su margen; `None` si no
/// se ahorra lo bastante para recortar.
fn recorte(visible: Visible, tam: wgpu::Extent3d) -> Option<[u32; 4]> {
    let [u0, v0, u1, v1] = visible.uv;
    if !visible.uv.iter().all(|x| x.is_finite()) {
        return None;
    }
    #[allow(
        clippy::cast_precision_loss,
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss
    )] // tamaños de textura, ya acotados
    let lado = |a: f32, b: f32, n: u32| {
        let n = n as f32;
        let desde = ((a - MARGEN) * n).floor().clamp(0.0, n - 1.0);
        let hasta = ((b + MARGEN) * n).ceil().clamp(desde + 1.0, n);
        (desde as u32, (hasta - desde) as u32)
    };
    let (x, w) = lado(u0, u1, tam.width);
    let (y, h) = lado(v0, v1, tam.height);
    let area = u64::from(w) * u64::from(h);
    let toda = u64::from(tam.width) * u64::from(tam.height);
    (area * 10 < toda * 9).then_some([x, y, w, h])
}

/// Una textura de destino con su tamaño, para `g_TextureNResolution`.
struct Objetivo {
    vista: wgpu::TextureView,
    resolucion: [f32; 4],
}

pub(crate) fn textura_destino(gpu: &Gpu, tam: [u32; 2]) -> wgpu::TextureView {
    gpu.dispositivo
        .create_texture(&wgpu::TextureDescriptor {
            label: Some("efecto"),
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
                | wgpu::TextureUsages::COPY_SRC
                | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
            texture_binding_view_dimension: None,
        })
        .create_view(&wgpu::TextureViewDescriptor::default())
}

#[allow(clippy::cast_precision_loss)] // tamaños de textura
pub(crate) fn resolucion(t: &Textura) -> [f32; 4] {
    [
        t.ancho as f32,
        t.alto as f32,
        t.ancho_imagen as f32,
        t.alto_imagen as f32,
    ]
}

const IDENTIDAD: [f32; 16] = [
    1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
];

/// Valores fijos de los uniformes del sistema; `None` si cambia cada cuadro o no se conoce.
pub(crate) fn valor_fijo(
    nombre: &str,
    resoluciones: &HashMap<usize, [f32; 4]>,
    destino: [f32; 2],
) -> Option<Vec<f32>> {
    let [w, h] = destino;
    Some(match nombre {
        "g_ModelViewProjectionMatrix"
        | "g_ModelViewProjectionMatrixInverse"
        | "g_EffectTextureProjectionMatrix"
        | "g_EffectTextureProjectionMatrixInverse"
        | "g_ModelMatrix"
        | "g_ViewProjectionMatrix" => IDENTIDAD.to_vec(),
        "g_TexelSize" => vec![1.0 / w, 1.0 / h],
        "g_TexelSizeHalf" => vec![0.5 / w, 0.5 / h],
        "g_ParallaxPosition" => vec![0.5, 0.5],
        "g_Screen" => vec![w, h, w / h.max(1.0)],
        "g_Brightness" | "g_UserAlpha" | "g_Alpha" => vec![1.0],
        "g_Color" => vec![1.0, 1.0, 1.0],
        "g_Color4" => vec![1.0, 1.0, 1.0, 1.0],
        otro => {
            let ranura: usize = otro
                .strip_prefix("g_Texture")?
                .strip_suffix("Resolution")?
                .parse()
                .ok()?;
            resoluciones.get(&ranura)?.to_vec()
        }
    })
}

pub(crate) fn dinamico(nombre: &str) -> Option<Dinamico> {
    match nombre {
        "g_Time" => Some(Dinamico::Tiempo),
        "g_Daytime" => Some(Dinamico::HoraDelDia),
        "g_PointerPosition" => Some(Dinamico::Puntero { anterior: false }),
        "g_PointerPositionLast" => Some(Dinamico::Puntero { anterior: true }),
        otro => {
            let resto = otro.strip_prefix("g_AudioSpectrum")?;
            let (bandas, derecha) = if let Some(n) = resto.strip_suffix("Left") {
                (n, false)
            } else {
                (resto.strip_suffix("Right")?, true)
            };
            Some(Dinamico::Audio {
                bandas: bandas.parse().ok()?,
                derecha,
            })
        }
    }
}

/// Enlaces de un pase: el bloque de uniformes y textura + muestreo por ranura.
pub(crate) fn disposicion_de_pase(gpu: &Gpu, t: &shader::Traducido) -> wgpu::BindGroupLayout {
    let visible = wgpu::ShaderStages::VERTEX_FRAGMENT;
    let mut entradas_layout = vec![wgpu::BindGroupLayoutEntry {
        binding: 0,
        visibility: visible,
        ty: wgpu::BindingType::Buffer {
            ty: wgpu::BufferBindingType::Uniform,
            has_dynamic_offset: false,
            min_binding_size: None,
        },
        count: None,
    }];
    for m in &t.muestreadores {
        entradas_layout.push(wgpu::BindGroupLayoutEntry {
            binding: enlace_textura(m.ranura),
            visibility: visible,
            ty: wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable: true },
                view_dimension: wgpu::TextureViewDimension::D2,
                multisampled: false,
            },
            count: None,
        });
        entradas_layout.push(wgpu::BindGroupLayoutEntry {
            binding: enlace_muestreo(m.ranura),
            visibility: visible,
            ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
            count: None,
        });
    }
    gpu.dispositivo
        .create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("efecto"),
            entries: &entradas_layout,
        })
}

/// Tubería y disposición de enlaces de un pase de efecto.
/// Se guarda en la caché de la GPU: compilar es lento y los efectos se repiten.
fn tuberia(gpu: &Gpu, t: &shader::Traducido) -> Tuberia {
    let clave = (t.vertice.clone(), t.fragmento.clone());
    if let Some(hecha) = gpu.tuberias_efectos.borrow().get(&clave) {
        return hecha.clone();
    }
    let alcance = gpu
        .dispositivo
        .push_error_scope(wgpu::ErrorFilter::Validation);
    let nueva = tuberia_nueva(gpu, t);
    let error = pollster::block_on(alcance.pop());
    let hecha = match error {
        None => nueva,
        Some(e) => Err(nueva.err().unwrap_or_else(|| e.to_string())),
    };
    gpu.tuberias_efectos
        .borrow_mut()
        .insert(clave, hecha.clone());
    hecha
}

/// Mensajes de error de un shader, si los tiene.
fn error_de_shader(modulo: &wgpu::ShaderModule, codigo: &str) -> Result<(), String> {
    let mensajes: Vec<String> = pollster::block_on(modulo.get_compilation_info())
        .messages
        .into_iter()
        .filter(|m| m.message_type == wgpu::CompilationMessageType::Error)
        .map(|m| {
            let linea = m
                .location
                .and_then(|l| codigo.lines().nth(l.line_number.saturating_sub(1) as usize))
                .unwrap_or_default();
            let mensaje = m
                .message
                .lines()
                .find(|l| !l.is_empty())
                .unwrap_or_default();
            format!("{mensaje} en «{}»", linea.trim())
        })
        .collect();
    if mensajes.is_empty() {
        Ok(())
    } else {
        Err(mensajes.join("; "))
    }
}

/// Compila un shader ya traducido.
pub(crate) fn modulo(
    gpu: &Gpu,
    codigo: &str,
    etapa: wgpu::naga::ShaderStage,
) -> Result<wgpu::ShaderModule, String> {
    let m = gpu
        .dispositivo
        .create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("efecto"),
            source: wgpu::ShaderSource::Glsl {
                shader: Cow::Owned(codigo.to_owned()),
                stage: etapa,
                defines: &[],
            },
        });
    error_de_shader(&m, codigo)?;
    Ok(m)
}

/// Escribe en el bloque un uniforme que cambia cada cuadro.
pub(crate) fn escribir_dinamico(
    bloque: &mut [u8],
    u: &Uniforme,
    d: &Dinamico,
    entorno: &Entorno<'_>,
) {
    match d {
        Dinamico::Tiempo => shader::escribir(bloque, u, &[entorno.segundos]),
        Dinamico::Animacion(a) => shader::escribir(bloque, u, &a.en(entorno.segundos)),
        Dinamico::HoraDelDia => shader::escribir(bloque, u, &[entorno.dia]),
        Dinamico::Audio { bandas, derecha } => {
            shader::escribir(bloque, u, &entorno.audio.bandas(*bandas, *derecha));
        }
        Dinamico::Puntero { anterior: true } => {
            shader::escribir(bloque, u, &entorno.puntero_anterior);
        }
        Dinamico::Puntero { anterior: false } => shader::escribir(bloque, u, &entorno.puntero),
    }
}

fn tuberia_nueva(gpu: &Gpu, t: &shader::Traducido) -> Tuberia {
    let vertice = modulo(gpu, &t.vertice, wgpu::naga::ShaderStage::Vertex)?;
    let fragmento = modulo(gpu, &t.fragmento, wgpu::naga::ShaderStage::Fragment)?;
    let disposicion = disposicion_de_pase(gpu, t);
    let layout = gpu
        .dispositivo
        .create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("efecto"),
            bind_group_layouts: &[Some(&disposicion)],
            immediate_size: 0,
        });
    // Vértice: posición (xyz) en 0 y coordenadas de textura (uv, 0, 1) en 16.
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
            offset: if a.nombre == "a_Position" { 0 } else { 16 },
            shader_location: a.posicion,
        })
        .collect();
    let tuberia = gpu
        .dispositivo
        .create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("efecto"),
            layout: Some(&layout),
            vertex: wgpu::VertexState {
                module: &vertice,
                entry_point: Some("main"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: 32,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &atributos,
                })],
            },
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleStrip,
                ..Default::default()
            },
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            fragment: Some(wgpu::FragmentState {
                module: &fragmento,
                entry_point: Some("main"),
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
    Ok((tuberia, disposicion))
}

/// Textura, resolución y si se repite, para la entrada `origen` de un pase.
fn entrada(
    gpu: &Gpu,
    origen: &Origen,
    objetivos: &[Objetivo],
    intermedias: &HashMap<&str, usize>,
    actual: usize,
    vistas: &mut HashMap<*const Textura, Vec<wgpu::TextureView>>,
    salidas: &Salidas,
) -> Result<(wgpu::TextureView, [f32; 4], bool), String> {
    Ok(match origen {
        Origen::Anterior => (
            objetivos[actual].vista.clone(),
            objetivos[actual].resolucion,
            false,
        ),
        Origen::Intermedia(n) => {
            let i = *intermedias
                .get(n.as_str())
                .ok_or_else(|| format!("textura {n} sin declarar"))?;
            (objetivos[i].vista.clone(), objetivos[i].resolucion, false)
        }
        Origen::Capa(id) => match salidas.get(id) {
            Some((vista, res)) => (vista.clone(), *res, false),
            // Ella misma, u otra que no se pudo cargar.
            None => (objetivos[0].vista.clone(), objetivos[0].resolucion, false),
        },
        Origen::Archivo(t) => {
            let v = vistas
                .entry(Arc::as_ptr(t))
                .or_insert_with(|| gpu.subir_imagenes(t));
            (v[0].clone(), resolucion(t), !t.sujetar_uv())
        }
    })
}

/// Un pase «copy»: de `origen` (`None` = lo actual) a la intermedia `destino`.
fn copia(
    objetivos: &[Objetivo],
    intermedias: &HashMap<&str, usize>,
    actual: usize,
    origen: Option<&str>,
    destino: &str,
) -> Result<PasoGpu, String> {
    let buscar = |n: &str| {
        intermedias
            .get(n)
            .copied()
            .ok_or_else(|| format!("textura {n} sin declarar"))
    };
    let origen = origen.map_or(Ok(actual), buscar)?;
    let destino = buscar(destino)?;
    if objetivos[origen].vista.texture().size() != objetivos[destino].vista.texture().size() {
        return Err("copia entre texturas de tamaño distinto".to_owned());
    }
    Ok(PasoGpu::Copia { origen, destino })
}

impl EfectosGpu {
    /// Prepara los efectos de una capa cuya imagen es `base` (ya subida en `vista_base`).
    /// `vistas` reutiliza las texturas ya subidas de la escena.
    pub fn nuevos(
        gpu: &Gpu,
        base: &Textura,
        vista_base: &wgpu::TextureView,
        efectos: &[Efecto],
        vistas: &mut HashMap<*const Textura, Vec<wgpu::TextureView>>,
        salidas: &Salidas,
    ) -> Self {
        let tam = [base.ancho, base.alto];
        let res_base = resolucion(base);
        // 0 = imagen de la capa; 1 y 2 = ida y vuelta.
        let mut objetivos = vec![
            Objetivo {
                vista: vista_base.clone(),
                resolucion: res_base,
            },
            Objetivo {
                vista: textura_destino(gpu, tam),
                resolucion: res_base,
            },
            Objetivo {
                vista: textura_destino(gpu, tam),
                resolucion: res_base,
            },
        ];
        let mut actual = 0usize;
        let mut pases = Vec::new();
        for efecto in efectos {
            let hasta = pases.len();
            let previos = objetivos.len();
            match Self::efecto(
                gpu,
                efecto,
                &mut objetivos,
                &mut pases,
                actual,
                vistas,
                salidas,
            ) {
                Ok(salida) => actual = salida,
                // Un efecto que no se puede pintar se salta; los demás siguen.
                Err(e) => {
                    eprintln!("wallux-render: efecto {}: {e}; se salta", efecto.nombre);
                    pases.truncate(hasta);
                    objetivos.truncate(previos);
                }
            }
        }
        // Un pase entero escribe en las dos texturas de ida y vuelta: hay que reponerla entera.
        if pases
            .iter()
            .any(|p| matches!(p, PasoGpu::Shader(p) if p.trozo.is_none()))
        {
            for p in &mut pases {
                if let PasoGpu::Reponer { cambia, .. } = p {
                    *cambia = None;
                }
            }
        }
        Self {
            pases,
            objetivos: objetivos.into_iter().map(|o| o.vista).collect(),
            salida: actual,
            locales: !efectos.iter().any(de_lejos),
            pintada: Cell::new(false),
        }
    }

    /// Prepara los pases de un efecto; devuelve qué textura tiene el resultado.
    fn efecto(
        gpu: &Gpu,
        efecto: &Efecto,
        objetivos: &mut Vec<Objetivo>,
        pases: &mut Vec<PasoGpu>,
        mut actual: usize,
        vistas: &mut HashMap<*const Textura, Vec<wgpu::TextureView>>,
        salidas: &Salidas,
    ) -> Result<usize, String> {
        let tam = objetivos[1].vista.texture().size();
        let mut intermedias: HashMap<&str, usize> = HashMap::new();
        for i in &efecto.intermedias {
            let t = [tam.width / i.escala, tam.height / i.escala];
            #[allow(clippy::cast_precision_loss)]
            let resolucion = [t[0] as f32, t[1] as f32, t[0] as f32, t[1] as f32];
            objetivos.push(Objetivo {
                vista: textura_destino(gpu, t),
                resolucion,
            });
            intermedias.insert(i.nombre.as_str(), objetivos.len() - 1);
        }
        // Un efecto de un solo pase puede cambiar solo un trozo.
        let de_un_pase = efecto.pases.len() == 1
            && !de_lejos(efecto)
            && objetivos[0].vista.texture().size() == tam
            && objetivos[0].vista.texture().format() == FORMATO;
        for paso in &efecto.pases {
            let pase = match paso {
                Paso::Shader(p) => p,
                Paso::Copia { origen, destino } => {
                    pases.push(copia(
                        objetivos,
                        &intermedias,
                        actual,
                        origen.as_deref(),
                        destino,
                    )?);
                    continue;
                }
            };
            let destino = match &pase.destino {
                Some(n) => *intermedias
                    .get(n.as_str())
                    .ok_or_else(|| format!("destino {n} sin declarar"))?,
                None => {
                    if actual == 1 {
                        2
                    } else {
                        1
                    }
                }
            };
            let mut entradas: Vec<Entrada> = Vec::new();
            for (ranura, origen) in &pase.texturas {
                let (vista, res, repetir) = entrada(
                    gpu,
                    origen,
                    objetivos,
                    &intermedias,
                    actual,
                    vistas,
                    salidas,
                )?;
                if vista == objetivos[destino].vista {
                    return Err("un pase lee y escribe la misma textura".to_owned());
                }
                entradas.push((*ranura, vista, res, repetir));
            }
            let destino_res = objetivos[destino].resolucion;
            let destino_res = [destino_res[0], destino_res[1]];
            if de_un_pase
                && pase.destino.is_none()
                && let Some(r) = trozos::de_pase(gpu, pase, &entradas, destino_res)
            {
                actual = Self::por_trozo(gpu, pase, entradas, objetivos, pases, actual, &r)?;
                continue;
            }
            pases.push(PasoGpu::Shader(Self::pase(
                gpu,
                pase,
                &entradas,
                destino_res,
                destino,
            )?));
            if pase.destino.is_none() {
                actual = destino;
            }
        }
        Ok(actual)
    }

    /// Añade un pase que solo cambia `cambia`: lo pinta en la otra textura y lo copia de vuelta.
    /// Devuelve dónde queda la imagen.
    fn por_trozo(
        gpu: &Gpu,
        pase: &Pase,
        mut entradas: Vec<Entrada>,
        objetivos: &[Objetivo],
        pases: &mut Vec<PasoGpu>,
        actual: usize,
        cambia: &Rejilla,
    ) -> Result<usize, String> {
        let origen = actual.max(1);
        let destino = 3 - origen;
        if actual == 0 {
            // La imagen original no se toca: se trabaja sobre una copia.
            pases.push(PasoGpu::Reponer {
                origen: 0,
                destino: origen,
                cambia: Some(Rejilla::default()),
            });
            for e in &mut entradas {
                if matches!(pase.texturas.get(&e.0), Some(Origen::Anterior)) {
                    e.1 = objetivos[origen].vista.clone();
                }
            }
        }
        let [w, h, ..] = objetivos[destino].resolucion;
        let mut hecho = Self::pase(gpu, pase, &entradas, [w, h], destino)?;
        // Al empezar el cuadro se repone lo que cambia, si no lo repinta otro pase entero.
        for p in pases.iter_mut().rev() {
            match p {
                PasoGpu::Shader(p) if p.trozo.is_some() => {}
                PasoGpu::Reponer { cambia: todo, .. } => {
                    if let Some(todo) = todo {
                        todo.unir(cambia);
                    }
                    break;
                }
                _ => break,
            }
        }
        hecho.trozo = Some(Trozo {
            origen,
            cambia: *cambia,
        });
        pases.push(PasoGpu::Shader(hecho));
        Ok(origen)
    }

    pub(crate) fn pase(
        gpu: &Gpu,
        de: &Pase,
        entradas: &[Entrada],
        destino: [f32; 2],
        indice_destino: usize,
    ) -> Result<PaseGpu, String> {
        let t = &de.shader;
        let resoluciones: HashMap<usize, [f32; 4]> =
            entradas.iter().map(|(r, _, res, _)| (*r, *res)).collect();
        let mut bloque = vec![0u8; t.tam_bloque];
        let mut dinamicos = Vec::new();
        for u in &t.uniformes {
            if let Some(d) = dinamico(&u.nombre) {
                dinamicos.push((u.clone(), d));
            } else if let Some(v) = valor_fijo(&u.nombre, &resoluciones, destino) {
                shader::escribir(&mut bloque, u, &v);
            }
        }
        dinamicos.extend(
            de.animadas
                .iter()
                .map(|(i, a)| (t.uniformes[*i].clone(), Dinamico::Animacion(a.clone()))),
        );
        for (i, valor) in &de.constantes {
            shader::escribir(&mut bloque, &t.uniformes[*i], valor);
        }

        let (tuberia, disposicion) = tuberia(gpu, t)?;
        let alcance = gpu
            .dispositivo
            .push_error_scope(wgpu::ErrorFilter::Validation);
        let uniforme = gpu.dispositivo.create_buffer(&wgpu::BufferDescriptor {
            label: Some("efecto"),
            size: t.tam_bloque as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let mut enlaces = vec![wgpu::BindGroupEntry {
            binding: 0,
            resource: uniforme.as_entire_binding(),
        }];
        for m in &t.muestreadores {
            let (vista, repetir) = entradas
                .iter()
                .find(|(r, ..)| *r == m.ranura)
                .map_or((&gpu.blanco, true), |(_, v, _, rep)| (v, *rep));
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
                label: Some("efecto"),
                layout: &disposicion,
                entries: &enlaces,
            });
        if let Some(e) = pollster::block_on(alcance.pop()) {
            return Err(e.to_string());
        }
        Ok(PaseGpu {
            tuberia,
            uniforme,
            bloque,
            dinamicos,
            grupo,
            destino: indice_destino,
            trozo: None,
        })
    }

    /// Si cambian con el tiempo (algún pase lee la hora, el tiempo o el audio).
    pub fn animados(&self) -> bool {
        self.pases.iter().any(|p| {
            matches!(p, PasoGpu::Shader(p)
                if p.dinamicos.iter().any(|(_, d)| !matches!(d, Dinamico::Puntero { .. })))
        })
    }

    /// Si algún pase lee el espectro de audio.
    pub fn usa_audio(&self) -> bool {
        self.pases.iter().any(|p| {
            matches!(p, PasoGpu::Shader(p)
                if p.dinamicos.iter().any(|(_, d)| matches!(d, Dinamico::Audio { .. })))
        })
    }

    /// Si algún pase sigue al ratón.
    pub fn usa_raton(&self) -> bool {
        self.pases.iter().any(|p| {
            matches!(p, PasoGpu::Shader(p)
                if p.dinamicos.iter().any(|(_, d)| matches!(d, Dinamico::Puntero { .. })))
        })
    }

    /// Textura con el resultado final, para pintar la capa.
    pub fn salida(&self) -> &wgpu::TextureView {
        &self.objetivos[self.salida]
    }

    /// Añade los pases al codificador. Con `visible`, y si sus efectos lo permiten, solo pinta esa
    /// parte; el resto se queda como la primera vez. `quieta`: la imagen de la capa no cambia, así
    /// que si los efectos tampoco, basta con la primera vez.
    pub fn pintar(
        &self,
        gpu: &Gpu,
        codificador: &mut wgpu::CommandEncoder,
        entorno: &Entorno<'_>,
        visible: Option<Visible>,
        quieta: bool,
    ) {
        let primera = !self.pintada.replace(true);
        if !primera && quieta && !self.animados() && !self.usa_raton() {
            return;
        }
        let visible = visible.filter(|_| self.locales && !primera);
        // Rectángulos de lo que cambia, sin lo que no se ve.
        let a_la_vista = |cambia: &Rejilla, tam| {
            let cambia = match visible.and_then(|v| v.casillas) {
                Some(se_ven) => cambia.comun(&se_ven),
                None => *cambia,
            };
            let mut lista = cambia.rectangulos(tam);
            if let Some(v) = visible.and_then(|v| recorte(v, tam)) {
                lista = lista.iter().filter_map(|r| trozos::comun(*r, v)).collect();
            }
            lista
        };
        let textura = |i: usize| self.objetivos[i].texture();
        for paso in &self.pases {
            let pase = match paso {
                PasoGpu::Shader(p) => p,
                PasoGpu::Copia { origen, destino } => {
                    copiar(codificador, textura(*origen), textura(*destino), None);
                    continue;
                }
                PasoGpu::Reponer {
                    origen,
                    destino,
                    cambia,
                } => {
                    let tam = textura(*destino).size();
                    let lista = cambia
                        .filter(|_| quieta && !primera)
                        .map(|r| a_la_vista(&r, tam));
                    copiar(
                        codificador,
                        textura(*origen),
                        textura(*destino),
                        lista.as_deref(),
                    );
                    continue;
                }
            };
            let destino = &self.objetivos[pase.destino];
            let tam = destino.texture().size();
            pase.preparar(gpu, entorno);
            if let Some(t) = &pase.trozo {
                let lista = a_la_vista(&t.cambia, tam);
                if !lista.is_empty() {
                    pase.dibujar(gpu, codificador, destino, Some(&lista));
                    copiar(
                        codificador,
                        destino.texture(),
                        textura(t.origen),
                        Some(&lista),
                    );
                }
            } else {
                let recortar = visible.and_then(|v| recorte(v, tam)).map(|r| [r]);
                pase.dibujar(gpu, codificador, destino, recortar.as_ref().map(|r| &r[..]));
            }
        }
    }
}
