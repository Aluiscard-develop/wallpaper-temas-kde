//! `wallux-ventana`: abre la ventana del gestor, o con `--selector` el selector a pantalla
//! completa pensado para un atajo de teclado.

use std::process::ExitCode;
use std::rc::Rc;

use kde::PlasmaDbus;
use nucleo::rutas::Rutas;
use slint::ComponentHandle;
use wallux_ventana::{Opciones, OpcionesSelector, montar, montar_selector};

const AYUDA: &str = "\
wallux-ventana                      abre el gestor de fondos
wallux-ventana --pantallas          abre el gestor en la sección «Pantallas»
wallux-ventana --selector [--pantalla N]
                                      selector a pantalla completa para la pantalla activa
wallux-ventana --tema <id> [--claro]  pone los colores de ese fondo como esquema de Plasma
wallux-ventana --version
";

fn main() -> ExitCode {
    // Español si el sistema está en español; si no, inglés.
    wallux_ventana::idioma::fijar(wallux_ventana::idioma::del_sistema());
    match ejecutar() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("wallux-ventana: {e}");
            ExitCode::FAILURE
        }
    }
}

fn ejecutar() -> Result<(), Box<dyn std::error::Error>> {
    let mut selector = false;
    let mut en_pantallas = false;
    let mut pantalla = None;
    let mut tema: Option<String> = None;
    let mut claro = false;
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "-h" | "--ayuda" | "--help" => {
                print!("{AYUDA}");
                return Ok(());
            }
            "-V" | "--version" => {
                println!("wallux-ventana {}", env!("CARGO_PKG_VERSION"));
                return Ok(());
            }
            "--selector" => selector = true,
            "--pantallas" => en_pantallas = true,
            "--tema" => tema = Some(args.next().ok_or("--tema espera el id de un fondo")?),
            "--claro" => claro = true,
            "--pantalla" => {
                pantalla = Some(
                    args.next()
                        .and_then(|n| n.parse::<i32>().ok())
                        .ok_or("--pantalla espera un número (0, 1…)")?,
                );
            }
            otro => {
                return Err(
                    format!("opción desconocida «{otro}» (mira: wallux-ventana --ayuda)").into(),
                );
            }
        }
    }

    let rutas = Rutas::desde_entorno();
    let colores = kde::colores::ColoresKde::desde_rutas(&rutas);
    // Poner un tema no abre ninguna ventana: no necesita sesión gráfica.
    if let Some(id) = tema {
        let biblioteca = nucleo::desinstalar::biblioteca_visible(&rutas);
        let fondo = biblioteca
            .por_id(&id)
            .ok_or_else(|| format!("no hay ningún fondo con id {id}"))?;
        let esquema = wallux_ventana::tema::poner(&rutas, &colores, fondo, !claro)?;
        println!("Colores de «{}» puestos (esquema {esquema}).", fondo.titulo);
        return Ok(());
    }

    if std::env::var_os("WAYLAND_DISPLAY").is_none() && std::env::var_os("DISPLAY").is_none() {
        return Err(
            "no hay sesión gráfica (ni WAYLAND_DISPLAY ni DISPLAY): abre Wallux desde tu \
                    escritorio de KDE Plasma"
                .into(),
        );
    }

    // El renderizador por software no crea un contexto OpenGL: con el driver de NVIDIA la ventana
    // ocupa ~50 MB en vez de ~256 MB más VRAM (medido en R4). SLINT_BACKEND sigue mandando.
    if std::env::var_os("SLINT_BACKEND").is_none() {
        let _ = slint::BackendSelector::new()
            .backend_name("winit".into())
            .renderer_name("software".into())
            .select();
    }
    let shell: wallux_ventana::Fabrica = Rc::new(|| Box::new(PlasmaDbus));

    if selector {
        let ui = montar_selector(OpcionesSelector {
            rutas,
            shell,
            pantalla,
            miniaturas: true,
            colores: Rc::new(colores),
        })?;
        ui.window().set_fullscreen(true);
        ui.run()?;
        return Ok(());
    }
    let (ventana, _temporizador) = montar(Opciones {
        rutas,
        shell,
        miniaturas: true,
        sistema: Rc::new(wallux::desinstalar::SistemaReal),
        atajos: Rc::new(kde::atajo::KGlobalAccelDbus),
    })?;
    if en_pantallas {
        ventana.invoke_abrir_pantallas();
    }
    ventana.run()?;
    Ok(())
}
