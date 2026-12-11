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
    let mut escena = EscenaGpu::subir(&gpu, escena_de_prueba());
    let lienzo = Lienzo::nuevo(&gpu, [100, 100]);
    assert!(escena.pintar(&gpu, &lienzo.vista, [100, 100], Encaje::Estirar, 0.0));
    // Escena quieta: el segundo cuadro no hace falta.
    assert!(!escena.pintar(&gpu, &lienzo.vista, [100, 100], Encaje::Estirar, 1.0));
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

#[test]
fn el_resplandor_derrama_lo_brillante_sobre_lo_vecino() {
    let gpu = match Gpu::nueva() {
        Ok(g) => g,
        Err(e) => {
            eprintln!("se omite: {e}");
            return;
        }
    };
    let rojo_en = |bloom| {
        let mut e = escena_de_prueba();
        e.bloom = bloom;
        let mut escena = EscenaGpu::subir(&gpu, e);
        let lienzo = Lienzo::nuevo(&gpu, [100, 100]);
        escena.pintar(&gpu, &lienzo.vista, [100, 100], Encaje::Estirar, 0.0);
        let rgba = lienzo.leer(&gpu).unwrap();
        // Fondo azul, a 3 píxeles del borde de la capa roja.
        rgba[(75 * 100 + 53) * 4]
    };
    assert_eq!(rojo_en(None), 0);
    let con = rojo_en(Some(escena::escena::Bloom {
        fuerza: 1.0,
        umbral: 0.5,
    }));
    assert!(con > 10, "rojo derramado: {con}");
}

const VERTICE_WE: &str = "\
#include \"common.h\"
uniform mat4 g_ModelViewProjectionMatrix;
attribute vec3 a_Position;
attribute vec2 a_TexCoord;
varying vec2 v_TexCoord;
void main() {
    gl_Position = mul(vec4(a_Position, 1.0), g_ModelViewProjectionMatrix);
    v_TexCoord = a_TexCoord;
}
";

#[test]
fn pinta_efectos_con_shaders_al_estilo_de_wallpaper_engine() {
    let gpu = match Gpu::nueva() {
        Ok(g) => g,
        Err(e) => {
            eprintln!("se omite: {e}");
            return;
        }
    };
    let rojo: Vec<u8> = [255u8, 0, 0, 255].repeat(4);
    let girar = "\
#include \"common.h\"
varying vec2 v_TexCoord;
uniform sampler2D g_Texture0; // {\"material\":\"framebuffer\",\"hidden\":true}
void main() {
    gl_FragColor = texSample2D(g_Texture0, v_TexCoord).bgra;
}
";
    let oscurecer = "\
#include \"common.h\"
varying vec2 v_TexCoord;
uniform sampler2D g_Texture0;
uniform float g_Brillo; // {\"material\":\"brillo\",\"default\":1}
uniform float g_Time;
void main() {
    vec4 c = texSample2D(g_Texture0, v_TexCoord);
    gl_FragColor = vec4(c.rgb * g_Brillo + CAST3(g_Time * 0.0), c.a);
}
";
    let datos = construir(&[
        (
            "scene.json",
            br#"{"general":{"orthogonalprojection":{"width":10,"height":10}},
                "objects":[{"image":"models/rojo.json","origin":"5 5 0","size":"10 10",
                  "effects":[{"file":"effects/girar/effect.json"},
                             {"file":"effects/oscurecer/effect.json",
                              "passes":[{"constantshadervalues":{"brillo":0.5}}]}]}]}"#,
        ),
        ("models/rojo.json", br#"{"material":"materials/rojo.json"}"#),
        (
            "materials/rojo.json",
            br#"{"passes":[{"blending":"translucent","textures":["rojo"]}]}"#,
        ),
        (
            "materials/rojo.tex",
            &tex::construir(3, 0, (2, 2), (2, 2), -1, false, &rojo),
        ),
        (
            "effects/girar/effect.json",
            // Copia la capa a una intermedia y gira desde ella (pase «command»).
            br#"{"fbos":[{"name":"_rt_Copia","scale":1}],
                 "passes":[{"command":"copy","source":"previous","target":"_rt_Copia"},
                           {"material":"materials/effects/girar.json","textures":["_rt_Copia"]}]}"#,
        ),
        (
            "materials/effects/girar.json",
            br#"{"passes":[{"shader":"effects/girar","textures":[null]}]}"#,
        ),
        (
            "effects/oscurecer/effect.json",
            br#"{"passes":[{"material":"materials/effects/oscurecer.json"}]}"#,
        ),
        (
            "materials/effects/oscurecer.json",
            br#"{"passes":[{"shader":"effects/oscurecer"}]}"#,
        ),
        ("shaders/common.h", b"#define M_PI 3.14159265359\n"),
        ("shaders/effects/girar.vert", VERTICE_WE.as_bytes()),
        ("shaders/effects/girar.frag", girar.as_bytes()),
        ("shaders/effects/oscurecer.vert", VERTICE_WE.as_bytes()),
        ("shaders/effects/oscurecer.frag", oscurecer.as_bytes()),
    ]);
    let fuente = Fuente::desde_paquete(Paquete::leer(datos).unwrap(), Path::new("/no-existe"));
    let escena = escena::escena::cargar(&fuente, "scene.json").unwrap();
    assert!(
        escena.omitido.is_empty(),
        "{:?} {:?}",
        escena.omitido,
        escena.avisos
    );
    assert_eq!(escena.capas[0].efectos.len(), 2);
    let mut escena = EscenaGpu::subir(&gpu, escena);
    assert!(escena.animada());
    let lienzo = Lienzo::nuevo(&gpu, [10, 10]);
    escena.pintar(&gpu, &lienzo.vista, [10, 10], Encaje::Estirar, 1.0);
    let rgba = lienzo.leer(&gpu).unwrap();
    let centro = &rgba[(5 * 10 + 5) * 4..(5 * 10 + 5) * 4 + 3];
    // Rojo → azul (girar) → azul a la mitad (oscurecer con la constante de la escena).
    assert!(
        centro[0] < 3 && centro[1] < 3 && centro[2].abs_diff(128) <= 2,
        "{centro:?}"
    );
}

/// Un efecto con máscara solo repinta su trozo, y el siguiente cuadro parte de la imagen limpia.
#[test]
#[allow(clippy::too_many_lines)] // la escena de prueba ocupa casi todo
fn los_efectos_con_mascara_no_se_acumulan() {
    let gpu = match Gpu::nueva() {
        Ok(g) => g,
        Err(e) => {
            eprintln!("se omite: {e}");
            return;
        }
    };
    let gris: Vec<u8> = [64u8, 64, 64, 255].repeat(64 * 64);
    let mascara: Vec<u8> = (0..64 * 64)
        .flat_map(|i| {
            let v = if i % 64 < 8 && i / 64 < 8 { 255 } else { 0 };
            [v, v, v, 255]
        })
        .collect();
    let aclarar = "\
#include \"common.h\"
varying vec2 v_TexCoord;
uniform sampler2D g_Texture0;
uniform sampler2D g_Texture1; // {\"mode\":\"opacitymask\",\"combo\":\"MASK\"}
uniform float g_Time;
void main() {
    vec4 c = texSample2D(g_Texture0, v_TexCoord);
    float m = texSample2D(g_Texture1, v_TexCoord).r;
    gl_FragColor = vec4(c.rgb + m * (0.25 + g_Time * 0.0), c.a);
}
";
    let apagar = "\
#include \"common.h\"
varying vec2 v_TexCoord;
uniform sampler2D g_Texture0;
uniform float g_Time;
void main() {
    vec4 c = texSample2D(g_Texture0, v_TexCoord);
    gl_FragColor = vec4(c.rg, c.b * 0.5 + g_Time * 0.0, c.a);
}
";
    for con_entero in [false, true] {
        let entero = if con_entero {
            // Dos, para que escriban en las dos texturas de ida y vuelta.
            r#",{"file":"effects/apagar/effect.json"},{"file":"effects/apagar/effect.json"}"#
        } else {
            ""
        };
        let json = format!(
            r#"{{"general":{{"orthogonalprojection":{{"width":64,"height":64}}}},
                "objects":[{{"image":"models/gris.json","origin":"32 32 0","size":"64 64",
                  "effects":[{{"file":"effects/aclarar/effect.json",
                               "passes":[{{"textures":[null,"mascara"]}}]}}{entero}]}}]}}"#
        );
        let datos = construir(&[
            ("scene.json", json.as_bytes()),
            ("models/gris.json", br#"{"material":"materials/gris.json"}"#),
            (
                "materials/gris.json",
                br#"{"passes":[{"blending":"translucent","textures":["gris"]}]}"#,
            ),
            (
                "materials/gris.tex",
                &tex::construir(3, 0, (64, 64), (64, 64), -1, false, &gris),
            ),
            (
                "materials/mascara.tex",
                &tex::construir(3, 0, (64, 64), (64, 64), -1, false, &mascara),
            ),
            (
                "effects/aclarar/effect.json",
                br#"{"passes":[{"material":"materials/effects/aclarar.json"}]}"#,
            ),
            (
                "materials/effects/aclarar.json",
                br#"{"passes":[{"shader":"effects/aclarar"}]}"#,
            ),
            (
                "effects/apagar/effect.json",
                br#"{"passes":[{"material":"materials/effects/apagar.json"}]}"#,
            ),
            (
                "materials/effects/apagar.json",
                br#"{"passes":[{"shader":"effects/apagar"}]}"#,
            ),
            ("shaders/common.h", b"#define M_PI 3.14159265359\n"),
            ("shaders/effects/aclarar.vert", VERTICE_WE.as_bytes()),
            ("shaders/effects/aclarar.frag", aclarar.as_bytes()),
            ("shaders/effects/apagar.vert", VERTICE_WE.as_bytes()),
            ("shaders/effects/apagar.frag", apagar.as_bytes()),
        ]);
        let fuente = Fuente::desde_paquete(Paquete::leer(datos).unwrap(), Path::new("/no-existe"));
        let escena = escena::escena::cargar(&fuente, "scene.json").unwrap();
        assert!(escena.omitido.is_empty(), "{:?}", escena.avisos);
        let mut escena = EscenaGpu::subir(&gpu, escena);
        let lienzo = Lienzo::nuevo(&gpu, [64, 64]);
        let azul = |v: u8| if con_entero { v / 4 } else { v };
        for cuadro in 0..4u8 {
            let t = f32::from(cuadro);
            escena.pintar(&gpu, &lienzo.vista, [64, 64], Encaje::Estirar, t);
            let rgba = lienzo.leer(&gpu).unwrap();
            for (x, y, v) in [(3, 3, 128u8), (40, 40, 64)] {
                let p = &rgba[(y * 64 + x) * 4..][..3];
                assert!(
                    p[0].abs_diff(v) <= 2 && p[2].abs_diff(azul(v)) <= 2,
                    "cuadro {cuadro}, ({x}, {y}): {p:?}"
                );
            }
        }
    }
}

#[test]
fn pinta_particulas() {
    let gpu = match Gpu::nueva() {
        Ok(g) => g,
        Err(e) => {
            eprintln!("se omite: {e}");
            return;
        }
    };
    let blanco: Vec<u8> = [255u8; 4].repeat(4);
    let datos = construir(&[
        (
            "scene.json",
            br#"{"general":{"clearcolor":"0 0 0","orthogonalprojection":{"width":100,"height":100}},
                "objects":[{"particle":"particles/humo.json","origin":"50 50 0"}]}"#,
        ),
        (
            "particles/humo.json",
            br#"{"material":"materials/humo.json","maxcount":10,"starttime":1,
                 "emitter":[{"name":"sphererandom","rate":50,"distancemax":0}],
                 "initializer":[{"name":"lifetimerandom","min":10,"max":10},
                                {"name":"sizerandom","min":40,"max":40}]}"#,
        ),
        (
            "materials/humo.json",
            br#"{"passes":[{"blending":"additive","textures":["blanco"]}]}"#,
        ),
        (
            "materials/blanco.tex",
            &tex::construir(3, 0, (2, 2), (2, 2), -1, false, &blanco),
        ),
    ]);
    let fuente = Fuente::desde_paquete(Paquete::leer(datos).unwrap(), Path::new("/no-existe"));
    let escena = escena::escena::cargar(&fuente, "scene.json").unwrap();
    assert!(escena.omitido.is_empty(), "{:?}", escena.omitido);
    let mut escena = EscenaGpu::subir(&gpu, escena);
    assert!(escena.animada());
    let lienzo = Lienzo::nuevo(&gpu, [100, 100]);
    escena.pintar(&gpu, &lienzo.vista, [100, 100], Encaje::Estirar, 0.0);
    let rgba = lienzo.leer(&gpu).unwrap();
    let pixel = |x: usize, y: usize| rgba[(y * 100 + x) * 4];
    // Un cuadrado blanco de 40 en el centro; las esquinas siguen negras.
    assert_eq!(pixel(50, 50), 255);
    assert_eq!(pixel(5, 5), 0);
}

#[test]
fn los_efectos_reciben_el_espectro_de_audio() {
    let gpu = match Gpu::nueva() {
        Ok(g) => g,
        Err(e) => {
            eprintln!("se omite: {e}");
            return;
        }
    };
    let negro: Vec<u8> = [0u8, 0, 0, 255].repeat(4);
    let sonido = "\
varying vec2 v_TexCoord;
uniform sampler2D g_Texture0;
uniform float g_AudioSpectrum16Left[16];
void main() {
    gl_FragColor = vec4(g_AudioSpectrum16Left[0], texSample2D(g_Texture0, v_TexCoord).g, 0.0, 1.0);
}
";
    let datos = construir(&[
        (
            "scene.json",
            br#"{"general":{"orthogonalprojection":{"width":10,"height":10}},
                "objects":[{"image":"models/negro.json","origin":"5 5 0","size":"10 10",
                  "effects":[{"file":"effects/sonido/effect.json"}]}]}"#,
        ),
        (
            "models/negro.json",
            br#"{"material":"materials/negro.json"}"#,
        ),
        (
            "materials/negro.json",
            br#"{"passes":[{"blending":"translucent","textures":["negro"]}]}"#,
        ),
        (
            "materials/negro.tex",
            &tex::construir(3, 0, (2, 2), (2, 2), -1, false, &negro),
        ),
        (
            "effects/sonido/effect.json",
            br#"{"passes":[{"material":"materials/effects/sonido.json"}]}"#,
        ),
        (
            "materials/effects/sonido.json",
            br#"{"passes":[{"shader":"effects/sonido"}]}"#,
        ),
        ("shaders/effects/sonido.vert", VERTICE_WE.as_bytes()),
        ("shaders/effects/sonido.frag", sonido.as_bytes()),
        ("shaders/common.h", b"\n"),
    ]);
    let fuente = Fuente::desde_paquete(Paquete::leer(datos).unwrap(), Path::new("/no-existe"));
    let escena = escena::escena::cargar(&fuente, "scene.json").unwrap();
    assert!(escena.avisos.is_empty(), "{:?}", escena.avisos);
    let mut escena = EscenaGpu::subir(&gpu, escena);
    assert!(escena.usa_audio());
    let audio = std::sync::Arc::new(wallux_render::audio::Audio::default());
    audio.espectro.lock().unwrap().izquierda[..4].copy_from_slice(&[1.0; 4]);
    escena.con_audio(audio);
    let lienzo = Lienzo::nuevo(&gpu, [10, 10]);
    escena.pintar(&gpu, &lienzo.vista, [10, 10], Encaje::Estirar, 0.0);
    let rgba = lienzo.leer(&gpu).unwrap();
    assert!(rgba[(5 * 10 + 5) * 4] > 250, "{:?}", &rgba[..4]);
}

#[test]
fn al_reducir_usa_mipmaps_y_no_parpadea() {
    let gpu = match Gpu::nueva() {
        Ok(g) => g,
        Err(e) => {
            eprintln!("se omite: {e}");
            return;
        }
    };
    // Tablero de 1 píxel: reducido 16 veces debe verse gris, no blanco o negro.
    let mut tablero = Vec::with_capacity(128 * 128 * 4);
    for y in 0..128 {
        for x in 0..128 {
            let v = if (x + y) % 2 == 0 { 255 } else { 0 };
            tablero.extend_from_slice(&[v, v, v, 255]);
        }
    }
    let datos = construir(&[
        (
            "scene.json",
            br#"{"general":{"orthogonalprojection":{"width":128,"height":128}},
                "objects":[{"image":"models/t.json","origin":"64 64 0","size":"128 128"}]}"#,
        ),
        ("models/t.json", br#"{"material":"materials/t.json"}"#),
        (
            "materials/t.json",
            br#"{"passes":[{"blending":"translucent","textures":["t"]}]}"#,
        ),
        (
            "materials/t.tex",
            &tex::construir(3, 0, (128, 128), (128, 128), -1, false, &tablero),
        ),
    ]);
    let fuente = Fuente::desde_paquete(Paquete::leer(datos).unwrap(), Path::new("/no-existe"));
    let escena = escena::escena::cargar(&fuente, "scene.json").unwrap();
    let mut escena = EscenaGpu::subir(&gpu, escena);
    let lienzo = Lienzo::nuevo(&gpu, [7, 7]);
    escena.pintar(&gpu, &lienzo.vista, [7, 7], Encaje::Estirar, 0.0);
    let rgba = lienzo.leer(&gpu).unwrap();
    for p in rgba.chunks(4) {
        assert!(p[0].abs_diff(128) < 20, "{p:?}");
    }
}

#[test]
fn sube_las_texturas_dxt_comprimidas() {
    let gpu = match Gpu::nueva() {
        Ok(g) => g,
        Err(e) => {
            eprintln!("se omite: {e}");
            return;
        }
    };
    eprintln!("BC en la GPU: {}", gpu.bc);
    // 8×8 en DXT1: cuatro bloques con los dos colores a rojo puro (RGB565 0xF800).
    let bloques = [0x00u8, 0xF8, 0x00, 0xF8, 0, 0, 0, 0].repeat(4);
    let datos = construir(&[
        (
            "scene.json",
            br#"{"general":{"orthogonalprojection":{"width":8,"height":8}},
                "objects":[{"image":"models/t.json","origin":"4 4 0","size":"8 8"}]}"#,
        ),
        ("models/t.json", br#"{"material":"materials/t.json"}"#),
        (
            "materials/t.json",
            br#"{"passes":[{"blending":"translucent","textures":["t"]}]}"#,
        ),
        (
            "materials/t.tex",
            &tex::construir(3, 7, (8, 8), (8, 8), -1, false, &bloques),
        ),
    ]);
    let fuente = Fuente::desde_paquete(Paquete::leer(datos).unwrap(), Path::new("/no-existe"));
    let escena = escena::escena::cargar(&fuente, "scene.json").unwrap();
    assert!(escena.capas[0].textura.bloques.is_some());
    let mut escena = EscenaGpu::subir(&gpu, escena);
    let lienzo = Lienzo::nuevo(&gpu, [8, 8]);
    escena.pintar(&gpu, &lienzo.vista, [8, 8], Encaje::Estirar, 0.0);
    let rgba = lienzo.leer(&gpu).unwrap();
    for p in rgba.chunks(4) {
        assert!(p[0] > 250 && p[1] < 5 && p[2] < 5, "{p:?}");
    }
}

#[test]
fn el_parallax_mueve_las_capas_contra_el_raton() {
    let gpu = match Gpu::nueva() {
        Ok(g) => g,
        Err(e) => {
            eprintln!("se omite: {e}");
            return;
        }
    };
    let mut e = escena_de_prueba();
    e.parallax = Some(escena::escena::Parallax {
        cantidad: 1.0,
        retardo: 0.0,
        influencia: 1.0,
    });
    e.capas[0].profundidad = [1.0, 1.0];
    let mut escena = EscenaGpu::subir(&gpu, e);
    let raton = std::sync::Arc::new(wallux_render::raton::Raton::nuevo());
    // Pantalla en x=1000 del escritorio; ratón en su borde derecho, a media altura.
    raton.poner(1100.0, 50.0);
    escena.con_raton(std::sync::Arc::clone(&raton), [1000, 0]);
    assert!(escena.usa_raton() && escena.animada());
    let lienzo = Lienzo::nuevo(&gpu, [100, 100]);
    assert!(escena.pintar(&gpu, &lienzo.vista, [100, 100], Encaje::Estirar, 0.1));
    let rgba = lienzo.leer(&gpu).unwrap();
    let rojo = |x: usize| rgba[(75 * 100 + x) * 4];
    // La capa roja (0..50) se corre 5 unidades a la izquierda.
    assert!(rojo(43) > 250 && rojo(47) < 5, "{} {}", rojo(43), rojo(47));
    // Sin moverse el ratón no hace falta otro cuadro.
    assert!(!escena.pintar(&gpu, &lienzo.vista, [100, 100], Encaje::Estirar, 0.2));
}

#[test]
fn pinta_marionetas_movidas_por_sus_huesos() {
    use escena::glam::{Mat4, Vec2, Vec3};
    use escena::marioneta::{Pose, Vertice, construir as construir_mdl};
    let gpu = match Gpu::nueva() {
        Ok(g) => g,
        Err(e) => {
            eprintln!("se omite: {e}");
            return;
        }
    };
    // Cuadrado de 40×40 centrado en el origen del objeto, todo en el hueso 0.
    let vertices = [
        ([-20.0, 20.0], [0.0, 0.0]),
        ([20.0, 20.0], [1.0, 0.0]),
        ([-20.0, -20.0], [0.0, 1.0]),
        ([20.0, -20.0], [1.0, 1.0]),
    ]
    .map(|([x, y], [u, v])| Vertice {
        posicion: Vec3::new(x, y, 0.0),
        uv: Vec2::new(u, v),
        huesos: [0; 4],
        pesos: [1.0, 0.0, 0.0, 0.0],
    });
    let movida = Pose {
        posicion: Vec3::new(20.0, 0.0, 0.0),
        ..Pose::default()
    };
    let mdl = construir_mdl(
        "materials/rojo.json",
        &vertices,
        &[0, 2, 1, 1, 2, 3],
        &[("raiz", -1, Mat4::IDENTITY)],
        &[(1, "ir", 10.0, vec![vec![Pose::default(), movida]])],
    );
    let rojo: Vec<u8> = [255u8, 0, 0, 255].repeat(4);
    let datos = construir(&[
        (
            "scene.json",
            br#"{"general":{"clearcolor":"0 0 0","orthogonalprojection":{"width":100,"height":100}},
                "objects":[{"image":"models/m.json","origin":"50 50 0",
                  "animationlayers":[{"animation":1,"rate":1,"blend":1,"visible":true}]}]}"#,
        ),
        (
            "models/m.json",
            br#"{"material":"materials/rojo.json","puppet":"models/m.mdl"}"#,
        ),
        ("models/m.mdl", &mdl),
        (
            "materials/rojo.json",
            br#"{"passes":[{"blending":"translucent","textures":["rojo"]}]}"#,
        ),
        (
            "materials/rojo.tex",
            &tex::construir(3, 0, (2, 2), (2, 2), -1, false, &rojo),
        ),
    ]);
    let fuente = Fuente::desde_paquete(Paquete::leer(datos).unwrap(), Path::new("/no-existe"));
    let escena = escena::escena::cargar(&fuente, "scene.json").unwrap();
    assert!(
        escena.omitido.is_empty(),
        "{:?} {:?}",
        escena.omitido,
        escena.avisos
    );
    let mut escena = EscenaGpu::subir(&gpu, escena);
    assert!(escena.animada());
    let lienzo = Lienzo::nuevo(&gpu, [100, 100]);
    let rojo_en = |rgba: &[u8], x: usize| rgba[(50 * 100 + x) * 4];
    escena.pintar(&gpu, &lienzo.vista, [100, 100], Encaje::Estirar, 0.0);
    let quieta = lienzo.leer(&gpu).unwrap();
    assert!(rojo_en(&quieta, 35) > 250 && rojo_en(&quieta, 85) < 5);
    // Medio cuadro a 10 fps (la animación es un bucle de un intervalo): el hueso va por la
    // mitad, 10 a la derecha.
    escena.pintar(&gpu, &lienzo.vista, [100, 100], Encaje::Estirar, 0.05);
    let movida = lienzo.leer(&gpu).unwrap();
    assert!(
        rojo_en(&movida, 35) < 5 && rojo_en(&movida, 75) > 250 && rojo_en(&movida, 85) < 5,
        "{} {} {}",
        rojo_en(&movida, 35),
        rojo_en(&movida, 75),
        rojo_en(&movida, 85)
    );
}

#[test]
// Se lee el dmabuf con mmap para comprobar que el cuadro llegó entero.
#[allow(unsafe_code)]
fn exporta_el_cuadro_como_dmabuf() {
    use std::os::fd::AsRawFd as _;
    use wallux_render::dmabuf;
    let gpu = match Gpu::nueva() {
        Ok(g) => g,
        Err(e) => {
            eprintln!("se omite: {e}");
            return;
        }
    };
    if !dmabuf::disponible(&gpu) {
        eprintln!("se omite: la GPU no exporta dmabuf");
        return;
    }
    let mut escena = EscenaGpu::subir(&gpu, escena_de_prueba());
    let lienzo = Lienzo::nuevo(&gpu, [100, 100]);
    escena.pintar(&gpu, &lienzo.vista, [100, 100], Encaje::Estirar, 0.0);
    let imagen = dmabuf::crear(&gpu, [100, 100]).unwrap();
    assert!(imagen.stride >= 400, "{imagen:?}");
    dmabuf::copiar(&gpu, &lienzo.textura, &imagen);
    if imagen.modificador != dmabuf::MODIFICADOR_LINEAL {
        eprintln!("se omite la lectura: la imagen no es lineal");
        return;
    }
    let tam = imagen.tam as usize;
    // SAFETY: se mapea solo para leer el dmabuf recién exportado y se desmapea al terminar.
    let datos = unsafe {
        let p = libc::mmap(
            std::ptr::null_mut(),
            tam,
            libc::PROT_READ,
            libc::MAP_SHARED,
            imagen.fd.as_raw_fd(),
            0,
        );
        if p == libc::MAP_FAILED {
            eprintln!("se omite la lectura: este controlador no deja mapear el dmabuf");
            return;
        }
        let v = std::slice::from_raw_parts(p.cast::<u8>(), tam).to_vec();
        libc::munmap(p, tam);
        v
    };
    let pixel = |x: usize, y: usize| {
        let i = imagen.offset as usize + y * imagen.stride as usize + x * 4;
        [datos[i], datos[i + 1], datos[i + 2]]
    };
    // Mismo resultado que el camino por memoria compartida.
    assert_eq!(pixel(10, 75), [255, 0, 0]);
    assert_eq!(pixel(90, 75), [0, 0, 255]);
}
