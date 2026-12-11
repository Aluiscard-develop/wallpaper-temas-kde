use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use kde::{PLUGIN, Plasma, Shell};
use nucleo::protocolo::{EstadoRotador, Peticion};
use nucleo::reproductor::Xorshift;
use nucleo::rutas::Rutas;
use nucleo::{Error, Resultado};
use serde_json::{Value, json};
use tempfile::TempDir;
use wallux::Servicio;

/// Plasma de mentira: dos pantallas, la 0 con el plugin. Aplica los scripts de escritura.
#[derive(Clone)]
struct PlasmaFalso(Arc<Mutex<Vec<Value>>>);

impl PlasmaFalso {
    fn nuevo() -> Self {
        Self(Arc::new(Mutex::new(vec![
            json!({"id": 500, "pantalla": 0, "plugin": PLUGIN,
                   "fuente": "file:$HOME/orig/1/scene.json+scene", "workshop": "1", "aleatorio": "true",
                   "modo": 0, "fps": 15, "silencio": "true", "volumen": 100, "extender": "false"}),
            json!({"id": 501, "pantalla": 1, "plugin": "org.kde.image",
                   "fuente": "", "workshop": "", "aleatorio": "false"}),
        ])))
    }

    fn clave(&self, id: i64, clave: &str) -> String {
        let escritorios = self.0.lock().unwrap();
        let e = escritorios.iter().find(|e| e["id"] == id).unwrap();
        e[clave].as_str().unwrap().to_owned()
    }

    fn clave_num(&self, id: i64, clave: &str) -> i64 {
        let escritorios = self.0.lock().unwrap();
        let e = escritorios.iter().find(|e| e["id"] == id).unwrap();
        e[clave].as_i64().unwrap()
    }

    fn cambiar_a_mano(&self, workshop: &str) {
        let mut escritorios = self.0.lock().unwrap();
        escritorios[0]["workshop"] = json!(workshop);
    }
}

impl Shell for PlasmaFalso {
    fn evaluar(&self, script: &str) -> Resultado<String> {
        let mut escritorios = self.0.lock().unwrap();
        let Some(inicio) = script.find("var C=") else {
            return Ok(Value::Array(escritorios.clone()).to_string());
        };
        let fin = script.find(";var n=0").unwrap();
        let cambios: Value = serde_json::from_str(&script[inicio + 6..fin]).unwrap();
        for (id, valores) in cambios.as_object().unwrap() {
            let e = escritorios
                .iter_mut()
                .find(|e| e["id"].as_i64() == id.parse().ok())
                .unwrap();
            if let Some(q) = valores.get("_plugin") {
                e["plugin"] = q.clone();
            }
            if !kde::es_nuestro(e["plugin"].as_str().unwrap_or("")) {
                continue;
            }
            let mut copiar = |clave: &str, a: &str, texto: bool| {
                if let Some(v) = valores.get(clave) {
                    e[a] = if texto {
                        json!(v.to_string().trim_matches('"'))
                    } else {
                        v.clone()
                    };
                }
            };
            copiar("WallpaperSource", "fuente", false);
            copiar("WallpaperWorkShopId", "workshop", false);
            copiar("RandomizeWallpaper", "aleatorio", true);
            copiar("DisplayMode", "modo", false);
            copiar("Fps", "fps", false);
            copiar("MuteAudio", "silencio", true);
            copiar("Volume", "volumen", false);
            copiar("SpanScreens", "extender", true);
        }
        Ok("1".into())
    }
}

fn proyecto(carpeta: &Path, titulo: &str, tipo: &str, archivo: &str) {
    std::fs::create_dir_all(carpeta).unwrap();
    let datos = json!({"title": titulo, "type": tipo, "file": archivo, "tags": ["Anime"]});
    std::fs::write(carpeta.join("project.json"), datos.to_string()).unwrap();
}

struct Entorno {
    _dir: TempDir,
    rutas: Rutas,
    plasma: PlasmaFalso,
}

impl Entorno {
    fn nuevo() -> Self {
        let dir = TempDir::new().unwrap();
        let raiz = dir.path().to_path_buf();
        let steam = raiz.join("steam");
        let workshop = steam.join("steamapps/workshop/content/431960");
        proyecto(&workshop.join("111"), "Rojo", "scene", "scene.json");
        proyecto(&workshop.join("222"), "Vídeo", "Video", "mi video.mp4");
        proyecto(&workshop.join("333"), "Azul", "web", "index.html");
        let item = |id: &str| format!("Z:{}/{id}/x", workshop.display());
        let config = json!({"usuario": {"general": {"playlists": [{
            "name": "Noche",
            "items": [item("111"), item("222"), item("333"), item("999")],
            "settings": {"delay": 15, "order": "sequential"}
        }]}}});
        let we = steam.join("steamapps/common/wallpaper_engine");
        std::fs::create_dir_all(&we).unwrap();
        std::fs::write(we.join("config.json"), config.to_string()).unwrap();
        let rutas = Rutas {
            steam,
            config: raiz.join("config/wallux"),
            estado: raiz.join("estado"),
            cache: raiz.join("cache"),
            datos: raiz.join("datos"),
            runtime: raiz.join("run"),
            config_usuario: raiz.join("config"),
        };
        Self {
            _dir: dir,
            rutas,
            plasma: PlasmaFalso::nuevo(),
        }
    }

    fn plugins(&self) -> PathBuf {
        let carpeta = self.rutas.estado.join("plugins");
        std::fs::create_dir_all(carpeta.join(kde::PLUGIN)).unwrap();
        std::fs::write(carpeta.join(kde::PLUGIN).join("metadata.json"), "{}").unwrap();
        carpeta
    }

    fn servicio(&self) -> Servicio<PlasmaFalso> {
        let plasma = Plasma::nuevo(
            self.plasma.clone(),
            self.rutas.global_del_plugin(),
            PathBuf::from("/home/u"),
        )
        // Como si el plugin de Wallpaper Engine estuviera instalado, tenga o no el equipo.
        .con_plugins_sistema(self.plugins());
        Servicio::nuevo(self.rutas.clone(), plasma, Box::new(Xorshift::nuevo(7)))
    }
}

fn reproducir(nombre: &str) -> Peticion {
    Peticion::Reproducir {
        playlist: nombre.into(),
        origen: None,
        pantalla: None,
    }
}

fn fondo(estado: &EstadoRotador) -> String {
    estado.fondo.as_ref().unwrap().id.clone()
}

#[test]
fn poner_guarda_respaldo_una_vez_y_restaurar_lo_devuelve() {
    let e = Entorno::nuevo();
    let mut s = e.servicio();
    let estado = s
        .atender(
            Peticion::Poner {
                fondo: "222".into(),
                pantalla: None,
            },
            0,
        )
        .unwrap();
    assert_eq!(fondo(&estado), "222");
    assert!(estado.hay_respaldo);
    assert!(
        e.plasma
            .clave(500, "fuente")
            .ends_with("/222/mi%20video.mp4+video")
    );
    assert_eq!(e.plasma.clave(500, "aleatorio"), "false");
    s.atender(
        Peticion::Poner {
            fondo: "333".into(),
            pantalla: None,
        },
        0,
    )
    .unwrap();

    let estado = s.atender(Peticion::Restaurar, 0).unwrap();
    assert!(!estado.hay_respaldo);
    assert_eq!(
        e.plasma.clave(500, "fuente"),
        "file:/home/u/orig/1/scene.json+scene"
    );
    assert_eq!(e.plasma.clave(500, "workshop"), "1");
    assert_eq!(e.plasma.clave(500, "aleatorio"), "true");
    assert!(matches!(
        s.atender(Peticion::Restaurar, 0),
        Err(Error::Usuario(_))
    ));
}

#[test]
fn errores_de_usuario_claros() {
    let e = Entorno::nuevo();
    let mut s = e.servicio();
    let poner = |fondo: &str, pantalla| Peticion::Poner {
        fondo: fondo.into(),
        pantalla,
    };
    assert!(
        s.atender(poner("999", None), 0)
            .unwrap_err()
            .texto()
            .contains("999")
    );
    assert!(
        s.atender(poner("111", Some(7)), 0)
            .unwrap_err()
            .texto()
            .contains("pantalla 7")
    );
    assert!(
        s.atender(Peticion::Siguiente, 0)
            .unwrap_err()
            .texto()
            .contains("ninguna playlist")
    );
    assert!(
        s.atender(reproducir("Día"), 0)
            .unwrap_err()
            .texto()
            .contains("Noche")
    );
    std::fs::create_dir_all(e.rutas.global_del_plugin().parent().unwrap()).unwrap();
    std::fs::write(e.rutas.global_del_plugin(), r#"{"enabled":true}"#).unwrap();
    assert!(
        s.atender(poner("111", None), 0)
            .unwrap_err()
            .texto()
            .contains("modo global")
    );
}

#[test]
fn reproduce_en_orden_con_temporizador() {
    let e = Entorno::nuevo();
    let mut s = e.servicio();
    let estado = s.atender(reproducir("Noche"), 100).unwrap();
    let info = estado.reproduccion.clone().unwrap();
    assert_eq!(
        (fondo(&estado).as_str(), info.lugar, info.total, info.faltan),
        ("111", 1, 3, 1)
    );
    assert_eq!(info.segundos_restantes, 15 * 60);
    assert_eq!(s.espera(100 + 60), Some(14 * 60));

    s.tick(100 + 60).unwrap();
    assert_eq!(e.plasma.clave(500, "workshop"), "111");
    s.tick(100 + 15 * 60).unwrap();
    assert_eq!(e.plasma.clave(500, "workshop"), "222");

    assert_eq!(fondo(&s.atender(Peticion::Siguiente, 2000).unwrap()), "333");
    assert_eq!(fondo(&s.atender(Peticion::Anterior, 2000).unwrap()), "222");
    assert_eq!(
        fondo(
            &s.atender(
                Peticion::IrA {
                    fondo: "111".into()
                },
                2000
            )
            .unwrap()
        ),
        "111"
    );
    assert!(
        s.atender(
            Peticion::IrA {
                fondo: "999".into()
            },
            2000
        )
        .is_err()
    );

    let estado = s.atender(Peticion::Detener, 2000).unwrap();
    assert!(estado.reproduccion.is_none());
    assert_eq!(e.plasma.clave(500, "workshop"), "111");
    assert_eq!(s.espera(99_999), None);
}

#[test]
fn retoma_tras_reiniciar_y_sigue_cambios_a_mano() {
    let e = Entorno::nuevo();
    {
        let mut s = e.servicio();
        s.atender(reproducir("Noche"), 0).unwrap();
        s.atender(Peticion::Siguiente, 0).unwrap();
    }
    let mut s = e.servicio();
    s.reanudar(0).unwrap();
    let estado = s.atender(Peticion::Estado, 0).unwrap();
    assert_eq!(fondo(&estado), "222");
    assert_eq!(estado.reproduccion.unwrap().nombre, "Noche");

    e.plasma.cambiar_a_mano("333");
    s.comprobar_externo().unwrap();
    assert_eq!(fondo(&s.atender(Peticion::Estado, 0).unwrap()), "333");
    assert_eq!(fondo(&s.atender(Peticion::Siguiente, 0).unwrap()), "111");
    assert_eq!(fondo(&s.atender(Peticion::Anterior, 0).unwrap()), "333");
}

#[test]
fn reproduce_playlists_propias() {
    let e = Entorno::nuevo();
    let mut propias = nucleo::propias::Propias::default();
    propias.crear("Mía").unwrap();
    propias
        .anadir("Mía", &["333".into(), "222".into()])
        .unwrap();
    propias.guardar(&e.rutas.playlists_propias()).unwrap();
    let mut s = e.servicio();
    s.atender(Peticion::Recargar, 0).unwrap();
    let estado = s.atender(reproducir("Mía"), 0).unwrap();
    let info = estado.reproduccion.unwrap();
    assert_eq!((info.total, info.intervalo_min), (2, 30));
    assert!(["333", "222"].contains(&fondo(&s.atender(Peticion::Estado, 0).unwrap()).as_str()));
}

#[test]
fn anadir_fondos_a_una_playlist_en_marcha_cuenta_sin_cambiar_el_fondo() {
    let e = Entorno::nuevo();
    let ruta = e.rutas.playlists_propias();
    let mut propias = nucleo::propias::Propias::default();
    propias.crear("Mía").unwrap();
    propias.anadir("Mía", &["333".into()]).unwrap();
    propias.guardar(&ruta).unwrap();
    let mut s = e.servicio();
    s.atender(Peticion::Recargar, 0).unwrap();
    s.atender(reproducir("Mía"), 0).unwrap();
    let antes = fondo(&s.atender(Peticion::Estado, 0).unwrap());

    let mut propias = nucleo::propias::Propias::leer(&ruta).unwrap();
    propias
        .anadir("Mía", &["111".into(), "222".into()])
        .unwrap();
    propias.guardar(&ruta).unwrap();
    let info = s
        .atender(Peticion::Recargar, 100)
        .unwrap()
        .reproduccion
        .unwrap();
    assert_eq!(info.total, 3, "la playlist en marcha ve los fondos nuevos");
    assert_eq!(
        info.segundos_restantes,
        30 * 60 - 100,
        "no se adelanta el cambio"
    );
    assert_eq!(fondo(&s.atender(Peticion::Estado, 100).unwrap()), antes);
}

#[test]
fn intervalo_propio_para_una_playlist_de_we_se_aplica_en_marcha() {
    let e = Entorno::nuevo();
    let mut s = e.servicio();
    s.atender(reproducir("Noche"), 100).unwrap();
    assert_eq!(s.espera(100), Some(15 * 60));

    let ajustar = |minutos| {
        let ruta = e.rutas.playlists_propias();
        let mut propias = nucleo::propias::Propias::leer(&ruta).unwrap();
        propias
            .ajustar_we(
                "Noche",
                nucleo::we::Ajustes {
                    intervalo_min: minutos,
                    orden: nucleo::we::Orden::Secuencial,
                },
            )
            .unwrap();
        propias.guardar(&ruta).unwrap();
    };
    ajustar(5);
    let info = s
        .atender(Peticion::Recargar, 160)
        .unwrap()
        .reproduccion
        .unwrap();
    assert_eq!((info.intervalo_min, info.segundos_restantes), (5, 4 * 60));

    // Más corto que lo ya esperado: cambia en la siguiente vuelta.
    ajustar(1);
    s.atender(Peticion::Recargar, 200).unwrap();
    assert_eq!(s.espera(200), Some(0));
    s.tick(200).unwrap();
    assert_eq!(e.plasma.clave(500, "workshop"), "222");
    assert_eq!(s.espera(200), Some(60));

    // Al volver a reproducirla también vale el ajuste de Wallux.
    let info = s
        .atender(reproducir("Noche"), 300)
        .unwrap()
        .reproduccion
        .unwrap();
    assert_eq!(info.intervalo_min, 1);
}

#[test]
fn rotador_por_socket() {
    let e = Entorno::nuevo();
    let socket = e.rutas.socket();
    let escucha = wallux::rotador::abrir_socket(&socket).unwrap();
    assert!(wallux::rotador::abrir_socket(&socket).is_err());
    let s = e.servicio();
    std::thread::spawn(move || wallux::rotador::ejecutar(s, escucha));

    let estado = wallux::cliente::pedir(&socket, reproducir("Noche"))
        .unwrap()
        .unwrap();
    assert_eq!(fondo(&estado), "111");
    let error = wallux::cliente::pedir(&socket, reproducir("X")).unwrap_err();
    assert!(matches!(error, Error::Usuario(_)));
    let otro = e.rutas.runtime.join("otro.sock");
    assert_eq!(
        wallux::cliente::pedir(&otro, Peticion::Estado).unwrap(),
        None
    );
}

/// Registra lo que se pediría al sistema en vez de abrir Steam o tocar la papelera.
#[derive(Default)]
struct SistemaFalso(Mutex<Vec<String>>);

impl wallux::desinstalar::Sistema for SistemaFalso {
    fn abrir(&self, url: &str) -> Resultado<()> {
        self.0.lock().unwrap().push(url.to_owned());
        Ok(())
    }

    fn a_la_papelera(&self, ruta: &Path) -> Resultado<()> {
        std::fs::remove_dir_all(ruta).unwrap();
        self.0
            .lock()
            .unwrap()
            .push(format!("papelera {}", ruta.file_name().unwrap().display()));
        Ok(())
    }
}

#[test]
fn desinstalar_fondos() {
    use nucleo::desinstalar::biblioteca_visible;
    use wallux::desinstalar::{Desinstalado, desinstalar, mostrar};

    let e = Entorno::nuevo();
    let we = e.rutas.wallpaper_engine();
    proyecto(
        &we.join("projects/myprojects/mio"),
        "Mío",
        "scene",
        "scene.json",
    );
    proyecto(
        &we.join("projects/defaultprojects/base"),
        "Base",
        "scene",
        "scene.json",
    );
    let sistema = SistemaFalso::default();
    let ids = || -> Vec<String> {
        biblioteca_visible(&e.rutas)
            .fondos()
            .iter()
            .map(|f| f.id.clone())
            .collect()
    };
    assert_eq!(ids().len(), 5);

    let puesto = ["111".to_owned()];
    let r = desinstalar(&e.rutas, "111", &puesto, true, &sistema);
    assert!(r.unwrap_err().texto().contains("está puesto"));

    let r = desinstalar(&e.rutas, "222", &puesto, false, &sistema).unwrap();
    assert_eq!(
        r,
        Desinstalado::EnSteam {
            titulo: "Vídeo".into()
        }
    );
    assert!(!ids().contains(&"222".to_owned()), "se oculta al momento");
    assert!(
        desinstalar(&e.rutas, "222", &[], true, &sistema).is_err(),
        "ya no está visible"
    );

    let r = desinstalar(&e.rutas, "mio", &[], false, &sistema);
    assert!(
        r.unwrap_err().texto().contains("papelera"),
        "pide confirmación"
    );
    let r = desinstalar(&e.rutas, "mio", &[], true, &sistema).unwrap();
    assert_eq!(
        r,
        Desinstalado::Papelera {
            titulo: "Mío".into()
        }
    );
    let r = desinstalar(&e.rutas, "base", &[], false, &sistema).unwrap();
    assert!(matches!(r, Desinstalado::Oculto { .. }), "{r:?}");
    assert!(
        !ids().contains(&"base".to_owned()),
        "se oculta sin tocar sus archivos"
    );
    assert!(
        e.rutas
            .wallpaper_engine()
            .join("projects/defaultprojects/base")
            .exists()
    );
    mostrar(&e.rutas, "base").unwrap();
    assert_eq!(
        *sistema.0.lock().unwrap(),
        ["steam://url/CommunityFilePage/222", "papelera mio"]
    );

    mostrar(&e.rutas, "222").unwrap();
    assert!(ids().contains(&"222".to_owned()));
    assert!(mostrar(&e.rutas, "222").is_err());

    // Cuando Steam borra la carpeta, la lista de ocultos lo olvida sola.
    desinstalar(&e.rutas, "333", &[], false, &sistema).unwrap();
    std::fs::remove_dir_all(e.rutas.carpetas_de_fondos()[0].join("333")).unwrap();
    assert_eq!(ids().len(), 3);
    let texto = std::fs::read_to_string(e.rutas.ocultos()).unwrap();
    assert!(!texto.contains("333"), "{texto}");
}

#[test]
fn ajustar_pantalla_y_restaurar() {
    use nucleo::estado::{CambioPantalla, Encaje};
    let e = Entorno::nuevo();
    let mut s = e.servicio();
    let cambio = CambioPantalla {
        encaje: Some(Encaje::Recortar),
        fps: Some(30),
        ..CambioPantalla::default()
    };
    s.atender(
        Peticion::Ajustar {
            pantalla: Some(0),
            cambio,
        },
        0,
    )
    .unwrap();
    assert_eq!(e.plasma.clave_num(500, "fps"), 30);
    assert_eq!(e.plasma.clave_num(500, "modo"), 1);
    assert_eq!(e.plasma.clave(500, "workshop"), "1", "no toca el fondo");

    let vacio = s.atender(
        Peticion::Ajustar {
            pantalla: None,
            cambio: CambioPantalla::default(),
        },
        0,
    );
    assert!(vacio.unwrap_err().texto().contains("ningún ajuste"));
    let fuera = CambioPantalla {
        fps: Some(1),
        ..CambioPantalla::default()
    };
    assert!(
        s.atender(
            Peticion::Ajustar {
                pantalla: None,
                cambio: fuera
            },
            0
        )
        .is_err()
    );

    s.atender(Peticion::Restaurar, 0).unwrap();
    assert_eq!(e.plasma.clave_num(500, "fps"), 15);
    assert_eq!(e.plasma.clave_num(500, "modo"), 0);
}

#[test]
fn poner_en_una_pantalla_con_otro_fondo_y_restaurar() {
    let e = Entorno::nuevo();
    let mut s = e.servicio();
    s.atender(
        Peticion::Poner {
            fondo: "111".into(),
            pantalla: Some(1),
        },
        0,
    )
    .unwrap();
    assert_eq!(e.plasma.clave(501, "plugin"), kde::PLUGIN_WALLUX);
    assert_eq!(e.plasma.clave(501, "workshop"), "111");
    assert_eq!(e.plasma.clave(500, "workshop"), "1");
    s.atender(Peticion::Restaurar, 0).unwrap();
    assert_eq!(e.plasma.clave(501, "plugin"), "org.kde.image");
    assert_eq!(e.plasma.clave(500, "plugin"), PLUGIN);
}

#[test]
fn cambiar_de_motor_conserva_el_fondo_y_restaurar_vuelve_al_plugin() {
    let e = Entorno::nuevo();
    let mut s = e.servicio();
    s.atender(
        Peticion::Motor {
            pantalla: None,
            motor: kde::Motor::Wallux,
        },
        0,
    )
    .unwrap();
    assert_eq!(e.plasma.clave(500, "plugin"), kde::PLUGIN_WALLUX);
    assert_eq!(
        e.plasma.clave(500, "fuente"),
        "file:/home/u/orig/1/scene.json+scene"
    );
    // La pantalla sin nuestro plugin no se toca.
    assert_eq!(e.plasma.clave(501, "plugin"), "org.kde.image");

    // Con el motor de Wallux se sigue poniendo fondos igual.
    s.atender(
        Peticion::Poner {
            fondo: "222".into(),
            pantalla: None,
        },
        0,
    )
    .unwrap();
    assert!(e.plasma.clave(500, "fuente").ends_with("+video"));
    assert_eq!(e.plasma.clave(500, "plugin"), kde::PLUGIN_WALLUX);

    s.atender(Peticion::Restaurar, 0).unwrap();
    assert_eq!(e.plasma.clave(500, "plugin"), PLUGIN);
    assert_eq!(
        e.plasma.clave(500, "fuente"),
        "file:/home/u/orig/1/scene.json+scene"
    );
}

#[test]
fn cada_pantalla_con_su_playlist_y_una_extendida_para_todas() {
    use nucleo::propias::Propias;
    let e = Entorno::nuevo();
    let mut propias = Propias::default();
    for (nombre, pantalla, extender, ids) in [
        ("H", Some(0), false, ["111", "222"]),
        ("V", Some(1), false, ["333", "222"]),
        ("X", None, true, ["222", "111"]),
    ] {
        propias.crear(nombre).unwrap();
        let ids = ids.map(str::to_owned);
        propias.anadir(nombre, &ids).unwrap();
        let ajustes = nucleo::we::Ajustes {
            intervalo_min: if nombre == "V" { 5 } else { 10 },
            orden: nucleo::we::Orden::Secuencial,
        };
        propias.ajustar(nombre, ajustes).unwrap();
        propias.situar(nombre, pantalla, extender).unwrap();
    }
    propias.guardar(&e.rutas.playlists_propias()).unwrap();

    let mut s = e.servicio();
    let puestos = || {
        (
            e.plasma.clave(500, "workshop"),
            e.plasma.clave(501, "workshop"),
        )
    };
    let par = |a: &str, b: &str| (a.to_owned(), b.to_owned());
    s.atender(reproducir("H"), 0).unwrap();
    assert_eq!(puestos(), par("111", ""));
    let estado = s.atender(reproducir("V"), 0).unwrap();
    assert_eq!(puestos(), par("111", "333"));
    assert_eq!(estado.reproducciones().count(), 2);

    // Cada una va a su ritmo.
    assert_eq!(s.espera(0), Some(300));
    s.tick(300).unwrap();
    assert_eq!(puestos(), par("111", "222"));
    s.tick(600).unwrap();
    assert_eq!(puestos(), par("222", "333"));

    // Tras reiniciar siguen las dos.
    let mut s = e.servicio();
    s.reanudar(0).unwrap();
    assert_eq!(s.estado_actual(0).reproducciones().count(), 2);

    // La extendida las sustituye en todas las pantallas.
    let estado = s.atender(reproducir("X"), 0).unwrap();
    assert_eq!(estado.reproducciones().count(), 1);
    assert_eq!(puestos(), par("222", "222"));
    assert_eq!(e.plasma.clave(500, "extender"), "true");
    assert_eq!(e.plasma.clave(501, "extender"), "true");

    // Y al volver a una por pantalla se deja de extender.
    s.atender(reproducir("V"), 0).unwrap();
    assert_eq!(e.plasma.clave(500, "extender"), "false");
    assert_eq!(puestos(), par("222", "333"));
    s.atender(Peticion::Detener, 0).unwrap();
    assert!(s.estado_actual(0).reproduccion.is_none());
}
