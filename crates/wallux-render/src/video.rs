//! Vídeos dentro de una escena (texturas `.tex` con un MP4): los decodifica `ffmpeg` en otro
//! proceso y los cuadros llegan por su salida estándar. Si nadie los recoge, el proceso se queda
//! esperando y no gasta CPU.

use std::hash::{DefaultHasher, Hash, Hasher};
use std::io::Read;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use crate::gpu::Gpu;

/// Cuadros por segundo que se decodifican.
const FPS: u32 = 30;

pub struct Video {
    proceso: Child,
    cuadros: mpsc::Receiver<Vec<u8>>,
    /// Para devolver los búferes usados y no pedir memoria en cada cuadro.
    usados: mpsc::Sender<Vec<u8>>,
    tam: [u32; 2],
    proximo: Instant,
    empezado: bool,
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
    pub fn nuevo(datos: &[u8], tam: [u32; 2]) -> Result<Self, String> {
        let ruta = en_cache("videos", datos, "mp4")?;
        let [w, h] = tam;
        let mut proceso = Command::new("ffmpeg")
            .args(["-nostdin", "-loglevel", "error", "-hwaccel", "auto"])
            // El vídeo viene del fondo: si en vez de un MP4 trae una lista que apunta a la red,
            // ffmpeg no la sigue.
            .args(["-protocol_whitelist", "file"])
            .args(["-stream_loop", "-1", "-i"])
            .arg(ruta)
            .args(["-an", "-vf", &format!("fps={FPS},scale={w}:{h}")])
            .args(["-pix_fmt", "rgba", "-f", "rawvideo", "-"])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .spawn()
            .map_err(|e| format!("no se pudo abrir ffmpeg: {e}"))?;
        let mut salida = proceso.stdout.take().ok_or("ffmpeg sin salida")?;
        let (enviar, cuadros) = mpsc::sync_channel::<Vec<u8>>(1);
        let (usados, recoger) = mpsc::channel::<Vec<u8>>();
        let largo = w as usize * h as usize * 4;
        std::thread::spawn(move || {
            loop {
                let mut b = recoger.try_recv().unwrap_or_default();
                b.resize(largo, 0);
                if salida.read_exact(&mut b).is_err() || enviar.send(b).is_err() {
                    return;
                }
            }
        });
        Ok(Self {
            proceso,
            cuadros,
            usados,
            tam,
            proximo: Instant::now(),
            empezado: false,
        })
    }

    /// Sube a `destino` el cuadro que toque, si ya está listo.
    pub fn subir(&mut self, gpu: &Gpu, destino: &wgpu::TextureView) {
        let periodo = Duration::from_secs(1) / FPS;
        let ahora = Instant::now();
        let mut ultimo = None;
        // A menos FPS que el vídeo se saltan cuadros, para que no vaya a cámara lenta.
        while self.proximo <= ahora {
            // El primero tarda en llegar, y sin él se vería negro.
            let espera = if self.empezado { 20 } else { 3000 };
            let llega = self.cuadros.recv_timeout(Duration::from_millis(espera));
            self.empezado = true;
            let Ok(b) = llega else {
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
        let [w, h] = self.tam;
        gpu.cola.write_texture(
            destino.texture().as_image_copy(),
            &b,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(w * 4),
                rows_per_image: Some(h),
            },
            destino.texture().size(),
        );
        let _ = self.usados.send(b);
    }
}

impl Drop for Video {
    fn drop(&mut self) {
        let _ = self.proceso.kill();
        let _ = self.proceso.wait();
    }
}
