//! Lectura de enteros little-endian y cadenas de los formatos binarios de WE.

use crate::{Error, Resultado};

pub(crate) struct Lector<'a> {
    datos: &'a [u8],
    pos: usize,
}

impl<'a> Lector<'a> {
    pub fn new(datos: &'a [u8]) -> Self {
        Self { datos, pos: 0 }
    }

    pub fn pos(&self) -> usize {
        self.pos
    }

    pub fn bytes(&mut self, n: usize) -> Resultado<&'a [u8]> {
        let fin = self
            .pos
            .checked_add(n)
            .filter(|&f| f <= self.datos.len())
            .ok_or_else(|| {
                Error::formato(format!(
                    "se acaba en el byte {} (faltan {n} bytes)",
                    self.pos
                ))
            })?;
        let trozo = &self.datos[self.pos..fin];
        self.pos = fin;
        Ok(trozo)
    }

    pub fn u8(&mut self) -> Resultado<u8> {
        Ok(self.bytes(1)?[0])
    }

    /// Vuelve a una posición ya leída (para probar una lectura y deshacerla).
    pub fn volver(&mut self, pos: usize) {
        self.pos = pos.min(self.datos.len());
    }

    /// Lo que queda por leer.
    pub fn quedan(&self) -> usize {
        self.datos.len() - self.pos
    }

    /// Salta hasta `n` bytes (menos si se acaba).
    pub fn saltar(&mut self, n: usize) {
        self.pos = self.pos.saturating_add(n).min(self.datos.len());
    }

    /// Cadena terminada en cero de cualquier largo (hasta 1 MB), como las de los `.mdl`.
    pub fn cadena_larga(&mut self) -> Resultado<String> {
        let resto = &self.datos[self.pos..];
        let fin = resto
            .iter()
            .take(1 << 20)
            .position(|&b| b == 0)
            .ok_or_else(|| Error::formato("cadena sin terminar"))?;
        let texto = String::from_utf8_lossy(&resto[..fin]).into_owned();
        self.pos += fin + 1;
        Ok(texto)
    }

    pub fn u32(&mut self) -> Resultado<u32> {
        let b = self.bytes(4)?;
        Ok(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }

    pub fn i32(&mut self) -> Resultado<i32> {
        let b = self.bytes(4)?;
        Ok(i32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }

    pub fn f32(&mut self) -> Resultado<f32> {
        let b = self.bytes(4)?;
        Ok(f32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }

    /// Un tamaño: entero de 32 bits que no puede ser negativo.
    pub fn tam(&mut self) -> Resultado<usize> {
        let n = self.i32()?;
        usize::try_from(n).map_err(|_| Error::formato(format!("tamaño negativo: {n}")))
    }

    /// Cadena precedida de su longitud (`u32`), como en `scene.pkg`.
    pub fn cadena_con_longitud(&mut self) -> Resultado<String> {
        let n = self.u32()? as usize;
        if n > 4096 {
            return Err(Error::formato(format!("cadena demasiado larga: {n}")));
        }
        Ok(String::from_utf8_lossy(self.bytes(n)?).into_owned())
    }

    /// Cadena terminada en cero, como las etiquetas `TEXV0005` de los `.tex`.
    pub fn cadena_terminada(&mut self) -> Resultado<String> {
        let resto = &self.datos[self.pos..];
        let fin = resto
            .iter()
            .take(64)
            .position(|&b| b == 0)
            .ok_or_else(|| Error::formato("etiqueta sin terminar"))?;
        let texto = String::from_utf8_lossy(&resto[..fin]).into_owned();
        self.pos += fin + 1;
        Ok(texto)
    }
}
