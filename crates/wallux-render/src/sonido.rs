//! El sonido propio de una escena: lo toca `mpv` (o `ffplay`) en otro proceso, uno por objeto de
//! sonido, solo si la pantalla no está en silencio. Mientras nadie mira, el proceso queda parado.

use std::path::PathBuf;
use std::process::{Child, Command, Stdio};

use escena::archivos::Fuente;
use escena::escena::Sonido;

use crate::video::en_cache;

struct Pista {
    sonido: Sonido,
    archivos: Vec<PathBuf>,
    proceso: Option<Child>,
}

pub struct Sonidos {
    pistas: Vec<Pista>,
    /// Volumen de la pantalla, de 0 a 1.
    volumen: f32,
}

impl Sonidos {
    /// Saca las pistas de la escena y arranca las que suenan desde el principio. `None` si la
    /// pantalla está en silencio o la escena no trae sonido.
    pub fn nuevos(fuente: &Fuente, sonidos: &[Sonido], volumen: f32) -> Option<Self> {
        if volumen <= 0.0 || sonidos.is_empty() {
            return None;
        }
        let pistas = sonidos
            .iter()
            .filter(|s| s.volumen > 0.0)
            .map(|s| Pista {
                archivos: s
                    .pistas
                    .iter()
                    .filter_map(|p| {
                        let extension = p.rsplit('.').next().unwrap_or("mp3");
                        let archivo = fuente
                            .leer(p)
                            .map_err(|e| e.to_string())
                            .and_then(|d| en_cache("sonidos", &d, extension));
                        archivo
                            .map_err(|e| eprintln!("wallux-render: sonido {p}: {e}"))
                            .ok()
                    })
                    .collect(),
                sonido: s.clone(),
                proceso: None,
            })
            .collect();
        let mut nuevos = Self { pistas, volumen };
        for p in &mut nuevos.pistas {
            if !p.sonido.callado {
                p.arrancar(volumen);
            }
        }
        Some(nuevos)
    }

    /// Lo que pide un guion: que suene o que pare.
    pub fn pedir(&mut self, nombre: &str, suena: bool) {
        for p in self.pistas.iter_mut().filter(|p| p.sonido.nombre == nombre) {
            p.parar();
            if suena {
                p.arrancar(self.volumen);
            }
        }
    }

    /// Detiene o sigue todo lo que suena.
    pub fn pausar(&self, si: bool) {
        for proceso in self.pistas.iter().filter_map(|p| p.proceso.as_ref()) {
            let senal = if si { "-STOP" } else { "-CONT" };
            let _ = Command::new("kill")
                .arg(senal)
                .arg(proceso.id().to_string())
                .status();
        }
    }
}

impl Pista {
    fn arrancar(&mut self, volumen: f32) {
        let Some(primera) = self.archivos.first() else {
            return;
        };
        let s = &self.sonido;
        let volumen = s.volumen * volumen;
        let mut mpv = Command::new("mpv");
        // Sin configuración ni yt-dlp: el sonido viene del fondo y no debe llevar a mpv a la red.
        mpv.args([
            "--no-config",
            "--no-terminal",
            "--vid=no",
            "--really-quiet",
            "--ytdl=no",
        ])
        // En mpv el volumen es cúbico.
        .arg(format!("--volume={:.1}", volumen.cbrt() * 100.0))
        .arg("--audio-client-name=Wallux");
        if s.repetir {
            mpv.arg("--loop-playlist=inf");
        }
        if s.azar {
            mpv.arg("--shuffle");
        }
        mpv.arg("--").args(&self.archivos);
        let mut ffplay = Command::new("ffplay");
        ffplay
            .args(["-nodisp", "-autoexit", "-loglevel", "error", "-volume"])
            .arg(format!("{:.0}", volumen * 100.0))
            .args(["-loop", if s.repetir { "0" } else { "1" }])
            .arg(primera);
        for orden in [&mut mpv, &mut ffplay] {
            orden
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null());
            if let Ok(proceso) = orden.spawn() {
                self.proceso = Some(proceso);
                return;
            }
        }
        eprintln!("wallux-render: para el sonido de las escenas hace falta mpv o ffplay");
    }

    fn parar(&mut self) {
        if let Some(mut p) = self.proceso.take() {
            let _ = p.kill();
            let _ = p.wait();
        }
    }
}

impl Drop for Pista {
    fn drop(&mut self) {
        self.parar();
    }
}
