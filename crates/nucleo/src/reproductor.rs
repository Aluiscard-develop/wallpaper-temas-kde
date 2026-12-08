//! Orden de reproducción de una playlist. Lógica pura con el azar inyectado.
//!
//! En aleatorio se usa una «bolsa»: salen todos los fondos antes de repetir ninguno, y el primero
//! de una bolsa nueva nunca es el que está puesto.

use serde::{Deserialize, Serialize};

use crate::we::Orden;

pub const LIMITE_HISTORIAL: usize = 50;

/// Fuente de azar. En producción, [`Xorshift`]; en las pruebas, una semilla fija.
pub trait Azar {
    /// Un número en `0..n` (`n > 0`).
    fn indice(&mut self, n: usize) -> usize;
}

/// Generador pequeño y suficiente para barajar fondos (no criptográfico).
#[derive(Debug, Clone)]
pub struct Xorshift(u64);

impl Xorshift {
    pub fn nuevo(semilla: u64) -> Self {
        Self(semilla.max(1))
    }
}

impl Azar for Xorshift {
    fn indice(&mut self, n: usize) -> usize {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        // n cabe en u64 y el resto en usize porque es menor que n.
        usize::try_from(x % n as u64).unwrap_or(0)
    }
}

/// Lo que se guarda en disco para retomar tras reiniciar.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Posicion {
    pub actual: Option<String>,
    pub historial: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct Reproductor {
    ids: Vec<String>,
    orden: Orden,
    bolsa: Vec<String>,
    posicion: Posicion,
}

impl Reproductor {
    /// `None` si no hay fondos que reproducir.
    pub fn nuevo(ids: &[String], orden: Orden, posicion: Posicion) -> Option<Self> {
        let mut unicos: Vec<String> = Vec::with_capacity(ids.len());
        for id in ids {
            if !unicos.contains(id) {
                unicos.push(id.clone());
            }
        }
        if unicos.is_empty() {
            return None;
        }
        let actual = posicion.actual.filter(|a| unicos.contains(a));
        let historial = posicion
            .historial
            .into_iter()
            .filter(|h| unicos.contains(h))
            .collect();
        Some(Self {
            ids: unicos,
            orden,
            bolsa: Vec::new(),
            posicion: Posicion { actual, historial },
        })
    }

    pub fn ids(&self) -> &[String] {
        &self.ids
    }

    pub fn actual(&self) -> Option<&str> {
        self.posicion.actual.as_deref()
    }

    pub fn posicion(&self) -> &Posicion {
        &self.posicion
    }

    /// Lugar (desde 1) del fondo actual en la playlist.
    pub fn lugar(&self) -> Option<usize> {
        let actual = self.actual()?;
        self.ids.iter().position(|i| i == actual).map(|i| i + 1)
    }

    fn indice_actual(&self) -> Option<usize> {
        let actual = self.actual()?;
        self.ids.iter().position(|i| i == actual)
    }

    pub fn siguiente(&mut self, azar: &mut dyn Azar) -> String {
        let nuevo = match self.orden {
            Orden::Secuencial => {
                let i = self.indice_actual().map_or(0, |i| (i + 1) % self.ids.len());
                self.ids[i].clone()
            }
            Orden::Aleatorio => {
                if self.bolsa.is_empty() {
                    self.llenar_bolsa(azar);
                }
                self.bolsa.pop().unwrap_or_else(|| self.ids[0].clone())
            }
        };
        self.ir(nuevo)
    }

    pub fn anterior(&mut self, azar: &mut dyn Azar) -> String {
        if let Some(previo) = self.posicion.historial.pop() {
            self.bolsa.retain(|i| *i != previo);
            self.posicion.actual = Some(previo.clone());
            return previo;
        }
        if self.orden == Orden::Secuencial
            && let Some(i) = self.indice_actual()
        {
            let previo = self.ids[(i + self.ids.len() - 1) % self.ids.len()].clone();
            self.posicion.actual = Some(previo.clone());
            return previo;
        }
        self.siguiente(azar)
    }

    /// Salta a un fondo de la playlist. `false` si no está en ella.
    pub fn ir_a(&mut self, id: &str) -> bool {
        if !self.ids.iter().any(|i| i == id) {
            return false;
        }
        self.ir(id.to_owned());
        true
    }

    /// El fondo cambió fuera del rotador: se sigue desde ahí sin repetirlo pronto.
    pub fn marcar_externo(&mut self, id: &str) {
        if self.actual() != Some(id) && self.ids.iter().any(|i| i == id) {
            self.ir(id.to_owned());
        }
    }

    fn llenar_bolsa(&mut self, azar: &mut dyn Azar) {
        let actual = self.actual();
        let mut bolsa: Vec<String> = self
            .ids
            .iter()
            .filter(|i| Some(i.as_str()) != actual)
            .cloned()
            .collect();
        if bolsa.is_empty() {
            bolsa.clone_from(&self.ids);
        }
        for i in (1..bolsa.len()).rev() {
            let j = azar.indice(i + 1);
            bolsa.swap(i, j);
        }
        self.bolsa = bolsa;
    }

    fn ir(&mut self, nuevo: String) -> String {
        if let Some(actual) = self.posicion.actual.take()
            && actual != nuevo
        {
            self.posicion.historial.push(actual);
            let sobra = self
                .posicion
                .historial
                .len()
                .saturating_sub(LIMITE_HISTORIAL);
            self.posicion.historial.drain(..sobra);
        }
        self.bolsa.retain(|i| *i != nuevo);
        self.posicion.actual = Some(nuevo.clone());
        nuevo
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use proptest::prelude::*;
    use std::collections::HashSet;

    fn ids(n: usize) -> Vec<String> {
        (1..=n).map(|i| i.to_string()).collect()
    }

    #[test]
    fn secuencial_da_la_vuelta_y_retrocede() {
        let mut r = Reproductor::nuevo(&ids(3), Orden::Secuencial, Posicion::default()).unwrap();
        let mut azar = Xorshift::nuevo(1);
        let vistos: Vec<String> = (0..4).map(|_| r.siguiente(&mut azar)).collect();
        assert_eq!(vistos, ["1", "2", "3", "1"]);
        assert_eq!(r.anterior(&mut azar), "3");
        assert_eq!(r.lugar(), Some(3));
    }

    #[test]
    fn anterior_sin_historial_en_secuencial_va_al_previo() {
        let posicion = Posicion {
            actual: Some("1".into()),
            historial: vec![],
        };
        let mut r = Reproductor::nuevo(&ids(3), Orden::Secuencial, posicion).unwrap();
        assert_eq!(r.anterior(&mut Xorshift::nuevo(1)), "3");
    }

    #[test]
    fn retoma_posicion_y_descarta_lo_que_ya_no_esta() {
        let posicion = Posicion {
            actual: Some("9".into()),
            historial: vec!["2".into(), "8".into()],
        };
        let r = Reproductor::nuevo(&ids(3), Orden::Aleatorio, posicion).unwrap();
        assert_eq!(r.actual(), None);
        assert_eq!(r.posicion().historial, ["2"]);
        assert!(Reproductor::nuevo(&[], Orden::Aleatorio, Posicion::default()).is_none());
    }

    #[test]
    fn ir_a_y_externo() {
        let mut r = Reproductor::nuevo(&ids(3), Orden::Aleatorio, Posicion::default()).unwrap();
        assert!(r.ir_a("2"));
        assert!(!r.ir_a("7"));
        r.marcar_externo("3");
        assert_eq!(r.actual(), Some("3"));
        assert_eq!(r.anterior(&mut Xorshift::nuevo(5)), "2");
    }

    proptest! {
        #[test]
        fn aleatorio_no_repite_hasta_agotar_la_bolsa(n in 2usize..30, semilla in any::<u64>()) {
            let lista = ids(n);
            let mut r = Reproductor::nuevo(&lista, Orden::Aleatorio, Posicion::default()).unwrap();
            let mut azar = Xorshift::nuevo(semilla);
            let primera: Vec<String> = (0..n).map(|_| r.siguiente(&mut azar)).collect();
            prop_assert_eq!(primera.iter().collect::<HashSet<_>>().len(), n);
            let ultimo = primera.last().cloned();
            let siguiente = r.siguiente(&mut azar);
            prop_assert_ne!(Some(siguiente), ultimo);
        }

        #[test]
        fn historial_limitado(pasos in 0usize..200) {
            let mut r = Reproductor::nuevo(&ids(5), Orden::Secuencial, Posicion::default()).unwrap();
            let mut azar = Xorshift::nuevo(3);
            for _ in 0..pasos { r.siguiente(&mut azar); }
            prop_assert!(r.posicion().historial.len() <= LIMITE_HISTORIAL);
        }
    }
}
