//! Agregar fondos propios: una imagen, un vídeo, una carpeta web o un proyecto de Wallpaper Engine
//! exportado. Se copian a la carpeta de Wallux (`~/.local/share/wallux/fondos/<id>/`) con un
//! `project.json` escrito por Wallux, así el plugin los dibuja como cualquier otro fondo y nunca se
//! escribe en las carpetas de Wallpaper Engine.
//!
//! Una imagen se envuelve en una página web con la imagen incrustada (`data:`), porque el plugin
//! no tiene tipo «imagen» y así no depende de que la página pueda leer otros archivos locales.

use std::path::{Path, PathBuf};

use serde_json::{Value, json};

#[cfg(test)]
use crate::we::Tipo;
use crate::we::{Fondo, leer_fondo};
use crate::{Error, Resultado, escribir_atomico};

/// Prefijo de los ids de los fondos agregados: nunca choca con un id numérico del Workshop.
pub const PREFIJO: &str = "wallux-";

const VIDEOS: [&str; 6] = ["mp4", "webm", "mkv", "mov", "avi", "m4v"];
const IMAGENES: [&str; 6] = ["png", "jpg", "jpeg", "webp", "gif", "bmp"];

/// Qué se va a agregar, según la ruta de origen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Clase {
    Imagen,
    Video,
    /// Carpeta con `index.html`.
    Web,
    /// Carpeta con su propio `project.json` (un fondo de Wallpaper Engine copiado o exportado).
    Proyecto,
}

fn extension(ruta: &Path) -> String {
    ruta.extension()
        .and_then(|e| e.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase()
}

/// Elegir el `project.json` o el `index.html` de una carpeta es elegir la carpeta (los diálogos
/// de abrir archivo no siempre dejan elegir carpetas).
pub fn normalizar(origen: &Path) -> &Path {
    let nombre = origen
        .file_name()
        .map(|n| n.to_string_lossy().to_ascii_lowercase());
    match (nombre.as_deref(), origen.parent()) {
        (Some("project.json" | "index.html"), Some(carpeta)) if origen.is_file() => carpeta,
        _ => origen,
    }
}

/// Lo que es `origen`, o un error que explica qué se acepta.
pub fn clasificar(origen: &Path) -> Resultado<Clase> {
    let origen = normalizar(origen);
    if origen.is_dir() {
        if origen.join("project.json").is_file() {
            return Ok(Clase::Proyecto);
        }
        if origen.join("index.html").is_file() {
            return Ok(Clase::Web);
        }
        return Err(Error::usuario(format!(
            "{} no tiene project.json ni index.html: no parece un fondo",
            origen.display()
        )));
    }
    if !origen.is_file() {
        return Err(Error::usuario(format!("no existe {}", origen.display())));
    }
    let ext = extension(origen);
    if VIDEOS.contains(&ext.as_str()) {
        Ok(Clase::Video)
    } else if IMAGENES.contains(&ext.as_str()) {
        Ok(Clase::Imagen)
    } else if ext == "html" || ext == "htm" {
        Err(Error::usuario(
            "para un fondo web elige la carpeta que contiene el index.html (con sus scripts e imágenes)",
        ))
    } else {
        Err(Error::usuario(format!(
            "no sé usar «{}» como fondo: elige una imagen ({}), un vídeo ({}) o una carpeta web",
            origen
                .file_name()
                .map_or_else(Default::default, |n| n.to_string_lossy()),
            IMAGENES.join(", "),
            VIDEOS.join(", ")
        )))
    }
}

/// Parte legible de un id: minúsculas, letras y números ASCII separados por guiones.
pub fn slug(titulo: &str) -> String {
    let mut salida = String::new();
    for c in titulo.chars().flat_map(char::to_lowercase) {
        let c = match c {
            'á' | 'à' | 'ä' | 'â' => 'a',
            'é' | 'è' | 'ë' | 'ê' => 'e',
            'í' | 'ì' | 'ï' | 'î' => 'i',
            'ó' | 'ò' | 'ö' | 'ô' => 'o',
            'ú' | 'ù' | 'ü' | 'û' => 'u',
            'ñ' => 'n',
            otro => otro,
        };
        if c.is_ascii_alphanumeric() {
            salida.push(c);
        } else if !salida.is_empty() && !salida.ends_with('-') {
            salida.push('-');
        }
        if salida.len() >= 40 {
            break;
        }
    }
    let salida = salida.trim_end_matches('-');
    if salida.is_empty() {
        "fondo".into()
    } else {
        salida.into()
    }
}

/// Id libre en `destino` para este título (`wallux-mi-fondo`, `wallux-mi-fondo-2`…).
fn id_libre(destino: &Path, titulo: &str) -> String {
    let base = format!("{PREFIJO}{}", slug(titulo));
    let mut id = base.clone();
    let mut n = 2;
    while destino.join(&id).exists() || destino.join(format!(".{id}.tmp")).exists() {
        id = format!("{base}-{n}");
        n += 1;
    }
    id
}

/// Título por defecto: el nombre del archivo o de la carpeta, sin extensión.
fn titulo_de(origen: &Path) -> String {
    origen
        .file_stem()
        .map(|n| {
            n.to_string_lossy()
                .replace(['_', '.'], " ")
                .trim()
                .to_owned()
        })
        .filter(|t| !t.is_empty())
        .unwrap_or_else(|| "Fondo".into())
}

const BASE64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

fn base64(datos: &[u8]) -> String {
    let mut salida = String::with_capacity(datos.len().div_ceil(3) * 4);
    for trozo in datos.chunks(3) {
        let b = [
            trozo[0],
            trozo.get(1).copied().unwrap_or(0),
            trozo.get(2).copied().unwrap_or(0),
        ];
        let n = (u32::from(b[0]) << 16) | (u32::from(b[1]) << 8) | u32::from(b[2]);
        for i in 0..4 {
            if i <= trozo.len() {
                salida.push(char::from(BASE64[((n >> (18 - 6 * i)) & 63) as usize]));
            } else {
                salida.push('=');
            }
        }
    }
    salida
}

fn mime(ext: &str) -> &'static str {
    match ext {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        "gif" => "image/gif",
        _ => "image/bmp",
    }
}

/// Página que llena la pantalla con la imagen (recortando lo que sobra, como «rellenar»).
pub fn pagina_de_imagen(datos: &[u8], ext: &str) -> String {
    format!(
        "<!DOCTYPE html>\n<html><head><meta charset=\"utf-8\"><title>Wallux</title><style>\
         html,body{{margin:0;width:100%;height:100%;overflow:hidden;background:#000}}\
         body{{background:url(\"data:{};base64,{}\") center/cover no-repeat}}\
         </style></head><body></body></html>\n",
        mime(ext),
        base64(datos)
    )
}

/// Copia una carpeta entera (solo archivos y carpetas normales; los enlaces simbólicos se saltan
/// para no sacar nada de fuera).
fn copiar_carpeta(origen: &Path, destino: &Path) -> Resultado<()> {
    std::fs::create_dir_all(destino).map_err(|e| Error::io(destino, &e))?;
    for entrada in std::fs::read_dir(origen).map_err(|e| Error::io(origen, &e))? {
        let entrada = entrada.map_err(|e| Error::io(origen, &e))?;
        let tipo = entrada
            .file_type()
            .map_err(|e| Error::io(&entrada.path(), &e))?;
        let hacia = destino.join(entrada.file_name());
        if tipo.is_dir() {
            copiar_carpeta(&entrada.path(), &hacia)?;
        } else if tipo.is_file() {
            std::fs::copy(entrada.path(), &hacia).map_err(|e| Error::io(&entrada.path(), &e))?;
        }
    }
    Ok(())
}

fn copiar(origen: &Path, destino: &Path) -> Resultado<()> {
    std::fs::copy(origen, destino)
        .map(drop)
        .map_err(|e| Error::io(origen, &e))
}

fn escribir_proyecto(carpeta: &Path, proyecto: &Value) -> Resultado<()> {
    let texto = serde_json::to_string_pretty(proyecto)
        .map_err(|e| Error::sistema(format!("no se pudo escribir project.json: {e}")))?;
    escribir_atomico(&carpeta.join("project.json"), texto.as_bytes())
}

/// Busca una vista previa ya hecha en una carpeta web (`preview.jpg`, `preview.png`…).
fn vista_previa_en(carpeta: &Path) -> Option<String> {
    ["preview.jpg", "preview.png", "preview.gif", "preview.jpeg"]
        .into_iter()
        .find(|n| carpeta.join(n).is_file())
        .map(str::to_owned)
}

/// Llena la carpeta `temporal` con el fondo listo para usar.
fn preparar(
    origen: &Path,
    clase: Clase,
    temporal: &Path,
    titulo: &str,
    etiquetas: &[String],
) -> Resultado<()> {
    let mut proyecto = match clase {
        Clase::Proyecto => {
            copiar_carpeta(origen, temporal)?;
            let ruta = temporal.join("project.json");
            let texto = std::fs::read_to_string(&ruta).map_err(|e| Error::io(&ruta, &e))?;
            let texto = texto.strip_prefix('\u{feff}').unwrap_or(&texto);
            serde_json::from_str(texto).map_err(|e| {
                Error::usuario(format!(
                    "el project.json de {} no es válido: {e}",
                    origen.display()
                ))
            })?
        }
        Clase::Web => {
            copiar_carpeta(origen, temporal)?;
            let mut p = json!({"type": "web", "file": "index.html"});
            if let Some(previa) = vista_previa_en(temporal) {
                p["preview"] = previa.into();
            }
            p
        }
        Clase::Video => {
            std::fs::create_dir_all(temporal).map_err(|e| Error::io(temporal, &e))?;
            let nombre = format!("video.{}", extension(origen));
            copiar(origen, &temporal.join(&nombre))?;
            json!({"type": "video", "file": nombre})
        }
        Clase::Imagen => {
            std::fs::create_dir_all(temporal).map_err(|e| Error::io(temporal, &e))?;
            let ext = extension(origen);
            let datos = std::fs::read(origen).map_err(|e| Error::io(origen, &e))?;
            let previa = format!("preview.{ext}");
            std::fs::write(temporal.join(&previa), &datos)
                .map_err(|e| Error::io(&temporal.join(&previa), &e))?;
            let pagina = temporal.join("index.html");
            std::fs::write(&pagina, pagina_de_imagen(&datos, &ext))
                .map_err(|e| Error::io(&pagina, &e))?;
            json!({"type": "web", "file": "index.html", "preview": previa})
        }
    };
    if !proyecto.is_object() {
        return Err(Error::usuario(format!(
            "el project.json de {} no tiene el formato esperado",
            origen.display()
        )));
    }
    proyecto["title"] = titulo.into();
    if !etiquetas.is_empty() {
        proyecto["tags"] = etiquetas.into();
    }
    // Para distinguirlos si alguien abre la carpeta.
    proyecto["wallux"] = json!({"origen": origen.to_string_lossy()});
    escribir_proyecto(temporal, &proyecto)
}

/// Copia `origen` a `destino/<id>/` y devuelve el fondo ya listo. `titulo` vacío o `None` usa el
/// nombre del archivo (o el título del `project.json` si es un proyecto).
pub fn agregar(
    origen: &Path,
    destino: &Path,
    titulo: Option<&str>,
    etiquetas: &[String],
) -> Resultado<Fondo> {
    let clase = clasificar(origen)?;
    let origen = normalizar(origen);
    let origen_real = origen.canonicalize().map_err(|e| Error::io(origen, &e))?;
    if let Ok(destino_real) = destino.canonicalize()
        && origen_real.starts_with(&destino_real)
    {
        return Err(Error::usuario("ese fondo ya está en la carpeta de Wallux"));
    }
    let titulo = match titulo.map(str::trim).filter(|t| !t.is_empty()) {
        Some(t) => t.to_owned(),
        None if clase == Clase::Proyecto => {
            leer_fondo(origen).map_or_else(|| titulo_de(origen), |f| f.titulo)
        }
        None => titulo_de(origen),
    };
    if clase == Clase::Proyecto && leer_fondo(origen).is_none() {
        return Err(Error::usuario(format!(
            "{} tiene project.json pero el plugin no puede ponerlo (¿tipo application o sin archivo?)",
            origen.display()
        )));
    }

    std::fs::create_dir_all(destino).map_err(|e| Error::io(destino, &e))?;
    let id = id_libre(destino, &titulo);
    let temporal = destino.join(format!(".{id}.tmp"));
    let final_ = destino.join(&id);
    let hecho = preparar(&origen_real, clase, &temporal, &titulo, etiquetas)
        .and_then(|()| std::fs::rename(&temporal, &final_).map_err(|e| Error::io(&final_, &e)));
    if let Err(e) = hecho {
        let _ = std::fs::remove_dir_all(&temporal);
        return Err(e);
    }
    leer_fondo(&final_).ok_or_else(|| {
        Error::sistema(format!(
            "se copió a {} pero no se pudo leer como fondo",
            final_.display()
        ))
    })
}

/// Carpeta de los fondos agregados dentro de la de datos de Wallux.
pub fn carpeta(datos: &Path) -> PathBuf {
    datos.join("fondos")
}

#[cfg(test)]
mod pruebas {
    use super::*;

    struct Dir(PathBuf);
    impl Dir {
        fn nuevo(nombre: &str) -> Self {
            let d = std::env::temp_dir()
                .join(format!("wallux-agregar-{nombre}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&d);
            std::fs::create_dir_all(&d).unwrap();
            Self(d)
        }
    }
    impl Drop for Dir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn base64_como_el_estandar() {
        assert_eq!(base64(b""), "");
        assert_eq!(base64(b"f"), "Zg==");
        assert_eq!(base64(b"fo"), "Zm8=");
        assert_eq!(base64(b"foo"), "Zm9v");
        assert_eq!(base64(b"foobar"), "Zm9vYmFy");
        assert_eq!(base64(&[0xff, 0xfe]), "//4=");
    }

    #[test]
    fn slug_legible() {
        assert_eq!(slug("Mi Atardecer (4K)"), "mi-atardecer-4k");
        assert_eq!(slug("Año nuevo — playa"), "ano-nuevo-playa");
        assert_eq!(slug("  ¡¿?!  "), "fondo");
        assert!(slug(&"x".repeat(100)).len() <= 40);
    }

    #[test]
    fn clasifica_y_explica_lo_que_no_sirve() {
        let d = Dir::nuevo("clase");
        let web = d.0.join("web");
        std::fs::create_dir_all(&web).unwrap();
        std::fs::write(web.join("index.html"), "<p>").unwrap();
        std::fs::write(d.0.join("a.MP4"), "v").unwrap();
        std::fs::write(d.0.join("b.jpeg"), "i").unwrap();
        std::fs::write(d.0.join("c.html"), "h").unwrap();
        std::fs::write(d.0.join("d.txt"), "t").unwrap();
        assert_eq!(clasificar(&web).unwrap(), Clase::Web);
        assert_eq!(clasificar(&d.0.join("a.MP4")).unwrap(), Clase::Video);
        assert_eq!(clasificar(&d.0.join("b.jpeg")).unwrap(), Clase::Imagen);
        assert!(clasificar(&d.0.join("c.html")).is_err());
        assert!(clasificar(&d.0.join("d.txt")).is_err());
        assert!(clasificar(&d.0.join("no-existe.png")).is_err());
        assert!(clasificar(&d.0).is_err(), "carpeta sin index.html");
        assert_eq!(clasificar(&web.join("index.html")).unwrap(), Clase::Web);
        assert_eq!(normalizar(&web.join("index.html")), web);
    }

    #[test]
    fn agrega_una_imagen_como_pagina_web() {
        let d = Dir::nuevo("imagen");
        let origen = d.0.join("Mi playa.png");
        std::fs::write(&origen, b"PNG!").unwrap();
        let destino = d.0.join("fondos");
        let fondo = agregar(&origen, &destino, None, &["Playa".into()]).unwrap();
        assert_eq!(fondo.id, "wallux-mi-playa");
        assert_eq!(fondo.titulo, "Mi playa");
        assert_eq!(fondo.tipo, Tipo::Web);
        assert_eq!(fondo.etiquetas, ["Playa"]);
        assert_eq!(
            fondo.vista_previa,
            Some(destino.join("wallux-mi-playa/preview.png"))
        );
        let html = std::fs::read_to_string(fondo.ruta_archivo()).unwrap();
        assert!(html.contains("data:image/png;base64,UE5HIQ=="));
        assert!(origen.exists(), "el original no se toca");

        // Otro con el mismo nombre no pisa al primero.
        let otro = agregar(&origen, &destino, Some(" "), &[]).unwrap();
        assert_eq!(otro.id, "wallux-mi-playa-2");
        assert!(!destino.join(".wallux-mi-playa-2.tmp").exists());
    }

    #[test]
    fn agrega_video_web_y_proyecto() {
        let d = Dir::nuevo("varios");
        let destino = d.0.join("fondos");

        let video = d.0.join("clip.webm");
        std::fs::write(&video, b"webm").unwrap();
        let f = agregar(&video, &destino, Some("Lluvia"), &[]).unwrap();
        assert_eq!((f.id.as_str(), f.tipo), ("wallux-lluvia", Tipo::Video));
        assert_eq!(std::fs::read(f.ruta_archivo()).unwrap(), b"webm");

        let web = d.0.join("reloj");
        std::fs::create_dir_all(web.join("js")).unwrap();
        std::fs::write(web.join("index.html"), "<script src=js/a.js>").unwrap();
        std::fs::write(web.join("js/a.js"), "1").unwrap();
        std::fs::write(web.join("preview.jpg"), "j").unwrap();
        let f = agregar(&web.join("index.html"), &destino, None, &[]).unwrap();
        assert_eq!((f.titulo.as_str(), f.tipo), ("reloj", Tipo::Web));
        assert!(f.carpeta.join("js/a.js").is_file());
        assert_eq!(f.vista_previa, Some(f.carpeta.join("preview.jpg")));

        let proyecto = d.0.join("123456");
        std::fs::create_dir_all(&proyecto).unwrap();
        std::fs::write(
            proyecto.join("project.json"),
            r#"{"type":"scene","file":"scene.pkg","title":"Ciudad","tags":["Sci-Fi"]}"#,
        )
        .unwrap();
        std::fs::write(proyecto.join("scene.pkg"), "pkg").unwrap();
        let f = agregar(&proyecto, &destino, None, &[]).unwrap();
        assert_eq!(
            (f.id.as_str(), f.titulo.as_str(), f.tipo),
            ("wallux-ciudad", "Ciudad", Tipo::Scene)
        );
        assert_eq!(f.etiquetas, ["Sci-Fi"]);
        let original = std::fs::read_to_string(proyecto.join("project.json")).unwrap();
        assert!(
            !original.contains("wallux"),
            "el project.json original no se toca"
        );

        // Lo que ya está en la carpeta de Wallux no se vuelve a copiar.
        assert!(agregar(&f.carpeta, &destino, None, &[]).is_err());
        // Un proyecto que el plugin no puede poner se rechaza sin dejar restos.
        let app = d.0.join("app");
        std::fs::create_dir_all(&app).unwrap();
        std::fs::write(
            app.join("project.json"),
            r#"{"type":"application","file":"a.exe"}"#,
        )
        .unwrap();
        assert!(agregar(&app, &destino, None, &[]).is_err());
        assert_eq!(std::fs::read_dir(&destino).unwrap().count(), 3);
    }
}
