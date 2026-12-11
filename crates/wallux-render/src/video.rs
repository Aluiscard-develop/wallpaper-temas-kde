//! Vídeos dentro de una escena (texturas `.tex` con un MP4): los decodifica `ffmpeg` en otro
//! proceso y los cuadros llegan en NV12 por su salida estándar; la GPU los pasa a RGBA. Si nadie los recoge, el proceso se queda
//! esperando y no gasta CPU.

use std::hash::{DefaultHasher, Hash, Hasher};
use std::io::Read;
use std::os::fd::AsRawFd as _;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use crate::gpu::{FORMATO, Gpu};

/// Cuadros por segundo que se decodifican como mucho.
const FPS: u32 = 30;

/// Tamaño de la tubería con ffmpeg: con la de serie (64 KiB) cada cuadro cuesta cien idas y vueltas.
const TUBERIA: libc::c_int = 1 << 20;

pub struct Video {
    proceso: Child,
    cuadros: mpsc::Receiver<Vec<u8>>,
    /// Para devolver los búferes usados y no pedir memoria en cada cuadro.
    usados: mpsc::Sender<Vec<u8>>,
    conversor: Conversor,
    fps: u32,
    /// Cómo volver a abrirlo si el decodificador de la gráfica no puede con él.
    reserva: Option<(PathBuf, [u32; 2])>,
    proximo: Instant,
    empezado: bool,
}

/// Pasa un cuadro NV12 a la textura RGBA de la capa.
struct Conversor {
    brillo: wgpu::Texture,
    color: wgpu::Texture,
    grupo: wgpu::BindGroup,
    tuberia: wgpu::RenderPipeline,
}

impl Conversor {
    fn nuevo(gpu: &Gpu, tam: [u32; 2]) -> Self {
        let d = &gpu.dispositivo;
        let textura = |formato, [w, h]: [u32; 2]| {
            d.create_texture(&wgpu::TextureDescriptor {
                label: Some("vídeo"),
                size: wgpu::Extent3d {
                    width: w,
                    height: h,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: formato,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
                texture_binding_view_dimension: None,
            })
        };
        let brillo = textura(wgpu::TextureFormat::R8Unorm, tam);
        let color = textura(wgpu::TextureFormat::Rg8Unorm, tam.map(|n| n / 2));
        let modulo = d.create_shader_module(wgpu::include_wgsl!("video.wgsl"));
        let hd = [("HD", f64::from(u8::from(tam[1] >= 720)))];
        let tuberia = d.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("vídeo"),
            layout: None,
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
                compilation_options: wgpu::PipelineCompilationOptions {
                    constants: &hd,
                    ..Default::default()
                },
                targets: &[Some(FORMATO.into())],
            }),
            multiview_mask: None,
            cache: None,
        });
        let vista = |t: &wgpu::Texture| t.create_view(&wgpu::TextureViewDescriptor::default());
        let grupo = d.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("vídeo"),
            layout: &tuberia.get_bind_group_layout(0),
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&vista(&brillo)),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&vista(&color)),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::Sampler(&gpu.muestreo_sujeto),
                },
            ],
        });
        Self {
            brillo,
            color,
            grupo,
            tuberia,
        }
    }

    fn pintar(&self, gpu: &Gpu, nv12: &[u8], destino: &wgpu::TextureView) {
        let tam = self.brillo.size();
        let (y, uv) = nv12.split_at(tam.width as usize * tam.height as usize);
        for (textura, datos) in [(&self.brillo, y), (&self.color, uv)] {
            gpu.cola.write_texture(
                textura.as_image_copy(),
                datos,
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    // Las dos filas miden lo mismo: el color va a la mitad con dos canales.
                    bytes_per_row: Some(tam.width),
                    rows_per_image: None,
                },
                textura.size(),
            );
        }
        let mut codificador = gpu
            .dispositivo
            .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        {
            let mut pase = crate::gpu::pase_sobre(
                &mut codificador,
                destino,
                wgpu::LoadOp::Clear(wgpu::Color::BLACK),
            );
            pase.set_pipeline(&self.tuberia);
            pase.set_bind_group(0, &self.grupo, &[]);
            pase.draw(0..3, 0..1);
        }
        gpu.cola.submit([codificador.finish()]);
    }
}

/// Decodificador de NVIDIA para ese MP4, que además lo reduce de tamaño sin gastar procesador.
fn decodificador_nvidia(gpu: &Gpu, datos: &[u8]) -> Option<&'static str> {
    if !gpu.nombre.contains("NVIDIA") {
        return None;
    }
    let trae = |marca: &[u8]| datos.windows(4).any(|v| v == marca);
    [
        (b"avc1", "h264_cuvid"),
        (b"hvc1", "hevc_cuvid"),
        (b"hev1", "hevc_cuvid"),
        (b"av01", "av1_cuvid"),
    ]
    .into_iter()
    .find(|(marca, _)| trae(*marca))
    .map(|(_, d)| d)
}

type Abierto = (Child, mpsc::Receiver<Vec<u8>>, mpsc::Sender<Vec<u8>>);

/// Arranca ffmpeg y el hilo que recoge sus cuadros NV12 de `tam`.
fn abrir(
    ruta: &Path,
    [w, h]: [u32; 2],
    fps: u32,
    decodificador: Option<&str>,
) -> Result<Abierto, String> {
    let mut orden = Command::new("ffmpeg");
    orden.args(["-nostdin", "-loglevel", "error"]);
    let filtro = if let Some(d) = decodificador {
        orden.args([
            "-hwaccel",
            "cuda",
            "-c:v",
            d,
            "-resize",
            &format!("{w}x{h}"),
        ]);
        format!("fps={fps}")
    } else {
        orden.args(["-hwaccel", "auto"]);
        format!("fps={fps},scale={w}:{h}")
    };
    let mut proceso = orden
        // El vídeo viene del fondo: si en vez de un MP4 trae una lista que apunta a la red,
        // ffmpeg no la sigue.
        .args(["-protocol_whitelist", "file"])
        .args(["-stream_loop", "-1", "-i"])
        .arg(ruta)
        .args(["-an", "-vf", &filtro])
        .args(["-pix_fmt", "nv12", "-f", "rawvideo", "-"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .spawn()
        .map_err(|e| format!("no se pudo abrir ffmpeg: {e}"))?;
    let mut salida = proceso.stdout.take().ok_or("ffmpeg sin salida")?;
    // Si no se puede agrandar, va igual con la de serie.
    #[allow(unsafe_code)]
    // SAFETY: solo cambia el tamaño de una tubería que está abierta.
    let _ = unsafe { libc::fcntl(salida.as_raw_fd(), libc::F_SETPIPE_SZ, TUBERIA) };
    let (enviar, cuadros) = mpsc::sync_channel::<Vec<u8>>(1);
    let (usados, recoger) = mpsc::channel::<Vec<u8>>();
    let largo = w as usize * h as usize * 3 / 2;
    std::thread::spawn(move || {
        loop {
            let mut b = recoger.try_recv().unwrap_or_default();
            b.resize(largo, 0);
            if salida.read_exact(&mut b).is_err() || enviar.send(b).is_err() {
                return;
            }
        }
    });
    Ok((proceso, cuadros, usados))
}

/// Guarda `datos` en la caché (una sola vez), para los programas que solo leen archivos.
pub fn en_cache(carpeta: &str, datos: &[u8], extension: &str) -> Result<PathBuf, String> {
    let base = std::env::var_os("XDG_CACHE_HOME")
        .map(PathBuf::from)
        .or_else(|| Some(PathBuf::from(std::env::var_os("HOME")?).join(".cache")))
        .ok_or("no se sabe dónde está la caché")?
        .join("wallux")
        .join(carpeta);
    std::fs::create_dir_all(&base).map_err(|e| format!("{}: {e}", base.display()))?;
    let mut resumen = DefaultHasher::new();
    datos.hash(&mut resumen);
    let ruta = base.join(format!("{:016x}.{extension}", resumen.finish()));
    let completo = std::fs::metadata(&ruta).is_ok_and(|m| m.len() == datos.len() as u64);
    if !completo {
        std::fs::write(&ruta, datos).map_err(|e| format!("{}: {e}", ruta.display()))?;
    }
    Ok(ruta)
}

impl Video {
    /// `fps`: los de la pantalla; no se decodifican más cuadros de los que se van a ver.
    pub fn nuevo(gpu: &Gpu, datos: &[u8], tam: [u32; 2], fps: u32) -> Result<Self, String> {
        let ruta = en_cache("videos", datos, "mp4")?;
        // NV12 solo existe en tamaños pares.
        let tam = tam.map(|n| n.next_multiple_of(2).max(2));
        let fps = fps.clamp(1, FPS);
        let decodificador = decodificador_nvidia(gpu, datos);
        let (proceso, cuadros, usados) = abrir(&ruta, tam, fps, decodificador)?;
        Ok(Self {
            proceso,
            cuadros,
            usados,
            conversor: Conversor::nuevo(gpu, tam),
            fps,
            reserva: decodificador.map(|_| (ruta, tam)),
            proximo: Instant::now(),
            empezado: false,
        })
    }

    /// Espera un cuadro. El primero tarda en llegar, y sin él se vería negro.
    fn esperar(&mut self) -> Option<Vec<u8>> {
        let espera = Duration::from_millis(if self.empezado { 20 } else { 3000 });
        let mut llega = self.cuadros.recv_timeout(espera);
        if !self.empezado
            && matches!(llega, Err(mpsc::RecvTimeoutError::Disconnected))
            && let Some((ruta, tam)) = self.reserva.take()
        {
            let _ = self.proceso.wait();
            match abrir(&ruta, tam, self.fps, None) {
                Ok((proceso, cuadros, usados)) => {
                    (self.proceso, self.cuadros, self.usados) = (proceso, cuadros, usados);
                    llega = self.cuadros.recv_timeout(espera);
                }
                Err(e) => eprintln!("wallux-render: {e}"),
            }
        }
        self.empezado = true;
        llega.ok()
    }

    /// Sube a `destino` el cuadro que toque, si ya está listo.
    pub fn subir(&mut self, gpu: &Gpu, destino: &wgpu::TextureView) {
        let periodo = Duration::from_secs(1) / self.fps;
        let ahora = Instant::now();
        let mut ultimo = None;
        // A menos FPS que el vídeo se saltan cuadros, para que no vaya a cámara lenta.
        while self.proximo <= ahora {
            let Some(b) = self.esperar() else {
                // Arrancando, o estuvo en pausa: se sigue desde aquí sin recuperar lo perdido.
                self.proximo = ahora + periodo;
                break;
            };
            self.proximo += periodo;
            if self.proximo + Duration::from_millis(500) < ahora {
                self.proximo = ahora + periodo;
            }
            if let Some(viejo) = ultimo.replace(b) {
                let _ = self.usados.send(viejo);
            }
        }
        let Some(b) = ultimo else { return };
        self.conversor.pintar(gpu, &b, destino);
        let _ = self.usados.send(b);
    }
}

impl Drop for Video {
    fn drop(&mut self) {
        let _ = self.proceso.kill();
        let _ = self.proceso.wait();
    }
}
