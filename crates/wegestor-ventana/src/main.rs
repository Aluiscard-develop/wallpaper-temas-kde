//! `wegestor-ventana`: abre la ventana del gestor.

use std::rc::Rc;

use kde::PlasmaDbus;
use nucleo::rutas::Rutas;
use slint::ComponentHandle;
use wegestor_ventana::{Opciones, montar};

fn main() -> Result<(), slint::PlatformError> {
    // El renderizador por software no crea un contexto OpenGL: con el driver de NVIDIA la ventana
    // ocupa ~50 MB en vez de ~256 MB más VRAM (medido en R4). SLINT_BACKEND sigue mandando.
    if std::env::var_os("SLINT_BACKEND").is_none() {
        let _ = slint::BackendSelector::new()
            .backend_name("winit".into())
            .renderer_name("software".into())
            .select();
    }
    let (ventana, _temporizador) = montar(Opciones {
        rutas: Rutas::desde_entorno(),
        shell: Rc::new(|| Box::new(PlasmaDbus)),
        miniaturas: true,
    })?;
    ventana.run()
}
