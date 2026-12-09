//! `wallux-ventana`: abre la ventana del gestor, o con `--selector` el selector a pantalla
//! completa pensado para un atajo de teclado.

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
";

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let selector = args.iter().any(|a| a == "--selector");
    let en_pantallas = args.iter().any(|a| a == "--pantallas");
    let pantalla = match args.iter().position(|a| a == "--pantalla") {
        Some(i) => Some(
            args.get(i + 1)
                .and_then(|n| n.parse::<i32>().ok())
                .ok_or("--pantalla espera un número")?,
        ),
        None => None,
    };
    if args
        .iter()
        .any(|a| a == "-h" || a == "--ayuda" || a == "--help")
    {
        print!("{AYUDA}");
        return Ok(());
    }

    // El renderizador por software no crea un contexto OpenGL: con el driver de NVIDIA la ventana
    // ocupa ~50 MB en vez de ~256 MB más VRAM (medido en R4). SLINT_BACKEND sigue mandando.
    if std::env::var_os("SLINT_BACKEND").is_none() {
        let _ = slint::BackendSelector::new()
            .backend_name("winit".into())
            .renderer_name("software".into())
            .select();
    }
    let rutas = Rutas::desde_entorno();
    let shell: wallux_ventana::Fabrica = Rc::new(|| Box::new(PlasmaDbus));

    if selector {
        let ui = montar_selector(OpcionesSelector {
            rutas,
            shell,
            pantalla,
            miniaturas: true,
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
