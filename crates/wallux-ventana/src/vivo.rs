//! Vista previa animada de la tarjeta elegida en el selector: unos segundos del vídeo (con
//! `ffmpeg`, como el renderizador) o la vista previa si es un GIF animado. Corre en un hilo que se
//! para solo al soltar el [`Vivo`]; los cuadros salen ya del tamaño de la tarjeta grande.

use std::io::{BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use image::imageops::FilterType;
use image::{AnimationDecoder, DynamicImage, RgbaImage};

/// Tamaño de los cuadros: 16:9, como la tarjeta grande (`miniaturas::GRANDE`), y pequeño para
/// que decodificar y pasar cada cuadro cueste poco.
pub const ANCHO: u32 = 640;
pub const ALTO: u32 = 360;
/// Cuadros por segundo del vídeo.
const FPS: u32 = 24;

/// De dónde salen los cuadros.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Fuente {
    /// Un vídeo: se decodifica con `ffmpeg` en bucle.
    Video(PathBuf),
    /// Un GIF animado (la vista previa de muchas escenas y webs).
    Gif(PathBuf),
}

impl Fuente {
    /// Qué se puede animar de un fondo: su vídeo si lo es, si no la vista previa si es un GIF.
    pub fn de(fondo: &nucleo::we::Fondo) -> Option<Self> {
        if fondo.tipo == nucleo::we::Tipo::Video && !fondo.archivo.is_empty() {
            let ruta = fondo.ruta_archivo();
            if ruta.is_file() {
                return Some(Fuente::Video(ruta));
            }
        }
        let previa = fondo.vista_previa.as_ref()?;
        let es_gif = previa
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("gif"));
        es_gif.then(|| Fuente::Gif(previa.clone()))
    }
}

/// Una vista previa en marcha. Al soltarla, el hilo (y `ffmpeg`, si lo hay) termina.
pub struct Vivo {
    parar: Arc<AtomicBool>,
}

impl Drop for Vivo {
    fn drop(&mut self) {
        self.parar.store(true, Ordering::Relaxed);
    }
}

/// Arranca el hilo. `entregar` recibe cada cuadro (`ANCHO`×`ALTO`) y devuelve `false` para parar.
pub fn arrancar(
    fuente: Fuente,
    mut entregar: impl FnMut(RgbaImage) -> bool + Send + 'static,
) -> Option<Vivo> {
    let parar = Arc::new(AtomicBool::new(false));
    let bandera = parar.clone();
    std::thread::Builder::new()
        .name("vista-previa".into())
        .spawn(move || {
            let mut seguir = |cuadro| !bandera.load(Ordering::Relaxed) && entregar(cuadro);
            match fuente {
                // Sin ffmpeg o con un vídeo que no lee no hay nada que mostrar.
                Fuente::Video(ruta) => video(&ruta, &bandera, &mut seguir),
                Fuente::Gif(ruta) => gif(&ruta, &bandera, &mut seguir),
            }
        })
        .ok()?;
    Some(Vivo { parar })
}

/// Decodifica el vídeo en bucle al ritmo real.
fn video(ruta: &Path, parar: &AtomicBool, seguir: &mut impl FnMut(RgbaImage) -> bool) {
    let filtro = format!(
        "scale={ANCHO}:{ALTO}:force_original_aspect_ratio=increase,crop={ANCHO}:{ALTO},fps={FPS}"
    );
    let Ok(mut proceso) = Command::new("ffmpeg")
        .args(["-nostdin", "-hide_banner", "-loglevel", "error", "-re"])
        .args(["-stream_loop", "-1", "-i"])
        .arg(ruta)
        .args([
            "-an", "-vf", &filtro, "-pix_fmt", "rgba", "-f", "rawvideo", "pipe:1",
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
    else {
        return;
    };
    if let Some(mut salida) = proceso.stdout.take() {
        let tam = (ANCHO * ALTO * 4) as usize;
        loop {
            let mut datos = vec![0; tam];
            if salida.read_exact(&mut datos).is_err() || parar.load(Ordering::Relaxed) {
                break;
            }
            let Some(cuadro) = RgbaImage::from_raw(ANCHO, ALTO, datos) else {
                break;
            };
            if !seguir(cuadro) {
                break;
            }
        }
    }
    let _ = proceso.kill();
    let _ = proceso.wait();
}

/// Reproduce un GIF en bucle con sus tiempos. Se vuelve a leer en cada vuelta para no tener
/// todos los cuadros en memoria; si solo tiene uno, no hace nada.
fn gif(ruta: &Path, parar: &AtomicBool, seguir: &mut impl FnMut(RgbaImage) -> bool) {
    loop {
        let Ok(archivo) = std::fs::File::open(ruta) else {
            return;
        };
        let Ok(decodificador) = image::codecs::gif::GifDecoder::new(BufReader::new(archivo)) else {
            return;
        };
        let mut cuadros = 0_u32;
        for cuadro in decodificador.into_frames() {
            let Ok(cuadro) = cuadro else {
                break;
            };
            let (num, den) = cuadro.delay().numer_denom_ms();
            // Los navegadores suben a 100 ms los retrasos menores de 20 ms; aquí igual.
            let ms = num.checked_div(den).unwrap_or(100);
            let espera = Duration::from_millis(u64::from(if ms < 20 { 100 } else { ms }));
            let imagen = DynamicImage::ImageRgba8(cuadro.into_buffer())
                .resize_to_fill(ANCHO, ALTO, FilterType::Triangle)
                .to_rgba8();
            cuadros += 1;
            if !seguir(imagen) || !dormir(espera, parar) {
                return;
            }
        }
        if cuadros <= 1 {
            return;
        }
    }
}

/// Espera a trozos para que soltar el [`Vivo`] se note enseguida. `false` si hay que parar.
fn dormir(tiempo: Duration, parar: &AtomicBool) -> bool {
    let paso = Duration::from_millis(20);
    let mut falta = tiempo;
    while !falta.is_zero() {
        if parar.load(Ordering::Relaxed) {
            return false;
        }
        let ahora = falta.min(paso);
        std::thread::sleep(ahora);
        falta -= ahora;
    }
    !parar.load(Ordering::Relaxed)
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use std::sync::mpsc;

    fn fondo(dir: &Path, tipo: nucleo::we::Tipo, archivo: &str, previa: &str) -> nucleo::we::Fondo {
        nucleo::we::Fondo {
            id: "1".into(),
            titulo: "t".into(),
            tipo,
            carpeta: dir.to_path_buf(),
            archivo: archivo.into(),
            vista_previa: Some(dir.join(previa)),
            etiquetas: vec![],
        }
    }

    #[test]
    fn elige_la_fuente() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("v.mp4"), b"x").unwrap();
        let video = fondo(dir.path(), nucleo::we::Tipo::Video, "v.mp4", "p.gif");
        assert_eq!(
            Fuente::de(&video),
            Some(Fuente::Video(dir.path().join("v.mp4")))
        );
        let escena = fondo(dir.path(), nucleo::we::Tipo::Scene, "scene.pkg", "p.GIF");
        assert_eq!(
            Fuente::de(&escena),
            Some(Fuente::Gif(dir.path().join("p.GIF")))
        );
        let quieta = fondo(dir.path(), nucleo::we::Tipo::Web, "index.html", "p.jpg");
        assert_eq!(Fuente::de(&quieta), None);
        // Un vídeo que falta usa la vista previa.
        let sin = fondo(dir.path(), nucleo::we::Tipo::Video, "no.mp4", "p.gif");
        assert_eq!(
            Fuente::de(&sin),
            Some(Fuente::Gif(dir.path().join("p.gif")))
        );
    }

    #[test]
    fn reproduce_un_gif_animado_y_para_al_soltarlo() {
        use image::codecs::gif::GifEncoder;
        use image::{Delay, Frame, Rgba};
        let dir = tempfile::tempdir().unwrap();
        let ruta = dir.path().join("p.gif");
        {
            let mut enc = GifEncoder::new(std::fs::File::create(&ruta).unwrap());
            for color in [[255, 0, 0, 255], [0, 0, 255, 255]] {
                let img = RgbaImage::from_pixel(32, 18, Rgba(color));
                enc.encode_frame(Frame::from_parts(
                    img,
                    0,
                    0,
                    Delay::from_numer_denom_ms(30, 1),
                ))
                .unwrap();
            }
        }
        let (tx, rx) = mpsc::channel();
        let vivo = arrancar(Fuente::Gif(ruta), move |c| tx.send(c).is_ok()).unwrap();
        let a = rx.recv_timeout(Duration::from_secs(5)).unwrap();
        let b = rx.recv_timeout(Duration::from_secs(5)).unwrap();
        let c = rx.recv_timeout(Duration::from_secs(5)).unwrap();
        assert_eq!(a.dimensions(), (ANCHO, ALTO));
        assert!(a.get_pixel(5, 5)[0] > 200 && b.get_pixel(5, 5)[2] > 200);
        assert_eq!(a, c, "da la vuelta");
        drop(vivo);
        std::thread::sleep(Duration::from_millis(200));
        while rx.try_recv().is_ok() {}
        std::thread::sleep(Duration::from_millis(200));
        assert!(rx.try_recv().is_err(), "dejó de mandar cuadros");
    }

    #[test]
    fn un_gif_quieto_no_anima() {
        let dir = tempfile::tempdir().unwrap();
        let ruta = dir.path().join("p.gif");
        RgbaImage::from_pixel(8, 8, image::Rgba([1, 2, 3, 255]))
            .save(&ruta)
            .unwrap();
        let (tx, rx) = mpsc::channel();
        let _vivo = arrancar(Fuente::Gif(ruta), move |c| tx.send(c).is_ok()).unwrap();
        assert!(rx.recv_timeout(Duration::from_secs(5)).is_ok());
        assert!(rx.recv_timeout(Duration::from_millis(400)).is_err());
    }
}
