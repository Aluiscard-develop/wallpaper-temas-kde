//! Saca una imagen de la sección «Ajustes» de un fondo con el renderizador por software de Slint,
//! sin abrir ventanas. No corre en las pruebas normales:
//! `WALLUX_CAPTURA=/tmp/a.png cargo test -p wallux-ventana --test captura -- --ignored`
//! y `WALLUX_FONDO=<id>` para elegir el fondo (de tu biblioteca real, solo lectura).

use std::rc::Rc;

use slint::platform::software_renderer::{MinimalSoftwareWindow, RepaintBufferType};
use slint::platform::{Platform, WindowAdapter};
use slint::{ComponentHandle, PhysicalSize, Rgb8Pixel};

struct Plataforma(Rc<MinimalSoftwareWindow>);

impl Platform for Plataforma {
    fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, slint::PlatformError> {
        Ok(self.0.clone())
    }
}

/// No toca los atajos de verdad.
struct SinAtajos;

impl kde::atajo::GlobalAccel for SinAtajos {
    fn registrar(&self) -> nucleo::Resultado<()> {
        Ok(())
    }
    fn leer(&self) -> nucleo::Resultado<Vec<i32>> {
        Ok(Vec::new())
    }
    fn poner(&self, teclas: &[i32]) -> nucleo::Resultado<Vec<i32>> {
        Ok(teclas.to_vec())
    }
}

#[test]
#[ignore = "saca una imagen: solo a mano"]
fn captura_de_los_ajustes() {
    let (Ok(salida), Ok(id)) = (
        std::env::var("WALLUX_CAPTURA"),
        std::env::var("WALLUX_FONDO"),
    ) else {
        return;
    };
    let ventana = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
    slint::platform::set_platform(Box::new(Plataforma(ventana.clone()))).unwrap();
    let (ui, _temporizador) = wallux_ventana::montar(wallux_ventana::Opciones {
        rutas: nucleo::rutas::Rutas::desde_entorno(),
        shell: Rc::new(|| Box::new(kde::PlasmaDbus)),
        miniaturas: false,
        sistema: Rc::new(wallux::desinstalar::SistemaReal),
        atajos: Rc::new(SinAtajos),
    })
    .unwrap();
    let (ancho, alto) = (1180, 760);
    ventana.set_size(PhysicalSize::new(ancho, alto));
    ui.show().unwrap();
    ui.invoke_abrir_ajustes(id.into());
    let mut pixeles = vec![Rgb8Pixel::default(); (ancho * alto) as usize];
    ventana.request_redraw();
    ventana.draw_if_needed(|r| {
        r.render(&mut pixeles, ancho as usize);
    });
    let bytes: Vec<u8> = pixeles.iter().flat_map(|p| [p.r, p.g, p.b]).collect();
    image::save_buffer(&salida, &bytes, ancho, alto, image::ColorType::Rgb8).unwrap();
}
