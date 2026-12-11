//! Texturas `.tex` de Wallpaper Engine.
//!
//! ```text
//! "TEXV0005\0" "TEXI0001\0"
//! formato i32 · banderas i32 · ancho/alto de textura i32 · ancho/alto de imagen i32 · u32
//! "TEXB000N\0" · imágenes i32 · [N≥3: formato `FreeImage` i32] · [N=4: es MP4 i32]
//! por imagen: mipmaps i32; por mipmap: ancho i32 · alto i32 ·
//!   [N≥2: lz4 i32 · tamaño descomprimido i32] · tamaño i32 · datos
//! ```
//!
//! La textura puede ser mayor que la imagen (relleno hasta potencia de dos): la imagen ocupa la
//! esquina superior izquierda. Si el formato de `FreeImage` no es −1, cada mipmap es un archivo de imagen
//! (PNG, JPEG…) en vez de píxeles crudos.

use crate::lector::Lector;
use crate::{Error, Resultado};

/// Formato de los píxeles crudos.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Formato {
    #[default]
    Rgba8888,
    Dxt5,
    Dxt3,
    Dxt1,
    Rg88,
    R8,
}

impl Formato {
    fn desde_codigo(codigo: i32) -> Resultado<Self> {
        Ok(match codigo {
            0 => Self::Rgba8888,
            4 => Self::Dxt5,
            6 => Self::Dxt3,
            7 => Self::Dxt1,
            8 => Self::Rg88,
            9 => Self::R8,
            otro => return Err(Error::formato(format!("formato de textura {otro}"))),
        })
    }
}

pub mod banderas {
    /// Muestreo sin interpolar (pixel art).
    pub const SIN_INTERPOLAR: u32 = 1;
    /// Coordenadas fijadas al borde en vez de repetir.
    pub const SUJETAR_UV: u32 = 2;
    /// Hoja de fotogramas de un GIF (`TEXS`).
    pub const GIF: u32 = 4;
    /// Los datos son un vídeo MP4 en vez de píxeles.
    pub const VIDEO: u32 = 32;
}

/// Textura decodificada a RGBA8 (solo el mipmap 0 de la primera imagen).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Textura {
    pub formato: Formato,
    pub banderas: u32,
    pub ancho: u32,
    pub alto: u32,
    pub ancho_imagen: u32,
    pub alto_imagen: u32,
    pub rgba: Vec<u8>,
    /// Imágenes 2.ª en adelante (hojas de fotogramas de un GIF largo) con su tamaño, que puede
    /// no ser el de la primera.
    pub otras_imagenes: Vec<([u32; 2], Vec<u8>)>,
    /// Fotogramas de un GIF; vacío si la textura es fija.
    pub fotogramas: Vec<Fotograma>,
    /// Bloques BC tal como vienen en el archivo (DXT1/3/5 crudo, una sola imagen), para subirlos
    /// comprimidos a la GPU sin pasar por RGBA. `None` si el formato no es de bloques.
    pub bloques: Option<Bloques>,
    /// Vídeo MP4 (la imagen fija queda en negro hasta que se decodifica).
    pub video: Option<std::sync::Arc<Vec<u8>>>,
}

/// Mipmaps comprimidos por bloques de 4×4 tal como están en el archivo.
#[derive(Debug, Clone, PartialEq)]
pub struct Bloques {
    pub formato: Formato,
    /// `(tamaño, datos)` de cada mipmap, del mayor al menor.
    pub mips: Vec<([u32; 2], Vec<u8>)>,
}

impl Formato {
    /// Bytes por bloque 4×4 si el formato es comprimido.
    #[must_use]
    pub fn bytes_por_bloque(self) -> Option<usize> {
        match self {
            Self::Dxt1 => Some(8),
            Self::Dxt3 | Self::Dxt5 => Some(16),
            _ => None,
        }
    }
}

/// Un fotograma de una textura animada.
#[derive(Debug, Clone, PartialEq)]
pub struct Fotograma {
    /// Índice de la imagen (0 = `rgba`, 1 = `otras_imagenes[0]`…).
    pub imagen: usize,
    /// Segundos.
    pub duracion: f32,
    /// Rectángulo en UV: `[u0, v0, u1, v1]`.
    pub uv: [f32; 4],
    pub tam: [u32; 2],
}

impl Textura {
    pub fn sin_interpolar(&self) -> bool {
        self.banderas & banderas::SIN_INTERPOLAR != 0
    }

    pub fn sujetar_uv(&self) -> bool {
        self.banderas & banderas::SUJETAR_UV != 0
    }

    pub fn animada(&self) -> bool {
        self.fotogramas.len() > 1
    }

    /// Fotograma que toca en el segundo `t` (en bucle).
    pub fn fotograma(&self, t: f32) -> Option<&Fotograma> {
        let total: f32 = self.fotogramas.iter().map(|f| f.duracion).sum();
        if total <= 0.0 {
            return self.fotogramas.first();
        }
        let mut resto = t.rem_euclid(total);
        for f in &self.fotogramas {
            if resto < f.duracion {
                return Some(f);
            }
            resto -= f.duracion;
        }
        self.fotogramas.last()
    }

    /// Imagen y rectángulo UV para el segundo `t`.
    pub fn uv_en(&self, t: f32) -> (usize, [f32; 4]) {
        if let Some(f) = self.fotograma(t) {
            (f.imagen, f.uv)
        } else {
            let [u, v] = self.escala_uv();
            (0, [0.0, 0.0, u, v])
        }
    }

    /// La misma textura sin sus píxeles, para cuando ya están en la GPU.
    #[must_use]
    pub fn sin_pixeles(&self) -> Self {
        Self {
            formato: self.formato,
            banderas: self.banderas,
            ancho: self.ancho,
            alto: self.alto,
            ancho_imagen: self.ancho_imagen,
            alto_imagen: self.alto_imagen,
            rgba: Vec::new(),
            otras_imagenes: Vec::new(),
            fotogramas: self.fotogramas.clone(),
            bloques: None,
            video: self.video.as_ref().map(|_| std::sync::Arc::default()),
        }
    }

    /// Parte de la textura que ocupa la imagen, en coordenadas UV.
    pub fn escala_uv(&self) -> [f32; 2] {
        #[allow(clippy::cast_precision_loss)] // tamaños de textura, muy por debajo de 2^24
        [
            self.ancho_imagen as f32 / self.ancho.max(1) as f32,
            self.alto_imagen as f32 / self.alto.max(1) as f32,
        ]
    }
}

fn etiqueta(l: &mut Lector, prefijo: &str) -> Resultado<u32> {
    let texto = l.cadena_terminada()?;
    texto
        .strip_prefix(prefijo)
        .and_then(|n| n.parse().ok())
        .ok_or_else(|| Error::formato(format!("se esperaba {prefijo}…, hay {texto:?}")))
}

/// Lo más que puede ocupar un bloque LZ4 descomprimido. Un RGBA de 16384×16384 son 1 GiB; un
/// archivo que pide más viene roto (o hecho a mala fe) y no se le reserva memoria.
const LIMITE_DESCOMPRIMIDO: usize = 1 << 30;

/// Descomprime un bloque LZ4 sin fiarse del tamaño que declara el archivo: LZ4 no pasa de ~255
/// veces lo comprimido, así que un tamaño mayor es falso y reservarlo podría agotar la memoria.
fn descomprimir(crudo: &[u8], tam: usize) -> Resultado<Vec<u8>> {
    let posible = crudo.len().saturating_mul(255).saturating_add(64);
    if tam > LIMITE_DESCOMPRIMIDO || tam > posible {
        return Err(Error::formato(format!(
            "LZ4: dice que ocupa {tam} bytes con solo {} comprimidos",
            crudo.len()
        )));
    }
    lz4_flex::block::decompress(crudo, tam).map_err(|e| Error::formato(format!("LZ4: {e}")))
}

fn dimension(n: i32) -> Resultado<u32> {
    u32::try_from(n)
        .ok()
        .filter(|&d| (1..=16384).contains(&d))
        .ok_or_else(|| Error::formato(format!("dimensión no válida: {n}")))
}

pub fn leer(datos: &[u8]) -> Resultado<Textura> {
    let mut l = Lector::new(datos);
    etiqueta(&mut l, "TEXV")?;
    etiqueta(&mut l, "TEXI")?;
    let formato = Formato::desde_codigo(l.i32()?)?;
    #[allow(clippy::cast_sign_loss)] // es un campo de bits
    let banderas = l.i32()? as u32;
    let ancho = dimension(l.i32()?)?;
    let alto = dimension(l.i32()?)?;
    let ancho_imagen = dimension(l.i32()?)?.min(ancho);
    let alto_imagen = dimension(l.i32()?)?.min(alto);
    l.u32()?;
    let version = etiqueta(&mut l, "TEXB")?;
    if !(1..=4).contains(&version) {
        return Err(Error::formato(format!("TEXB{version:04}")));
    }
    let imagenes = l.tam()?;
    let formato_archivo = if version >= 3 { l.i32()? } else { -1 };
    let mp4 = version >= 4 && l.i32()? != 0;
    let es_video = mp4 || banderas & banderas::VIDEO != 0;
    if imagenes == 0 {
        return Err(Error::formato("textura sin imágenes"));
    }
    if es_video {
        return leer_video(&mut l, version, mp4, banderas, [ancho, alto]);
    }
    // El número de imágenes sale del archivo: se reserva poco y el bucle para al acabarse los datos.
    let mut leidas = Vec::with_capacity(imagenes.min(64));
    let mut bloques = None;
    for i in 0..imagenes {
        let guardar = i == 0 && imagenes == 1 && formato.bytes_por_bloque().is_some();
        let (w, h, datos, crudos) =
            leer_imagen(&mut l, version, formato, formato_archivo, guardar)?;
        if let Some(mips) = crudos {
            bloques = Some(Bloques { formato, mips });
        }
        leidas.push((w, h, datos));
    }
    let (ancho_mip, alto_mip) = (leidas[0].0, leidas[0].1);
    let fotogramas = if banderas & banderas::GIF != 0 {
        leer_fotogramas(&mut l, &mut leidas)?
    } else {
        Vec::new()
    };
    let (ancho_imagen, alto_imagen) = match fotogramas.first() {
        // En un GIF la «imagen» es un fotograma.
        Some(f) => (f.tam[0], f.tam[1]),
        None => (ancho_imagen.min(ancho_mip), alto_imagen.min(alto_mip)),
    };
    let mut rgba = Vec::new();
    let mut otras = Vec::new();
    for (i, (w, h, datos)) in leidas.into_iter().enumerate() {
        if i == 0 {
            rgba = datos;
        } else {
            otras.push(([w, h], datos));
        }
    }
    Ok(Textura {
        formato,
        banderas,
        ancho: ancho_mip,
        alto: alto_mip,
        ancho_imagen,
        alto_imagen,
        rgba,
        otras_imagenes: otras,
        bloques: bloques.filter(|_| fotogramas.is_empty()),
        fotogramas,
        video: None,
    })
}

/// Textura de vídeo: el primer «mipmap» es el archivo MP4 entero.
fn leer_video(
    l: &mut Lector,
    version: u32,
    con_condicion: bool,
    banderas: u32,
    [ancho, alto]: [u32; 2],
) -> Resultado<Textura> {
    l.tam()?; // mipmaps
    if con_condicion {
        // Dos números, una condición en JSON y otro número que no hacen falta.
        l.saltar(8);
        l.cadena_larga()?;
        l.saltar(4);
    }
    let (w, h) = (dimension(l.i32()?)?, dimension(l.i32()?)?);
    let (lz4, descomprimido) = if version >= 2 {
        (l.i32()? != 0, l.tam()?)
    } else {
        (false, 0)
    };
    let tam = l.tam()?;
    let crudo = l.bytes(tam)?;
    let datos = if lz4 {
        descomprimir(crudo, descomprimido)?
    } else {
        crudo.to_vec()
    };
    let (w, h) = (w.min(ancho), h.min(alto));
    // Los de 4K se reducen al decodificar: mover esos cuadros cuesta más de lo que se nota.
    let divisor = w.max(h).div_ceil(1920);
    // Nunca 0: un vídeo de 1×16384 daría una textura vacía que la GPU no acepta.
    let (w, h) = ((w / divisor).max(1), (h / divisor).max(1));
    Ok(Textura {
        banderas,
        ancho: w,
        alto: h,
        ancho_imagen: w,
        alto_imagen: h,
        rgba: [0u8, 0, 0, 255].repeat(w as usize * h as usize),
        video: Some(std::sync::Arc::new(datos)),
        ..Textura::default()
    })
}

/// Mipmaps crudos guardados de una imagen comprimida.
type MipsCrudos = Vec<([u32; 2], Vec<u8>)>;

/// Una imagen: se decodifica su mipmap 0 y se saltan los demás. Devuelve `(ancho, alto, rgba)`
/// y, si `guardar` y la imagen es de bloques cruda, todos sus mipmaps tal cual.
fn leer_imagen(
    l: &mut Lector,
    version: u32,
    formato: Formato,
    formato_archivo: i32,
    guardar: bool,
) -> Resultado<(u32, u32, Vec<u8>, Option<MipsCrudos>)> {
    let mipmaps = l.tam()?;
    if mipmaps == 0 {
        return Err(Error::formato("imagen sin mipmaps"));
    }
    let guardar = guardar && formato_archivo == -1;
    let por_bloque = formato.bytes_por_bloque().unwrap_or(0);
    let mut crudos: MipsCrudos = Vec::new();
    let mut primera = None;
    for _ in 0..mipmaps {
        let ancho = dimension(l.i32()?)?;
        let alto = dimension(l.i32()?)?;
        let (lz4, descomprimido) = if version >= 2 {
            (l.i32()? != 0, l.tam()?)
        } else {
            (false, 0)
        };
        let tam = l.tam()?;
        let crudo = l.bytes(tam)?;
        if primera.is_some() && !guardar {
            continue;
        }
        let crudo = if lz4 {
            descomprimir(crudo, descomprimido)?
        } else {
            crudo.to_vec()
        };
        if guardar {
            let bloques = (ancho as usize).div_ceil(4) * (alto as usize).div_ceil(4);
            if crudo.len() >= bloques * por_bloque {
                crudos.push(([ancho, alto], crudo[..bloques * por_bloque].to_vec()));
            }
            if primera.is_some() {
                continue;
            }
        }
        primera = Some(if formato_archivo == -1 {
            (ancho, alto, a_rgba(formato, &crudo, ancho, alto)?)
        } else {
            // Imagen incrustada (PNG, JPEG…): ya viene sin relleno, manda su tamaño.
            let imagen = image::load_from_memory(&crudo)
                .map_err(|e| Error::formato(format!("imagen incrustada: {e}")))?
                .into_rgba8();
            let (w, h) = imagen.dimensions();
            (w, h, imagen.into_raw())
        });
    }
    let (w, h, rgba) = primera.ok_or_else(|| Error::formato("imagen sin mipmaps"))?;
    let completos = guardar && crudos.len() == mipmaps;
    Ok((w, h, rgba, completos.then_some(crudos)))
}

/// Fotogramas de un GIF (`TEXS000N`): imagen, duración y rectángulo dentro de la textura. Los que
/// van girados en la hoja (para aprovechar los huecos) se copian derechos a `imagenes`.
fn leer_fotogramas(
    l: &mut Lector,
    imagenes: &mut Vec<(u32, u32, Vec<u8>)>,
) -> Resultado<Vec<Fotograma>> {
    let version = etiqueta(l, "TEXS")?;
    if !(1..=3).contains(&version) {
        return Err(Error::formato(format!("TEXS{version:04}")));
    }
    let cuantos = l.tam()?;
    if version >= 3 {
        l.i32()?;
        l.i32()?;
    }
    let mut lista = Vec::with_capacity(cuantos.min(4096));
    for _ in 0..cuantos {
        let imagen = l.tam()?;
        let duracion = l.f32()?;
        let mut valores = [0.0f32; 6];
        for n in &mut valores {
            *n = if version == 1 {
                #[allow(clippy::cast_precision_loss)] // coordenadas en píxeles
                {
                    l.i32()? as f32
                }
            } else {
                l.f32()?
            };
        }
        // x, y, ancho, (ancho en y), (alto en x), alto: con los cruzados, el fotograma va girado.
        let [x, y, ancho, ancho_y, alto_x, alto] = valores;
        let hoja = imagenes.get(imagen).unwrap_or(&imagenes[0]);
        if ancho == 0.0 && alto == 0.0 {
            if let Some(derecho) = enderezar(hoja, [x, y], ancho_y, alto_x) {
                let tam = [derecho.0, derecho.1];
                imagenes.push(derecho);
                lista.push(Fotograma {
                    imagen: imagenes.len() - 1,
                    duracion: duracion.max(0.001),
                    uv: [0.0, 0.0, 1.0, 1.0],
                    tam,
                });
            }
            continue;
        }
        let (ancho, alto) = (ancho.abs(), alto.abs());
        #[allow(clippy::cast_precision_loss)]
        let [tw, th] = [hoja.0 as f32, hoja.1 as f32];
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        lista.push(Fotograma {
            imagen,
            duracion: duracion.max(0.001),
            uv: [x / tw, y / th, (x + ancho) / tw, (y + alto) / th],
            tam: [ancho.round() as u32, alto.round() as u32],
        });
    }
    Ok(lista)
}

/// Copia derecho un fotograma girado 90° en la hoja: su ancho va a lo largo de `ancho_y` y su alto
/// a lo largo de `alto_x`. `None` si está vacío o es mayor que la hoja.
fn enderezar(
    hoja: &(u32, u32, Vec<u8>),
    [x, y]: [f32; 2],
    ancho_y: f32,
    alto_x: f32,
) -> Option<(u32, u32, Vec<u8>)> {
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // satura
    let (ancho, alto) = (ancho_y.abs().round() as u32, alto_x.abs().round() as u32);
    if ancho == 0 || alto == 0 || ancho > hoja.1 || alto > hoja.0 {
        return None;
    }
    let (w, h, rgba) = hoja;
    let mut pixeles = Vec::with_capacity(ancho as usize * alto as usize * 4);
    for j in 0..alto {
        for i in 0..ancho {
            #[allow(
                clippy::cast_precision_loss,
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss
            )] // coordenadas en píxeles, dentro de la hoja
            let (px, py) = (
                (x + (j as f32 + 0.5).copysign(alto_x)).max(0.0) as u32,
                (y + (i as f32 + 0.5).copysign(ancho_y)).max(0.0) as u32,
            );
            let sitio = (py.min(h - 1) as usize * *w as usize + px.min(w - 1) as usize) * 4;
            pixeles.extend_from_slice(rgba.get(sitio..sitio + 4)?);
        }
    }
    Some((ancho, alto, pixeles))
}

fn a_rgba(formato: Formato, crudo: &[u8], ancho: u32, alto: u32) -> Resultado<Vec<u8>> {
    let (w, h) = (ancho as usize, alto as usize);
    let pixeles = w * h;
    let corto = |necesita: usize| {
        Error::formato(format!(
            "faltan píxeles: {} de {necesita} bytes",
            crudo.len()
        ))
    };
    let bloques = |f: texpresso::Format| -> Resultado<Vec<u8>> {
        let necesita = f.compressed_size(w, h);
        if crudo.len() < necesita {
            return Err(corto(necesita));
        }
        let mut salida = vec![0u8; pixeles * 4];
        f.decompress(&crudo[..necesita], w, h, &mut salida);
        Ok(salida)
    };
    match formato {
        Formato::Rgba8888 => {
            let necesita = pixeles * 4;
            crudo
                .get(..necesita)
                .map(<[u8]>::to_vec)
                .ok_or_else(|| corto(necesita))
        }
        Formato::Rg88 => {
            // Luminancia y alfa.
            let datos = crudo.get(..pixeles * 2).ok_or_else(|| corto(pixeles * 2))?;
            Ok(datos
                .as_chunks::<2>()
                .0
                .iter()
                .flat_map(|&[l, a]| [l, l, l, a])
                .collect())
        }
        Formato::R8 => {
            let datos = crudo.get(..pixeles).ok_or_else(|| corto(pixeles))?;
            Ok(datos.iter().flat_map(|&v| [v, v, v, 255]).collect())
        }
        Formato::Dxt1 => bloques(texpresso::Format::Bc1),
        Formato::Dxt3 => bloques(texpresso::Format::Bc2),
        Formato::Dxt5 => bloques(texpresso::Format::Bc3),
    }
}

/// Escribe un `.tex` de GIF en memoria (para pruebas): una imagen y fotogramas
/// `(duración, x, y, ancho, alto)` en píxeles, con `TEXS0003`.
pub fn construir_gif(
    tam: (u32, u32),
    pixeles: &[u8],
    fotogramas: &[(f32, f32, f32, f32, f32)],
) -> Vec<u8> {
    let mut s = construir(3, 0, tam, tam, -1, false, pixeles);
    // Banderas: justo tras «TEXV0005\0TEXI0001\0» y el formato.
    s[22..26].copy_from_slice(&banderas::GIF.to_le_bytes());
    s.extend_from_slice(b"TEXS0003\0");
    let n = i32::try_from(fotogramas.len()).unwrap_or(0);
    for v in [n, 0, 0] {
        s.extend_from_slice(&v.to_le_bytes());
    }
    for &(duracion, x, y, w, h) in fotogramas {
        s.extend_from_slice(&0i32.to_le_bytes());
        for v in [duracion, x, y, w, 0.0, 0.0, h] {
            s.extend_from_slice(&v.to_le_bytes());
        }
    }
    s
}

/// Escribe un `.tex` en memoria (para pruebas): una imagen y un mipmap.
pub fn construir(
    version_b: u32,
    formato: i32,
    tam_textura: (u32, u32),
    tam_imagen: (u32, u32),
    formato_archivo: i32,
    lz4: bool,
    pixeles: &[u8],
) -> Vec<u8> {
    let mut s = Vec::new();
    let i = |s: &mut Vec<u8>, v: i64| {
        s.extend_from_slice(&i32::try_from(v).unwrap_or(-1).to_le_bytes());
    };
    s.extend_from_slice(b"TEXV0005\0TEXI0001\0");
    for v in [
        i64::from(formato),
        0,
        i64::from(tam_textura.0),
        i64::from(tam_textura.1),
        i64::from(tam_imagen.0),
        i64::from(tam_imagen.1),
        0,
    ] {
        i(&mut s, v);
    }
    s.extend_from_slice(format!("TEXB{version_b:04}\0").as_bytes());
    i(&mut s, 1);
    if version_b >= 3 {
        i(&mut s, i64::from(formato_archivo));
    }
    if version_b >= 4 {
        i(&mut s, 0);
    }
    i(&mut s, 1);
    i(&mut s, i64::from(tam_textura.0));
    i(&mut s, i64::from(tam_textura.1));
    let datos = if lz4 {
        lz4_flex::block::compress(pixeles)
    } else {
        pixeles.to_vec()
    };
    if version_b >= 2 {
        i(&mut s, i64::from(lz4));
        i(&mut s, i64::try_from(pixeles.len()).unwrap_or(0));
    }
    i(&mut s, i64::try_from(datos.len()).unwrap_or(0));
    s.extend_from_slice(&datos);
    s
}

#[cfg(test)]
#[allow(clippy::float_cmp)] // se comparan valores leídos tal cual, sin cuentas
mod pruebas {
    use super::*;

    fn cuadro(w: u32, h: u32) -> Vec<u8> {
        (0..w * h)
            .flat_map(|i| {
                let v = u8::try_from(i % 256).unwrap();
                [v, 255 - v, 7, 255]
            })
            .collect()
    }

    #[test]
    fn lee_rgba_crudo_con_y_sin_lz4() {
        let pix = cuadro(4, 4);
        for (version, lz4) in [(1, false), (2, false), (2, true), (3, true), (4, false)] {
            let datos = construir(version, 0, (4, 4), (3, 2), -1, lz4, &pix);
            let t = leer(&datos).unwrap();
            assert_eq!(
                (t.ancho, t.alto, t.ancho_imagen, t.alto_imagen),
                (4, 4, 3, 2)
            );
            assert_eq!(t.rgba, pix, "TEXB{version} lz4={lz4}");
            assert_eq!(t.escala_uv(), [0.75, 0.5]);
        }
    }

    #[test]
    fn endereza_los_fotogramas_girados() {
        // Hoja de 3×2; el fotograma girado de 2×1 va en la última columna, de abajo arriba.
        let pix = cuadro(3, 2);
        let mut datos = construir_gif(
            (3, 2),
            &pix,
            &[(0.1, 0.0, 0.0, 2.0, 2.0), (0.1, 2.0, 2.0, 0.0, 0.0)],
        );
        let n = datos.len();
        datos[n - 16..n - 4].copy_from_slice(&[0.0f32, -2.0, 1.0].map(f32::to_le_bytes).concat());
        let t = leer(&datos).unwrap();
        assert_eq!(t.fotogramas[1].tam, [2, 1]);
        assert_eq!(t.fotogramas[1].imagen, 1);
        assert_eq!(
            t.otras_imagenes[0],
            ([2, 1], [&pix[20..24], &pix[8..12]].concat())
        );
    }

    #[test]
    fn convierte_r8_y_rg88() {
        let t = leer(&construir(3, 9, (2, 1), (2, 1), -1, false, &[10, 20])).unwrap();
        assert_eq!(t.rgba, [10, 10, 10, 255, 20, 20, 20, 255]);
        let t = leer(&construir(3, 8, (1, 1), (1, 1), -1, false, &[9, 128])).unwrap();
        assert_eq!(t.rgba, [9, 9, 9, 128]);
    }

    #[test]
    fn descomprime_dxt() {
        // Un bloque DXT1 de 4×4 con los dos colores a blanco: todo blanco.
        let bloque = [0xFF, 0xFF, 0xFF, 0xFF, 0, 0, 0, 0];
        let t = leer(&construir(3, 7, (4, 4), (4, 4), -1, false, &bloque)).unwrap();
        assert_eq!(t.rgba.len(), 64);
        assert!(t.rgba.iter().all(|&b| b == 255));
        // Además guarda los bloques tal cual para subirlos comprimidos.
        let b = t.bloques.unwrap();
        assert_eq!(
            (b.formato, b.mips),
            (Formato::Dxt1, vec![([4, 4], bloque.to_vec())])
        );
        // Un RGBA no tiene bloques.
        assert!(
            leer(&construir(3, 0, (1, 1), (1, 1), -1, false, &[0; 4]))
                .unwrap()
                .bloques
                .is_none()
        );
    }

    #[test]
    fn lee_una_imagen_incrustada() {
        let mut png = Vec::new();
        image::RgbaImage::from_pixel(3, 2, image::Rgba([1, 2, 3, 4]))
            .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
            .unwrap();
        // Declara 4×4 de textura pero la imagen incrustada mide 3×2.
        let t = leer(&construir(3, 0, (4, 4), (3, 2), 13, false, &png)).unwrap();
        assert_eq!(
            (t.ancho, t.alto, t.ancho_imagen, t.alto_imagen),
            (3, 2, 3, 2)
        );
        assert_eq!(&t.rgba[..4], &[1, 2, 3, 4]);
    }

    #[test]
    fn lee_los_fotogramas_de_un_gif() {
        let datos = construir_gif(
            (4, 2),
            &cuadro(4, 2),
            &[(0.1, 0.0, 0.0, 2.0, 2.0), (0.3, 2.0, 0.0, 2.0, 2.0)],
        );
        let t = leer(&datos).unwrap();
        assert!(t.animada());
        assert_eq!((t.ancho_imagen, t.alto_imagen), (2, 2));
        assert_eq!(t.uv_en(0.05), (0, [0.0, 0.0, 0.5, 1.0]));
        assert_eq!(t.uv_en(0.2), (0, [0.5, 0.0, 1.0, 1.0]));
        // En bucle: 0.45 s = 0.05 s de la segunda vuelta.
        assert_eq!(t.uv_en(0.45).1, [0.0, 0.0, 0.5, 1.0]);
        let fija = leer(&construir(2, 0, (4, 4), (2, 4), -1, false, &cuadro(4, 4))).unwrap();
        assert!(!fija.animada());
        assert_eq!(fija.uv_en(9.0), (0, [0.0, 0.0, 0.5, 1.0]));
    }

    #[test]
    fn rechaza_datos_rotos() {
        assert!(leer(b"TEXV0005\0TEXI0001\0").is_err());
        assert!(leer(b"hola").is_err());
        let mut datos = construir(2, 0, (4, 4), (4, 4), -1, false, &cuadro(4, 4));
        datos.truncate(datos.len() - 1);
        assert!(leer(&datos).is_err());
        // Formato desconocido.
        assert!(leer(&construir(2, 3, (1, 1), (1, 1), -1, false, &[0; 4])).is_err());
    }

    /// Escribe un `i32` en `pos` de un `.tex` hecho con [`construir`].
    fn poner(datos: &mut [u8], pos: usize, v: i32) {
        datos[pos..pos + 4].copy_from_slice(&v.to_le_bytes());
    }

    #[test]
    fn no_reserva_las_imagenes_que_dice_un_archivo_roto() {
        // «TEXV0005\0TEXI0001\0» (18) + 7 enteros (28) + «TEXB0002\0» (9): imágenes en el 55.
        let mut datos = construir(2, 0, (4, 4), (4, 4), -1, false, &cuadro(4, 4));
        poner(&mut datos, 55, i32::MAX);
        assert!(leer(&datos).is_err());
    }

    #[test]
    fn no_se_fia_del_tamano_lz4_declarado() {
        // Tras imágenes (55), mipmaps (59), ancho (63) y alto (67): lz4 en el 71 y tamaño en el 75.
        let mut datos = construir(2, 0, (4, 4), (4, 4), -1, true, &cuadro(4, 4));
        poner(&mut datos, 75, i32::MAX);
        let error = leer(&datos).unwrap_err().to_string();
        assert!(error.contains("LZ4"), "{error}");
        // Un tamaño posible pero falso tampoco cuela.
        poner(&mut datos, 75, 1 << 20);
        assert!(leer(&datos).is_err());
    }
}
