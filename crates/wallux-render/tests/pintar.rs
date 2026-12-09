//! Pinta una escena sintética con la GPU real (lavapipe en CI si lo hay). Si no hay ningún
//! dispositivo Vulkan, la prueba lo dice y no falla: la lógica sin GPU tiene sus propias pruebas.

use std::path::Path;

use escena::archivos::Fuente;
use escena::pkg::{Paquete, construir};
use escena::tex;
use nucleo::estado::Encaje;
use wallux_render::gpu::{EscenaGpu, Gpu, Lienzo};

fn escena_de_prueba() -> escena::escena::Escena {
    let rojo: Vec<u8> = [255u8, 0, 0, 255].repeat(4);
    let verde_medio: Vec<u8> = [0u8, 255, 0, 128].repeat(4);
    let datos = construir(&[
        (
            "scene.json",
            br#"{"general":{"clearcolor":"0 0 1","orthogonalprojection":{"width":100,"height":100}},
                "objects":[{"image":"models/rojo.json","origin":"25 50 0","size":"50 100"},
                           {"image":"models/verde.json","origin":"50 75 0","size":"100 50"}]}"#,
        ),
        ("models/rojo.json", br#"{"material":"materials/rojo.json"}"#),
        ("models/verde.json", br#"{"material":"materials/verde.json"}"#),
        (
            "materials/rojo.json",
            br#"{"passes":[{"blending":"translucent","textures":["rojo"]}]}"#,
        ),
        (
            "materials/verde.json",
            br#"{"passes":[{"blending":"translucent","textures":["verde"]}]}"#,
        ),
        (
            "materials/rojo.tex",
            &tex::construir(3, 0, (2, 2), (2, 2), -1, true, &rojo),
        ),
        (
            "materials/verde.tex",
            &tex::construir(3, 0, (2, 2), (2, 2), -1, false, &verde_medio),
        ),
    ]);
    let fuente = Fuente::desde_paquete(Paquete::leer(datos).unwrap(), Path::new("/no-existe"));
    escena::escena::cargar(&fuente, "scene.json").unwrap()
}

#[test]
fn pinta_capas_con_mezcla_por_alfa() {
    let gpu = match Gpu::nueva() {
        Ok(g) => g,
        Err(e) => {
            eprintln!("se omite: {e}");
            return;
        }
    };
    let escena = EscenaGpu::subir(&gpu, escena_de_prueba());
    let lienzo = Lienzo::nuevo(&gpu, [100, 100]);
    escena.pintar(&gpu, &lienzo.vista, [100, 100], Encaje::Estirar, 0.0);
    let rgba = lienzo.leer(&gpu).unwrap();
    let pixel = |x: usize, y: usize| {
        let i = (y * 100 + x) * 4;
        [rgba[i], rgba[i + 1], rgba[i + 2]]
    };
    let cerca = |a: [u8; 3], b: [u8; 3]| a.iter().zip(b).all(|(&x, y)| x.abs_diff(y) <= 2);
    // Abajo a la izquierda (fila 75 desde arriba): solo la capa roja.
    assert!(cerca(pixel(10, 75), [255, 0, 0]), "{:?}", pixel(10, 75));
    // Abajo a la derecha: el azul del fondo.
    assert!(cerca(pixel(90, 75), [0, 0, 255]), "{:?}", pixel(90, 75));
    // Arriba a la izquierda: verde al 50 % sobre rojo.
    assert!(cerca(pixel(10, 10), [127, 128, 0]), "{:?}", pixel(10, 10));
    // Arriba a la derecha: verde al 50 % sobre azul.
    assert!(cerca(pixel(90, 10), [0, 128, 127]), "{:?}", pixel(90, 10));
}
