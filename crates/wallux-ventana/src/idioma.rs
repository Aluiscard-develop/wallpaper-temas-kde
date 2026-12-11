//! Idioma de la ventana y del selector. Los textos se escriben en español; si el sistema no está
//! en español se muestran en inglés. Los de `ui/*.slint` los traduce Slint con `lang/en`; los que
//! pone Rust pasan por [`tr`] y [`trf`] con la tabla de abajo.

use std::fmt::{Display, Write as _};
use std::sync::atomic::{AtomicBool, Ordering};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Idioma {
    Espanol,
    Ingles,
}

/// Español mientras nadie diga otra cosa: así las pruebas no dependen del idioma de la máquina.
static INGLES: AtomicBool = AtomicBool::new(false);

pub fn fijar(idioma: Idioma) {
    INGLES.store(idioma == Idioma::Ingles, Ordering::Relaxed);
}

#[must_use]
pub fn actual() -> Idioma {
    if INGLES.load(Ordering::Relaxed) {
        Idioma::Ingles
    } else {
        Idioma::Espanol
    }
}

/// El idioma del sistema, mirando `LANGUAGE`, `LC_ALL`, `LC_MESSAGES` y `LANG` como gettext.
#[must_use]
pub fn del_sistema() -> Idioma {
    del_entorno(|v| std::env::var(v).ok())
}

fn del_entorno(leer: impl Fn(&str) -> Option<String>) -> Idioma {
    let Some(valor) = ["LANGUAGE", "LC_ALL", "LC_MESSAGES", "LANG"]
        .into_iter()
        .filter_map(leer)
        .find(|v| !v.is_empty())
    else {
        return Idioma::Espanol;
    };
    // «es_CR.UTF-8», «es:en» o «es@euro»: cuenta la lengua del primero.
    let primero = valor.split(':').next().unwrap_or_default();
    let lengua = primero
        .split(['_', '.', '@', '-'])
        .next()
        .unwrap_or_default();
    if lengua == "es" {
        Idioma::Espanol
    } else {
        Idioma::Ingles
    }
}

/// Pasa el idioma a los textos de Slint. Va justo después de crear cada ventana.
pub(crate) fn aplicar_a_slint() {
    let codigo = match actual() {
        Idioma::Espanol => "",
        Idioma::Ingles => "en",
    };
    // Solo falla si la interfaz se compiló sin traducciones: entonces se queda en español.
    let _ = slint::select_bundled_translation(codigo);
}

/// El texto en el idioma actual. Si falta en la tabla, sale en español.
#[must_use]
pub fn tr(es: &'static str) -> &'static str {
    if actual() == Idioma::Espanol {
        return es;
    }
    INGLES_DE
        .iter()
        .find(|(original, _)| *original == es)
        .map_or(es, |(_, en)| en)
}

/// Como [`tr`], rellenando cada `{}` con el siguiente argumento, en orden.
#[must_use]
pub fn trf(es: &'static str, argumentos: &[&dyn Display]) -> String {
    let plantilla = tr(es);
    let mut salida = String::with_capacity(plantilla.len() + 16);
    let mut argumentos = argumentos.iter();
    let mut resto = plantilla;
    while let Some(i) = resto.find("{}") {
        salida.push_str(&resto[..i]);
        if let Some(a) = argumentos.next() {
            let _ = write!(salida, "{a}");
        }
        resto = &resto[i + 2..];
    }
    salida.push_str(resto);
    salida
}

/// Los textos que pone Rust, en español y en inglés. Los `{}` van en el mismo orden.
const INGLES_DE: &[(&str, &str)] = &[
    // Nombres que vienen de `nucleo`.
    ("Escena", "Scene"),
    ("Vídeo", "Video"),
    ("aleatorio", "random"),
    ("secuencial", "in order"),
    ("propia", "own"),
    ("todos", "all"),
    ("Carrusel", "Carousel"),
    ("Rejilla", "Grid"),
    ("Profundidad", "Depth"),
    ("Abanico", "Fan"),
    ("Rueda", "Wheel"),
    ("Panal", "Honeycomb"),
    ("Pila", "Stack"),
    ("al azar", "random"),
    ("subir", "rise"),
    ("cascada", "cascade"),
    ("barajar", "shuffle"),
    ("espiral", "spiral"),
    ("repartir", "deal"),
    ("acercar", "zoom in"),
    (
        "ninguna (solo la del escritorio)",
        "none (only the desktop one)",
    ),
    ("expandir", "expand"),
    ("destello", "flash"),
    ("cortina", "curtain"),
    ("círculo", "circle"),
    ("persiana", "blinds"),
    ("Animación al abrir: {}", "Opening animation: {}"),
    ("Animación al poner: {}", "Apply animation: {}"),
    ("el de la lista", "playlist order"),
    ("nombre", "name"),
    ("recién instalados", "recently installed"),
    ("usados hace poco", "recently used"),
    // Ventana.
    ("{} · {} fondos · {} min", "{} · {} wallpapers · {} min"),
    (" · {} faltan", " · {} missing"),
    ("Playlist de Wallpaper Engine", "Wallpaper Engine playlist"),
    (
        "Playlist de Wallpaper Engine (tiempo ajustado en Wallux)",
        "Wallpaper Engine playlist (timing changed in Wallux)",
    ),
    ("Playlist propia", "Your own playlist"),
    ("{} · cada {} min · {}", "{} · every {} min · {}"),
    ("Biblioteca", "Library"),
    (
        "Todos los fondos instalados de Wallpaper Engine",
        "All installed Wallpaper Engine wallpapers",
    ),
    ("Sin fondo conocido", "No known wallpaper"),
    (
        "{} · {}/{} · siguiente en {} min {} s",
        "{} · {}/{} · next in {} min {} s",
    ),
    (
        "Rotador en marcha, sin playlist",
        "Rotator running, no playlist",
    ),
    (
        "Rotador parado: las playlists no avanzan",
        "Rotator stopped: playlists don't advance",
    ),
    (
        "el rotador no está en marcha: pulsa «Iniciar rotador»",
        "the rotator isn't running: press “Start rotator”",
    ),
    ("elige antes una playlist", "choose a playlist first"),
    (
        "elige antes una playlist propia",
        "choose one of your own playlists first",
    ),
    (
        "Rotador iniciado con systemd.",
        "Rotator started with systemd.",
    ),
    (
        "no se pudo lanzar el rotador: {}",
        "couldn't start the rotator: {}",
    ),
    (
        "Rotador iniciado (sin systemd: se parará al cerrar la sesión).",
        "Rotator started (without systemd: it stops when you log out).",
    ),
    ("vertical", "portrait"),
    ("horizontal", "landscape"),
    ("Pantalla {}", "Screen {}"),
    ("El selector se abre con {}.", "The picker opens with {}."),
    (
        "El selector ya no tiene atajo.",
        "The picker no longer has a shortcut.",
    ),
    ("Pantalla {} ajustada.", "Screen {} updated."),
    (
        "Extendido: pon un fondo en «Todas las pantallas» para que cruce los monitores.",
        "Spanned: set a wallpaper on “All screens” so it crosses the monitors.",
    ),
    (
        "Cada pantalla vuelve a dibujar su fondo entero.",
        "Each screen draws its whole wallpaper again.",
    ),
    (
        "«{}» agregado a la biblioteca. Pulsa «Poner» para usarlo.",
        "“{}” added to the library. Press “Set” to use it.",
    ),
    ("Fondo puesto.", "Wallpaper set."),
    ("Reproduciendo «{}».", "Playing “{}”."),
    (
        "Playlist detenida; el fondo se queda.",
        "Playlist stopped; the wallpaper stays.",
    ),
    (
        "Escritorio restaurado como estaba.",
        "Desktop restored as it was.",
    ),
    (
        "Playlist «{}» creada: añade fondos desde la biblioteca.",
        "Playlist “{}” created: add wallpapers from the library.",
    ),
    ("Playlist renombrada.", "Playlist renamed."),
    ("Playlist «{}» borrada.", "Playlist “{}” deleted."),
    ("Ajustes guardados.", "Settings saved."),
    (
        "Vuelve a usar el tiempo de Wallpaper Engine.",
        "Back to Wallpaper Engine's timing.",
    ),
    ("elige la playlist de destino", "choose the target playlist"),
    ("Ya estaba en «{}».", "Already in “{}”."),
    ("Añadido a «{}».", "Added to “{}”."),
    ("Quitado de la playlist.", "Removed from the playlist."),
    ("Todas las pantallas", "All screens"),
    ("Todas las etiquetas", "All tags"),
    (
        "No encuentro fondos de Wallpaper Engine en {}. Indica tu carpeta de Steam en ~/.config/wallux/config.toml (steam = \"…\").",
        "I can't find Wallpaper Engine wallpapers in {}. Set your Steam folder in ~/.config/wallux/config.toml (steam = \"…\").",
    ),
    // Selector.
    ("  ·  ★ solo favoritos", "  ·  ★ favorites only"),
    (
        "{}  ·  Tipo: {}  ·  Orden: {}{}",
        "{}  ·  Type: {}  ·  Sort: {}{}",
    ),
    ("Proyecto propio", "Your own project"),
    (
        "Incluido con Wallpaper Engine",
        "Included with Wallpaper Engine",
    ),
    ("sin etiquetas", "no tags"),
    ("\n★ Favorito", "\n★ Favorite"),
    (
        "Tipo: {}\nEtiquetas: {}\nOrigen: {}\nId: {}\nCarpeta: {}{}",
        "Type: {}\nTags: {}\nSource: {}\nId: {}\nFolder: {}{}",
    ),
    (
        "Colores de «{}» puestos ({}). «wallux tema --quitar» devuelve los de antes.",
        "Colors from “{}” applied ({}). “wallux tema --quitar” brings back the old ones.",
    ),
    ("oscuro", "dark"),
    ("claro", "light"),
    ("no hay ningún fondo elegido", "no wallpaper is selected"),
];

#[cfg(test)]
mod pruebas {
    use super::*;

    fn entorno<'a>(pares: &'a [(&'a str, &'a str)]) -> impl Fn(&str) -> Option<String> + 'a {
        move |clave| {
            pares
                .iter()
                .find(|(k, _)| *k == clave)
                .map(|(_, v)| (*v).to_owned())
        }
    }

    #[test]
    fn lee_el_idioma_como_gettext() {
        assert_eq!(
            del_entorno(entorno(&[("LANG", "es_CR.UTF-8")])),
            Idioma::Espanol
        );
        assert_eq!(
            del_entorno(entorno(&[("LANG", "en_US.UTF-8")])),
            Idioma::Ingles
        );
        assert_eq!(
            del_entorno(entorno(&[("LANG", "de_DE.UTF-8")])),
            Idioma::Ingles
        );
        // LANGUAGE manda sobre LANG, y de su lista cuenta el primero.
        assert_eq!(
            del_entorno(entorno(&[("LANGUAGE", "es:en"), ("LANG", "en_US.UTF-8")])),
            Idioma::Espanol
        );
        assert_eq!(
            del_entorno(entorno(&[
                ("LANGUAGE", ""),
                ("LC_ALL", "en_GB.UTF-8"),
                ("LANG", "es_ES")
            ])),
            Idioma::Ingles
        );
        assert_eq!(del_entorno(entorno(&[("LANG", "C")])), Idioma::Ingles);
        assert_eq!(del_entorno(entorno(&[])), Idioma::Espanol);
        // «et» (estonio) no es español aunque empiece parecido.
        assert_eq!(del_entorno(entorno(&[("LANG", "et_EE")])), Idioma::Ingles);
    }

    #[test]
    fn la_tabla_conserva_los_huecos() {
        let mut vistos = std::collections::HashSet::new();
        for (es, en) in INGLES_DE {
            assert!(vistos.insert(es), "repetido: {es}");
            assert_eq!(es.matches("{}").count(), en.matches("{}").count(), "{es}");
        }
    }

    #[test]
    fn rellena_los_huecos_en_orden() {
        // Sin fijar idioma: español.
        assert_eq!(trf("Pantalla {} ajustada.", &[&2]), "Pantalla 2 ajustada.");
        assert_eq!(tr("texto que no está"), "texto que no está");
    }
}
