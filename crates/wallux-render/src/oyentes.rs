//! Espectro del audio para los fondos web (`wallpaperRegisterAudioListener` de Wallpaper Engine).
//!
//! La página no puede escuchar el sonido del equipo por sí sola (el navegador no ofrece los
//! «monitores» de `PipeWire`), así que se lo damos nosotros: un servidor HTTP mínimo en
//! `127.0.0.1`, en un puerto libre, que manda el espectro como *Server-Sent Events* unas 30 veces
//! por segundo. El puerto y una clave se anotan en `$XDG_RUNTIME_DIR/wallux-audio.json`
//! (solo legible por el usuario); sin la clave no se responde nada.
//! Mientras alguien escucha se captura el audio, igual que para una escena que lo usa.

use std::fmt::Write as _;
use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::os::unix::fs::OpenOptionsExt;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;

use crate::audio::{Audio, BANDAS};

/// Más no hacen falta (una página por pantalla) y así nadie agota los hilos.
const MAXIMO: usize = 8;
const PERIODO: Duration = Duration::from_millis(33);

/// Abre el servidor en su hilo y anota dónde está en `anotacion`.
pub fn servir(audio: Arc<Audio>, anotacion: &Path) -> Result<(), String> {
    let escucha = TcpListener::bind("127.0.0.1:0").map_err(|e| e.to_string())?;
    let puerto = escucha.local_addr().map_err(|e| e.to_string())?.port();
    let clave = clave()?;
    anotar(anotacion, puerto, &clave)?;
    std::thread::Builder::new()
        .name("audio-web".into())
        .stack_size(64 * 1024)
        .spawn(move || {
            for flujo in escucha.incoming().flatten() {
                if audio.oyentes.load(Ordering::Relaxed) >= MAXIMO {
                    continue;
                }
                let audio = Arc::clone(&audio);
                let clave = clave.clone();
                let _ = std::thread::Builder::new()
                    .name("oyente".into())
                    .stack_size(64 * 1024)
                    .spawn(move || atender(&flujo, &audio, &clave));
            }
        })
        .map_err(|e| e.to_string())?;
    Ok(())
}

fn clave() -> Result<String, String> {
    let mut bytes = [0u8; 16];
    std::fs::File::open("/dev/urandom")
        .and_then(|mut f| std::io::Read::read_exact(&mut f, &mut bytes))
        .map_err(|e| format!("sin azar para la clave del audio: {e}"))?;
    Ok(bytes.iter().fold(String::new(), |mut texto, b| {
        let _ = write!(texto, "{b:02x}");
        texto
    }))
}

fn anotar(ruta: &Path, puerto: u16, clave: &str) -> Result<(), String> {
    let texto = serde_json::json!({ "puerto": puerto, "clave": clave }).to_string();
    let temporal = ruta.with_extension("nuevo");
    let _ = std::fs::remove_file(&temporal);
    std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&temporal)
        .and_then(|mut f| f.write_all(texto.as_bytes()))
        .and_then(|()| std::fs::rename(&temporal, ruta))
        .map_err(|e| format!("{}: {e}", ruta.display()))
}

/// Si la petición (su primera línea) trae la clave.
pub fn pide_bien(linea: &str, clave: &str) -> bool {
    linea
        .strip_prefix("GET /espectro?clave=")
        .and_then(|resto| resto.split_whitespace().next())
        .is_some_and(|c| c == clave)
}

/// Las 128 cifras que espera Wallpaper Engine: 64 bandas del canal izquierdo y 64 del derecho.
pub fn mensaje(izquierda: &[f32; BANDAS], derecha: &[f32; BANDAS]) -> String {
    let mut texto = String::from("data: [");
    for (i, v) in izquierda.iter().chain(derecha).enumerate() {
        if i > 0 {
            texto.push(',');
        }
        let _ = write!(texto, "{:.3}", v.max(0.0));
    }
    texto.push_str("]\n\n");
    texto
}

fn atender(flujo: &TcpStream, audio: &Audio, clave: &str) {
    let _ = flujo.set_read_timeout(Some(Duration::from_secs(5)));
    let mut lector = BufReader::new(flujo);
    let mut linea = String::new();
    if lector.read_line(&mut linea).is_err() {
        return;
    }
    let mut escritura = flujo;
    if !pide_bien(&linea, clave) {
        let _ = escritura.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\n\r\n");
        return;
    }
    // Las páginas de los fondos son archivos locales: su origen es «null».
    let cabecera = "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nCache-Control: no-cache\r\n\
                    Access-Control-Allow-Origin: *\r\nConnection: keep-alive\r\n\r\n";
    if escritura.write_all(cabecera.as_bytes()).is_err() {
        return;
    }
    audio.oyentes.fetch_add(1, Ordering::Relaxed);
    loop {
        let e = audio.leer();
        if escritura
            .write_all(mensaje(&e.izquierda, &e.derecha).as_bytes())
            .is_err()
        {
            break;
        }
        std::thread::sleep(PERIODO);
    }
    audio.oyentes.fetch_sub(1, Ordering::Relaxed);
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn solo_con_la_clave_y_en_el_formato_de_wallpaper_engine() {
        assert!(pide_bien("GET /espectro?clave=abc HTTP/1.1\r\n", "abc"));
        assert!(!pide_bien("GET /espectro?clave=abd HTTP/1.1\r\n", "abc"));
        assert!(!pide_bien("GET /espectro?clave=abcd HTTP/1.1\r\n", "abc"));
        assert!(!pide_bien("GET / HTTP/1.1\r\n", "abc"));
        let mut izquierda = [0.0; BANDAS];
        izquierda[0] = 0.5;
        let texto = mensaje(&izquierda, &[-1.0; BANDAS]);
        let datos: Vec<f32> =
            serde_json::from_str(texto.trim().strip_prefix("data: ").unwrap()).unwrap();
        assert_eq!(datos.len(), 128);
        assert_eq!((datos[0], datos[64]), (0.5, 0.0));
    }

    #[test]
    fn el_servidor_manda_el_espectro_a_quien_trae_la_clave() {
        use std::io::Read;
        let dir = std::env::temp_dir().join(format!("wallux-oyentes-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let ruta = dir.join("wallux-audio.json");
        let audio = Arc::new(Audio::default());
        servir(Arc::clone(&audio), &ruta).unwrap();
        let datos: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&ruta).unwrap()).unwrap();
        let puerto = datos["puerto"].as_u64().unwrap();
        let mut c = TcpStream::connect(("127.0.0.1", u16::try_from(puerto).unwrap())).unwrap();
        write!(
            c,
            "GET /espectro?clave={} HTTP/1.1\r\n\r\n",
            datos["clave"].as_str().unwrap()
        )
        .unwrap();
        let mut leido = vec![0u8; 400];
        c.read_exact(&mut leido).unwrap();
        let texto = String::from_utf8_lossy(&leido);
        assert!(texto.contains("text/event-stream") && texto.contains("data: [0.000,"));
        assert!(audio.quiere(), "con alguien escuchando se captura el audio");
        std::fs::remove_dir_all(dir).unwrap();
    }
}
