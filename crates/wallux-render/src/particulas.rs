//! Partículas en la GPU: la simulación va en la CPU ([`escena::particulas`]) y cada cuadro se
//! sube un búfer de instancias (sitio, tamaño, giro, trozo de textura y color de cada una).

use escena::escena::{Colocacion, Mezcla, ObjetoParticulas};
use escena::particulas::{
    Azar, Definicion, Dibujo, Fotogramas, Particula, Salidas, Sistema, TipoHijo,
};
use escena::tex::Formato;

use crate::geometria::Vista;
use crate::gpu::Gpu;
use escena::glam::{Mat4, Vec3};

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Instancia {
    /// Centro y vector a lo ancho.
    sitio: [f32; 4],
    /// Vector a lo alto y, en la tercera, si el color va multiplicado por el alfa.
    alto: [f32; 4],
    uv: [f32; 4],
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
    textura: [f32; 2],
}

/// Cómo se ven en perspectiva las partículas de un objeto.
#[derive(Clone, Copy)]
pub struct Perspectiva {
    /// Del objeto a coordenadas de recorte.
    matriz: Mat4,
    aspecto: f32,
    /// Lo que mide en pantalla algo de tamaño 1 a distancia 1.
    aumento: f32,
}

impl Perspectiva {
    /// `vista` va del mundo a recorte y `objeto`, del objeto al mundo.
    pub fn nueva(vista: Mat4, objeto: Mat4, aspecto: f32) -> Self {
        Self {
            matriz: vista * objeto,
            aspecto,
            aumento: vista.row(1).truncate().length() * objeto.x_axis.truncate().length(),
        }
    }

    /// Sitio en pantalla (alto de −1 a 1) y aumento; `None` si queda detrás de la cámara.
    fn de(&self, p: [f32; 3]) -> Option<([f32; 2], f32)> {
        let r = self.matriz * Vec3::from(p).extend(1.0);
        (r.w > 0.01).then(|| ([r.x / r.w * self.aspecto, r.y / r.w], self.aumento / r.w))
    }
}

/// Un sistema y los que salen de él.
struct Grupo {
    sistema: Sistema,
    instancias: wgpu::Buffer,
    vivas: u32,
    uniforme: wgpu::Buffer,
    enlaces: wgpu::BindGroup,
    /// Escala de los tamaños (la de los hijos).
    escala: f32,
    /// Para no subir las instancias en un búfer nuevo cada cuadro.
    datos: Vec<Instancia>,
    hijos: Vec<(TipoHijo, [f32; 3], f32, Grupo)>,
    azar: Azar,
}

pub struct ParticulasGpu {
    pub despues_de: usize,
    pub objeto: ObjetoParticulas,
    visible: bool,
    grupo: Grupo,
    ultimo: Option<f32>,
}

pub const TAM_INSTANCIA: u64 = std::mem::size_of::<Instancia>() as u64;

impl Grupo {
    fn nuevo(
        gpu: &Gpu,
        definicion: &Definicion,
        subir: &mut dyn FnMut(&Definicion) -> wgpu::TextureView,
        semilla: u32,
        escala: f32,
    ) -> Self {
        let maximo = definicion.maximo.max(1) as u64;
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
        let vista = subir(definicion);
        let enlaces = gpu.grupo_de_capa(&uniforme, &vista, &gpu.muestreo_sujeto);
        let hijos = definicion
            .hijos
            .iter()
            .zip(1..)
            .map(|(h, i)| {
                let g = Self::nuevo(
                    gpu,
                    &h.definicion,
                    subir,
                    semilla.wrapping_mul(31).wrapping_add(i),
                    escala * h.escala,
                );
                (h.tipo, h.origen, h.probabilidad, g)
            })
            .collect();
        let mut g = Self {
            sistema: Sistema::nuevo(definicion.clone(), semilla),
            instancias,
            vivas: 0,
            uniforme,
            enlaces,
            escala,
            datos: Vec::new(),
            hijos,
            azar: Azar::nuevo(semilla ^ 0x9e37),
        };
        let mut t = definicion.precalentar;
        while t > 0.0 {
            let paso = t.min(1.0 / 30.0);
            g.avanzar(paso, Salidas::Propia);
            t -= paso;
        }
        g
    }

    /// Un paso de este sistema y de los que salen de él.
    fn avanzar(&mut self, dt: f32, salidas: Salidas<'_>) {
        self.sistema.avanzar(dt, salidas);
        for (tipo, origen, probabilidad, hijo) in &mut self.hijos {
            hijo.sistema.raton = self.sistema.raton;
            let de_golpe = matches!(tipo, TipoHijo::AlNacer | TipoHijo::AlMorir);
            let mut sitios: Vec<[f32; 3]> = match tipo {
                TipoHijo::Fijo => vec![[0.0; 3]],
                TipoHijo::Sigue => self.sistema.particulas.iter().map(|p| p.posicion).collect(),
                TipoHijo::AlNacer => self.sistema.nacidas.clone(),
                TipoHijo::AlMorir => self.sistema.muertas.clone(),
            };
            if de_golpe && *probabilidad < 1.0 {
                sitios.retain(|_| self.azar.unidad() < *probabilidad);
            }
            for s in &mut sitios {
                for (x, o) in s.iter_mut().zip(*origen) {
                    *x += o;
                }
            }
            // El fijo sin moverse usa lo suyo, que cuenta también el golpe inicial.
            let salidas = if de_golpe {
                Salidas::DeGolpe(&sitios)
            } else if *tipo == TipoHijo::Fijo && origen.iter().all(|o| *o == 0.0) {
                Salidas::Propia
            } else {
                Salidas::Desde(&sitios)
            };
            hijo.avanzar(dt, salidas);
        }
    }

    fn subir(
        &mut self,
        gpu: &Gpu,
        vista: &Vista,
        sitio: &Colocacion,
        perspectiva: Option<&Perspectiva>,
    ) {
        instancias(&self.sistema, self.escala, perspectiva, &mut self.datos);
        self.vivas = u32::try_from(self.datos.len()).unwrap_or(0);
        if !self.datos.is_empty() {
            gpu.cola
                .write_buffer(&self.instancias, 0, bytemuck::cast_slice(&self.datos));
        }
        let (seno, coseno) = sitio.angulo.sin_cos();
        let material = &self.sistema.definicion.material;
        let u = UniformeVista {
            centro: vista.centro,
            medio: vista.medio,
            origen: sitio.centro,
            escala: sitio.escala,
            giro: [seno, coseno],
            textura: [
                f32::from(u8::from(material.textura.formato == Formato::R8)),
                material.brillo,
            ],
        };
        gpu.cola
            .write_buffer(&self.uniforme, 0, bytemuck::bytes_of(&u));
        for (.., hijo) in &mut self.hijos {
            hijo.subir(gpu, vista, sitio, perspectiva);
        }
    }

    fn dibujar(&self, gpu: &Gpu, pase: &mut wgpu::RenderPass<'_>) {
        if self.vivas > 0 {
            let material = &self.sistema.definicion.material;
            pase.set_pipeline(match (material.refracta, material.mezcla) {
                (true, _) => &gpu.particulas_refractan,
                (false, Mezcla::Alfa) => &gpu.particulas_alfa,
                (false, Mezcla::Aditiva) => &gpu.particulas_aditiva,
            });
            pase.set_bind_group(0, &self.enlaces, &[]);
            pase.set_vertex_buffer(0, self.instancias.slice(..));
            pase.draw(0..6, 0..self.vivas);
        }
        for (.., hijo) in &self.hijos {
            hijo.dibujar(gpu, pase);
        }
    }

    fn usa_raton(&self) -> bool {
        self.sistema.definicion.controles.iter().any(|c| c.raton)
            || self.hijos.iter().any(|(.., h)| h.usa_raton())
    }
}

/// Trozo de textura que le toca a una partícula y su relación alto/ancho.
#[allow(clippy::many_single_char_names)] // definición, partícula, textura, u y v
fn trozo(d: &Definicion, p: &Particula) -> ([f32; 4], f32) {
    let t = &d.material.textura;
    let n = t.fotogramas.len();
    #[allow(
        clippy::cast_precision_loss,
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss
    )] // tamaños de textura y pocos fotogramas
    if n > 0 {
        let f = match d.fotogramas {
            Fotogramas::AlAzar => p.azar[1],
            Fotogramas::Secuencia => (p.edad / p.vida * d.repeticiones).fract(),
        };
        let f = &t.fotogramas[((f * n as f32) as usize).min(n - 1)];
        (f.uv, f.tam[1] as f32 / f.tam[0].max(1) as f32)
    } else {
        let [u, v] = t.escala_uv();
        (
            [0.0, 0.0, u, v],
            t.alto_imagen as f32 / t.ancho_imagen.max(1) as f32,
        )
    }
}

#[allow(clippy::many_single_char_names)] // cuentas con vectores
fn instancias(
    sistema: &Sistema,
    escala: f32,
    perspectiva: Option<&Perspectiva>,
    datos: &mut Vec<Instancia>,
) {
    let d = &sistema.definicion;
    datos.clear();
    let tinte = f32::from(u8::from(d.material.refracta));
    // Dónde se ve y cuánto se agranda.
    let sitio = |p: &Particula| {
        let [x, y] = [
            p.posicion[0] + p.desplazamiento[0],
            p.posicion[1] + p.desplazamiento[1],
        ];
        match perspectiva {
            Some(per) => per.de([x, y, p.posicion[2]]),
            None => Some(([x, y], 1.0)),
        }
    };
    let color = |p: &Particula| [p.color[0], p.color[1], p.color[2], p.alfa.clamp(0.0, 1.0)];
    if d.dibujo == Dibujo::Cuerda {
        #[allow(clippy::cast_precision_loss)] // pocas
        let tramos = sistema.particulas.len().saturating_sub(1).max(1) as f32;
        let mut tramo = 0.0;
        for par in sistema.particulas.windows(2) {
            let (Some((a, k)), Some((b, _))) = (sitio(&par[0]), sitio(&par[1])) else {
                continue;
            };
            let [dx, dy] = [b[0] - a[0], b[1] - a[1]];
            let largo = dx.hypot(dy).max(1e-3);
            let ancho = f32::midpoint(par[0].tam, par[1].tam) * escala * k / largo;
            let [u0, v0, u1, v1] = trozo(d, &par[0]).0;
            let v = |f: f32| v0 + (v1 - v0) * f / tramos;
            datos.push(Instancia {
                sitio: [
                    f32::midpoint(a[0], b[0]),
                    f32::midpoint(a[1], b[1]),
                    dy * ancho,
                    -dx * ancho,
                ],
                alto: [dx, dy, tinte, 0.0],
                uv: [u0, v(tramo + 1.0), u1, v(tramo)],
                color: color(&par[0]),
            });
            tramo += 1.0;
        }
        return;
    }
    // Una partícula transparente del todo no se ve, pero la gráfica la pintaría igual.
    let se_ve = |p: &&Particula| d.material.refracta || p.alfa > 1.0 / 512.0;
    datos.extend(sistema.particulas.iter().filter(se_ve).filter_map(|p| {
        let (uv, relacion) = trozo(d, p);
        let ([x, y], aumento) = sitio(p)?;
        let tam = p.tam * escala * aumento;
        let (ancho, alto) = match d.dibujo {
            Dibujo::Estela {
                longitud,
                minima,
                maxima,
            } => {
                let [vx, vy, _] = p.velocidad;
                let rapidez = vx.hypot(vy).max(1e-3);
                let (dx, dy) = (vx / rapidez, vy / rapidez);
                // Nunca más corta que ancha del todo: una parada se ve como un punto.
                let largo = minima.max((rapidez * longitud).min(maxima)) * tam * relacion;
                ([dy * tam, -dx * tam], [dx * largo, dy * largo])
            }
            Dibujo::Sprite | Dibujo::Cuerda => {
                let (seno, coseno) = p.giro.sin_cos();
                (
                    [coseno * tam, seno * tam],
                    [-seno * tam * relacion, coseno * tam * relacion],
                )
            }
        };
        Some(Instancia {
            sitio: [x, y, ancho[0], ancho[1]],
            alto: [alto[0], alto[1], tinte, 0.0],
            uv,
            color: color(p),
        })
    }));
}

impl ParticulasGpu {
    /// `subir` devuelve la textura de un sistema ya en la GPU.
    pub fn nuevas(
        gpu: &Gpu,
        objeto: ObjetoParticulas,
        subir: &mut dyn FnMut(&Definicion) -> wgpu::TextureView,
        semilla: u32,
    ) -> Self {
        Self {
            despues_de: objeto.despues_de,
            grupo: Grupo::nuevo(gpu, &objeto.definicion, subir, semilla, 1.0),
            objeto,
            visible: true,
            ultimo: None,
        }
    }

    /// Simula hasta el segundo `segundos` y sube las instancias y la vista; `sitio` es dónde está
    /// el objeto en la escena y `raton`, dónde está el cursor. `camara`: en una escena en
    /// perspectiva, del mundo a recorte y la proporción de la pantalla.
    pub fn preparar(
        &mut self,
        gpu: &Gpu,
        vista: &Vista,
        segundos: f32,
        sitio: &Colocacion,
        raton: [f32; 2],
        camara: Option<(Mat4, f32)>,
    ) {
        self.visible = sitio.visible;
        let dt = self.ultimo.map_or(0.0, |u| (segundos - u).max(0.0));
        self.ultimo = Some(segundos);
        if !sitio.visible {
            return;
        }
        // El cursor en coordenadas del objeto.
        let (seno, coseno) = sitio.angulo.sin_cos();
        let [dx, dy] = [raton[0] - sitio.centro[0], raton[1] - sitio.centro[1]];
        let entre = |v: f32, e: f32| if e.abs() > 1e-6 { v / e } else { 0.0 };
        self.grupo.sistema.raton = Some([
            entre(dx * coseno + dy * seno, sitio.escala[0]),
            entre(dy * coseno - dx * seno, sitio.escala[1]),
        ]);
        // Pasos de 1/30 s como mucho, para que la física no dependa de los FPS; tras una pausa
        // larga no se recupera lo perdido.
        let mut resto = dt.min(1.0);
        while resto > 0.0 {
            let paso = resto.min(1.0 / 30.0);
            self.grupo.avanzar(paso, Salidas::Propia);
            resto -= paso;
        }
        let perspectiva =
            camara.map(|(vista, aspecto)| Perspectiva::nueva(vista, self.objeto.matriz, aspecto));
        if let Some(p) = &perspectiva {
            // La cuenta ya está hecha: la vista es la pantalla.
            let pantalla = Vista {
                centro: [0.0; 2],
                medio: [p.aspecto, 1.0],
            };
            let sitio = Colocacion {
                centro: [0.0; 2],
                escala: [1.0; 2],
                angulo: 0.0,
                ..*sitio
            };
            self.grupo
                .subir(gpu, &pantalla, &sitio, perspectiva.as_ref());
        } else {
            self.grupo.subir(gpu, vista, sitio, None);
        }
    }

    /// Si alguna partícula sigue al ratón.
    pub fn usa_raton(&self) -> bool {
        self.grupo.usa_raton()
    }

    pub fn dibujar(&self, gpu: &Gpu, pase: &mut wgpu::RenderPass<'_>) {
        if self.visible {
            self.grupo.dibujar(gpu, pase);
        }
    }
}
