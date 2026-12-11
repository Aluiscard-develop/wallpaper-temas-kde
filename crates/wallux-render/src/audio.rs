//! Audio para los fondos que reaccionan al sonido: se captura lo que suena en el equipo (el
//! monitor de la salida por defecto, vía `PipeWire`) y se resume en 64 bandas por canal, como
//! los `g_AudioSpectrum…` de Wallpaper Engine. Solo se captura mientras alguna escena visible lo
//! usa.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use pipewire as pw;
use pw::spa;

/// Bandas por canal; las de 32 y 16 se sacan juntando de dos en dos.
pub const BANDAS: usize = 64;
/// Muestras por análisis (unos 21 ms a 48 kHz).
const VENTANA: usize = 1024;
const FRECUENCIA: f32 = 48_000.0;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Espectro {
    pub izquierda: [f32; BANDAS],
    pub derecha: [f32; BANDAS],
}

impl Default for Espectro {
    fn default() -> Self {
        Self {
            izquierda: [0.0; BANDAS],
            derecha: [0.0; BANDAS],
        }
    }
}

impl Espectro {
    /// `n` bandas (16, 32 o 64) del canal: promedio de las de 64.
    pub fn bandas(&self, n: usize, derecha: bool) -> Vec<f32> {
        let origen = if derecha {
            &self.derecha
        } else {
            &self.izquierda
        };
        let n = n.clamp(1, BANDAS);
        let grupo = BANDAS / n;
        #[allow(clippy::cast_precision_loss)] // grupos pequeños
        origen
            .chunks(grupo)
            .take(n)
            .map(|c| c.iter().sum::<f32>() / c.len() as f32)
            .collect()
    }
}

/// Estado compartido entre la captura (bucle de `PipeWire`) y el hilo de pintado.
#[derive(Debug, Default)]
pub struct Audio {
    pub espectro: Mutex<Espectro>,
    /// Lo pone el hilo de pintado: hay una escena visible que usa el audio.
    pub quiere: AtomicBool,
    /// Fondos web escuchando el espectro ([`crate::oyentes`]).
    pub oyentes: AtomicUsize,
}

impl Audio {
    pub fn leer(&self) -> Espectro {
        self.espectro.lock().map(|e| *e).unwrap_or_default()
    }

    fn poner(&self, e: &Espectro) {
        if let Ok(mut actual) = self.espectro.lock() {
            *actual = *e;
        }
    }

    pub fn quiere(&self) -> bool {
        self.quiere.load(Ordering::Relaxed) || self.oyentes.load(Ordering::Relaxed) > 0
    }
}

/// FFT in situ (radix 2, `datos.len()` potencia de dos) sobre pares (real, imaginaria).
fn fft(datos: &mut [(f32, f32)]) {
    let n = datos.len();
    let mut j = 0;
    for i in 1..n {
        let mut bit = n >> 1;
        while j & bit != 0 {
            j ^= bit;
            bit >>= 1;
        }
        j |= bit;
        if i < j {
            datos.swap(i, j);
        }
    }
    let mut largo = 2;
    while largo <= n {
        #[allow(clippy::cast_precision_loss)] // tamaños pequeños
        let angulo = -2.0 * std::f32::consts::PI / largo as f32;
        for inicio in (0..n).step_by(largo) {
            for k in 0..largo / 2 {
                #[allow(clippy::cast_precision_loss)]
                let (s, c) = (angulo * k as f32).sin_cos();
                let (ar, ai) = datos[inicio + k];
                let (br, bi) = datos[inicio + k + largo / 2];
                let (tr, ti) = (br * c - bi * s, br * s + bi * c);
                datos[inicio + k] = (ar + tr, ai + ti);
                datos[inicio + k + largo / 2] = (ar - tr, ai - ti);
            }
        }
        largo <<= 1;
    }
}

/// Banda (0..64) de cada frecuencia, en escala logarítmica de 20 Hz a 16 kHz.
#[allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss
)] // índices pequeños y positivos
fn banda_de(indice: usize) -> Option<usize> {
    let f = indice as f32 * FRECUENCIA / VENTANA as f32;
    if !(20.0..16_000.0).contains(&f) {
        return None;
    }
    let t = (f / 20.0).ln() / (16_000.0f32 / 20.0).ln();
    Some(((t * BANDAS as f32) as usize).min(BANDAS - 1))
}

/// Espectro de una ventana de muestras (ventana de Hann), con valores de 0 a 1.
pub fn analizar(muestras: &[f32]) -> [f32; BANDAS] {
    let n = muestras.len().next_power_of_two().min(VENTANA);
    #[allow(clippy::cast_precision_loss)]
    let mut datos: Vec<(f32, f32)> = (0..n)
        .map(|i| {
            let hann = 0.5 - 0.5 * (2.0 * std::f32::consts::PI * i as f32 / n as f32).cos();
            (muestras.get(i).copied().unwrap_or(0.0) * hann, 0.0)
        })
        .collect();
    fft(&mut datos);
    let mut suma = [0.0f32; BANDAS];
    let mut cuantos = [0u32; BANDAS];
    for (i, (re, im)) in datos.iter().take(n / 2).enumerate() {
        if let Some(b) = banda_de(i * VENTANA / n) {
            suma[b] = suma[b].max((re * re + im * im).sqrt());
            cuantos[b] += 1;
        }
    }
    // Las bandas graves sin frecuencia propia toman la de la vecina.
    let mut ultima = 0.0;
    #[allow(clippy::cast_precision_loss)]
    let escala = 4.0 / n as f32;
    let mut salida = [0.0f32; BANDAS];
    for b in 0..BANDAS {
        if cuantos[b] > 0 {
            ultima = suma[b] * escala;
        }
        // Compresión suave para que la música normal quede entre 0 y 1.
        salida[b] = (ultima * 2.0).sqrt().min(1.0);
    }
    salida
}

/// Suaviza: sube enseguida y baja poco a poco, como un vúmetro.
fn suavizar(anterior: &mut [f32; BANDAS], nuevo: &[f32; BANDAS]) {
    for (a, n) in anterior.iter_mut().zip(nuevo) {
        *a = if *n > *a { *n } else { *a * 0.85 + n * 0.15 };
    }
}

struct Buferes {
    izquierda: Vec<f32>,
    derecha: Vec<f32>,
    actual: Espectro,
}

/// Captura de audio viva; al soltarla se deja de capturar y el espectro vuelve a cero.
pub struct Captura {
    _flujo: pw::stream::StreamRc,
    _escucha: pw::stream::StreamListener<()>,
    audio: Arc<Audio>,
}

impl Drop for Captura {
    fn drop(&mut self) {
        self.audio.poner(&Espectro::default());
    }
}

fn formato() -> Result<Vec<u8>, pw::Error> {
    let mut info = spa::param::audio::AudioInfoRaw::new();
    info.set_format(spa::param::audio::AudioFormat::F32LE);
    info.set_rate(48_000);
    info.set_channels(2);
    let objeto = spa::pod::Object {
        type_: spa::sys::SPA_TYPE_OBJECT_Format,
        id: spa::sys::SPA_PARAM_EnumFormat,
        properties: info.into(),
    };
    Ok(spa::pod::serialize::PodSerializer::serialize(
        std::io::Cursor::new(Vec::new()),
        &spa::pod::Value::Object(objeto),
    )
    .map_err(|_| pw::Error::CreationFailed)?
    .0
    .into_inner())
}

impl Captura {
    pub fn nueva(core: &pw::core::CoreRc, audio: Arc<Audio>) -> Result<Self, pw::Error> {
        let flujo = pw::stream::StreamRc::new(
            core.clone(),
            "wallux-audio",
            pw::properties::properties! {
                *pw::keys::MEDIA_TYPE => "Audio",
                *pw::keys::MEDIA_CATEGORY => "Capture",
                *pw::keys::MEDIA_ROLE => "Music",
                *pw::keys::NODE_NAME => "wallux-audio",
                *pw::keys::NODE_DESCRIPTION => "Wallux (fondos que reaccionan al sonido)",
                // Lo que suena por la salida, no el micrófono.
                *pw::keys::STREAM_CAPTURE_SINK => "true",
            },
        )?;
        let buferes = Rc::new(RefCell::new(Buferes {
            izquierda: Vec::with_capacity(VENTANA),
            derecha: Vec::with_capacity(VENTANA),
            actual: Espectro::default(),
        }));
        let destino = Arc::clone(&audio);
        let escucha = flujo
            .add_local_listener_with_user_data(())
            .process(move |flujo, ()| {
                let Some(mut bufer) = flujo.dequeue_buffer() else {
                    return;
                };
                let datos = &mut bufer.datas_mut()[0];
                let tam = datos.chunk().size() as usize;
                let Some(bytes) = datos.data() else { return };
                let mut b = buferes.borrow_mut();
                for marco in bytes[..tam.min(bytes.len())].as_chunks::<8>().0 {
                    let [l0, l1, l2, l3, r0, r1, r2, r3] = *marco;
                    let l = f32::from_le_bytes([l0, l1, l2, l3]);
                    let r = f32::from_le_bytes([r0, r1, r2, r3]);
                    b.izquierda.push(l);
                    b.derecha.push(r);
                    if b.izquierda.len() == VENTANA {
                        let (l, r) = (analizar(&b.izquierda), analizar(&b.derecha));
                        suavizar(&mut b.actual.izquierda, &l);
                        suavizar(&mut b.actual.derecha, &r);
                        destino.poner(&b.actual);
                        b.izquierda.clear();
                        b.derecha.clear();
                    }
                }
            })
            .register()?;
        let datos = formato()?;
        let pod = spa::pod::Pod::from_bytes(&datos).ok_or(pw::Error::CreationFailed)?;
        flujo.connect(
            spa::utils::Direction::Input,
            None,
            pw::stream::StreamFlags::AUTOCONNECT | pw::stream::StreamFlags::MAP_BUFFERS,
            &mut [pod],
        )?;
        Ok(Self {
            _flujo: flujo,
            _escucha: escucha,
            audio,
        })
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn un_tono_cae_en_su_banda() {
        #[allow(clippy::cast_precision_loss)]
        let tono = |hz: f32| -> Vec<f32> {
            (0..VENTANA)
                .map(|i| (2.0 * std::f32::consts::PI * hz * i as f32 / FRECUENCIA).sin() * 0.5)
                .collect()
        };
        let graves = analizar(&tono(100.0));
        let agudos = analizar(&tono(5000.0));
        let maximo = |e: &[f32; BANDAS]| {
            e.iter()
                .enumerate()
                .max_by(|a, b| a.1.total_cmp(b.1))
                .map(|(i, _)| i)
                .unwrap()
        };
        let (g, a) = (maximo(&graves), maximo(&agudos));
        assert!(g < 20 && a > 40, "graves en {g}, agudos en {a}");
        assert!(graves[g] > 0.3 && graves[g] <= 1.0, "{}", graves[g]);
        assert!(analizar(&[0.0; VENTANA]).iter().all(|v| *v == 0.0));
    }

    #[test]
    #[allow(clippy::float_cmp)] // promedios exactos en binario
    fn junta_bandas_de_dos_en_dos() {
        let mut e = Espectro::default();
        e.derecha[0] = 1.0;
        e.derecha[1] = 0.5;
        assert_eq!(e.bandas(32, true)[0], 0.75);
        assert_eq!(e.bandas(16, true).len(), 16);
        assert_eq!(e.bandas(64, false)[0], 0.0);
    }
}
