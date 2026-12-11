//! `wallux`: CLI y rotador.

use std::process::ExitCode;

use kde::{Plasma, PlasmaDbus};
use lexopt::prelude::*;
use nucleo::filtro::Filtro;
use nucleo::propias::{Origen, Propias};
use nucleo::protocolo::{EstadoRotador, Peticion};
use nucleo::reproductor::Xorshift;
use nucleo::rutas::Rutas;
use nucleo::we::{Ajustes, Orden, Tipo};
use nucleo::{Error, Resultado};
use wallux::{Servicio, cliente, rotador, segundos_monotonos, semilla};

const AYUDA: &str = "\
wallux — gestor ligero de Wallpaper Engine para KDE Plasma 6

Biblioteca:
  wallux fondos [--buscar TEXTO] [--tipo scene|video|web] [--etiqueta E]...
  wallux playlists [-d]
  wallux poner <id> [--pantalla N]        pone un fondo (todas las pantallas por defecto)
  wallux restaurar                         vuelve al fondo, ajustes y colores de antes de wallux
  wallux pantallas                         resolución, fondo y ajustes de cada pantalla
  wallux ajustar [--pantalla N] [--encaje ajustar|recortar|estirar] [--fps 5-60]
                 [--silencio si|no] [--volumen 0-100] [--extender si|no] [--pausa si|no]
  wallux pausar | reanudar [--pantalla N]  para el fondo (ni se anima ni suena) o lo sigue
  wallux pausa [--pantalla N]              alterna entre las dos (para un atajo de teclado)
  wallux propiedades <id>                  los ajustes del fondo (colores, deslizadores…)
  wallux propiedades <id> <clave> <valor>  cambia uno (color: #rrggbb; interruptor: si|no)
  wallux propiedades <id> --original [clave]
                                           vuelve a lo que trae el fondo (todo o esa clave)
  wallux motor [plugin|wallux] [--pantalla N]
                                           quién pinta: Wallux (por defecto) o el plugin de
                                             Wallpaper Engine para KDE, si lo tienes
  wallux desinstalar <id> [--si]           Workshop: lo oculta y abre Steam para desuscribirte;
                                             proyecto propio: a la papelera (pide --si)
  wallux mostrar <id>                      vuelve a mostrar un fondo oculto
  wallux agregar <ruta> [--titulo T] [--etiqueta E]...
                                           copia a Wallux una imagen, un vídeo, una carpeta web
                                             (con index.html) o un proyecto (con project.json)
  wallux workshop                          abre el Workshop de Wallpaper Engine en Steam

Playlists (necesitan el rotador en marcha):
  wallux reproducir <playlist> [--we|--propia] [--pantalla N]
  wallux siguiente | anterior | detener | estado
  wallux ir <id>                           salta a un fondo de la playlist en curso
  wallux intervalo <playlist> [MIN] [--orden aleatorio|secuencial] [--we|--propia]
                                           cuánto dura cada fondo (1–1440 min); en las de
                                             Wallpaper Engine se guarda en Wallux, no en WE
  wallux intervalo <playlist> --original   la de Wallpaper Engine vuelve a su intervalo

Playlists propias:
  wallux propia crear <nombre>
  wallux propia borrar <nombre>
  wallux propia renombrar <nombre> <nuevo>
  wallux propia anadir <nombre> <id>...
  wallux propia quitar <nombre> <id>
  wallux propia ajustar <nombre> [--intervalo MIN] [--orden aleatorio|secuencial]
                 [--pantalla N|todas|extendida]  dónde sale si no se dice otra cosa

Selector:
  wallux atajo                             muestra el atajo que abre el selector
  wallux atajo <teclas>                    lo cambia, p. ej. «Meta+F9» o «Ctrl+Alt+Mayús+W»
  wallux atajo --quitar | --original       sin atajo | vuelve a Ctrl+Alt+Mayús+W

Temas de color (esquema de KDE sacado del fondo):
  wallux tema <id> [--claro]               pone los colores de ese fondo (oscuro por defecto)
  wallux tema --quitar                     vuelve al esquema de color de antes

  wallux rotador                           proceso residente (lo arranca systemd)
  wallux --version
";

fn main() -> ExitCode {
    match ejecutar() {
        Ok(()) => ExitCode::SUCCESS,
        Err(Error::Usuario(texto)) => {
            eprintln!("wallux: {texto}");
            ExitCode::from(2)
        }
        Err(Error::Sistema(texto)) => {
            eprintln!("wallux: error: {texto}");
            ExitCode::from(3)
        }
    }
}

#[allow(clippy::needless_pass_by_value)] // map_err entrega el error por valor
fn error_args(e: lexopt::Error) -> Error {
    use lexopt::Error as E;
    let texto = match &e {
        E::MissingValue { option: Some(o) } => format!("a {o} le falta su valor"),
        E::MissingValue { option: None } => "falta un argumento".to_owned(),
        E::UnexpectedOption(o) => format!("opción desconocida {o}"),
        E::UnexpectedArgument(a) => format!("sobra «{}»", a.to_string_lossy()),
        E::UnexpectedValue { option, .. } => format!("{option} no lleva valor"),
        E::NonUnicodeValue(v) => format!("«{}» no es texto válido", v.to_string_lossy()),
        otro => otro.to_string(),
    };
    Error::usuario(format!("{texto} (mira: wallux --ayuda)"))
}

fn plasma_en(rutas: &Rutas) -> Plasma<PlasmaDbus> {
    let home = std::env::var_os("HOME")
        .map(std::path::PathBuf::from)
        .unwrap_or_default();
    Plasma::nuevo(PlasmaDbus, rutas.global_del_plugin(), home)
}

fn servicio(rutas: &Rutas) -> Servicio<PlasmaDbus> {
    Servicio::nuevo(
        rutas.clone(),
        plasma_en(rutas),
        Box::new(Xorshift::nuevo(semilla())),
    )
}

/// Por el rotador si está en marcha; si no, directamente (solo para órdenes que no lo necesitan).
fn pedir_o_local(rutas: &Rutas, peticion: Peticion) -> Resultado<EstadoRotador> {
    if let Some(estado) = cliente::pedir(&rutas.socket(), peticion.clone())? {
        return Ok(estado);
    }
    let mut s = servicio(rutas);
    s.atender(peticion, segundos_monotonos())
}

fn pedir_rotador(rutas: &Rutas, peticion: Peticion) -> Resultado<EstadoRotador> {
    cliente::pedir(&rutas.socket(), peticion)?.ok_or_else(|| {
        Error::usuario(
            "el rotador no está en marcha: systemctl --user start wallux (o: wallux rotador)",
        )
    })
}

fn describir(estado: &EstadoRotador) {
    match &estado.fondo {
        Some(f) => println!("Fondo: {}  [{}]", f.titulo, f.id),
        None => println!("Fondo: (desconocido)"),
    }
    for r in estado.reproducciones() {
        let pantalla = r
            .pantalla
            .map_or_else(|| "todas".to_owned(), |p| p.to_string());
        println!(
            "Playlist: {} ({}) · {}/{} · cada {} min, {} · pantallas: {pantalla}",
            r.nombre,
            r.origen.nombre(),
            r.lugar,
            r.total,
            r.intervalo_min,
            r.orden.nombre()
        );
        println!(
            "Siguiente en {} min {} s",
            r.segundos_restantes / 60,
            r.segundos_restantes % 60
        );
        if r.faltan > 0 {
            println!("⚠ {} fondos de la playlist no están instalados", r.faltan);
        }
    }
    if estado.reproduccion.is_none() {
        println!("Playlist: ninguna");
    }
}

fn texto(args: &mut lexopt::Parser) -> Resultado<String> {
    args.value()
        .map_err(error_args)?
        .string()
        .map_err(error_args)
}

fn pantalla(valor: std::ffi::OsString) -> Resultado<i32> {
    valor
        .string()
        .map_err(error_args)?
        .parse()
        .map_err(|_| Error::usuario("--pantalla espera un número (0, 1…)"))
}

fn ejecutar() -> Resultado<()> {
    let rutas = Rutas::desde_entorno();
    let mut args = lexopt::Parser::from_env();
    let Some(primero) = args.next().map_err(error_args)? else {
        print!("{AYUDA}");
        return Ok(());
    };
    let orden = match primero {
        _ if es_version(&primero) => {
            println!("wallux {}", env!("CARGO_PKG_VERSION"));
            return Ok(());
        }
        _ if es_ayuda(&primero) => {
            print!("{AYUDA}");
            return Ok(());
        }
        Value(v) => v.string().map_err(error_args)?,
        otro => return Err(error_args(otro.unexpected())),
    };
    match orden.as_str() {
        "fondos" => fondos(&rutas, &mut args),
        "playlists" => playlists(&rutas, &mut args),
        "poner" => poner(&rutas, &mut args),
        "restaurar" => sin_argumentos(&mut args, || {
            // Los colores van aparte del fondo: se devuelven aunque no haya respaldo del fondo.
            if let Some(esquema) = quitar_tema(&rutas)? {
                println!("Esquema de color restaurado: {esquema}.");
            }
            pedir_o_local(&rutas, Peticion::Restaurar)?;
            println!("Fondo y ajustes de antes restaurados.");
            Ok(())
        }),
        "tema" => tema(&rutas, &mut args),
        "pantallas" => sin_argumentos(&mut args, || pantallas(&rutas)),
        "ajustar" => ajustar(&rutas, &mut args),
        "pausar" => pausar(&rutas, &mut args, Some(true)),
        "reanudar" => pausar(&rutas, &mut args, Some(false)),
        "pausa" => pausar(&rutas, &mut args, None),
        "motor" => motor(&rutas, &mut args),
        "propiedades" => propiedades(&rutas, &mut args),
        "desinstalar" => desinstalar(&rutas, &mut args),
        "mostrar" => {
            let id = texto(&mut args)?;
            wallux::desinstalar::mostrar(&rutas, &id)?;
            let _ = cliente::pedir(&rutas.socket(), Peticion::Recargar);
            println!("El fondo {id} vuelve a verse.");
            Ok(())
        }
        "agregar" => agregar(&rutas, &mut args),
        "workshop" => sin_argumentos(&mut args, || {
            use wallux::desinstalar::Sistema;
            wallux::desinstalar::SistemaReal.abrir(wallux::desinstalar::WORKSHOP)?;
            println!(
                "Abriendo el Workshop en Steam. Lo que suscribas se descarga solo y sale en \
                 «wallux fondos»."
            );
            Ok(())
        }),
        "reproducir" => reproducir(&rutas, &mut args),
        "siguiente" => sin_argumentos(&mut args, || {
            describir(&pedir_rotador(&rutas, Peticion::Siguiente)?);
            Ok(())
        }),
        "anterior" => sin_argumentos(&mut args, || {
            describir(&pedir_rotador(&rutas, Peticion::Anterior)?);
            Ok(())
        }),
        "detener" => sin_argumentos(&mut args, || {
            pedir_rotador(&rutas, Peticion::Detener)?;
            println!("Playlist detenida; el fondo actual se queda.");
            Ok(())
        }),
        "ir" => {
            let fondo = texto(&mut args)?;
            describir(&pedir_rotador(&rutas, Peticion::IrA { fondo })?);
            Ok(())
        }
        "estado" => sin_argumentos(&mut args, || {
            if let Some(estado) = cliente::pedir(&rutas.socket(), Peticion::Estado)? {
                describir(&estado);
            } else {
                let mut s = servicio(&rutas);
                s.leer_fondo_puesto()?;
                describir(&s.estado_actual(0));
                println!("(rotador parado)");
            }
            Ok(())
        }),
        "intervalo" => intervalo(&rutas, &mut args),
        "atajo" => atajo(&mut args),
        "propia" => propia(&rutas, &mut args),
        "rotador" => sin_argumentos(&mut args, || {
            let escucha = rotador::abrir_socket(&rutas.socket())?;
            eprintln!("wallux rotador escuchando en {}", rutas.socket().display());
            rotador::ejecutar(servicio(&rutas), escucha)
        }),
        otra => Err(Error::usuario(format!(
            "orden desconocida «{otra}» (mira: wallux --ayuda)"
        ))),
    }
}

fn es_ayuda(arg: &lexopt::Arg) -> bool {
    match arg {
        Long("ayuda" | "help") | Short('h') => true,
        Value(v) => v == "ayuda" || v == "help",
        _ => false,
    }
}

fn es_version(arg: &lexopt::Arg) -> bool {
    match arg {
        Long("version") | Short('V') => true,
        Value(v) => v == "version",
        _ => false,
    }
}

fn sin_argumentos(
    args: &mut lexopt::Parser,
    hacer: impl FnOnce() -> Resultado<()>,
) -> Resultado<()> {
    if let Some(arg) = args.next().map_err(error_args)? {
        return Err(error_args(arg.unexpected()));
    }
    hacer()
}

fn fondos(rutas: &Rutas, args: &mut lexopt::Parser) -> Resultado<()> {
    let mut filtro = Filtro::default();
    while let Some(arg) = args.next().map_err(error_args)? {
        match arg {
            Long("buscar") => filtro.texto = texto(args)?,
            Long("tipo") => {
                let texto = texto(args)?;
                let tipo = Tipo::desde_clave(&texto)
                    .ok_or_else(|| Error::usuario("--tipo espera scene, video o web"))?;
                filtro.tipos.push(tipo);
            }
            Long("etiqueta") => {
                filtro.etiquetas.push(texto(args)?);
            }
            otro => return Err(error_args(otro.unexpected())),
        }
    }
    let mut s = servicio(rutas);
    for aviso in s.tomar_avisos() {
        eprintln!("aviso: {aviso}");
    }
    if s.biblioteca().is_empty() {
        eprintln!(
            "No encuentro fondos en {}. Si Steam está en otro sitio, indícalo con WALLUX_STEAM \
             o «steam = \"~/ruta\"» en ~/.config/wallux/config.toml.",
            rutas.steam.display()
        );
    }
    let biblioteca = s.biblioteca();
    let elegidos = filtro.aplicar(biblioteca.fondos());
    for f in &elegidos {
        let etiquetas = if f.etiquetas.is_empty() {
            String::new()
        } else {
            format!("  [{}]", f.etiquetas.join(", "))
        };
        println!(
            "{:<12} {:<6} {}{etiquetas}",
            f.id,
            f.tipo.nombre(),
            f.titulo
        );
    }
    println!("{} de {} fondos", elegidos.len(), biblioteca.len());
    Ok(())
}

fn playlists(rutas: &Rutas, args: &mut lexopt::Parser) -> Resultado<()> {
    let mut detalle = false;
    while let Some(arg) = args.next().map_err(error_args)? {
        match arg {
            Short('d') | Long("detalle") => detalle = true,
            otro => return Err(error_args(otro.unexpected())),
        }
    }
    let mut s = servicio(rutas);
    for aviso in s.tomar_avisos() {
        eprintln!("aviso: {aviso}");
    }
    if s.playlists().is_empty() {
        println!(
            "No hay playlists. Créalas en Wallpaper Engine o con: wallux propia crear <nombre>"
        );
    }
    for p in s.playlists() {
        let (hay, faltan) = s.biblioteca().resolver(&p.ids);
        let aviso = if faltan.is_empty() {
            String::new()
        } else {
            format!("  ⚠ {} no instalados", faltan.len())
        };
        println!(
            "{}  ({}; {} fondos, cada {} min, {}{}){aviso}",
            p.nombre,
            p.origen.nombre(),
            hay.len(),
            p.ajustes.intervalo_min,
            p.ajustes.orden.nombre(),
            if p.ajustada {
                ", ajustada en Wallux"
            } else {
                ""
            }
        );
        if detalle {
            for f in hay {
                println!("    {:<12} {:<6} {}", f.id, f.tipo.nombre(), f.titulo);
            }
            for id in faltan {
                println!("    {id:<12} (falta)");
            }
        }
    }
    Ok(())
}

fn quitar_tema(rutas: &Rutas) -> Resultado<Option<String>> {
    let colores = kde::colores::ColoresKde::desde_rutas(rutas);
    kde::colores::quitar(&colores, &rutas.respaldo_tema())
}

/// `wallux tema`: quitar se hace aquí; poner necesita leer la imagen del fondo, así que lo hace
/// `wallux-ventana --tema` (este binario es también el rotador y no carga decodificadores).
fn tema(rutas: &Rutas, args: &mut lexopt::Parser) -> Resultado<()> {
    let mut id = None;
    let mut quitar = false;
    let mut claro = false;
    while let Some(arg) = args.next().map_err(error_args)? {
        match arg {
            Long("quitar") => quitar = true,
            Long("claro") => claro = true,
            Value(v) if id.is_none() => id = Some(v.string().map_err(error_args)?),
            otro => return Err(error_args(otro.unexpected())),
        }
    }
    match (id, quitar) {
        (None, true) => {
            match quitar_tema(rutas)? {
                Some(esquema) => println!("Esquema de color restaurado: {esquema}."),
                None => println!("No hay ningún tema de Wallux puesto."),
            }
            Ok(())
        }
        (Some(id), false) => {
            let ventana = std::env::current_exe()
                .ok()
                .and_then(|e| e.parent().map(|d| d.join("wallux-ventana")))
                .filter(|r| r.exists())
                .unwrap_or_else(|| "wallux-ventana".into());
            let mut orden = std::process::Command::new(&ventana);
            orden.args(["--tema", &id]);
            if claro {
                orden.arg("--claro");
            }
            let estado = orden.status().map_err(|e| {
                Error::sistema(format!("no se pudo ejecutar {}: {e}", ventana.display()))
            })?;
            if estado.success() {
                Ok(())
            } else {
                Err(Error::sistema("no se pudo poner el tema"))
            }
        }
        _ => Err(Error::usuario(
            "usa: wallux tema <id> [--claro] | wallux tema --quitar",
        )),
    }
}

fn atajo(args: &mut lexopt::Parser) -> Resultado<()> {
    use kde::atajo::{self, KGlobalAccelDbus};
    let mut teclas = None;
    let mut quitar = false;
    let mut original = false;
    let mut instalar = false;
    while let Some(arg) = args.next().map_err(error_args)? {
        match arg {
            Long("quitar") => quitar = true,
            Long("original") => original = true,
            // Lo usa empaquetado/instalar.sh: pone el de por defecto solo si no hay ninguno.
            Long("instalar") => instalar = true,
            Value(v) if teclas.is_none() => teclas = Some(v.string().map_err(error_args)?),
            otro => return Err(error_args(otro.unexpected())),
        }
    }
    let kde = KGlobalAccelDbus;
    let opciones = usize::from(quitar) + usize::from(original) + usize::from(instalar);
    if opciones + usize::from(teclas.is_some()) > 1 {
        return Err(Error::usuario(
            "usa solo una: <teclas>, --quitar, --original o --instalar",
        ));
    }
    let nuevo = if instalar {
        match atajo::instalar(&kde)? {
            Some(t) => println!("Atajo del selector: {}", atajo::describir(t)),
            None => println!(
                "{} ya lo usa otra acción: elige otro con «wallux atajo <teclas>»",
                atajo::POR_DEFECTO
            ),
        }
        return Ok(());
    } else if quitar {
        None
    } else if original {
        Some(atajo::interpretar(atajo::POR_DEFECTO)?)
    } else if let Some(t) = teclas {
        Some(atajo::interpretar(&t)?)
    } else {
        match atajo::actual(&kde)? {
            Some(t) => println!("Atajo del selector: {}", atajo::describir(t)),
            None => println!("El selector no tiene atajo (ponlo con: wallux atajo <teclas>)"),
        }
        return Ok(());
    };
    atajo::cambiar(&kde, nuevo)?;
    match nuevo {
        Some(t) => println!("Atajo del selector: {}", atajo::describir(t)),
        None => println!("El selector ya no tiene atajo."),
    }
    Ok(())
}

fn orden_de(texto: &str) -> Resultado<Orden> {
    match texto {
        "aleatorio" => Ok(Orden::Aleatorio),
        "secuencial" => Ok(Orden::Secuencial),
        _ => Err(Error::usuario("--orden espera aleatorio o secuencial")),
    }
}

fn minutos(texto: &str) -> Resultado<u32> {
    texto
        .parse()
        .map_err(|_| Error::usuario(format!("«{texto}» no son minutos")))
}

fn intervalo(rutas: &Rutas, args: &mut lexopt::Parser) -> Resultado<()> {
    let mut nombre = None;
    let mut min = None;
    let mut orden = None;
    let mut origen = None;
    let mut original = false;
    while let Some(arg) = args.next().map_err(error_args)? {
        match arg {
            Long("we") => origen = Some(Origen::We),
            Long("propia") => origen = Some(Origen::Propia),
            Long("orden") => orden = Some(orden_de(&texto(args)?)?),
            Long("original") => original = true,
            Value(v) if nombre.is_none() => nombre = Some(v.string().map_err(error_args)?),
            Value(v) if min.is_none() => min = Some(minutos(&v.string().map_err(error_args)?)?),
            otro => return Err(error_args(otro.unexpected())),
        }
    }
    let nombre = nombre.ok_or_else(|| Error::usuario("falta el nombre de la playlist"))?;
    let s = servicio(rutas);
    let playlist = nucleo::propias::buscar(s.playlists(), &nombre, origen)?.clone();
    let ruta = rutas.playlists_propias();
    let mut propias = Propias::leer(&ruta)?;
    if original {
        if playlist.origen != Origen::We || min.is_some() || orden.is_some() {
            return Err(Error::usuario(
                "--original va solo, y únicamente con playlists de Wallpaper Engine",
            ));
        }
        if !propias.olvidar_we(&playlist.nombre) {
            println!("«{}» ya usa lo que dice Wallpaper Engine.", playlist.nombre);
            return Ok(());
        }
    } else if min.is_none() && orden.is_none() {
        let de_donde = if playlist.ajustada {
            " (ajustado en Wallux)"
        } else {
            ""
        };
        println!(
            "«{}»: cada {} min, {}{de_donde}",
            playlist.nombre,
            playlist.ajustes.intervalo_min,
            playlist.ajustes.orden.nombre()
        );
        return Ok(());
    } else {
        let ajustes = Ajustes {
            intervalo_min: min.unwrap_or(playlist.ajustes.intervalo_min),
            orden: orden.unwrap_or(playlist.ajustes.orden),
        };
        match playlist.origen {
            Origen::We => propias.ajustar_we(&playlist.nombre, ajustes)?,
            Origen::Propia => propias.ajustar(&playlist.nombre, ajustes)?,
        }
    }
    propias.guardar(&ruta)?;
    let _ = cliente::pedir(&rutas.socket(), Peticion::Recargar);
    let s = servicio(rutas);
    let p = nucleo::propias::buscar(s.playlists(), &playlist.nombre, Some(playlist.origen))?;
    println!(
        "«{}»: cada {} min, {}.",
        p.nombre,
        p.ajustes.intervalo_min,
        p.ajustes.orden.nombre()
    );
    Ok(())
}

fn propia(rutas: &Rutas, args: &mut lexopt::Parser) -> Resultado<()> {
    let accion = texto(args)?;
    let mut valores: Vec<String> = Vec::new();
    let mut intervalo = None;
    let mut orden = None;
    let mut donde = None;
    while let Some(arg) = args.next().map_err(error_args)? {
        match arg {
            Long("pantalla") => donde = Some(texto(args)?),
            Long("intervalo") => intervalo = Some(minutos(&texto(args)?)?),
            Long("orden") => orden = Some(orden_de(&texto(args)?)?),
            Value(v) => valores.push(v.string().map_err(error_args)?),
            otro => return Err(error_args(otro.unexpected())),
        }
    }
    let ruta = rutas.playlists_propias();
    let mut propias = Propias::leer(&ruta)?;
    let falta = || Error::usuario("falta el nombre de la playlist");
    let nombre = valores.first().cloned().ok_or_else(falta)?;
    let hecho = match (accion.as_str(), &valores[1..]) {
        ("crear", []) => {
            propias.crear(&nombre)?;
            format!(
                "Playlist «{nombre}» creada. Añade fondos con: wallux propia anadir {nombre} <id>…"
            )
        }
        ("borrar", []) => {
            propias.borrar(&nombre)?;
            format!("Playlist «{nombre}» borrada.")
        }
        ("renombrar", [nuevo]) => {
            propias.renombrar(&nombre, nuevo)?;
            format!("«{nombre}» ahora se llama «{nuevo}».")
        }
        ("anadir" | "añadir", ids) if !ids.is_empty() => {
            let s = servicio(rutas);
            if let Some(id) = ids.iter().find(|id| s.biblioteca().por_id(id).is_none()) {
                return Err(Error::usuario(format!("no encuentro el fondo {id}")));
            }
            let n = propias.anadir(&nombre, ids)?;
            format!("{n} fondos añadidos a «{nombre}».")
        }
        ("quitar", [id]) => {
            propias.quitar(&nombre, id)?;
            format!("Fondo {id} quitado de «{nombre}».")
        }
        ("ajustar", []) => {
            let actual = propias.buscar(&nombre).ok_or_else(|| {
                Error::usuario(format!("no existe la playlist propia «{nombre}»"))
            })?;
            let ajustes = Ajustes {
                intervalo_min: intervalo.unwrap_or(actual.intervalo_min),
                orden: orden.unwrap_or(actual.orden),
            };
            propias.ajustar(&nombre, ajustes)?;
            match donde.as_deref() {
                None => {}
                Some("todas") => propias.situar(&nombre, None, false)?,
                Some("extendida") => propias.situar(&nombre, None, true)?,
                Some(n) => propias.situar(&nombre, Some(pantalla(n.into())?), false)?,
            }
            format!(
                "«{nombre}»: cada {} min, {}.",
                ajustes.intervalo_min,
                ajustes.orden.nombre()
            )
        }
        _ => {
            return Err(Error::usuario(
                "uso: wallux propia crear|borrar|renombrar|anadir|quitar|ajustar … (mira: wallux --ayuda)",
            ));
        }
    };
    propias.guardar(&ruta)?;
    let _ = cliente::pedir(&rutas.socket(), Peticion::Recargar);
    println!("{hecho}");
    Ok(())
}

fn poner(rutas: &Rutas, args: &mut lexopt::Parser) -> Resultado<()> {
    let mut id = None;
    let mut en = None;
    while let Some(arg) = args.next().map_err(error_args)? {
        match arg {
            Long("pantalla") => en = Some(pantalla(args.value().map_err(error_args)?)?),
            Value(v) if id.is_none() => id = Some(v.string().map_err(error_args)?),
            otro => return Err(error_args(otro.unexpected())),
        }
    }
    let fondo = id.ok_or_else(|| Error::usuario("falta el id del fondo"))?;
    describir(&pedir_o_local(
        rutas,
        Peticion::Poner {
            fondo,
            pantalla: en,
        },
    )?);
    Ok(())
}

fn pantallas(rutas: &Rutas) -> Resultado<()> {
    let biblioteca = nucleo::desinstalar::biblioteca_visible(rutas);
    for e in plasma_en(rutas).escritorios()? {
        let tamano = e.tamano.map_or_else(String::new, |(an, al)| {
            let forma = if al > an { "vertical" } else { "horizontal" };
            format!("{an}×{al} {forma}")
        });
        if !kde::es_nuestro(&e.plugin) {
            println!("Pantalla {}  {tamano}  (otro fondo de KDE)", e.pantalla);
            continue;
        }
        let fondo = kde::id_de(&e)
            .map(|id| {
                biblioteca
                    .por_id(&id)
                    .map_or(id.clone(), |f| f.titulo.clone())
            })
            .unwrap_or_default();
        let a = e.ajustes.unwrap_or_default();
        let audio = if a.silencio {
            "sin sonido".to_owned()
        } else {
            format!("volumen {}", a.volumen)
        };
        let extender = if a.extender { " · extendido" } else { "" };
        let pausa = if a.pausa { " · en pausa" } else { "" };
        println!(
            "Pantalla {}  {tamano}  {} · {} FPS · {audio}{extender}{pausa}\n  {fondo}",
            e.pantalla,
            a.encaje.nombre(),
            a.fps
        );
    }
    Ok(())
}

fn si_no(texto: &str) -> Resultado<bool> {
    match texto.to_lowercase().as_str() {
        "si" | "sí" | "s" | "true" => Ok(true),
        "no" | "n" | "false" => Ok(false),
        otro => Err(Error::usuario(format!("se esperaba si o no, no «{otro}»"))),
    }
}

fn ajustar(rutas: &Rutas, args: &mut lexopt::Parser) -> Resultado<()> {
    use nucleo::estado::{CambioPantalla, Encaje};
    let mut cambio = CambioPantalla::default();
    let mut en = None;
    while let Some(arg) = args.next().map_err(error_args)? {
        let clave = match arg {
            Long(nombre) => nombre.to_owned(),
            otro => return Err(error_args(otro.unexpected())),
        };
        let v = args
            .value()
            .map_err(error_args)?
            .string()
            .map_err(error_args)?;
        match clave.as_str() {
            "pantalla" => en = Some(pantalla(v.into())?),
            "encaje" => {
                cambio.encaje = Some(Encaje::desde_clave(&v).ok_or_else(|| {
                    Error::usuario(format!("encaje «{v}»: usa ajustar, recortar o estirar"))
                })?);
            }
            "fps" => cambio.fps = Some(numero(&v)?),
            "volumen" => cambio.volumen = Some(numero(&v)?),
            "silencio" => cambio.silencio = Some(si_no(&v)?),
            "extender" => cambio.extender = Some(si_no(&v)?),
            "pausa" => cambio.pausa = Some(si_no(&v)?),
            otra => {
                return Err(Error::usuario(format!(
                    "opción --{otra} desconocida (mira: wallux --ayuda)"
                )));
            }
        }
    }
    pedir_o_local(
        rutas,
        Peticion::Ajustar {
            pantalla: en,
            cambio,
        },
    )?;
    pantallas(rutas)
}

/// `si`: `Some(true)` pausa, `Some(false)` sigue, `None` alterna (si alguna se mueve, pausa todas).
fn pausar(rutas: &Rutas, args: &mut lexopt::Parser, si: Option<bool>) -> Resultado<()> {
    use nucleo::estado::CambioPantalla;
    let mut en = None;
    while let Some(arg) = args.next().map_err(error_args)? {
        match arg {
            Long("pantalla") => en = Some(pantalla(args.value().map_err(error_args)?)?),
            otro => return Err(error_args(otro.unexpected())),
        }
    }
    let pausa = match si {
        Some(si) => si,
        None => plasma_en(rutas)
            .escritorios()?
            .iter()
            .filter(|e| kde::es_nuestro(&e.plugin) && en.is_none_or(|p| p == e.pantalla))
            .any(|e| !e.ajustes.unwrap_or_default().pausa),
    };
    let cambio = CambioPantalla {
        pausa: Some(pausa),
        ..CambioPantalla::default()
    };
    pedir_o_local(
        rutas,
        Peticion::Ajustar {
            pantalla: en,
            cambio,
        },
    )?;
    println!(
        "{}",
        if pausa {
            "Fondo en pausa."
        } else {
            "Fondo en marcha."
        }
    );
    Ok(())
}

fn propiedades(rutas: &Rutas, args: &mut lexopt::Parser) -> Resultado<()> {
    use nucleo::ajustes_fondo as af;
    let mut sueltos = Vec::new();
    let mut original = false;
    while let Some(arg) = args.next().map_err(error_args)? {
        match arg {
            Long("original") => original = true,
            Value(v) => sueltos.push(v.string().map_err(error_args)?),
            otro => return Err(error_args(otro.unexpected())),
        }
    }
    let Some(id) = sueltos.first() else {
        return Err(Error::usuario(
            "usa: wallux propiedades <id> [<clave> <valor>]",
        ));
    };
    let biblioteca = nucleo::desinstalar::biblioteca_visible(rutas);
    let fondo = biblioteca
        .por_id(id)
        .ok_or_else(|| Error::usuario(format!("no hay ningún fondo {id}")))?;
    let lista = af::leer_proyecto(&fondo.carpeta)?;
    let ruta = af::ruta(rutas, id);
    let mut cambios = af::cargar(&ruta);
    match (&sueltos[1..], original) {
        ([], false) => {}
        ([clave, valor], false) => {
            let p = lista.iter().find(|p| &p.clave == clave).ok_or_else(|| {
                Error::usuario(format!("«{}» no tiene la propiedad {clave}", fondo.titulo))
            })?;
            let valor = af::interpretar(p, valor)?;
            if valor == p.original {
                cambios.remove(clave);
            } else {
                cambios.insert(clave.clone(), valor);
            }
            af::guardar(&ruta, &cambios)?;
        }
        ([], true) => {
            cambios.clear();
            af::guardar(&ruta, &cambios)?;
        }
        ([clave], true) => {
            cambios.remove(clave);
            af::guardar(&ruta, &cambios)?;
        }
        _ => {
            return Err(Error::usuario(
                "usa: wallux propiedades <id> [<clave> <valor>]",
            ));
        }
    }
    if lista.is_empty() {
        println!("«{}» no tiene ajustes.", fondo.titulo);
    }
    println!("{}", fondo.titulo);
    for p in &lista {
        let actual = cambios.get(&p.clave).unwrap_or(&p.original);
        let que = match &p.tipo {
            af::Tipo::Rotulo => {
                println!("  — {}", p.texto);
                continue;
            }
            af::Tipo::Interruptor => if actual.as_bool() == Some(true) {
                "sí"
            } else {
                "no"
            }
            .to_owned(),
            af::Tipo::Deslizador { min, max, .. } => {
                format!("{}  ({min} a {max})", af::en_texto(actual))
            }
            af::Tipo::Desplegable(ops) => {
                let v = af::en_texto(actual);
                let nombres: Vec<&str> = ops.iter().map(|(v, _)| v.as_str()).collect();
                let etiqueta = ops
                    .iter()
                    .find(|(o, _)| *o == v)
                    .map_or(v.as_str(), |(_, e)| e);
                format!("{etiqueta}  ({})", nombres.join(" | "))
            }
            _ => af::en_texto(actual),
        };
        let marca = if cambios.contains_key(&p.clave) {
            "  *cambiado"
        } else {
            ""
        };
        println!("  {:<22} {}: {que}{marca}", p.clave, p.texto);
    }
    Ok(())
}

fn motor(rutas: &Rutas, args: &mut lexopt::Parser) -> Resultado<()> {
    let mut motor = None;
    let mut en = None;
    while let Some(arg) = args.next().map_err(error_args)? {
        match arg {
            Long("pantalla") => {
                en = Some(pantalla(args.value().map_err(error_args)?)?);
            }
            Value(v) if motor.is_none() => {
                let v = v.string().map_err(error_args)?;
                motor =
                    Some(kde::Motor::desde_clave(&v).ok_or_else(|| {
                        Error::usuario(format!("motor «{v}»: usa plugin o wallux"))
                    })?);
            }
            otro => return Err(error_args(otro.unexpected())),
        }
    }
    if let Some(motor) = motor {
        pedir_o_local(
            rutas,
            Peticion::Motor {
                pantalla: en,
                motor,
            },
        )?;
    }
    for e in plasma_en(rutas).escritorios()? {
        let quien = kde::motor_de(&e.plugin).map_or("otro fondo de KDE", kde::Motor::nombre);
        println!("Pantalla {}: {quien}", e.pantalla);
    }
    Ok(())
}

fn numero(texto: &str) -> Resultado<u32> {
    texto
        .parse()
        .map_err(|_| Error::usuario(format!("«{texto}» no es un número")))
}

fn desinstalar(rutas: &Rutas, args: &mut lexopt::Parser) -> Resultado<()> {
    let mut id = None;
    let mut si = false;
    while let Some(arg) = args.next().map_err(error_args)? {
        match arg {
            Long("si") => si = true,
            Value(v) if id.is_none() => id = Some(v.string().map_err(error_args)?),
            otro => return Err(error_args(otro.unexpected())),
        }
    }
    let id = id.ok_or_else(|| Error::usuario("falta el id del fondo"))?;
    let puestos = plasma_en(rutas).fondos_puestos()?;
    let hecho = wallux::desinstalar::desinstalar(
        rutas,
        &id,
        &puestos,
        si,
        &wallux::desinstalar::SistemaReal,
    )
    .map_err(|e| match e {
        Error::Usuario(t) if t.contains("papelera") => {
            Error::usuario(format!("{t} (repite con --si)"))
        }
        otro => otro,
    })?;
    let _ = cliente::pedir(&rutas.socket(), Peticion::Recargar);
    println!("{}", hecho.mensaje());
    Ok(())
}

fn agregar(rutas: &Rutas, args: &mut lexopt::Parser) -> Resultado<()> {
    let mut ruta = None;
    let mut titulo = None;
    let mut etiquetas = Vec::new();
    while let Some(arg) = args.next().map_err(error_args)? {
        match arg {
            Long("titulo" | "título") => titulo = Some(texto(args)?),
            Long("etiqueta") => etiquetas.push(texto(args)?),
            Value(v) if ruta.is_none() => ruta = Some(std::path::PathBuf::from(v)),
            otro => return Err(error_args(otro.unexpected())),
        }
    }
    let ruta = ruta.ok_or_else(|| Error::usuario("falta la ruta del fondo que quieres agregar"))?;
    let fondo = nucleo::agregar::agregar(
        &ruta,
        &rutas.fondos_agregados(),
        titulo.as_deref(),
        &etiquetas,
    )?;
    let _ = cliente::pedir(&rutas.socket(), Peticion::Recargar);
    println!(
        "Agregado «{}» ({}) con id {}. Ponlo con: wallux poner {}",
        fondo.titulo,
        fondo.tipo.nombre(),
        fondo.id,
        fondo.id
    );
    Ok(())
}

fn reproducir(rutas: &Rutas, args: &mut lexopt::Parser) -> Resultado<()> {
    let mut nombre = None;
    let mut origen = None;
    let mut en = None;
    while let Some(arg) = args.next().map_err(error_args)? {
        match arg {
            Long("we") => origen = Some(Origen::We),
            Long("propia") => origen = Some(Origen::Propia),
            Long("pantalla") => en = Some(pantalla(args.value().map_err(error_args)?)?),
            Value(v) if nombre.is_none() => nombre = Some(v.string().map_err(error_args)?),
            otro => return Err(error_args(otro.unexpected())),
        }
    }
    let playlist = nombre.ok_or_else(|| Error::usuario("falta el nombre de la playlist"))?;
    let peticion = Peticion::Reproducir {
        playlist,
        origen,
        pantalla: en,
    };
    describir(&pedir_rotador(rutas, peticion)?);
    Ok(())
}
