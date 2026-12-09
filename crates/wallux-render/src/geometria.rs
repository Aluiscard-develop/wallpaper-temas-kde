//! Cuentas de colocación: de coordenadas de escena (origen abajo a la izquierda, `y` arriba) a
//! espacio de recorte de Vulkan/wgpu, con el encaje elegido para la pantalla. Sin GPU, se prueba.

use escena::escena::Capa;
use nucleo::estado::Encaje;

/// Rectángulo visible de la escena: centro y semiancho/semialto en unidades de escena.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Vista {
    pub centro: [f32; 2],
    pub medio: [f32; 2],
}

impl Vista {
    /// Qué parte de una escena `ancho×alto` se ve en una salida `salida` con `encaje`.
    /// `Ajustar` deja bandas (se ve más que la escena), `Recortar` corta lo que sobra.
    pub fn nueva(escena: [f32; 2], salida: [u32; 2], encaje: Encaje) -> Self {
        #[allow(clippy::cast_precision_loss)] // resoluciones de pantalla
        let salida = [salida[0].max(1) as f32, salida[1].max(1) as f32];
        let [w, h] = escena;
        let centro = [w / 2.0, h / 2.0];
        let medio = match encaje {
            Encaje::Estirar => [w / 2.0, h / 2.0],
            Encaje::Recortar | Encaje::Ajustar => {
                let sx = salida[0] / w;
                let sy = salida[1] / h;
                let s = if encaje == Encaje::Recortar {
                    sx.max(sy)
                } else {
                    sx.min(sy)
                };
                [salida[0] / s / 2.0, salida[1] / s / 2.0]
            }
        };
        Self { centro, medio }
    }

    pub fn a_recorte(&self, p: [f32; 2]) -> [f32; 2] {
        [
            (p[0] - self.centro[0]) / self.medio[0],
            (p[1] - self.centro[1]) / self.medio[1],
        ]
    }
}

/// Las cuatro esquinas de una capa: `[x, y, u, v]` en recorte y UV, en el orden del shader
/// (arriba-izq, arriba-der, abajo-izq, abajo-der). `uv` es el rectángulo de textura
/// `[u0, v0, u1, v1]` que toca (cambia con los fotogramas de un GIF).
pub fn esquinas(capa: &Capa, vista: &Vista, uv: [f32; 4]) -> [[f32; 4]; 4] {
    let [u0, v0, u1, v1] = uv;
    let medio = [
        capa.tam[0] * capa.escala[0] / 2.0,
        capa.tam[1] * capa.escala[1] / 2.0,
    ];
    let (seno, coseno) = capa.angulo.sin_cos();
    let local = [
        ([-medio[0], medio[1]], [u0, v0]),
        ([medio[0], medio[1]], [u1, v0]),
        ([-medio[0], -medio[1]], [u0, v1]),
        ([medio[0], -medio[1]], [u1, v1]),
    ];
    local.map(|([x, y], [u, v])| {
        let p = [
            capa.centro[0] + x * coseno - y * seno,
            capa.centro[1] + x * seno + y * coseno,
        ];
        let [cx, cy] = vista.a_recorte(p);
        [cx, cy, u, v]
    })
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use escena::escena::Mezcla;
    use escena::tex::{Formato, Textura};
    use std::sync::Arc;

    fn cerca(a: [f32; 2], b: [f32; 2]) -> bool {
        (a[0] - b[0]).abs() < 1e-4 && (a[1] - b[1]).abs() < 1e-4
    }

    #[test]
    fn la_vista_encaja_como_el_plugin() {
        // Escena 16:9 en una pantalla vertical 9:16.
        let recortar = Vista::nueva([1920.0, 1080.0], [1080, 1920], Encaje::Recortar);
        assert!(cerca(recortar.medio, [303.75, 540.0]));
        let ajustar = Vista::nueva([1920.0, 1080.0], [1080, 1920], Encaje::Ajustar);
        assert!(cerca(ajustar.medio, [960.0, 1706.6666]));
        let estirar = Vista::nueva([1920.0, 1080.0], [1080, 1920], Encaje::Estirar);
        assert!(cerca(estirar.medio, [960.0, 540.0]));
        assert!(cerca(estirar.a_recorte([0.0, 0.0]), [-1.0, -1.0]));
        assert!(cerca(estirar.a_recorte([1920.0, 1080.0]), [1.0, 1.0]));
    }

    #[test]
    fn una_capa_a_pantalla_completa_cubre_el_recorte() {
        let textura = Arc::new(Textura {
            formato: Formato::Rgba8888,
            banderas: 0,
            ancho: 4,
            alto: 4,
            ancho_imagen: 2,
            alto_imagen: 4,
            rgba: vec![0; 64],
            otras_imagenes: Vec::new(),
            bloques: None,
            fotogramas: Vec::new(),
        });
        let mut capa = Capa {
            nombre: String::new(),
            textura,
            centro: [960.0, 540.0],
            tam: [1920.0, 1080.0],
            escala: [1.0, 1.0],
            angulo: 0.0,
            color: [1.0; 3],
            alfa: 1.0,
            mezcla: Mezcla::Alfa,
            efectos: Vec::new(),
            visible: true,
            guiones: Vec::new(),
            texto: None,
            profundidad: [0.0, 0.0],
            marioneta: None,
            animaciones: Vec::new(),
        };
        let vista = Vista::nueva([1920.0, 1080.0], [1920, 1080], Encaje::Recortar);
        let e = esquinas(&capa, &vista, [0.0, 0.0, 0.5, 1.0]);
        assert!(cerca([e[0][0], e[0][1]], [-1.0, 1.0]));
        assert!(cerca([e[3][0], e[3][1]], [1.0, -1.0]));
        // La imagen ocupa media textura en ancho.
        assert!(cerca([e[3][2], e[3][3]], [0.5, 1.0]));

        // Girada 90°: la esquina de arriba a la izquierda pasa abajo a la izquierda.
        capa.tam = [1080.0, 1080.0];
        capa.angulo = std::f32::consts::FRAC_PI_2;
        let e = esquinas(&capa, &vista, [0.0, 0.0, 0.5, 1.0]);
        assert!(cerca([e[0][0], e[0][1]], [-0.5625, -1.0]));
    }
}
