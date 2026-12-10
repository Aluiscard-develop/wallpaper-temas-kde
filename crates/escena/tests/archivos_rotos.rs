//! Fondos del Workshop rotos o hechos a mala fe: los lectores devuelven un error y nunca se caen
//! (en release, un pánico o una reserva imposible tumban `wallux-render` entero).
//!
//! Se parte de archivos válidos y se estropean bytes sueltos o se cortan, que es como llegan los
//! archivos dañados de verdad y llega más hondo que el ruido puro.

use escena::glam::{Mat4, Vec3};
use escena::marioneta::{self, Marioneta, Pose};
use escena::pkg::{self, Paquete};
use escena::tex;
use proptest::prelude::*;

fn cuadro() -> Vec<u8> {
    (0..16u8).flat_map(|i| [i * 16, 255 - i, 7, 255]).collect()
}

fn texturas() -> Vec<Vec<u8>> {
    vec![
        tex::construir(1, 0, (4, 4), (3, 2), -1, false, &cuadro()),
        tex::construir(2, 0, (4, 4), (4, 4), -1, true, &cuadro()),
        tex::construir(3, 7, (4, 4), (4, 4), -1, false, &[0x55; 8]),
        tex::construir(4, 4, (4, 4), (4, 4), -1, true, &[0x55; 16]),
        tex::construir_gif(
            (4, 4),
            &cuadro(),
            &[(0.1, 0.0, 0.0, 2.0, 2.0), (0.2, 2.0, 2.0, 2.0, 2.0)],
        ),
    ]
}

fn paquete() -> Vec<u8> {
    let textura = tex::construir(2, 0, (4, 4), (4, 4), -1, true, &cuadro());
    pkg::construir(&[
        ("scene.json", br#"{"objects": []}"#),
        ("materials/a.tex", &textura),
    ])
}

fn modelo() -> Vec<u8> {
    let arriba = Mat4::from_translation(Vec3::new(0.0, 10.0, 0.0));
    let movida = Pose {
        posicion: Vec3::new(5.0, 10.0, 0.0),
        ..Pose::de_matriz(arriba)
    };
    marioneta::construir(
        "materials/m.json",
        &[],
        &[0, 1, 2],
        &[("raiz", -1, Mat4::IDENTITY), ("cabeza", 0, arriba)],
        &[(
            1,
            "saludo",
            10.0,
            vec![
                vec![Pose::default(); 3],
                vec![Pose::default(), movida, Pose::default()],
            ],
        )],
    )
}

/// Cambia los bytes indicados (posiciones en bucle) y, si hay corte, deja solo ese principio.
fn estropear(base: &[u8], cambios: &[(usize, u8)], corte: Option<usize>) -> Vec<u8> {
    let mut datos = base.to_vec();
    let largo = datos.len();
    for &(i, b) in cambios {
        datos[i % largo] = b;
    }
    if let Some(c) = corte {
        datos.truncate(c % (largo + 1));
    }
    datos
}

#[test]
fn los_archivos_de_partida_son_validos() {
    for t in texturas() {
        assert!(tex::leer(&t).is_ok());
    }
    let p = Paquete::leer(paquete()).unwrap();
    assert!(tex::leer(p.archivo("materials/a.tex").unwrap()).is_ok());
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(512))]

    #[test]
    fn una_textura_rota_no_tumba_el_lector(
        cambios in prop::collection::vec((any::<usize>(), any::<u8>()), 1..8),
        corte in prop::option::of(any::<usize>()),
    ) {
        for t in texturas() {
            let _ = tex::leer(&estropear(&t, &cambios, corte));
        }
    }

    #[test]
    fn un_paquete_roto_no_tumba_el_lector(
        cambios in prop::collection::vec((any::<usize>(), any::<u8>()), 1..8),
        corte in prop::option::of(any::<usize>()),
    ) {
        if let Ok(p) = Paquete::leer(estropear(&paquete(), &cambios, corte)) {
            let nombres: Vec<String> = p.nombres().map(str::to_owned).collect();
            for nombre in nombres {
                let _ = tex::leer(p.archivo(&nombre).unwrap_or_default());
            }
        }
    }

    #[test]
    fn un_modelo_roto_no_tumba_el_lector(
        cambios in prop::collection::vec((any::<usize>(), any::<u8>()), 1..8),
        corte in prop::option::of(any::<usize>()),
    ) {
        let _ = Marioneta::leer(&estropear(&modelo(), &cambios, corte));
    }

    #[test]
    fn bytes_al_azar_no_tumban_ningun_lector(datos in prop::collection::vec(any::<u8>(), 0..512)) {
        let _ = tex::leer(&datos);
        let _ = Marioneta::leer(&datos);
        let _ = Paquete::leer(datos);
    }
}
