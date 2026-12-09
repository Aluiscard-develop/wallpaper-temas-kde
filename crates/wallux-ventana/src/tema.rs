//! Tema de color sacado de un fondo: lee su vista previa, saca la paleta (`nucleo::tema`) y la
//! pone como esquema de color de Plasma (`kde::colores`).

use image::imageops::FilterType;
use kde::colores::{self, Colores};
use nucleo::rutas::Rutas;
use nucleo::tema;
use nucleo::we::Fondo;
use nucleo::{Error, Resultado};

/// Lado de la imagen reducida de la que se saca la paleta.
const MUESTRA: u32 = 64;

/// Pone los colores de `fondo`. Devuelve el nombre del esquema aplicado.
pub fn poner(
    rutas: &Rutas,
    colores: &dyn Colores,
    fondo: &Fondo,
    oscuro: bool,
) -> Resultado<String> {
    let previa = fondo.vista_previa.as_ref().ok_or_else(|| {
        Error::usuario(format!(
            "«{}» no tiene vista previa de la que sacar colores",
            fondo.titulo
        ))
    })?;
    let imagen = image::open(previa)
        .map_err(|e| Error::sistema(format!("no se pudo leer {}: {e}", previa.display())))?
        .resize(MUESTRA, MUESTRA, FilterType::Triangle)
        .to_rgb8();
    let paleta = tema::paleta(imagen.pixels().map(|p| p.0), oscuro);
    colores::poner(colores, &rutas.respaldo_tema(), &paleta)
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use std::cell::RefCell;
    use std::path::PathBuf;

    #[derive(Default)]
    struct Doble(RefCell<Vec<String>>);

    impl Colores for Doble {
        fn actual(&self) -> Resultado<Option<String>> {
            Ok(Some("BreezeDark".into()))
        }
        fn instalar(&self, _nombre: &str, contenido: &str) -> Resultado<()> {
            self.0.borrow_mut().push(contenido.to_owned());
            Ok(())
        }
        fn aplicar(&self, _nombre: &str) -> Resultado<()> {
            Ok(())
        }
    }

    #[test]
    fn saca_los_colores_de_la_vista_previa() {
        let dir = tempfile::tempdir().unwrap();
        let previa = dir.path().join("preview.png");
        // Rojo casi entero: el acento debe ser rojo.
        image::RgbImage::from_fn(32, 32, |x, _| {
            if x < 28 {
                image::Rgb([200, 30, 30])
            } else {
                image::Rgb([30, 30, 200])
            }
        })
        .save(&previa)
        .unwrap();
        let rutas = Rutas {
            steam: dir.path().join("steam"),
            config: dir.path().join("config"),
            estado: dir.path().join("estado"),
            cache: dir.path().join("cache"),
            datos: dir.path().join("datos"),
            runtime: dir.path().to_path_buf(),
            config_usuario: dir.path().join("cfg"),
        };
        let fondo = Fondo {
            id: "1".into(),
            titulo: "Rojo".into(),
            tipo: nucleo::we::Tipo::Scene,
            carpeta: PathBuf::from("/w"),
            archivo: "x".into(),
            vista_previa: Some(previa),
            etiquetas: vec![],
        };
        let doble = Doble::default();
        assert_eq!(poner(&rutas, &doble, &fondo, true).unwrap(), "WalluxA");
        let esquema = doble.0.borrow()[0].clone();
        let foco = esquema
            .lines()
            .find_map(|l| l.strip_prefix("DecorationFocus="))
            .unwrap();
        let rgb: Vec<u8> = foco.split(',').map(|c| c.parse().unwrap()).collect();
        assert!(rgb[0] > rgb[1] && rgb[0] > rgb[2], "acento rojo: {foco}");
        assert!(rutas.respaldo_tema().exists());

        let sin_previa = Fondo {
            vista_previa: None,
            ..fondo
        };
        assert!(poner(&rutas, &doble, &sin_previa, true).is_err());
    }
}
