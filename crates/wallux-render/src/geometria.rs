//! Cuentas de colocación: de coordenadas de escena (origen abajo a la izquierda, `y` arriba) a
//! espacio de recorte de Vulkan/wgpu, con el encaje elegido para la pantalla. Sin GPU, se prueba.

use escena::escena::Colocacion;
use nucleo::estado::Encaje;

/// Sitio de una pantalla en un fondo extendido por varias.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Trozo {
    /// Esquina de arriba a la izquierda de la pantalla dentro del total.
    pub desfase: [u32; 2],
    /// Lo que ocupan todas las pantallas juntas.
    pub total: [u32; 2],
}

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

    /// Solo la parte que toca a una pantalla `tam` en `desfase` (hacia abajo) de un total.
    #[must_use]
    pub fn trozo(&self, trozo: Trozo, tam: [u32; 2]) -> Self {
        #[allow(clippy::cast_precision_loss)] // resoluciones de pantalla
        let [total, desfase, tam] = [trozo.total, trozo.desfase, tam].map(|p| p.map(|v| v as f32));
        let parte = |i: usize| tam[i] / total[i].max(1.0);
        // Centro de la pantalla dentro del total, de −1 a 1.
        let sitio = |i: usize| (desfase[i] * 2.0 + tam[i]) / total[i].max(1.0) - 1.0;
        Self {
            centro: [
                self.centro[0] + sitio(0) * self.medio[0],
                self.centro[1] - sitio(1) * self.medio[1],
            ],
            medio: [self.medio[0] * parte(0), self.medio[1] * parte(1)],
        }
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
pub fn esquinas(tam: [f32; 2], sitio: &Colocacion, vista: &Vista, uv: [f32; 4]) -> [[f32; 4]; 4] {
    let [u0, v0, u1, v1] = uv;
    let medio = [
        tam[0] * sitio.escala[0] / 2.0,
        tam[1] * sitio.escala[1] / 2.0,
    ];
    let (seno, coseno) = sitio.angulo.sin_cos();
    let local = [
        ([-medio[0], medio[1]], [u0, v0]),
        ([medio[0], medio[1]], [u1, v0]),
        ([-medio[0], -medio[1]], [u0, v1]),
        ([medio[0], -medio[1]], [u1, v1]),
    ];
    local.map(|([x, y], [u, v])| {
        let p = [
            sitio.centro[0] + x * coseno - y * seno,
            sitio.centro[1] + x * seno + y * coseno,
        ];
        let [cx, cy] = vista.a_recorte(p);
        [cx, cy, u, v]
    })
}

#[cfg(test)]
mod pruebas {
    use super::*;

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
    fn dos_pantallas_se_reparten_la_escena_sin_hueco() {
        // Vertical a la izquierda, horizontal a la derecha y más abajo.
        let total = [3000, 1920];
        let entera = Vista::nueva([3000.0, 1920.0], total, Encaje::Recortar);
        let pieza = |desfase, tam| entera.trozo(Trozo { desfase, total }, tam);
        let vertical = pieza([0, 0], [1080, 1920]);
        assert!(cerca(vertical.centro, [540.0, 960.0]));
        assert!(cerca(vertical.medio, [540.0, 960.0]));
        let horizontal = pieza([1080, 513], [1920, 1080]);
        assert!(cerca(horizontal.centro, [2040.0, 1920.0 - 513.0 - 540.0]));
        assert!(cerca(horizontal.medio, [960.0, 540.0]));
    }

    #[test]
    fn una_capa_a_pantalla_completa_cubre_el_recorte() {
        let mut sitio = Colocacion {
            centro: [960.0, 540.0],
            escala: [1.0, 1.0],
            angulo: 0.0,
            visible: true,
            profundidad: [0.0, 0.0],
        };
        let vista = Vista::nueva([1920.0, 1080.0], [1920, 1080], Encaje::Recortar);
        let e = esquinas([1920.0, 1080.0], &sitio, &vista, [0.0, 0.0, 0.5, 1.0]);
        assert!(cerca([e[0][0], e[0][1]], [-1.0, 1.0]));
        assert!(cerca([e[3][0], e[3][1]], [1.0, -1.0]));
        // La imagen ocupa media textura en ancho.
        assert!(cerca([e[3][2], e[3][3]], [0.5, 1.0]));

        // Girada 90°: la esquina de arriba a la izquierda pasa abajo a la izquierda.
        sitio.angulo = std::f32::consts::FRAC_PI_2;
        let e = esquinas([1080.0, 1080.0], &sitio, &vista, [0.0, 0.0, 0.5, 1.0]);
        assert!(cerca([e[0][0], e[0][1]], [-0.5625, -1.0]));
    }
}
