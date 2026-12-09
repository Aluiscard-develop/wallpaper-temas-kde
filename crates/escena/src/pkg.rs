//! `scene.pkg`: cabecera `PKGV000N` y una tabla de archivos (nombre, desplazamiento, tamaño); los
//! datos van seguidos tras la tabla y los desplazamientos cuentan desde el final de ella.

use std::collections::BTreeMap;
use std::ops::Range;

use crate::lector::Lector;
use crate::{Error, Resultado};

#[derive(Debug, Clone)]
pub struct Paquete {
    pub version: String,
    datos: Vec<u8>,
    entradas: BTreeMap<String, Range<usize>>,
}

impl Paquete {
    pub fn leer(datos: Vec<u8>) -> Resultado<Self> {
        let mut l = Lector::new(&datos);
        let version = l.cadena_con_longitud()?;
        if !version.starts_with("PKGV") {
            return Err(Error::formato(format!(
                "no es un scene.pkg (cabecera {version:?})"
            )));
        }
        let cuantos = l.u32()?;
        let mut crudas = Vec::new();
        for _ in 0..cuantos {
            let nombre = l.cadena_con_longitud()?;
            let desde = l.u32()? as usize;
            let tam = l.u32()? as usize;
            crudas.push((nombre, desde, tam));
        }
        let base = l.pos();
        let mut entradas = BTreeMap::new();
        for (nombre, desde, tam) in crudas {
            let inicio = base + desde;
            let fin = inicio
                .checked_add(tam)
                .filter(|&f| f <= datos.len())
                .ok_or_else(|| Error::formato(format!("{nombre} se sale del paquete")))?;
            entradas.insert(normalizar(&nombre), inicio..fin);
        }
        Ok(Self {
            version,
            datos,
            entradas,
        })
    }

    pub fn archivo(&self, nombre: &str) -> Option<&[u8]> {
        self.entradas
            .get(&normalizar(nombre))
            .map(|r| &self.datos[r.clone()])
    }

    pub fn nombres(&self) -> impl Iterator<Item = &str> {
        self.entradas.keys().map(String::as_str)
    }
}

/// Las rutas de WE usan `/` y a veces `\`; se comparan sin barra inicial.
pub fn normalizar(nombre: &str) -> String {
    nombre.replace('\\', "/").trim_start_matches('/').to_owned()
}

/// Construye un `scene.pkg` en memoria. Sirve a las pruebas de este crate y de los que lo usan.
pub fn construir(archivos: &[(&str, &[u8])]) -> Vec<u8> {
    fn cadena(salida: &mut Vec<u8>, texto: &str) {
        salida.extend_from_slice(&u32::try_from(texto.len()).unwrap_or(0).to_le_bytes());
        salida.extend_from_slice(texto.as_bytes());
    }
    let mut salida = Vec::new();
    cadena(&mut salida, "PKGV0001");
    salida.extend_from_slice(&u32::try_from(archivos.len()).unwrap_or(0).to_le_bytes());
    let mut desde = 0u32;
    for (nombre, datos) in archivos {
        cadena(&mut salida, nombre);
        let tam = u32::try_from(datos.len()).unwrap_or(0);
        salida.extend_from_slice(&desde.to_le_bytes());
        salida.extend_from_slice(&tam.to_le_bytes());
        desde += tam;
    }
    for (_, datos) in archivos {
        salida.extend_from_slice(datos);
    }
    salida
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn lee_los_archivos_de_un_paquete() {
        let datos = construir(&[("scene.json", b"{}"), ("materials/a.tex", b"xyz")]);
        let p = Paquete::leer(datos).unwrap();
        assert_eq!(p.version, "PKGV0001");
        assert_eq!(p.archivo("scene.json"), Some(&b"{}"[..]));
        assert_eq!(p.archivo("materials\\a.tex"), Some(&b"xyz"[..]));
        assert_eq!(p.archivo("/materials/a.tex"), Some(&b"xyz"[..]));
        assert_eq!(p.nombres().count(), 2);
    }

    #[test]
    fn rechaza_lo_que_no_es_un_paquete_o_esta_cortado() {
        assert!(Paquete::leer(b"\x04\0\0\0ABCD\0\0\0\0".to_vec()).is_err());
        let mut datos = construir(&[("a", b"0123456789")]);
        datos.truncate(datos.len() - 3);
        assert!(Paquete::leer(datos).is_err());
        assert!(Paquete::leer(Vec::new()).is_err());
    }
}
