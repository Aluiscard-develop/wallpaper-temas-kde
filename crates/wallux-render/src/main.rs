//! `wallux-render`: renderizador propio de Wallux (Vulkan).

use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Instant;

use lexopt::prelude::*;
use nucleo::estado::Encaje;
use nucleo::rutas::Rutas;
use nucleo::we::{Biblioteca, Fondo, Tipo, leer_fondo};
use wallux_render::gpu::{EscenaGpu, Gpu, Lienzo};

const AYUDA: &str = "\
wallux-render — renderizador propio de Wallux (Vulkan)

  wallux-render servir                     residente: pinta las escenas de las pantallas con el
                                             fondo «Wallux» y las manda a Plasma por PipeWire
                                             (lo arranca wallux-render.service)
  wallux-render informe                    todas tus escenas: cuántas se pintan enteras y qué
                                             falta más a menudo (para priorizar)
  wallux-render info <id|carpeta>          capas de la escena y lo que aún no se pinta
  wallux-render captura <id|carpeta> <salida.png> [--ancho 1920] [--alto 1080]
                [--encaje ajustar|recortar|estirar] [--segundos 0]
  wallux-render --version
";

fn main() -> ExitCode {
    match ejecutar() {
        Ok(()) => ExitCode::SUCCESS,
        Err(texto) => {
            eprintln!("wallux-render: {texto}");
            ExitCode::from(2)
        }
    }
}

fn ejecutar() -> Result<(), String> {
    let mut args = lexopt::Parser::from_env();
    let mut posicionales: Vec<String> = Vec::new();
    let (mut ancho, mut alto, mut encaje) = (1920u32, 1080u32, Encaje::Recortar);
    let mut segundos = 0;
    while let Some(arg) = args.next().map_err(|e| e.to_string())? {
        match arg {
            Long("ayuda" | "help") | Short('h') => {
                print!("{AYUDA}");
                return Ok(());
            }
            Long("version") => {
                println!("wallux-render {}", env!("CARGO_PKG_VERSION"));
                return Ok(());
            }
            Long("ancho") => ancho = numero(&mut args)?,
            Long("segundos") => {
                let texto = args.value().map_err(|e| e.to_string())?;
                segundos = texto
                    .to_str()
                    .and_then(|t| t.parse().ok())
                    .filter(|s| *s <= 600)
                    .ok_or("segundos: de 0 a 600")?;
            }
            Long("alto") => alto = numero(&mut args)?,
            Long("encaje") => {
                let texto = args.value().map_err(|e| e.to_string())?;
                encaje = texto
                    .to_str()
                    .and_then(Encaje::desde_clave)
                    .ok_or("encaje: ajustar, recortar o estirar")?;
            }
            Value(v) => posicionales.push(v.string().map_err(|e| e.to_string())?),
            otro => return Err(otro.unexpected().to_string()),
        }
    }
    match posicionales
        .iter()
        .map(String::as_str)
        .collect::<Vec<_>>()
        .as_slice()
    {
        ["servir"] => servir(),
        ["informe"] => {
            informe();
            Ok(())
        }
        ["info", fondo] => info(fondo),
        ["captura", fondo, salida] => {
            captura(fondo, Path::new(salida), [ancho, alto], encaje, segundos)
        }
        _ => {
            print!("{AYUDA}");
            Err("orden no reconocida".into())
        }
    }
}

fn servir() -> Result<(), String> {
    let rutas = Rutas::desde_entorno();
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_default();
    let plasma = kde::Plasma::nuevo(kde::PlasmaDbus, rutas.global_del_plugin(), home);
    wallux_render::servidor::servir(
        plasma,
        &rutas.wallpaper_engine().join("assets"),
        &rutas.appletsrc(),
        &rutas.runtime.join("wallux-audio.json"),
        &nucleo::ajustes_fondo::carpeta(&rutas),
    )
}

fn numero(args: &mut lexopt::Parser) -> Result<u32, String> {
    let n: u32 = args
        .value()
        .map_err(|e| e.to_string())?
        .parse()
        .map_err(|e: lexopt::Error| e.to_string())?;
    if (16..=16384).contains(&n) {
        Ok(n)
    } else {
        Err(format!("tamaño fuera de rango: {n}"))
    }
}

/// Un id de la biblioteca o una carpeta con `project.json`.
fn buscar(fondo: &str, rutas: &Rutas) -> Result<Fondo, String> {
    let carpeta = PathBuf::from(fondo);
    let encontrado = if carpeta.is_dir() {
        leer_fondo(&carpeta)
    } else {
        Biblioteca::leer(&rutas.carpetas_de_fondos())
            .por_id(fondo)
            .cloned()
    };
    let fondo = encontrado.ok_or_else(|| format!("no encuentro el fondo {fondo}"))?;
    if fondo.tipo != Tipo::Scene {
        return Err(format!(
            "«{}» es de tipo {}: por ahora el renderizador solo pinta escenas",
            fondo.titulo,
            fondo.tipo.nombre()
        ));
    }
    Ok(fondo)
}

fn cargar(fondo: &str) -> Result<(Fondo, escena::escena::Escena), String> {
    let rutas = Rutas::desde_entorno();
    let fondo = buscar(fondo, &rutas)?;
    let assets = rutas.wallpaper_engine().join("assets");
    let fuente = escena::archivos::Fuente::abrir(&fondo.carpeta, Some(&assets))
        .map_err(|e| e.to_string())?;
    let escena = escena::escena::cargar(&fuente, &fondo.archivo).map_err(|e| e.to_string())?;
    Ok((fondo, escena))
}

fn informe() {
    use std::collections::BTreeMap;
    let rutas = Rutas::desde_entorno();
    let assets = rutas.wallpaper_engine().join("assets");
    let biblioteca = Biblioteca::leer(&rutas.carpetas_de_fondos());
    let escenas: Vec<&Fondo> = biblioteca
        .fondos()
        .iter()
        .filter(|f| f.tipo == Tipo::Scene)
        .collect();
    let mut completas = Vec::new();
    let mut errores = Vec::new();
    // Qué falta → en cuántas escenas.
    let mut faltas: BTreeMap<String, usize> = BTreeMap::new();
    for fondo in &escenas {
        let cargada = escena::archivos::Fuente::abrir(&fondo.carpeta, Some(&assets))
            .and_then(|f| escena::escena::cargar(&f, &fondo.archivo));
        match cargada {
            Ok(e) if e.omitido.is_empty() => completas.push(fondo.titulo.as_str()),
            Ok(e) => {
                for que in e.omitido.keys() {
                    // Los archivos que faltan se agrupan: cada escena tiene los suyos.
                    let clave = if que.starts_with("falta ") {
                        "archivos que faltan".to_owned()
                    } else {
                        que.clone()
                    };
                    *faltas.entry(clave).or_default() += 1;
                }
            }
            Err(e) => errores.push(format!("{} ({}): {e}", fondo.titulo, fondo.id)),
        }
    }
    println!(
        "{} escenas: {} se pintan enteras, {} a medias, {} no se pueden leer",
        escenas.len(),
        completas.len(),
        escenas.len() - completas.len() - errores.len(),
        errores.len()
    );
    if !completas.is_empty() {
        println!("Enteras: {}", completas.join(", "));
    }
    let mut orden: Vec<(String, usize)> = faltas.into_iter().collect();
    orden.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    if !orden.is_empty() {
        println!("Lo que falta (en cuántas escenas):");
        for (que, n) in orden {
            println!("  {n:>4}  {que}");
        }
    }
    if !errores.is_empty() {
        println!("No se pueden leer:");
        for e in errores {
            println!("  {e}");
        }
    }
    let si = |b: bool| if b { "sí" } else { "no" };
    match Gpu::nueva() {
        Ok(g) => println!(
            "GPU {}: texturas BC comprimidas {}, cuadros por dmabuf {}",
            g.nombre,
            si(g.bc),
            si(wallux_render::dmabuf::disponible(&g))
        ),
        Err(e) => println!("GPU: {e}"),
    }
}

fn info(fondo: &str) -> Result<(), String> {
    let (fondo, e) = cargar(fondo)?;
    println!("{} ({})", fondo.titulo, fondo.id);
    println!("escena {}×{}, fondo {:?}", e.ancho, e.alto, e.fondo);
    println!("{} capas:", e.capas.len());
    for c in &e.capas {
        println!(
            "  {:<24} {}×{} en ({:.0}, {:.0}) escala {:?} alfa {:.2} {:?}  textura {}×{}",
            c.nombre,
            c.tam[0],
            c.tam[1],
            c.centro[0],
            c.centro[1],
            c.escala,
            c.alfa,
            c.mezcla,
            c.textura.ancho_imagen,
            c.textura.alto_imagen
        );
    }
    if e.omitido.is_empty() {
        println!("Nada omitido.");
    } else {
        println!("Aún no se pinta:");
        for (que, cuantos) in &e.omitido {
            println!("  {que}: {cuantos}");
        }
    }
    for aviso in &e.avisos {
        println!("  {aviso}");
    }
    Ok(())
}

fn captura(
    fondo: &str,
    salida: &Path,
    tam: [u32; 2],
    encaje: Encaje,
    segundos: u32,
) -> Result<(), String> {
    let inicio = Instant::now();
    let (fondo, escena) = cargar(fondo)?;
    let leida = inicio.elapsed();
    let gpu = Gpu::nueva().map_err(|e| e.to_string())?;
    let mut escena = EscenaGpu::subir(&gpu, escena);
    let lienzo = Lienzo::nuevo(&gpu, tam);
    // Cuadro a cuadro, para que guiones y partículas lleguen hasta ese segundo.
    for n in 0..=segundos * 10 {
        #[allow(clippy::cast_precision_loss)] // pocos segundos
        escena.pintar(&gpu, &lienzo.vista, tam, encaje, n as f32 / 10.0);
    }
    let rgba = lienzo.leer(&gpu).map_err(|e| e.to_string())?;
    image::save_buffer(
        salida,
        &rgba,
        tam[0],
        tam[1],
        image::ExtendedColorType::Rgba8,
    )
    .map_err(|e| format!("no se pudo guardar {}: {e}", salida.display()))?;
    println!(
        "«{}» → {} ({}×{}, {} capas) en {:.0?} (leer {:.0?}) con {}",
        fondo.titulo,
        salida.display(),
        tam[0],
        tam[1],
        escena.escena.capas.len(),
        inicio.elapsed(),
        leida,
        gpu.nombre
    );
    Ok(())
}
