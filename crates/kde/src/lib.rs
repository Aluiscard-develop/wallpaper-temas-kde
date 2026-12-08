//! Control de wallpaper-engine-kde-plugin con el scripting de Plasma (ADR 0001).
//!
//! Se llama a `org.kde.PlasmaShell.evaluateScript` por D-Bus. Los valores viajan como JSON
//! incrustado en el script, así nunca se interpola texto sin escapar.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use nucleo::estado::Escritorio;
use nucleo::we::Fondo;
use nucleo::{Error, Resultado};
use serde_json::{Value, json};

pub const PLUGIN: &str = "com.github.catsout.wallpaperEngineKde";

/// Quien ejecuta los scripts. En producción, [`PlasmaDbus`]; en las pruebas, un doble.
pub trait Shell {
    fn evaluar(&self, script: &str) -> Resultado<String>;
}

impl<T: Shell + ?Sized> Shell for Box<T> {
    fn evaluar(&self, script: &str) -> Resultado<String> {
        (**self).evaluar(script)
    }
}

/// Habla con plasmashell por el bus de sesión. Abre una conexión por llamada: los cambios son
/// cada varios minutos y así no queda ningún hilo de zbus vivo entre medias.
#[derive(Debug, Default, Clone, Copy)]
pub struct PlasmaDbus;

impl Shell for PlasmaDbus {
    fn evaluar(&self, script: &str) -> Resultado<String> {
        zbus::block_on(async {
            let conexion = zbus::Connection::session().await?;
            let respuesta = conexion
                .call_method(
                    Some("org.kde.plasmashell"),
                    "/PlasmaShell",
                    Some("org.kde.PlasmaShell"),
                    "evaluateScript",
                    &(script,),
                )
                .await?;
            respuesta.body().deserialize::<String>()
        })
        .map_err(|e| Error::sistema(format!("plasmashell no responde por D-Bus: {e}")))
    }
}

/// Como `encodeURIComponent` de JavaScript, que es lo que usa el plugin para sus rutas.
fn codificar_segmento(segmento: &str) -> String {
    let mut salida = String::with_capacity(segmento.len());
    for byte in segmento.bytes() {
        if byte.is_ascii_alphanumeric() || b"-_.!~*'()".contains(&byte) {
            salida.push(char::from(byte));
        } else {
            let _ = write!(salida, "%{byte:02X}");
        }
    }
    salida
}

fn codificar_ruta(ruta: &str) -> String {
    ruta.split('/')
        .map(codificar_segmento)
        .collect::<Vec<_>>()
        .join("/")
}

fn decodificar(texto: &str) -> String {
    let bytes = texto.as_bytes();
    let mut salida = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && let Some(valor) = std::str::from_utf8(&bytes[i + 1..i + 3])
                .ok()
                .and_then(|h| u8::from_str_radix(h, 16).ok())
        {
            salida.push(valor);
            i += 3;
        } else {
            salida.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8_lossy(&salida).into_owned()
}

/// Valor de `WallpaperSource` que el propio plugin genera para este fondo.
pub fn fuente_para(fondo: &Fondo) -> String {
    format!(
        "file://{}/{}+{}",
        codificar_ruta(&fondo.carpeta.to_string_lossy()),
        codificar_ruta(&fondo.archivo),
        fondo.tipo.clave()
    )
}

/// Id del fondo puesto en un escritorio: el `WallpaperWorkShopId` o, si falta, la carpeta de
/// `WallpaperSource`.
pub fn id_de(escritorio: &Escritorio) -> Option<String> {
    if !escritorio.workshop_id.is_empty() {
        return Some(escritorio.workshop_id.clone());
    }
    let (sin_tipo, _) = escritorio.fuente.rsplit_once('+')?;
    let ruta = sin_tipo
        .strip_prefix("file://")
        .or_else(|| sin_tipo.strip_prefix("file:"))
        .unwrap_or(sin_tipo);
    let ruta = PathBuf::from(decodificar(ruta));
    Some(ruta.parent()?.file_name()?.to_string_lossy().into_owned())
}

fn grupo() -> Value {
    json!(["Wallpaper", PLUGIN, "General"])
}

pub fn script_leer() -> String {
    format!(
        "var G={};var r=[];desktops().forEach(function(d){{d.currentConfigGroup=G;r.push({{\
         id:d.id,pantalla:d.screen,plugin:d.wallpaperPlugin,\
         fuente:String(d.readConfig(\"WallpaperSource\",\"\")),\
         workshop:String(d.readConfig(\"WallpaperWorkShopId\",\"\")),\
         aleatorio:String(d.readConfig(\"RandomizeWallpaper\",false))}})}});\
         print(JSON.stringify(r));",
        grupo()
    )
}

/// Escribe claves del plugin solo en los escritorios indicados que usan el plugin.
pub fn script_escribir(cambios: &BTreeMap<i64, Value>) -> String {
    let datos: serde_json::Map<String, Value> = cambios
        .iter()
        .map(|(id, v)| (id.to_string(), v.clone()))
        .collect();
    format!(
        "var G={};var C={};var n=0;desktops().forEach(function(d){{var c=C[String(d.id)];\
         if(!c||d.wallpaperPlugin!=={})return;d.currentConfigGroup=G;\
         for(var k in c){{d.writeConfig(k,c[k]);}}n++;}});print(n);",
        grupo(),
        Value::Object(datos),
        json!(PLUGIN)
    )
}

pub fn interpretar_escritorios(salida: &str) -> Resultado<Vec<Escritorio>> {
    let inesperada = || Error::sistema(format!("respuesta inesperada de plasmashell: {salida:?}"));
    let linea = salida.trim().lines().last().ok_or_else(inesperada)?;
    let datos: Value = serde_json::from_str(linea).map_err(|_| inesperada())?;
    let lista = datos.as_array().ok_or_else(inesperada)?;
    let texto = |d: &Value, clave: &str| {
        d.get(clave)
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_owned()
    };
    Ok(lista
        .iter()
        .filter_map(|d| {
            Some(Escritorio {
                id: d.get("id")?.as_i64()?,
                pantalla: i32::try_from(d.get("pantalla")?.as_i64()?).ok()?,
                plugin: texto(d, "plugin"),
                fuente: texto(d, "fuente"),
                workshop_id: texto(d, "workshop"),
                aleatorio: texto(d, "aleatorio").eq_ignore_ascii_case("true"),
            })
        })
        .collect())
}

/// Geometría de cada pantalla según plasmashell: `(pantalla, x, y)`.
pub fn script_geometrias() -> String {
    "var r=[];for(var i=0;i<screenCount;i++){var g=screenGeometry(i);r.push([i,g.x,g.y]);}\
     print(JSON.stringify(r));"
        .to_owned()
}

fn enteros(v: &Value) -> Option<Vec<i64>> {
    v.as_array()?.iter().map(Value::as_i64).collect()
}

/// Qué pantalla de Plasma corresponde a la salida activa de KWin. Se cruzan por posición: KWin da
/// el nombre de la salida, kscreen su posición y plasmashell la posición de cada pantalla.
pub fn pantalla_de(salida: &str, kscreen: &Value, geometrias: &Value) -> Option<i32> {
    let posicion = kscreen.get("outputs")?.as_array()?.iter().find_map(|o| {
        (o.get("name")?.as_str()? == salida).then(|| {
            let pos = o.get("pos")?;
            Some((pos.get("x")?.as_i64()?, pos.get("y")?.as_i64()?))
        })?
    })?;
    geometrias
        .as_array()?
        .iter()
        .filter_map(enteros)
        .find_map(|g| match g.as_slice() {
            [pantalla, x, y] if (*x, *y) == posicion => i32::try_from(*pantalla).ok(),
            _ => None,
        })
}

/// Nombre de la salida con el foco (la del ratón o la ventana activa), por D-Bus a KWin.
pub fn salida_activa() -> Resultado<String> {
    zbus::block_on(async {
        let conexion = zbus::Connection::session().await?;
        let respuesta = conexion
            .call_method(
                Some("org.kde.KWin"),
                "/KWin",
                Some("org.kde.KWin"),
                "activeOutputName",
                &(),
            )
            .await?;
        respuesta.body().deserialize::<String>()
    })
    .map_err(|e| Error::sistema(format!("KWin no responde por D-Bus: {e}")))
}

/// Salidas y sus posiciones según `kscreen-doctor -j` (viene con Plasma).
pub fn salidas_kscreen() -> Resultado<Value> {
    let salida = std::process::Command::new("kscreen-doctor")
        .arg("-j")
        .stderr(std::process::Stdio::null())
        .output()
        .map_err(|e| Error::sistema(format!("no se pudo ejecutar kscreen-doctor: {e}")))?;
    serde_json::from_slice(&salida.stdout)
        .map_err(|e| Error::sistema(format!("salida de kscreen-doctor no válida: {e}")))
}

pub fn modo_global_activo(global_json: &Path) -> bool {
    std::fs::read_to_string(global_json)
        .ok()
        .and_then(|t| serde_json::from_str::<Value>(&t).ok())
        .and_then(|v| v.get("enabled").and_then(Value::as_bool))
        .unwrap_or(false)
}

pub struct Plasma<S: Shell> {
    shell: S,
    global_json: PathBuf,
    home: PathBuf,
}

impl<S: Shell> Plasma<S> {
    pub fn nuevo(shell: S, global_json: PathBuf, home: PathBuf) -> Self {
        Self {
            shell,
            global_json,
            home,
        }
    }

    pub fn escritorios(&self) -> Resultado<Vec<Escritorio>> {
        interpretar_escritorios(&self.shell.evaluar(&script_leer())?)
    }

    /// Escritorios con el plugin en la pantalla pedida (o en todas).
    pub fn destinos(&self, pantalla: Option<i32>) -> Resultado<Vec<Escritorio>> {
        let con_plugin: Vec<Escritorio> = self
            .escritorios()?
            .into_iter()
            .filter(|e| e.plugin == PLUGIN)
            .collect();
        if con_plugin.is_empty() {
            return Err(Error::usuario(
                "ningún escritorio usa el fondo «Wallpaper Engine for Kde». Actívalo en \
                 Configurar escritorio y fondo → Tipo de fondo.",
            ));
        }
        if modo_global_activo(&self.global_json) {
            return Err(Error::usuario(
                "el «modo global» del plugin está activo y pisaría los cambios. Desactívalo \
                 en los ajustes del plugin.",
            ));
        }
        let Some(pantalla) = pantalla else {
            return Ok(con_plugin);
        };
        let elegidos: Vec<Escritorio> = con_plugin
            .iter()
            .filter(|e| e.pantalla == pantalla)
            .cloned()
            .collect();
        if elegidos.is_empty() {
            let hay: Vec<String> = con_plugin.iter().map(|e| e.pantalla.to_string()).collect();
            return Err(Error::usuario(format!(
                "la pantalla {pantalla} no usa el plugin (pantallas con el plugin: {})",
                hay.join(", ")
            )));
        }
        Ok(elegidos)
    }

    /// Pone el fondo y apaga la rotación al azar del plugin, que si no lo cambiaría solo.
    pub fn poner(&self, fondo: &Fondo, destinos: &[Escritorio]) -> Resultado<()> {
        let valores = json!({
            "WallpaperSource": fuente_para(fondo),
            "WallpaperWorkShopId": fondo.id,
            "RandomizeWallpaper": false,
        });
        let cambios = destinos.iter().map(|e| (e.id, valores.clone())).collect();
        self.shell.evaluar(&script_escribir(&cambios)).map(|_| ())
    }

    /// Ids de los fondos que el plugin tiene puestos ahora.
    pub fn fondos_puestos(&self) -> Resultado<Vec<String>> {
        Ok(self
            .escritorios()?
            .iter()
            .filter(|e| e.plugin == PLUGIN)
            .filter_map(id_de)
            .collect())
    }

    /// Pantalla donde está el foco ahora mismo, o `None` si no se puede saber.
    pub fn pantalla_activa(&self) -> Option<i32> {
        let salida = salida_activa().ok()?;
        let kscreen = salidas_kscreen().ok()?;
        let geometrias = self.shell.evaluar(&script_geometrias()).ok()?;
        let geometrias: Value = serde_json::from_str(geometrias.trim().lines().last()?).ok()?;
        pantalla_de(&salida, &kscreen, &geometrias)
    }

    pub fn restaurar(&self, escritorios: &[Escritorio]) -> Resultado<()> {
        let home = self.home.to_string_lossy();
        let cambios: BTreeMap<i64, Value> = escritorios
            .iter()
            .filter(|e| e.plugin == PLUGIN)
            .map(|e| {
                // KDE guarda «file:$HOME/…» con expansión; al reescribirla se perdería la marca
                // [$e], así que se expande aquí.
                let valores = json!({
                    "WallpaperSource": e.fuente.replace("$HOME", &home),
                    "WallpaperWorkShopId": e.workshop_id,
                    "RandomizeWallpaper": e.aleatorio,
                });
                (e.id, valores)
            })
            .collect();
        if cambios.is_empty() {
            return Ok(());
        }
        self.shell.evaluar(&script_escribir(&cambios)).map(|_| ())
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use nucleo::we::Tipo;
    use std::cell::RefCell;

    #[derive(Default)]
    struct ShellFalso {
        respuesta: String,
        scripts: RefCell<Vec<String>>,
    }

    impl Shell for ShellFalso {
        fn evaluar(&self, script: &str) -> Resultado<String> {
            self.scripts.borrow_mut().push(script.to_owned());
            Ok(self.respuesta.clone())
        }
    }

    fn fondo() -> Fondo {
        Fondo {
            id: "222".into(),
            titulo: "t".into(),
            tipo: Tipo::Video,
            carpeta: PathBuf::from("/home/u/Steam/431960/222"),
            archivo: "mi vídeo (1).mp4".into(),
            vista_previa: None,
            etiquetas: vec![],
        }
    }

    const SALIDA: &str = r#"[{"id":500,"pantalla":0,"plugin":"com.github.catsout.wallpaperEngineKde","fuente":"file:$HOME/x/1/scene.json+scene","workshop":"1","aleatorio":"true"},{"id":501,"pantalla":1,"plugin":"org.kde.image","fuente":"","workshop":"","aleatorio":"false"}]"#;

    #[test]
    fn fuente_codifica_como_el_plugin() {
        assert_eq!(
            fuente_para(&fondo()),
            "file:///home/u/Steam/431960/222/mi%20v%C3%ADdeo%20(1).mp4+video"
        );
    }

    #[test]
    fn id_desde_la_fuente_si_falta_el_del_workshop() {
        let mut e = interpretar_escritorios(SALIDA).unwrap().remove(0);
        assert_eq!(id_de(&e).as_deref(), Some("1"));
        e.workshop_id.clear();
        e.fuente = fuente_para(&fondo());
        assert_eq!(id_de(&e).as_deref(), Some("222"));
        e.fuente = "file:///x/%E2%82/%€/a.mp4+video".into();
        assert_eq!(id_de(&e).as_deref(), Some("%€"));
        e.fuente = "sin-tipo".into();
        assert_eq!(id_de(&e), None);
    }

    #[test]
    fn interpreta_escritorios() {
        let lista = interpretar_escritorios(&format!("aviso\n{SALIDA}\n")).unwrap();
        assert_eq!(lista.len(), 2);
        assert!(lista[0].aleatorio && !lista[1].aleatorio);
        assert!(interpretar_escritorios("no es json").is_err());
    }

    #[test]
    fn poner_solo_toca_pantallas_con_el_plugin() {
        let shell = ShellFalso {
            respuesta: SALIDA.into(),
            ..ShellFalso::default()
        };
        let plasma = Plasma::nuevo(shell, PathBuf::from("/no/existe"), PathBuf::from("/home/u"));
        let destinos = plasma.destinos(None).unwrap();
        assert_eq!(destinos.iter().map(|e| e.id).collect::<Vec<_>>(), [500]);
        assert!(
            plasma
                .destinos(Some(1))
                .unwrap_err()
                .texto()
                .contains("pantallas con el plugin: 0")
        );
        plasma.poner(&fondo(), &destinos).unwrap();
        let script = plasma.shell.scripts.borrow().last().unwrap().clone();
        assert!(
            script.contains(r#""500":{"RandomizeWallpaper":false"#),
            "{script}"
        );
        assert!(script.contains("mi%20v%C3%ADdeo"));
    }

    #[test]
    fn restaurar_expande_home() {
        let shell = ShellFalso::default();
        let plasma = Plasma::nuevo(shell, PathBuf::from("/no"), PathBuf::from("/home/u"));
        let escritorios = interpretar_escritorios(SALIDA).unwrap();
        plasma.restaurar(&escritorios).unwrap();
        let scripts = plasma.shell.scripts.borrow();
        assert_eq!(scripts.len(), 1);
        assert!(scripts[0].contains("file:/home/u/x/1/scene.json+scene"));
        assert!(!scripts[0].contains("\"501\""));
    }

    #[test]
    fn pantalla_de_la_salida_activa() {
        let kscreen = json!({"outputs": [
            {"name": "DP-2", "pos": {"x": 1080, "y": 513}},
            {"name": "DP-3", "pos": {"x": 0, "y": 0}}
        ]});
        let geometrias = json!([[0, 1080, 513], [1, 0, 0]]);
        assert_eq!(pantalla_de("DP-2", &kscreen, &geometrias), Some(0));
        assert_eq!(pantalla_de("DP-3", &kscreen, &geometrias), Some(1));
        assert_eq!(pantalla_de("HDMI-1", &kscreen, &geometrias), None);
        assert_eq!(pantalla_de("DP-2", &kscreen, &json!([[0, 5, 5]])), None);
    }

    #[test]
    fn modo_global() {
        let dir = std::env::temp_dir().join(format!("wegestor-kde-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let archivo = dir.join("global.json");
        std::fs::write(&archivo, r#"{"enabled": true}"#).unwrap();
        assert!(modo_global_activo(&archivo));
        std::fs::write(&archivo, r#"{"enabled": false}"#).unwrap();
        assert!(!modo_global_activo(&archivo));
        std::fs::remove_dir_all(dir).unwrap();
    }
}
