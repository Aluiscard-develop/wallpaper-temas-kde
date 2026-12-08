//! Recorre la ventana con el backend de pruebas de Slint: sin pantalla, sin D-Bus y sin rotador.

use std::path::Path;
use std::rc::Rc;
use std::sync::{Arc, Mutex};

use i_slint_backend_testing::ElementHandle;
use kde::{PLUGIN, Shell};
use nucleo::Resultado;
use nucleo::rutas::Rutas;
use serde_json::{Value, json};
use slint::{ComponentHandle, Model};
use wegestor_ventana::{Opciones, Ventana, montar};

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
                e["workshop"] = v["WallpaperWorkShopId"].clone();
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

#[test]
#[allow(clippy::too_many_lines)] // un recorrido de punta a punta se lee mejor de corrido
fn recorrido_por_la_ventana() {
    i_slint_backend_testing::init_integration_test_with_mock_time();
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
        config: dir.path().join("config/wegestor"),
        estado: dir.path().join("estado"),
        cache: dir.path().join("cache"),
        runtime: dir.path().join("run"),
        config_usuario: dir.path().join("config"),
    };
    let escritorios = Arc::new(Mutex::new(vec![
        json!({"id": 500, "pantalla": 0, "plugin": PLUGIN, "fuente": "file:/x/1/f+scene", "workshop": "1", "aleatorio": "true"}),
        json!({"id": 501, "pantalla": 1, "plugin": PLUGIN, "fuente": "", "workshop": "", "aleatorio": "false"}),
    ]));
    let compartido = escritorios.clone();
    let (ui, _temporizador) = montar(Opciones {
        rutas: rutas.clone(),
        shell: Rc::new(move || Box::new(PlasmaFalso(compartido.clone()))),
        miniaturas: false,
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

    // Restaurar devuelve el fondo original.
    ui.invoke_restaurar();
    assert!(!ui.get_mensaje_error(), "{}", ui.get_mensaje());
    assert!(!ui.get_hay_respaldo());
    assert_eq!(escritorios.lock().unwrap()[1]["workshop"], "");
    ui.hide().unwrap();
}
