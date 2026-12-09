//! Esquema de color de Plasma: poner el tema que Wallux saca de un fondo y devolver el que había.
//!
//! Antes del primer tema se guarda el nombre del esquema en uso (`tema.toml` del estado de
//! Wallux); `quitar` lo vuelve a aplicar y borra el respaldo. Los esquemas de Wallux se instalan en
//! `~/.local/share/color-schemes` con dos nombres que se alternan (ver `nucleo::tema`).

use std::path::{Path, PathBuf};

use nucleo::rutas::Rutas;
use nucleo::tema::{self, Paleta, RespaldoTema};
use nucleo::{Error, Resultado};

/// Lo que Wallux necesita del escritorio para los temas. Las pruebas usan un doble.
pub trait Colores {
    /// Nombre del esquema en uso (`None` si Plasma usa el de serie y no lo anota).
    fn actual(&self) -> Resultado<Option<String>>;
    /// Instala (o reemplaza) un esquema con ese nombre y contenido.
    fn instalar(&self, nombre: &str, contenido: &str) -> Resultado<()>;
    /// Aplica un esquema ya instalado.
    fn aplicar(&self, nombre: &str) -> Resultado<()>;
}

/// El escritorio de verdad: `kdeglobals` y `plasma-apply-colorscheme`.
#[derive(Debug, Clone)]
pub struct ColoresKde {
    pub kdeglobals: PathBuf,
    /// Carpeta `color-schemes` del usuario.
    pub esquemas: PathBuf,
}

impl ColoresKde {
    pub fn desde_rutas(rutas: &Rutas) -> Self {
        let datos = std::env::var_os("XDG_DATA_HOME")
            .filter(|v| !v.is_empty())
            .map_or_else(
                || {
                    std::env::var_os("HOME")
                        .map_or_else(|| PathBuf::from("/"), PathBuf::from)
                        .join(".local/share")
                },
                PathBuf::from,
            );
        Self {
            kdeglobals: rutas.kdeglobals(),
            esquemas: datos.join("color-schemes"),
        }
    }
}

/// Valor de `ColorScheme` en la sección `[General]` de un `kdeglobals`.
pub fn esquema_en_kdeglobals(texto: &str) -> Option<String> {
    let mut en_general = false;
    for linea in texto.lines().map(str::trim) {
        if linea.starts_with('[') {
            en_general = linea == "[General]";
        } else if en_general
            && let Some(valor) = linea.strip_prefix("ColorScheme=")
            && !valor.trim().is_empty()
        {
            return Some(valor.trim().to_owned());
        }
    }
    None
}

impl Colores for ColoresKde {
    fn actual(&self) -> Resultado<Option<String>> {
        match std::fs::read_to_string(&self.kdeglobals) {
            Ok(texto) => Ok(esquema_en_kdeglobals(&texto)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(Error::io(&self.kdeglobals, &e)),
        }
    }

    fn instalar(&self, nombre: &str, contenido: &str) -> Resultado<()> {
        let ruta = self.esquemas.join(format!("{nombre}.colors"));
        nucleo::escribir_atomico(&ruta, contenido.as_bytes())
    }

    fn aplicar(&self, nombre: &str) -> Resultado<()> {
        let salida = std::process::Command::new("plasma-apply-colorscheme")
            .arg(nombre)
            .output()
            .map_err(|e| {
                Error::sistema(format!("no se pudo ejecutar plasma-apply-colorscheme: {e}"))
            })?;
        if salida.status.success() {
            Ok(())
        } else {
            Err(Error::sistema(format!(
                "plasma-apply-colorscheme {nombre} falló: {}",
                String::from_utf8_lossy(&salida.stderr).trim()
            )))
        }
    }
}

/// Esquema de serie de Plasma 6, por si `kdeglobals` no dice cuál hay.
pub const ESQUEMA_DE_SERIE: &str = "BreezeLight";

/// Pone el tema de la paleta. Devuelve el nombre del esquema aplicado.
pub fn poner(colores: &dyn Colores, respaldo: &Path, paleta: &Paleta) -> Resultado<String> {
    let actual = colores.actual()?;
    if RespaldoTema::leer(respaldo)?.is_none() {
        let esquema = actual
            .clone()
            .filter(|a| !tema::es_de_wallux(a))
            .unwrap_or_else(|| ESQUEMA_DE_SERIE.to_owned());
        RespaldoTema { esquema }.guardar(respaldo)?;
    }
    let nombre = tema::siguiente_nombre(actual.as_deref());
    colores.instalar(&nombre, &tema::esquema_kde(paleta, &nombre))?;
    colores.aplicar(&nombre)?;
    Ok(nombre)
}

/// Devuelve el esquema de antes del primer tema. `Ok(None)` si no había nada que devolver.
pub fn quitar(colores: &dyn Colores, respaldo: &Path) -> Resultado<Option<String>> {
    let Some(r) = RespaldoTema::leer(respaldo)? else {
        return Ok(None);
    };
    colores.aplicar(&r.esquema)?;
    RespaldoTema::borrar(respaldo)?;
    Ok(Some(r.esquema))
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use std::cell::RefCell;

    #[derive(Default)]
    struct Doble {
        actual: RefCell<Option<String>>,
        instalados: RefCell<Vec<String>>,
    }

    impl Colores for Doble {
        fn actual(&self) -> Resultado<Option<String>> {
            Ok(self.actual.borrow().clone())
        }
        fn instalar(&self, nombre: &str, contenido: &str) -> Resultado<()> {
            assert!(contenido.contains(&format!("Name={nombre}")));
            self.instalados.borrow_mut().push(nombre.to_owned());
            Ok(())
        }
        fn aplicar(&self, nombre: &str) -> Resultado<()> {
            self.actual.replace(Some(nombre.to_owned()));
            Ok(())
        }
    }

    #[test]
    fn lee_el_esquema_de_kdeglobals() {
        let texto = "[Colors:View]\nColorScheme=No\n\n[General]\nfont=x\nColorScheme=BreezeDark\n";
        assert_eq!(esquema_en_kdeglobals(texto).as_deref(), Some("BreezeDark"));
        assert_eq!(esquema_en_kdeglobals("[General]\nfont=x\n"), None);
    }

    #[test]
    fn poner_guarda_respaldo_una_vez_y_quitar_lo_devuelve() {
        let dir = tempfile::tempdir().unwrap();
        let respaldo = dir.path().join("tema.toml");
        let doble = Doble::default();
        doble.actual.replace(Some("BreezeDark".into()));
        let p = tema::paleta([[30, 80, 200]; 4], true);

        assert_eq!(poner(&doble, &respaldo, &p).unwrap(), "WalluxA");
        assert_eq!(poner(&doble, &respaldo, &p).unwrap(), "WalluxB");
        assert_eq!(*doble.instalados.borrow(), ["WalluxA", "WalluxB"]);
        assert_eq!(
            RespaldoTema::leer(&respaldo).unwrap().unwrap().esquema,
            "BreezeDark",
            "el respaldo es el de antes del primer tema"
        );

        assert_eq!(
            quitar(&doble, &respaldo).unwrap().as_deref(),
            Some("BreezeDark")
        );
        assert_eq!(doble.actual.borrow().as_deref(), Some("BreezeDark"));
        assert_eq!(quitar(&doble, &respaldo).unwrap(), None);
    }

    #[test]
    fn sin_esquema_anotado_se_vuelve_al_de_serie() {
        let dir = tempfile::tempdir().unwrap();
        let respaldo = dir.path().join("tema.toml");
        let doble = Doble::default();
        let p = tema::paleta([[30, 80, 200]; 4], false);
        poner(&doble, &respaldo, &p).unwrap();
        assert_eq!(
            quitar(&doble, &respaldo).unwrap().as_deref(),
            Some(ESQUEMA_DE_SERIE)
        );
    }
}
