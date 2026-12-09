//! Posición del ratón para el parallax y los efectos que siguen al cursor.
//!
//! Plasma no le pasa el cursor al fondo, así que un script de KWin (`empaquetado/kwin/wallux-raton`)
//! llama a `Cursor("x y")` en el servicio de D-Bus de `wallux-render` con la posición global en
//! píxeles lógicos. Aquí se guarda; cada pantalla la convierte a sus coordenadas.

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

/// Nombre en el bus de sesión e interfaz.
pub const SERVICIO: &str = "com.github.aluiscard.WalluxRender";

/// Última posición global del cursor.
#[derive(Debug, Default)]
pub struct Raton {
    /// `x` e `y` como `f32` empaquetados; `u64::MAX` = aún no se sabe.
    xy: AtomicU64,
}

impl Raton {
    pub fn nuevo() -> Self {
        Self {
            xy: AtomicU64::new(u64::MAX),
        }
    }

    pub fn poner(&self, x: f32, y: f32) {
        let valor = (u64::from(x.to_bits()) << 32) | u64::from(y.to_bits());
        self.xy.store(valor, Ordering::Relaxed);
    }

    /// Posición global, si el script de KWin ya mandó alguna.
    pub fn leer(&self) -> Option<[f32; 2]> {
        let v = self.xy.load(Ordering::Relaxed);
        #[allow(clippy::cast_possible_truncation)] // se desempaquetan los 32 bits de cada uno
        (v != u64::MAX).then(|| [f32::from_bits((v >> 32) as u32), f32::from_bits(v as u32)])
    }

    /// Posición dentro de una pantalla en `origen` de tamaño `tam`, de 0 a 1 (y hacia abajo).
    /// `None` si no se sabe o el cursor está en otra pantalla.
    pub fn en_pantalla(&self, origen: [i32; 2], tam: [u32; 2]) -> Option<[f32; 2]> {
        let [x, y] = self.leer()?;
        #[allow(clippy::cast_precision_loss)] // coordenadas de pantalla
        let (u, v) = (
            (x - origen[0] as f32) / tam[0].max(1) as f32,
            (y - origen[1] as f32) / tam[1].max(1) as f32,
        );
        ((0.0..=1.0).contains(&u) && (0.0..=1.0).contains(&v)).then_some([u, v])
    }
}

struct Servicio(Arc<Raton>);

#[zbus::interface(name = "com.github.aluiscard.WalluxRender")]
impl Servicio {
    /// `"x y"` en píxeles lógicos del escritorio global (texto: los números de los scripts de
    /// KWin no siempre llegan con el mismo tipo de D-Bus).
    fn cursor(&self, posicion: &str) {
        let mut partes = posicion
            .split_whitespace()
            .filter_map(|t| t.parse::<f32>().ok());
        if let (Some(x), Some(y)) = (partes.next(), partes.next()) {
            self.0.poner(x, y);
        }
    }
}

/// Publica el servicio en el bus de sesión. Mientras viva la conexión, atiende llamadas.
pub fn publicar(raton: Arc<Raton>) -> zbus::Result<zbus::Connection> {
    zbus::block_on(async {
        zbus::connection::Builder::session()
            .name(SERVICIO)
            .serve_at("/", Servicio(raton))
            .build()
            .await
    })
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn situa_el_cursor_en_cada_pantalla() {
        let r = Raton::nuevo();
        assert_eq!(r.leer(), None);
        r.poner(2400.0, 540.0);
        assert_eq!(r.leer(), Some([2400.0, 540.0]));
        assert_eq!(r.en_pantalla([0, 0], [1920, 1080]), None);
        assert_eq!(r.en_pantalla([1920, 0], [960, 1080]), Some([0.5, 0.5]));
    }
}
