//! Recorre la ventana con el backend de pruebas de Slint: sin pantalla, sin D-Bus y sin rotador.

use std::path::Path;
use std::rc::Rc;
use std::sync::{Arc, Mutex};

use i_slint_backend_testing::ElementHandle;
use kde::{PLUGIN, Shell};
use nucleo::Resultado;
use nucleo::rutas::Rutas;
use serde_json::{Value, json};
use slint::platform::{Key, WindowEvent};
use slint::{ComponentHandle, Model};
use wallux_ventana::{Opciones, OpcionesSelector, Ventana, montar, montar_selector};

#[derive(Clone)]
struct PlasmaFalso(Arc<Mutex<Vec<Value>>>);

impl Shell for PlasmaFalso {
    fn evaluar(&self, script: &str) -> Resultado<String> {
        let mut escritorios = self.0.lock().unwrap();
        let Some(inicio) = script.find("var C=") else {
            return Ok(Value::Array(escritorios.clone()).to_string());
        };
        let fin = script.find(";var n=0").unwrap();
        let cambios: Value = serde_json::from_str(&script[inicio + 6..fin]).unwrap();
        for (id, v) in cambios.as_object().unwrap() {
            if let Some(e) = escritorios
                .iter_mut()
                .find(|e| e["id"].as_i64() == id.parse().ok())
            {
                if let Some(w) = v.get("WallpaperWorkShopId") {
                    e["workshop"] = w.clone();
                }
                for (clave, campo) in [
                    ("Fps", "fps"),
                    ("DisplayMode", "modo"),
                    ("Volume", "volumen"),
                ] {
                    if let Some(x) = v.get(clave) {
                        e[campo] = x.clone();
                    }
                }
                for (clave, campo) in [("MuteAudio", "silencio"), ("SpanScreens", "extender")] {
                    if let Some(x) = v.get(clave) {
                        e[campo] = json!(x.to_string());
                    }
                }
            }
        }
        Ok("1".into())
    }
}

fn proyecto(carpeta: &Path, titulo: &str, tipo: &str, etiquetas: &[&str]) {
    std::fs::create_dir_all(carpeta).unwrap();
    let datos = json!({"title": titulo, "type": tipo, "file": "f", "tags": etiquetas});
    std::fs::write(carpeta.join("project.json"), datos.to_string()).unwrap();
}

fn titulos(ui: &Ventana) -> Vec<String> {
    ui.get_tarjetas()
        .iter()
        .map(|t| t.titulo.to_string())
        .collect()
}

fn playlists(ui: &Ventana) -> Vec<String> {
    ui.get_playlists()
        .iter()
        .map(|p| p.nombre.to_string())
        .collect()
}

struct Entorno {
    _dir: tempfile::TempDir,
    rutas: Rutas,
    escritorios: Arc<Mutex<Vec<Value>>>,
}

impl Entorno {
    fn nuevo() -> Self {
        let dir = tempfile::TempDir::new().unwrap();
        let steam = dir.path().join("steam");
        let workshop = steam.join("steamapps/workshop/content/431960");
        proyecto(
            &workshop.join("111"),
            "Ciudad de noche",
            "scene",
            &["Anime", "Cyberpunk"],
        );
        proyecto(&workshop.join("222"), "Bosque", "video", &["Anime"]);
        proyecto(&workshop.join("333"), "Reloj web", "web", &[]);
        let we = steam.join("steamapps/common/wallpaper_engine");
        std::fs::create_dir_all(&we).unwrap();
        let item = |id: &str| format!("Z:{}/{id}/f", workshop.display());
        let config = json!({"u": {"general": {"playlists": [
            {"name": "Fondoslinux", "items": [item("111"), item("999")], "settings": {"delay": 60, "order": "random"}}
        ]}}});
        std::fs::write(we.join("config.json"), config.to_string()).unwrap();
        let rutas = Rutas {
            steam,
            config: dir.path().join("config/wallux"),
            estado: dir.path().join("estado"),
            cache: dir.path().join("cache"),
            datos: dir.path().join("datos"),
            runtime: dir.path().join("run"),
            config_usuario: dir.path().join("config"),
        };
        let escritorios = Arc::new(Mutex::new(vec![
            json!({"id": 500, "pantalla": 0, "plugin": PLUGIN, "fuente": "file:/x/1/f+scene", "workshop": "1", "aleatorio": "true"}),
            json!({"id": 501, "pantalla": 1, "plugin": PLUGIN, "fuente": "", "workshop": "", "aleatorio": "false",
                   "modo": 1, "fps": 15, "silencio": "true", "volumen": 100, "extender": "false", "tam": [1080, 1920]}),
        ]));
        Self {
            _dir: dir,
            rutas,
            escritorios,
        }
    }

    fn shell(&self) -> wallux_ventana::Fabrica {
        let compartido = self.escritorios.clone();
        Rc::new(move || Box::new(PlasmaFalso(compartido.clone())))
    }
}

/// Apunta lo que se pediría a Steam o a la papelera.
/// El segundo campo es lo que «elegiría» el diálogo de agregar fondo.
#[derive(Default)]
struct SistemaFalso(
    std::cell::RefCell<Vec<String>>,
    std::cell::RefCell<Option<std::path::PathBuf>>,
);

impl wallux::desinstalar::Sistema for SistemaFalso {
    fn abrir(&self, url: &str) -> nucleo::Resultado<()> {
        self.0.borrow_mut().push(url.to_owned());
        Ok(())
    }

    fn a_la_papelera(&self, ruta: &std::path::Path) -> nucleo::Resultado<()> {
        self.0.borrow_mut().push(ruta.display().to_string());
        Ok(())
    }

    fn elegir_fondo(&self) -> nucleo::Resultado<Option<std::path::PathBuf>> {
        Ok(self.1.borrow_mut().take())
    }
}

/// kglobalaccel de mentira: rechaza Meta+L como si ya lo usara otra acción.
#[derive(Default)]
struct AtajosFalsos(std::cell::RefCell<Vec<i32>>);

impl kde::atajo::GlobalAccel for AtajosFalsos {
    fn registrar(&self) -> nucleo::Resultado<()> {
        Ok(())
    }
    fn leer(&self) -> nucleo::Resultado<Vec<i32>> {
        Ok(self.0.borrow().clone())
    }
    fn poner(&self, teclas: &[i32]) -> nucleo::Resultado<Vec<i32>> {
        let ocupada = kde::atajo::interpretar("Meta+L").unwrap();
        let libres: Vec<i32> = teclas.iter().copied().filter(|&t| t != ocupada).collect();
        self.0.replace(libres.clone());
        Ok(libres)
    }
}

/// Esquema de color de Plasma de mentira: recuerda el último aplicado.
#[derive(Default)]
struct ColoresFalsos(std::cell::RefCell<Option<String>>);

impl kde::colores::Colores for ColoresFalsos {
    fn actual(&self) -> nucleo::Resultado<Option<String>> {
        Ok(self.0.borrow().clone())
    }
    fn instalar(&self, _nombre: &str, _contenido: &str) -> nucleo::Resultado<()> {
        Ok(())
    }
    fn aplicar(&self, nombre: &str) -> nucleo::Resultado<()> {
        self.0.replace(Some(nombre.to_owned()));
        Ok(())
    }
}

/// Slint solo admite iniciar la plataforma una vez por proceso: un único test recorre todo.
#[test]
fn interfaz() {
    i_slint_backend_testing::init_integration_test_with_mock_time();
    recorrido_por_la_ventana();
    ajustes_de_un_fondo();
    selector_con_teclado();
    en_ingles();
}

/// Con el sistema en inglés, la ventana sale en inglés: lo de Slint y lo que pone Rust.
fn en_ingles() {
    use wallux_ventana::idioma::{self, Idioma};
    idioma::fijar(Idioma::Ingles);
    let e = Entorno::nuevo();
    let (ui, _temporizador) = montar(Opciones {
        rutas: e.rutas.clone(),
        shell: e.shell(),
        miniaturas: false,
        sistema: Rc::new(SistemaFalso::default()),
        atajos: Rc::new(AtajosFalsos::default()),
    })
    .unwrap();
    ui.window().set_size(slint::LogicalSize::new(1180.0, 760.0));
    ui.show().unwrap();
    assert_eq!(ui.get_vista_titulo(), "Library");
    assert_eq!(ui.get_pantallas().row_data(0).unwrap(), "All screens");
    assert!(
        ElementHandle::find_by_accessible_label(&ui, "Create")
            .next()
            .is_some(),
        "el botón «Crear» no sale traducido"
    );
    assert!(
        ElementHandle::find_by_accessible_label(&ui, "Crear")
            .next()
            .is_none()
    );
    ui.hide().unwrap();
    idioma::fijar(Idioma::Espanol);
}

/// Los ajustes de un fondo: se ven según su tipo, se guardan aparte y se devuelven a lo original.
fn ajustes_de_un_fondo() {
    let e = Entorno::nuevo();
    let carpeta = e.rutas.steam.join("steamapps/workshop/content/431960/333");
    let datos = json!({"title": "Reloj web", "type": "web", "file": "f", "general": {"properties": {
        "titulo": {"type": "text", "text": "<b>Reloj</b>", "order": 0},
        "color": {"type": "color", "text": "Color", "value": "1 0 0", "order": 1},
        "vel": {"type": "slider", "text": "Velocidad", "value": 1, "min": 0, "max": 2, "order": 2},
        "segundos": {"type": "bool", "text": "Segundos", "value": false, "order": 3},
        "estilo": {"type": "combo", "text": "Estilo", "value": "a", "order": 4,
                   "options": [{"label": "Analógico", "value": "a"}, {"label": "Digital", "value": "d"}]},
        "aguja": {"type": "color", "text": "Aguja", "value": "0 0 0", "order": 5, "condition": "estilo.value == 'a'"}
    }}});
    std::fs::write(carpeta.join("project.json"), datos.to_string()).unwrap();
    let (ui, _temporizador) = montar(Opciones {
        rutas: e.rutas.clone(),
        shell: e.shell(),
        miniaturas: false,
        sistema: Rc::new(SistemaFalso::default()),
        atajos: Rc::new(AtajosFalsos::default()),
    })
    .unwrap();
    ui.window().set_size(slint::LogicalSize::new(1180.0, 760.0));
    ui.show().unwrap();
    ui.set_seleccion("333".into());
    ElementHandle::find_by_accessible_label(&ui, "Ajustes del fondo")
        .next()
        .unwrap()
        .invoke_accessible_default_action();
    assert_eq!(ui.get_vista(), -3);
    let filas = |ui: &Ventana| -> Vec<(String, i32, String)> {
        ui.get_lista_propiedades()
            .iter()
            .map(|p| (p.clave.to_string(), p.tipo, p.valor.to_string()))
            .collect()
    };
    let claves = |ui: &Ventana| filas(ui).into_iter().map(|f| f.0).collect::<Vec<_>>();
    assert_eq!(
        claves(&ui),
        ["titulo", "color", "vel", "segundos", "estilo", "aguja"]
    );
    assert_eq!(filas(&ui)[1], ("color".into(), 3, "#ff0000".into()));

    ui.invoke_cambiar_propiedad("estilo".into(), "1".into());
    ui.invoke_cambiar_propiedad("vel".into(), "1.5".into());
    ui.invoke_cambiar_propiedad("color".into(), "rgb 0 0 255".into());
    ui.invoke_cambiar_propiedad("segundos".into(), "si".into());
    assert_eq!(
        claves(&ui),
        ["titulo", "color", "vel", "segundos", "estilo"],
        "la aguja solo en analógico"
    );
    let guardado = nucleo::ajustes_fondo::cargar(&nucleo::ajustes_fondo::ruta(&e.rutas, "333"));
    assert_eq!(
        Value::Object(guardado),
        json!({"estilo": "d", "vel": 1.5, "color": "0.0000 0.0000 1.0000", "segundos": true})
    );
    assert!(ui.get_lista_propiedades().row_data(2).unwrap().cambiada);
    ui.invoke_cambiar_propiedad("vel".into(), "9".into());
    assert!(ui.get_mensaje_error(), "fuera de rango");
    ui.invoke_propiedad_original("vel".into());
    assert!(!ui.get_lista_propiedades().row_data(2).unwrap().cambiada);
    ui.invoke_propiedad_original("".into());
    assert!(!nucleo::ajustes_fondo::ruta(&e.rutas, "333").exists());
    ui.invoke_cerrar_ajustes();
    assert_eq!(ui.get_vista(), -1);
    let datos_fondo = std::fs::read_to_string(carpeta.join("project.json")).unwrap();
    assert_eq!(datos_fondo, datos.to_string(), "el project.json no se toca");
    ui.hide().unwrap();
}

#[allow(clippy::too_many_lines)] // un recorrido de punta a punta se lee mejor de corrido
fn recorrido_por_la_ventana() {
    let e = Entorno::nuevo();
    let (rutas, escritorios) = (e.rutas.clone(), e.escritorios.clone());
    let sistema = Rc::new(SistemaFalso::default());
    let (ui, _temporizador) = montar(Opciones {
        rutas: rutas.clone(),
        shell: e.shell(),
        miniaturas: false,
        sistema: sistema.clone(),
        atajos: Rc::new(AtajosFalsos(std::cell::RefCell::new(vec![234_881_111]))),
    })
    .unwrap();
    ui.window().set_size(slint::LogicalSize::new(1180.0, 760.0));
    ui.show().unwrap();

    // Biblioteca, ordenada por título; selector de pantallas con las dos que usan el plugin.
    assert_eq!(titulos(&ui), ["Bosque", "Ciudad de noche", "Reloj web"]);
    assert_eq!(ui.get_total(), 3);
    let pantallas: Vec<String> = ui.get_pantallas().iter().map(|p| p.to_string()).collect();
    assert_eq!(
        pantallas,
        ["Todas las pantallas", "Pantalla 0", "Pantalla 1"]
    );
    assert_eq!(ui.get_etiquetas().row_data(1).unwrap(), "Anime (2)");
    assert!(!ui.get_rotador_activo());

    // Filtros: texto sin tildes, tipo y etiqueta.
    ui.invoke_buscar("CIUDAD".into());
    assert_eq!(titulos(&ui), ["Ciudad de noche"]);
    ui.invoke_buscar("".into());
    ui.invoke_filtrar_tipo(2);
    assert_eq!(titulos(&ui), ["Bosque"]);
    ui.invoke_filtrar_tipo(0);
    ui.invoke_filtrar_etiqueta(2);
    assert_eq!(titulos(&ui), ["Ciudad de noche"]);
    ui.invoke_filtrar_etiqueta(0);

    // Seleccionar una tarjeta con la acción accesible y ponerla en la pantalla 1.
    let tarjeta = ElementHandle::find_by_accessible_label(&ui, "Bosque")
        .next()
        .unwrap();
    tarjeta.invoke_accessible_default_action();
    assert_eq!(ui.get_seleccion(), "222");
    ui.invoke_elegir_pantalla(2);
    ui.invoke_poner("222".into());
    assert!(!ui.get_mensaje_error(), "{}", ui.get_mensaje());
    let puesto: Vec<String> = escritorios
        .lock()
        .unwrap()
        .iter()
        .map(|e| e["workshop"].to_string())
        .collect();
    assert_eq!(puesto, ["\"1\"", "\"222\""]);
    assert!(ui.get_hay_respaldo());
    assert!(ui.get_tarjetas().iter().any(|t| t.id == "222" && t.actual));

    // Sin rotador, reproducir avisa en vez de fallar en silencio.
    ui.invoke_abrir_vista(0);
    assert_eq!(ui.get_vista_titulo(), "Fondoslinux");
    assert_eq!(titulos(&ui), ["Ciudad de noche"]);
    ui.invoke_reproducir();
    assert!(ui.get_mensaje_error());
    assert!(ui.get_mensaje().contains("Iniciar rotador"));

    // Playlist propia: crear, añadir, ajustar, renombrar, quitar y borrar.
    ui.invoke_crear_playlist("  Mía ".into());
    assert_eq!(playlists(&ui), ["Fondoslinux", "Mía"]);
    assert!(ui.get_vista_propia());
    ui.invoke_crear_playlist("Mía".into());
    assert!(ui.get_mensaje().contains("ya existe"));
    ui.invoke_anadir_a(0, "333".into());
    ui.invoke_anadir_a(0, "111".into());
    ui.invoke_anadir_a(0, "111".into());
    assert!(ui.get_mensaje().contains("Ya estaba"));
    assert_eq!(titulos(&ui), ["Reloj web", "Ciudad de noche"]);
    ui.invoke_ajustar_playlist(5, 1);
    assert_eq!((ui.get_vista_intervalo(), ui.get_vista_orden()), (5, 1));
    ui.invoke_renombrar_playlist("Noches".into());
    assert_eq!(ui.get_vista_titulo(), "Noches");
    ui.invoke_quitar("333".into());
    assert_eq!(titulos(&ui), ["Ciudad de noche"]);
    let guardado = std::fs::read_to_string(rutas.playlists_propias()).unwrap();
    assert!(guardado.contains("nombre = \"Noches\"") && guardado.contains("intervalo_min = 5"));
    ui.invoke_borrar_playlist();
    assert_eq!(playlists(&ui), ["Fondoslinux"]);
    assert_eq!(ui.get_vista(), -1);

    // Playlist de Wallpaper Engine: su tiempo se cambia en Wallux sin tocar config.json.
    let config_we = rutas.config_we();
    let config_antes = std::fs::read(&config_we).unwrap();
    ui.invoke_abrir_vista(0);
    assert!(!ui.get_vista_propia() && !ui.get_vista_ajustada());
    ui.invoke_ajustar_playlist(3, 1);
    assert!(!ui.get_mensaje_error(), "{}", ui.get_mensaje());
    assert!(ui.get_vista_ajustada());
    assert_eq!((ui.get_vista_intervalo(), ui.get_vista_orden()), (3, 1));
    assert!(ui.get_vista_detalle().contains("cada 3 min"));
    assert_eq!(std::fs::read(&config_we).unwrap(), config_antes);
    ui.invoke_intervalo_original();
    assert!(!ui.get_vista_ajustada());
    assert_ne!(ui.get_vista_intervalo(), 3);

    // Pantallas: se ven con su forma y sus ajustes; cambiar uno lo aplica solo en esa pantalla.
    ui.invoke_abrir_pantallas();
    assert_eq!(ui.get_vista(), -2);

    // Atajo del selector: se lee de KDE, se cambia y, si otra acción lo usa, se queda el de antes.
    assert_eq!(ui.get_atajo(), "Ctrl+Alt+Mayús+W");
    ui.invoke_cambiar_atajo("meta+f9".into());
    assert!(!ui.get_mensaje_error(), "{}", ui.get_mensaje());
    assert_eq!(ui.get_atajo(), "Meta+F9");
    ui.invoke_cambiar_atajo("Meta+L".into());
    assert!(ui.get_mensaje().contains("otra acción"));
    assert_eq!(ui.get_atajo(), "Meta+F9");
    ui.invoke_cambiar_atajo("W".into());
    assert!(ui.get_mensaje_error());
    ui.invoke_quitar_atajo();
    assert_eq!(ui.get_atajo(), "");
    let lista: Vec<_> = ui.get_lista_pantallas().iter().collect();
    assert_eq!(lista.len(), 2);
    assert_eq!(lista[1].detalle, "1080 × 1920 · vertical");
    assert!(lista[1].proporcion > 1.0);
    assert_eq!((lista[1].encaje, lista[1].fps), (1, 15));
    ui.invoke_ajustar_pantalla(1, 2, 30, false, 40);
    assert!(!ui.get_mensaje_error(), "{}", ui.get_mensaje());
    {
        let e = escritorios.lock().unwrap();
        assert_eq!(
            (e[1]["fps"].clone(), e[1]["modo"].clone()),
            (json!(30), json!(2))
        );
        assert_eq!(e[1]["silencio"], "false");
    }
    assert_eq!(ui.get_lista_pantallas().row_data(1).unwrap().fps, 30);
    ui.invoke_ajustar_pantalla(1, 2, 3, false, 40);
    assert!(ui.get_mensaje_error(), "FPS fuera de rango");
    ui.invoke_extender(true);
    assert!(ui.get_extendido());
    ui.invoke_abrir_vista(-1);
    assert_eq!(ui.get_vista(), -1);

    // Restaurar devuelve el fondo original y los ajustes de pantalla.
    ui.invoke_restaurar();
    assert!(!ui.get_mensaje_error(), "{}", ui.get_mensaje());
    assert!(!ui.get_hay_respaldo());
    assert_eq!(escritorios.lock().unwrap()[1]["workshop"], "");
    assert_eq!(escritorios.lock().unwrap()[1]["fps"], 15);
    assert_eq!(escritorios.lock().unwrap()[1]["extender"], "false");

    // Desinstalar pide un segundo clic; el del Workshop se oculta y se abre su página de Steam.
    ElementHandle::find_by_accessible_label(&ui, "Reloj web")
        .next()
        .unwrap()
        .invoke_accessible_default_action();
    let boton = || {
        ElementHandle::find_by_accessible_label(&ui, "Desinstalar")
            .next()
            .unwrap()
    };
    boton().invoke_accessible_default_action();
    assert_eq!(
        titulos(&ui).len(),
        3,
        "el primer clic solo pide confirmación"
    );
    boton().invoke_accessible_default_action();
    assert!(!ui.get_mensaje_error(), "{}", ui.get_mensaje());
    assert!(ui.get_mensaje().contains("Desuscribirse"));
    assert_eq!(titulos(&ui), ["Bosque", "Ciudad de noche"]);
    assert_eq!(*sistema.0.borrow(), ["steam://url/CommunityFilePage/333"]);
    assert_eq!(ui.get_seleccion(), "");

    // Agregar un vídeo propio: se copia a la carpeta de Wallux y queda elegido. Cancelar el
    // diálogo no hace nada.
    let agregar = || {
        ElementHandle::find_by_accessible_label(&ui, "Agregar fondo")
            .next()
            .unwrap()
            .invoke_accessible_default_action();
    };
    agregar();
    assert_eq!(titulos(&ui).len(), 2);
    assert!(!rutas.fondos_agregados().exists());
    let video = rutas.datos.with_file_name("Mar en calma.mp4");
    std::fs::create_dir_all(video.parent().unwrap()).unwrap();
    std::fs::write(&video, b"mp4").unwrap();
    *sistema.1.borrow_mut() = Some(video);
    agregar();
    assert!(!ui.get_mensaje_error(), "{}", ui.get_mensaje());
    assert_eq!(titulos(&ui), ["Bosque", "Ciudad de noche", "Mar en calma"]);
    assert_eq!(ui.get_seleccion(), "wallux-mar-en-calma");
    assert!(
        rutas
            .fondos_agregados()
            .join("wallux-mar-en-calma/video.mp4")
            .is_file()
    );
    ElementHandle::find_by_accessible_label(&ui, "Abrir el Workshop")
        .next()
        .unwrap()
        .invoke_accessible_default_action();
    assert_eq!(
        sistema.0.borrow().last().unwrap(),
        "steam://url/SteamWorkshopPage/431960"
    );
    ui.hide().unwrap();
}

fn tecla(ui: &wallux_ventana::Selector, tecla: Key) {
    let texto: slint::SharedString = tecla.into();
    ui.window().dispatch_event(WindowEvent::KeyPressed {
        text: texto.clone(),
    });
    ui.window()
        .dispatch_event(WindowEvent::KeyReleased { text: texto });
}

fn teclear(ui: &wallux_ventana::Selector, texto: &str) {
    for c in texto.chars() {
        let texto: slint::SharedString = c.to_string().into();
        ui.window().dispatch_event(WindowEvent::KeyPressed {
            text: texto.clone(),
        });
        ui.window()
            .dispatch_event(WindowEvent::KeyReleased { text: texto });
    }
}

fn con_modificador(ui: &wallux_ventana::Selector, modificador: Key, tecla_: Key) {
    let m: slint::SharedString = modificador.into();
    ui.window()
        .dispatch_event(WindowEvent::KeyPressed { text: m.clone() });
    tecla(ui, tecla_);
    ui.window()
        .dispatch_event(WindowEvent::KeyReleased { text: m });
}

fn favoritos(ui: &wallux_ventana::Selector) -> Vec<bool> {
    ui.get_cartas().iter().map(|c| c.favorito).collect()
}

/// Favoritos, tipo, búsqueda, orden, detalles, azar y rejilla. Empieza y acaba en «Ciudad de
/// noche» (posición 1 de la biblioteca).
fn vista_del_selector(ui: &wallux_ventana::Selector, rutas: &Rutas) {
    teclear(ui, "f");
    assert_eq!(favoritos(ui), [false, true, false]);
    let guardadas = nucleo::selector::Preferencias::leer(&rutas.selector()).unwrap();
    assert!(guardadas.es_favorito("111"));
    teclear(ui, "F");
    assert_eq!(ui.get_cartas().row_count(), 1, "solo favoritos");
    assert!(ui.get_filtros().contains("solo favoritos"));
    teclear(ui, "F");
    assert_eq!(ui.get_cartas().row_count(), 3);
    assert_eq!(ui.get_actual(), 1, "se queda en el elegido");

    tecla(ui, Key::Tab);
    assert!(ui.get_filtros().contains("Tipo: Escena"));
    assert_eq!(ui.get_cartas().row_count(), 1);
    for _ in 0..3 {
        tecla(ui, Key::Tab);
    }
    assert!(ui.get_filtros().contains("Tipo: todos"));
    assert_eq!(ui.get_cartas().row_count(), 3);

    teclear(ui, "/");
    assert!(ui.get_buscando());
    teclear(ui, "reloj");
    assert_eq!(ui.get_cartas().row_count(), 1);
    assert_eq!(ui.get_cartas().row_data(0).unwrap().titulo, "Reloj web");
    tecla(ui, Key::Return);
    assert!(!ui.get_buscando());
    assert_eq!(ui.get_busqueda(), "reloj");
    teclear(ui, "/");
    tecla(ui, Key::Escape);
    assert!(!ui.get_buscando());
    assert_eq!(ui.get_busqueda(), "");
    assert_eq!(ui.get_cartas().row_count(), 3);
    assert_eq!(ui.get_actual(), 2, "sigue en Reloj web");
    tecla(ui, Key::LeftArrow);

    con_modificador(ui, Key::Alt, Key::RightArrow);
    assert!(ui.get_filtros().contains("Orden: nombre"));
    con_modificador(ui, Key::Alt, Key::LeftArrow);
    assert!(ui.get_filtros().contains("Orden: el de la lista"));

    teclear(ui, " ");
    assert!(ui.get_volteada());
    assert!(ui.get_detalles().contains("Cyberpunk"));
    tecla(ui, Key::Escape);
    assert!(
        !ui.get_volteada(),
        "Esc da la vuelta a la tarjeta sin cerrar"
    );

    teclear(ui, "t");
    assert!(
        ui.get_mensaje().contains("no tiene vista previa"),
        "{}",
        ui.get_mensaje()
    );
    ui.set_mensaje("".into());

    teclear(ui, "r");
    assert_ne!(ui.get_actual(), 1, "al azar, otro distinto");
    tecla(ui, Key::Home);

    teclear(ui, "m");
    assert!(ui.get_rejilla());
    assert!(ui.get_columnas() > 2);
    tecla(ui, Key::DownArrow);
    assert_eq!(ui.get_actual(), 2, "una fila abajo, sin pasar del último");
    tecla(ui, Key::UpArrow);
    assert_eq!(ui.get_actual(), 0);
    assert_eq!(
        ui.get_lista(),
        "Biblioteca",
        "en la rejilla ↑ ↓ no cambian de lista"
    );
    // Profundidad, abanico, rueda, panal (con filas otra vez) y pila; de vuelta al carrusel.
    for modo in 2..=6 {
        teclear(ui, "m");
        assert_eq!(ui.get_modo(), modo);
        assert_eq!(ui.get_cuadricula(), modo == 5);
        tecla(ui, Key::RightArrow);
        tecla(ui, Key::LeftArrow);
        assert_eq!(ui.get_actual(), 0);
    }
    teclear(ui, "m");
    assert!(!ui.get_rejilla());
    teclear(ui, "m");
    teclear(ui, "M");
    assert_eq!(ui.get_modo(), 0);
    let guardadas = nucleo::selector::Preferencias::leer(&rutas.selector()).unwrap();
    assert_eq!(guardadas.modo, nucleo::selector::Modo::Carrusel);

    teclear(ui, "a");
    assert!(ui.get_mensaje().contains("subir"), "{}", ui.get_mensaje());
    teclear(ui, "A");
    assert!(ui.get_mensaje().contains("al azar"), "{}", ui.get_mensaje());
    let guardadas = nucleo::selector::Preferencias::leer(&rutas.selector()).unwrap();
    assert_eq!(guardadas.entrada, nucleo::selector::Entrada::Subir);
    assert_eq!(guardadas.al_poner, nucleo::selector::AlPoner::Azar);
    ui.set_mensaje("".into());
    tecla(ui, Key::RightArrow);
}

fn selector_con_teclado() {
    let e = Entorno::nuevo();
    let ui = montar_selector(OpcionesSelector {
        rutas: e.rutas.clone(),
        shell: e.shell(),
        pantalla: Some(1),
        miniaturas: false,
        colores: Rc::new(ColoresFalsos::default()),
    })
    .unwrap();
    ui.window()
        .set_size(slint::LogicalSize::new(1920.0, 1080.0));
    ui.show().unwrap();
    assert_eq!(ui.get_pantalla(), "Pantalla 1");
    assert_eq!(ui.get_lista(), "Biblioteca");
    assert_eq!(ui.get_actual(), 0);
    assert_eq!(ui.get_cartas().row_count(), 3);

    tecla(&ui, Key::RightArrow);
    tecla(&ui, Key::RightArrow);
    tecla(&ui, Key::RightArrow);
    assert_eq!(ui.get_actual(), 2, "no pasa del último");
    tecla(&ui, Key::LeftArrow);
    assert_eq!(
        ui.get_cartas().row_data(1).unwrap().titulo,
        "Ciudad de noche"
    );

    tecla(&ui, Key::DownArrow);
    assert_eq!(ui.get_lista(), "Fondoslinux (Wallpaper Engine)");
    assert_eq!(ui.get_cartas().row_count(), 1);
    tecla(&ui, Key::UpArrow);
    assert_eq!(ui.get_lista(), "Biblioteca");
    assert_eq!(ui.get_actual(), 0);

    tecla(&ui, Key::RightArrow);
    assert_eq!(ui.get_actual(), 1, "tras volver a la biblioteca");
    vista_del_selector(&ui, &e.rutas);
    tecla(&ui, Key::Return);
    let puestos: Vec<Value> = e
        .escritorios
        .lock()
        .unwrap()
        .iter()
        .map(|d| d["workshop"].clone())
        .collect();
    assert_eq!(
        puestos,
        [json!("1"), json!("111")],
        "solo cambia la pantalla 1"
    );
    let guardadas = nucleo::selector::Preferencias::leer(&e.rutas.selector()).unwrap();
    assert_eq!(guardadas.recientes, ["111"]);
}
