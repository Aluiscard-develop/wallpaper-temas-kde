//! Desinstalar un fondo: los del Workshop se ocultan y se abre su página de Steam para
//! desuscribirse (Steam borra los archivos); los proyectos propios van a la papelera; los que trae
//! Wallpaper Engine solo se ocultan (sus archivos son de la instalación de Wallpaper Engine).

use std::path::Path;
use std::process::{Command, Stdio};

use nucleo::desinstalar::{Ocultos, Procedencia, biblioteca_visible, procedencia};
use nucleo::rutas::Rutas;
use nucleo::{Error, Resultado};

/// Lo que se hace fuera del programa, separado para poder probarlo.
pub trait Sistema {
    fn abrir(&self, url: &str) -> Resultado<()>;
    fn a_la_papelera(&self, ruta: &Path) -> Resultado<()>;
}

/// `xdg-open` para abrir Steam y `gio trash` (o `kioclient`) para la papelera.
pub struct SistemaReal;

fn lanzar(programa: &str, args: &[&str]) -> Resultado<bool> {
    match Command::new(programa)
        .args(args)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
    {
        Ok(estado) => Ok(estado.success()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(Error::sistema(format!(
            "no se pudo ejecutar {programa}: {e}"
        ))),
    }
}

impl Sistema for SistemaReal {
    fn abrir(&self, url: &str) -> Resultado<()> {
        // Se lanza sin esperar: si Steam no está abierto, xdg-open tarda lo que tarde en arrancar.
        Command::new("xdg-open")
            .arg(url)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map(drop)
            .map_err(|e| Error::sistema(format!("no se pudo abrir Steam: {e}")))
    }

    fn a_la_papelera(&self, ruta: &Path) -> Resultado<()> {
        let texto = ruta.to_string_lossy();
        if lanzar("gio", &["trash", &texto])? || lanzar("kioclient", &["move", &texto, "trash:/"])?
        {
            return Ok(());
        }
        Err(Error::sistema(format!(
            "no se pudo mandar a la papelera {texto}"
        )))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Desinstalado {
    /// Oculto aquí; falta desuscribirse en la página de Steam que se abrió.
    EnSteam {
        titulo: String,
    },
    Papelera {
        titulo: String,
    },
    /// Viene con Wallpaper Engine: solo se oculta en wegestor.
    Oculto {
        id: String,
        titulo: String,
    },
}

impl Desinstalado {
    pub fn mensaje(&self) -> String {
        match self {
            Self::EnSteam { titulo } => format!(
                "«{titulo}» oculto. Pulsa «Desuscribirse» en la página de Steam que se abrió y Steam \
                 borrará sus archivos."
            ),
            Self::Papelera { titulo } => format!("«{titulo}» enviado a la papelera."),
            Self::Oculto { id, titulo } => format!(
                "«{titulo}» viene con Wallpaper Engine: queda oculto (wegestor mostrar {id} lo devuelve)."
            ),
        }
    }
}

/// Desinstala el fondo `id`. `en_pantalla` son los fondos puestos ahora: esos no se quitan, porque
/// el escritorio se quedaría sin fondo. Un proyecto propio solo va a la papelera si `confirmado`.
pub fn desinstalar(
    rutas: &Rutas,
    id: &str,
    en_pantalla: &[String],
    confirmado: bool,
    sistema: &dyn Sistema,
) -> Resultado<Desinstalado> {
    let biblioteca = biblioteca_visible(rutas);
    let fondo = biblioteca
        .por_id(id)
        .ok_or_else(|| Error::usuario(format!("no hay ningún fondo instalado con id {id}")))?;
    let titulo = fondo.titulo.clone();
    if en_pantalla.iter().any(|p| p == id) {
        return Err(Error::usuario(format!(
            "«{titulo}» está puesto en el escritorio: pon otro fondo antes de desinstalarlo"
        )));
    }
    match procedencia(rutas, fondo) {
        Procedencia::Workshop => {
            ocultar(rutas, id)?;
            sistema.abrir(&format!("steam://url/CommunityFilePage/{id}"))?;
            Ok(Desinstalado::EnSteam { titulo })
        }
        Procedencia::Propio if !confirmado => Err(Error::usuario(format!(
            "«{titulo}» es un proyecto tuyo: su carpeta irá a la papelera; confírmalo para seguir"
        ))),
        Procedencia::Propio => {
            sistema.a_la_papelera(&fondo.carpeta)?;
            Ok(Desinstalado::Papelera { titulo })
        }
        Procedencia::Incluido => {
            ocultar(rutas, id)?;
            Ok(Desinstalado::Oculto {
                id: id.to_owned(),
                titulo,
            })
        }
    }
}

fn ocultar(rutas: &Rutas, id: &str) -> Resultado<()> {
    let ruta = rutas.ocultos();
    let mut ocultos = Ocultos::leer(&ruta)?;
    ocultos.ocultos.insert(id.to_owned());
    ocultos.guardar(&ruta)
}

/// Vuelve a mostrar un fondo oculto (por ejemplo, si al final no te desuscribiste).
pub fn mostrar(rutas: &Rutas, id: &str) -> Resultado<()> {
    let ruta = rutas.ocultos();
    let mut ocultos = Ocultos::leer(&ruta)?;
    if !ocultos.ocultos.remove(id) {
        return Err(Error::usuario(format!("el fondo {id} no estaba oculto")));
    }
    ocultos.guardar(&ruta)
}
