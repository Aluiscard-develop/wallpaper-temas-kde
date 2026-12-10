//! Atajo global que abre el selector, guardado en kglobalaccel (el de Preferencias del sistema →
//! Atajos). Wallux no guarda copia: lo que diga KDE es lo que vale.
//!
//! Las teclas viajan como códigos de Qt (`Qt::Key` | modificadores), igual que en
//! `org.kde.KGlobalAccel.setShortcut`.

use nucleo::{Error, Resultado};

/// Componente y acción del lanzador `wallux-selector.desktop`, más sus nombres visibles.
pub const ACCION: [&str; 4] = [
    "wallux-selector.desktop",
    "_launch",
    "Selector de fondos",
    "Abrir el selector de fondos",
];

pub const POR_DEFECTO: &str = "Ctrl+Alt+Mayús+W";

const MAYUS: i32 = 0x0200_0000;
const CTRL: i32 = 0x0400_0000;
const ALT: i32 = 0x0800_0000;
const META: i32 = 0x1000_0000;
const MODIFICADORES: i32 = MAYUS | CTRL | ALT | META;
const F1: i32 = 0x0100_0030;

/// Teclas con nombre (aparte de letras, cifras y F1–F35): nombre que se muestra, código de Qt y
/// otros nombres que se aceptan al escribirlo.
const TECLAS: &[(&str, i32, &[&str])] = &[
    ("Espacio", 0x20, &["space"]),
    ("Esc", 0x0100_0000, &["escape"]),
    ("Tab", 0x0100_0001, &["tabulador"]),
    ("Retroceso", 0x0100_0003, &["backspace"]),
    ("Intro", 0x0100_0004, &["return", "enter"]),
    ("Insert", 0x0100_0006, &["ins", "insertar"]),
    ("Supr", 0x0100_0007, &["delete", "del", "suprimir"]),
    ("Pausa", 0x0100_0008, &["pause"]),
    ("Impr", 0x0100_0009, &["print", "imprimir"]),
    ("Inicio", 0x0100_0010, &["home"]),
    ("Fin", 0x0100_0011, &["end"]),
    ("Izquierda", 0x0100_0012, &["left"]),
    ("Arriba", 0x0100_0013, &["up"]),
    ("Derecha", 0x0100_0014, &["right"]),
    ("Abajo", 0x0100_0015, &["down"]),
    ("RePág", 0x0100_0016, &["pageup", "repag", "pgup"]),
    ("AvPág", 0x0100_0017, &["pagedown", "avpag", "pgdown"]),
];

fn modificador(nombre: &str) -> Option<i32> {
    match nombre {
        "ctrl" | "control" | "strg" => Some(CTRL),
        "alt" => Some(ALT),
        "mayús" | "mayus" | "shift" | "mayúsculas" => Some(MAYUS),
        "meta" | "super" | "win" | "logo" => Some(META),
        _ => None,
    }
}

fn tecla(nombre: &str) -> Option<i32> {
    let mut letras = nombre.chars();
    if let (Some(c), None) = (letras.next(), letras.next())
        && (c.is_ascii_alphanumeric())
    {
        return Some(i32::from(c.to_ascii_uppercase() as u8));
    }
    if let Some(n) = nombre.strip_prefix('f').and_then(|n| n.parse::<i32>().ok())
        && (1..=35).contains(&n)
    {
        return Some(F1 + n - 1);
    }
    TECLAS
        .iter()
        .find(|(visible, _, otros)| visible.to_lowercase() == nombre || otros.contains(&nombre))
        .map(|(_, codigo, _)| *codigo)
}

/// Convierte «Ctrl+Alt+Mayús+W» (también en inglés: «Ctrl+Alt+Shift+W», «Meta+F9»…) en el
/// código de Qt. Las letras, cifras y teclas de escribir piden al menos un modificador, para no
/// quitarle una tecla al teclado.
pub fn interpretar(texto: &str) -> Resultado<i32> {
    let partes: Vec<String> = texto.split('+').map(|p| p.trim().to_lowercase()).collect();
    let invalido = || {
        Error::usuario(format!(
            "atajo «{texto}» no válido: escribe modificadores y una tecla, como {POR_DEFECTO} o Meta+F9"
        ))
    };
    let (ultima, mods) = partes.split_last().ok_or_else(invalido)?;
    let mut codigo = 0;
    for m in mods {
        codigo |= modificador(m).ok_or_else(|| {
            Error::usuario(format!(
                "«{m}» no es un modificador (usa Ctrl, Alt, Mayús o Meta)"
            ))
        })?;
    }
    let tecla = tecla(ultima).ok_or_else(invalido)?;
    let es_de_funcion = (F1..F1 + 35).contains(&tecla);
    if codigo == 0 && !es_de_funcion {
        return Err(Error::usuario(format!(
            "«{texto}» necesita al menos un modificador (Ctrl, Alt, Mayús o Meta)"
        )));
    }
    Ok(codigo | tecla)
}

/// El código de Qt en texto, en el orden que usa KDE: «Meta+Ctrl+Alt+Mayús+W».
pub fn describir(codigo: i32) -> String {
    let mut partes = Vec::new();
    for (bit, nombre) in [
        (META, "Meta"),
        (CTRL, "Ctrl"),
        (ALT, "Alt"),
        (MAYUS, "Mayús"),
    ] {
        if codigo & bit != 0 {
            partes.push(nombre.to_owned());
        }
    }
    let tecla = codigo & !MODIFICADORES;
    let nombre = if (F1..F1 + 35).contains(&tecla) {
        format!("F{}", tecla - F1 + 1)
    } else if let Some((visible, _, _)) = TECLAS.iter().find(|(_, c, _)| *c == tecla) {
        (*visible).to_owned()
    } else {
        u8::try_from(tecla)
            .ok()
            .filter(u8::is_ascii_graphic)
            .map_or_else(
                || format!("tecla 0x{tecla:x}"),
                |b| char::from(b).to_string(),
            )
    };
    partes.push(nombre);
    partes.join("+")
}

/// kglobalaccel. En producción, [`KGlobalAccelDbus`]; en las pruebas, un doble.
pub trait GlobalAccel {
    fn registrar(&self) -> Resultado<()>;
    fn leer(&self) -> Resultado<Vec<i32>>;
    /// Devuelve las teclas que KDE aceptó (quita las que ya usa otra acción).
    fn poner(&self, teclas: &[i32]) -> Resultado<Vec<i32>>;
}

/// Habla con kglobalaccel por el bus de sesión, una conexión por llamada.
#[derive(Debug, Default, Clone, Copy)]
pub struct KGlobalAccelDbus;

/// `SetPresent` (2: la acción existe) más `NoAutoloading` (4): sin este último, kglobalaccel ignora
/// las teclas pedidas y devuelve las que ya tenía guardadas la acción.
const PRESENTE: u32 = 2 | 4;

fn llamar<R>(
    metodo: &str,
    cuerpo: &(impl serde::Serialize + zbus::zvariant::DynamicType),
) -> Resultado<R>
where
    R: for<'d> zbus::zvariant::DynamicDeserialize<'d>,
{
    zbus::block_on(async {
        let conexion = zbus::Connection::session().await?;
        let respuesta = conexion
            .call_method(
                Some("org.kde.kglobalaccel"),
                "/kglobalaccel",
                Some("org.kde.KGlobalAccel"),
                metodo,
                cuerpo,
            )
            .await?;
        respuesta.body().deserialize::<R>()
    })
    .map_err(|e| crate::error_dbus("kglobalaccel", &e))
}

impl GlobalAccel for KGlobalAccelDbus {
    fn registrar(&self) -> Resultado<()> {
        llamar::<()>("doRegister", &(ACCION.to_vec(),))
    }

    fn leer(&self) -> Resultado<Vec<i32>> {
        llamar("shortcut", &(ACCION.to_vec(),))
    }

    fn poner(&self, teclas: &[i32]) -> Resultado<Vec<i32>> {
        llamar("setShortcut", &(ACCION.to_vec(), teclas.to_vec(), PRESENTE))
    }
}

/// Atajo actual del selector, si tiene.
pub fn actual(kde: &(impl GlobalAccel + ?Sized)) -> Resultado<Option<i32>> {
    kde.registrar()?;
    Ok(kde.leer()?.into_iter().find(|&t| t != 0))
}

/// Cambia el atajo del selector; con `None`, lo quita.
pub fn cambiar(kde: &(impl GlobalAccel + ?Sized), nuevo: Option<i32>) -> Resultado<()> {
    kde.registrar()?;
    let antes = kde.leer()?;
    let pedidas: Vec<i32> = nuevo.into_iter().collect();
    let aceptadas = kde.poner(&pedidas)?;
    if let Some(tecla) = nuevo
        && !aceptadas.contains(&tecla)
    {
        // Sin esto la acción se quedaría sin atajo.
        kde.poner(&antes)?;
        return Err(Error::usuario(format!(
            "KDE no aceptó {}: seguramente ya lo usa otra acción (míralo en Preferencias del sistema → Atajos)",
            describir(tecla)
        )));
    }
    Ok(())
}

/// Para el instalador: registra la acción y pone el atajo por defecto solo si no tiene ninguno,
/// así reinstalar no pisa el que haya elegido la persona.
pub fn instalar(kde: &(impl GlobalAccel + ?Sized)) -> Resultado<Option<i32>> {
    if let Some(t) = actual(kde)? {
        return Ok(Some(t));
    }
    let defecto = interpretar(POR_DEFECTO)?;
    match cambiar(kde, Some(defecto)) {
        Ok(()) => Ok(Some(defecto)),
        Err(Error::Usuario(_)) => Ok(None),
        Err(e) => Err(e),
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use std::cell::RefCell;

    #[test]
    fn interpreta_como_el_instalador() {
        // El instalador ponía 234881111 para Ctrl+Alt+Mayús+W.
        assert_eq!(interpretar("Ctrl+Alt+Mayús+W").unwrap(), 234_881_111);
        assert_eq!(
            interpretar(" ctrl + alt + shift + w ").unwrap(),
            234_881_111
        );
        assert_eq!(describir(234_881_111), "Ctrl+Alt+Mayús+W");
    }

    #[test]
    fn ida_y_vuelta() {
        for texto in [
            "Meta+F9",
            "F12",
            "Ctrl+Espacio",
            "Meta+Alt+RePág",
            "Ctrl+7",
            "Meta+Supr",
        ] {
            assert_eq!(describir(interpretar(texto).unwrap()), texto);
        }
        assert_eq!(
            describir(interpretar("super+pagedown").unwrap()),
            "Meta+AvPág"
        );
    }

    #[test]
    fn rechaza_lo_que_no_sirve() {
        for texto in [
            "",
            "W",
            "Espacio",
            "Ctrl+",
            "Ctrl+Hiper+W",
            "Ctrl+WW",
            "Alt+F36",
            "Ctrl",
        ] {
            assert!(
                matches!(interpretar(texto), Err(Error::Usuario(_))),
                "{texto:?} debería fallar"
            );
        }
    }

    #[derive(Default)]
    struct KdeFalso {
        teclas: RefCell<Vec<i32>>,
        ocupadas: Vec<i32>,
        registros: RefCell<usize>,
    }

    impl GlobalAccel for KdeFalso {
        fn registrar(&self) -> Resultado<()> {
            *self.registros.borrow_mut() += 1;
            Ok(())
        }
        fn leer(&self) -> Resultado<Vec<i32>> {
            Ok(self.teclas.borrow().clone())
        }
        fn poner(&self, teclas: &[i32]) -> Resultado<Vec<i32>> {
            let libres: Vec<i32> = teclas
                .iter()
                .copied()
                .filter(|t| !self.ocupadas.contains(t))
                .collect();
            self.teclas.replace(libres.clone());
            Ok(libres)
        }
    }

    #[test]
    fn cambiar_quitar_e_instalar() {
        let meta_f9 = interpretar("Meta+F9").unwrap();
        let kde = KdeFalso {
            ocupadas: vec![interpretar("Meta+L").unwrap()],
            ..KdeFalso::default()
        };
        assert_eq!(instalar(&kde).unwrap(), Some(234_881_111));
        cambiar(&kde, Some(meta_f9)).unwrap();
        // Reinstalar no pisa el elegido.
        assert_eq!(instalar(&kde).unwrap(), Some(meta_f9));
        assert_eq!(actual(&kde).unwrap(), Some(meta_f9));

        let error = cambiar(&kde, Some(interpretar("Meta+L").unwrap())).unwrap_err();
        assert!(error.texto().contains("otra acción"));
        assert_eq!(actual(&kde).unwrap(), Some(meta_f9), "se queda el anterior");

        cambiar(&kde, None).unwrap();
        assert_eq!(actual(&kde).unwrap(), None);
        assert!(*kde.registros.borrow() >= 5);
    }
}
