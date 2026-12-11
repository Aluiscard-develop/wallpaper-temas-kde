//! Control de wallpaper-engine-kde-plugin con el scripting de Plasma (ADR 0001).
//!
//! Se llama a `org.kde.PlasmaShell.evaluateScript` por D-Bus. Los valores viajan como JSON
//! incrustado en el script, así nunca se interpola texto sin escapar.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use nucleo::estado::{AjustesPantalla, CambioPantalla, Encaje, Escritorio};
use nucleo::we::Fondo;
use nucleo::{Error, Resultado};
use serde_json::{Value, json};

pub mod atajo;
pub mod colores;

pub const PLUGIN: &str = "com.github.catsout.wallpaperEngineKde";

/// Plugin puente de Wallux (`empaquetado/plasma/wallux-fondo`): muestra lo que pinta
/// `wallux-render` (escenas) o reproduce el vídeo o la web él mismo. Usa las mismas claves de
/// configuración que el plugin de Wallpaper Engine, así el resto de `kde` sirve para los dos.
pub const PLUGIN_WALLUX: &str = "com.github.aluiscard.wallux";

/// Plugins que Wallux sabe manejar.
pub const PLUGINS: [&str; 2] = [PLUGIN, PLUGIN_WALLUX];

pub fn es_nuestro(plugin: &str) -> bool {
    PLUGINS.contains(&plugin)
}

pub use nucleo::estado::Motor;

/// Plugin de Plasma de cada motor.
pub fn plugin_de(motor: Motor) -> &'static str {
    match motor {
        Motor::Plugin => PLUGIN,
        Motor::Wallux => PLUGIN_WALLUX,
    }
}

pub fn motor_de(plugin: &str) -> Option<Motor> {
    Motor::TODOS.into_iter().find(|m| plugin_de(*m) == plugin)
}

/// Quien ejecuta los scripts. En producción, [`PlasmaDbus`]; en las pruebas, un doble.
pub trait Shell {
    fn evaluar(&self, script: &str) -> Resultado<String>;

    /// Deja en marcha el servicio que pinta las escenas, si está instalado.
    fn arrancar_render(&self) {}
}

impl<T: Shell + ?Sized> Shell for Box<T> {
    fn evaluar(&self, script: &str) -> Resultado<String> {
        (**self).evaluar(script)
    }

    fn arrancar_render(&self) {
        (**self).arrancar_render();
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
        .map_err(|e| error_dbus("plasmashell", &e))
    }

    fn arrancar_render(&self) {
        let hecho = std::process::Command::new("systemctl")
            .args(["--user", "enable", "--now", "wallux-render.service"])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .is_ok_and(|s| s.success());
        if !hecho {
            eprintln!(
                "wallux: aviso: no se pudo arrancar wallux-render.service; las escenas saldrán \
                 en negro hasta que corra «wallux-render servir»"
            );
        }
    }
}

/// Explica un fallo de D-Bus en palabras de usuario: sin sesión, servicio caído o error del
/// servicio (este último con el detalle tal cual).
pub(crate) fn error_dbus(servicio: &str, e: &zbus::Error) -> Error {
    let sin_dueno =
        |nombre: &str| nombre.contains("ServiceUnknown") || nombre.contains("NameHasNoOwner");
    match e {
        zbus::Error::InputOutput(_) | zbus::Error::Address(_) | zbus::Error::Connection(..) => {
            Error::sistema(format!(
                "no hay sesión de D-Bus ({e}). Wallux necesita ejecutarse dentro de KDE Plasma 6"
            ))
        }
        zbus::Error::FDO(f)
            if matches!(
                **f,
                zbus::fdo::Error::ServiceUnknown(_) | zbus::fdo::Error::NameHasNoOwner(_)
            ) =>
        {
            Error::sistema(format!(
                "{servicio} no está en marcha. ¿Estás en una sesión de KDE Plasma 6?"
            ))
        }
        zbus::Error::MethodError(nombre, _, _) if sin_dueno(nombre.as_str()) => Error::sistema(
            format!("{servicio} no está en marcha. ¿Estás en una sesión de KDE Plasma 6?"),
        ),
        otro => Error::sistema(format!("{servicio} no responde por D-Bus: {otro}")),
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

/// Archivo y tipo de un `WallpaperSource` (`file:///…/scene.json+scene`).
pub fn archivo_de(fuente: &str) -> Option<(PathBuf, String)> {
    let (sin_tipo, tipo) = fuente.rsplit_once('+')?;
    let ruta = sin_tipo
        .strip_prefix("file://")
        .or_else(|| sin_tipo.strip_prefix("file:"))?;
    Some((PathBuf::from(decodificar(ruta)), tipo.to_owned()))
}

/// Cada escritorio se lee y se escribe en el grupo de su propio plugin.
const GRUPO_JS: &str = "[\"Wallpaper\",d.wallpaperPlugin,\"General\"]";

/// `[a, b]` de enteros → `(a, b)`.
fn par(v: Option<&Value>) -> Option<(i32, i32)> {
    let t = v?.as_array()?;
    Some((
        i32::try_from(t.first()?.as_i64()?).ok()?,
        i32::try_from(t.get(1)?.as_i64()?).ok()?,
    ))
}

pub fn script_leer() -> String {
    format!(
        "var r=[];desktops().forEach(function(d){{d.currentConfigGroup={GRUPO_JS};r.push({{\
         id:d.id,pantalla:d.screen,plugin:d.wallpaperPlugin,\
         fuente:String(d.readConfig(\"WallpaperSource\",\"\")),\
         workshop:String(d.readConfig(\"WallpaperWorkShopId\",\"\")),\
         aleatorio:String(d.readConfig(\"RandomizeWallpaper\",false)),\
         modo:Number(d.readConfig(\"DisplayMode\",0)),fps:Number(d.readConfig(\"Fps\",15)),\
         silencio:String(d.readConfig(\"MuteAudio\",true)),volumen:Number(d.readConfig(\"Volume\",100)),\
         extender:String(d.readConfig(\"SpanScreens\",false)),\
         pausa:String(d.readConfig(\"Pausado\",false)),\
         tam:(d.screen>=0&&d.screen<screenCount)?[screenGeometry(d.screen).width,screenGeometry(d.screen).height]:null,\
         pos:(d.screen>=0&&d.screen<screenCount)?[screenGeometry(d.screen).x,screenGeometry(d.screen).y]:null}})}});\
         print(JSON.stringify(r));"
    )
}

/// Clave especial de [`script_escribir`]: cambia el plugin del escritorio antes de escribir. Se puede
/// pasar a uno de los nuestros, o de uno de los nuestros al que hubiera antes.
pub const CAMBIAR_PLUGIN: &str = "_plugin";

/// Escribe claves solo en los escritorios indicados que usan uno de nuestros plugins (o que pasan
/// a usarlo con [`CAMBIAR_PLUGIN`]), en el grupo de configuración de su plugin.
pub fn script_escribir(cambios: &BTreeMap<i64, Value>) -> String {
    let datos: serde_json::Map<String, Value> = cambios
        .iter()
        .map(|(id, v)| (id.to_string(), v.clone()))
        .collect();
    format!(
        "var P={};var C={};var n=0;desktops().forEach(function(d){{var c=C[String(d.id)];\
         if(!c)return;var q=c[\"{CAMBIAR_PLUGIN}\"];\
         if(q&&d.wallpaperPlugin!==q&&(P.indexOf(q)>=0||P.indexOf(d.wallpaperPlugin)>=0))\
         d.wallpaperPlugin=q;\
         if(P.indexOf(d.wallpaperPlugin)<0)return;d.currentConfigGroup={GRUPO_JS};\
         for(var k in c){{if(k!==\"{CAMBIAR_PLUGIN}\")d.writeConfig(k,c[k]);}}n++;}});print(n);",
        json!(PLUGINS),
        Value::Object(datos),
    )
}

/// Ajustes de pantalla leídos con `script_leer`; `None` si la respuesta no los trae.
fn ajustes_de(d: &Value) -> Option<AjustesPantalla> {
    let numero = |clave: &str| d.get(clave)?.as_f64();
    let si = |clave: &str| Some(d.get(clave)?.as_str()?.eq_ignore_ascii_case("true"));
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    // valores pequeños del plugin
    Some(AjustesPantalla {
        encaje: Encaje::desde_modo(numero("modo")? as i64),
        fps: numero("fps")?.max(0.0) as u32,
        silencio: si("silencio")?,
        volumen: numero("volumen")?.max(0.0) as u32,
        extender: si("extender")?,
        pausa: si("pausa").unwrap_or(false),
    })
}

/// Valores que se escriben en el plugin para unos ajustes de pantalla.
pub fn claves_de_ajustes(a: &AjustesPantalla) -> Value {
    json!({
        "DisplayMode": a.encaje.modo(),
        "Fps": a.fps,
        "MuteAudio": a.silencio,
        "Volume": a.volumen,
        "SpanScreens": a.extender,
        "Pausado": a.pausa,
    })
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
                ajustes: ajustes_de(d),
                tamano: par(d.get("tam")),
                posicion: par(d.get("pos")),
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
    .map_err(|e| error_dbus("KWin", &e))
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
    /// Donde el sistema instala los fondos de Plasma (los paquetes).
    plugins_sistema: PathBuf,
}

impl<S: Shell> Plasma<S> {
    pub fn nuevo(shell: S, global_json: PathBuf, home: PathBuf) -> Self {
        Self {
            shell,
            global_json,
            home,
            plugins_sistema: PathBuf::from("/usr/share/plasma/wallpapers"),
        }
    }

    /// Otra carpeta de fondos del sistema (las pruebas no miran la del equipo).
    #[must_use]
    pub fn con_plugins_sistema(mut self, carpeta: PathBuf) -> Self {
        self.plugins_sistema = carpeta;
        self
    }

    /// Si Plasma tiene ese fondo (del sistema o del usuario). Mira su `metadata.json`: al
    /// desinstalar un paquete puede quedar la carpeta con algún archivo suelto.
    pub fn plugin_instalado(&self, plugin: &str) -> bool {
        let local = self.home.join(".local/share/plasma/wallpapers");
        [&self.plugins_sistema, &local]
            .iter()
            .any(|base| base.join(plugin).join("metadata.json").is_file())
    }

    pub fn escritorios(&self) -> Resultado<Vec<Escritorio>> {
        interpretar_escritorios(&self.shell.evaluar(&script_leer())?)
    }

    /// Escritorios con uno de nuestros fondos en la pantalla pedida (o en todas).
    pub fn destinos(&self, pantalla: Option<i32>) -> Resultado<Vec<Escritorio>> {
        let nuestros: Vec<Escritorio> = self
            .escritorios()?
            .into_iter()
            .filter(|e| es_nuestro(&e.plugin))
            .collect();
        if nuestros.is_empty() {
            return Err(Error::usuario(
                "ninguna pantalla tiene todavía un fondo de Wallux. Pon uno con \
                 «wallux poner <id>» o desde la ventana.",
            ));
        }
        self.sin_modo_global(&nuestros)?;
        let Some(pantalla) = pantalla else {
            return Ok(nuestros);
        };
        let elegidos: Vec<Escritorio> = nuestros
            .iter()
            .filter(|e| e.pantalla == pantalla)
            .cloned()
            .collect();
        if elegidos.is_empty() {
            let hay: Vec<String> = nuestros.iter().map(|e| e.pantalla.to_string()).collect();
            return Err(Error::usuario(format!(
                "la pantalla {pantalla} no tiene un fondo de Wallux (lo tienen: {})",
                hay.join(", ")
            )));
        }
        Ok(elegidos)
    }

    /// Dónde poner un fondo: la pantalla pedida, tenga el fondo que tenga. Sin pedir ninguna, las
    /// que ya tienen uno nuestro; si no hay, todas.
    pub fn destinos_para_poner(&self, pantalla: Option<i32>) -> Resultado<Vec<Escritorio>> {
        let visibles: Vec<Escritorio> = self
            .escritorios()?
            .into_iter()
            .filter(|e| e.pantalla >= 0)
            .collect();
        let hay_nuestros = visibles.iter().any(|e| es_nuestro(&e.plugin));
        let elegidos: Vec<Escritorio> = visibles
            .iter()
            .filter(|e| match pantalla {
                Some(p) => e.pantalla == p,
                None => !hay_nuestros || es_nuestro(&e.plugin),
            })
            .cloned()
            .collect();
        if elegidos.is_empty() {
            let hay: Vec<String> = visibles.iter().map(|e| e.pantalla.to_string()).collect();
            let cual = pantalla.map_or_else(String::new, |p| format!(" {p}"));
            return Err(Error::usuario(format!(
                "no encuentro la pantalla{cual} (hay: {})",
                hay.join(", ")
            )));
        }
        self.sin_modo_global(&elegidos)?;
        Ok(elegidos)
    }

    fn sin_modo_global(&self, escritorios: &[Escritorio]) -> Resultado<()> {
        if escritorios.iter().any(|e| e.plugin == PLUGIN) && modo_global_activo(&self.global_json) {
            return Err(Error::usuario(
                "el «modo global» del plugin de Wallpaper Engine está activo y pisaría los \
                 cambios. Desactívalo en sus ajustes.",
            ));
        }
        Ok(())
    }

    /// Pone el fondo y apaga la rotación al azar del plugin, que si no lo cambiaría solo. Las
    /// pantallas con un fondo que no es nuestro pasan al de Wallux.
    pub fn poner(&self, fondo: &Fondo, destinos: &[Escritorio]) -> Resultado<()> {
        let valores = json!({
            "WallpaperSource": fuente_para(fondo),
            "WallpaperWorkShopId": fondo.id,
            "RandomizeWallpaper": false,
        });
        let cambios = destinos
            .iter()
            .map(|e| {
                let mut v = valores.clone();
                if !es_nuestro(&e.plugin) {
                    v[CAMBIAR_PLUGIN] = PLUGIN_WALLUX.into();
                }
                (e.id, v)
            })
            .collect();
        self.shell.evaluar(&script_escribir(&cambios))?;
        if destinos.iter().any(|e| !es_nuestro(&e.plugin)) {
            self.shell.arrancar_render();
        }
        Ok(())
    }

    /// Ids de los fondos que el plugin tiene puestos ahora.
    pub fn fondos_puestos(&self) -> Resultado<Vec<String>> {
        Ok(self
            .escritorios()?
            .iter()
            .filter(|e| es_nuestro(&e.plugin))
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

    /// Aplica un cambio parcial de ajustes a cada destino, sobre lo que ya tiene.
    pub fn ajustar(&self, cambio: &CambioPantalla, destinos: &[Escritorio]) -> Resultado<()> {
        cambio.validar()?;
        let cambios: BTreeMap<i64, Value> = destinos
            .iter()
            .map(|e| {
                let nuevos = cambio.sobre(e.ajustes.unwrap_or_default());
                (e.id, claves_de_ajustes(&nuevos))
            })
            .collect();
        if cambios.is_empty() {
            return Ok(());
        }
        self.shell.evaluar(&script_escribir(&cambios)).map(|_| ())
    }

    /// Pasa los destinos al motor pedido conservando su fondo y sus ajustes (cada plugin guarda
    /// los suyos en su propio grupo, así que se copian).
    pub fn cambiar_motor(&self, motor: Motor, destinos: &[Escritorio]) -> Resultado<usize> {
        if !self.plugin_instalado(plugin_de(motor)) && motor == Motor::Plugin {
            return Err(Error::usuario(
                "el plugin de Wallpaper Engine para KDE no está instalado: sigue con Wallux",
            ));
        }
        let home = self.home.to_string_lossy();
        let cambios: BTreeMap<i64, Value> = destinos
            .iter()
            .filter(|e| e.plugin != plugin_de(motor))
            .map(|e| {
                let mut valores = json!({
                    CAMBIAR_PLUGIN: plugin_de(motor),
                    "WallpaperSource": e.fuente.replace("$HOME", &home),
                    "WallpaperWorkShopId": e.workshop_id,
                    "RandomizeWallpaper": false,
                });
                if let (Some(a), Some(mapa)) = (&e.ajustes, valores.as_object_mut())
                    && let Some(claves) = claves_de_ajustes(a).as_object()
                {
                    mapa.extend(claves.clone());
                }
                (e.id, valores)
            })
            .collect();
        if !cambios.is_empty() {
            self.shell.evaluar(&script_escribir(&cambios))?;
        }
        if motor == Motor::Wallux {
            self.shell.arrancar_render();
        }
        Ok(cambios.len())
    }

    /// Anota en el escritorio el nodo de `PipeWire` por el que `wallux-render` le manda la imagen.
    pub fn anotar_nodo(&self, escritorio: i64, nodo: u32) -> Resultado<()> {
        let cambios = BTreeMap::from([(escritorio, json!({ "NodeId": nodo }))]);
        self.shell.evaluar(&script_escribir(&cambios)).map(|_| ())
    }

    pub fn restaurar(&self, escritorios: &[Escritorio]) -> Resultado<()> {
        let home = self.home.to_string_lossy();
        let cambios: BTreeMap<i64, Value> = escritorios
            .iter()
            .filter(|e| !e.plugin.is_empty())
            .map(|e| {
                // Un fondo que no es nuestro conserva su configuración en Plasma: basta con volver.
                if !es_nuestro(&e.plugin) {
                    return (e.id, json!({ CAMBIAR_PLUGIN: e.plugin }));
                }
                // Si ya desinstalaste el plugin de Wallpaper Engine, el mismo fondo vuelve con el de
                // Wallux (usan las mismas claves) en vez de dejar el escritorio con un fondo roto.
                let plugin = if self.plugin_instalado(&e.plugin) {
                    e.plugin.as_str()
                } else {
                    PLUGIN_WALLUX
                };
                // KDE guarda «file:$HOME/…» con expansión; al reescribirla se perdería la marca
                // [$e], así que se expande aquí.
                let mut valores = json!({
                    "WallpaperSource": e.fuente.replace("$HOME", &home),
                    "WallpaperWorkShopId": e.workshop_id,
                    "RandomizeWallpaper": e.aleatorio,
                    CAMBIAR_PLUGIN: plugin,
                });
                if let (Some(a), Some(mapa)) = (&e.ajustes, valores.as_object_mut())
                    && let Some(claves) = claves_de_ajustes(a).as_object()
                {
                    mapa.extend(claves.clone());
                }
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
    fn poner_toca_las_nuestras_o_la_que_se_pida() {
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
                .contains("lo tienen: 0")
        );
        plasma.poner(&fondo(), &destinos).unwrap();
        let script = plasma.shell.scripts.borrow().last().unwrap().clone();
        assert!(
            script.contains(r#""500":{"RandomizeWallpaper":false"#),
            "{script}"
        );
        assert!(script.contains("mi%20v%C3%ADdeo"));
        assert!(!script.contains(r#""_plugin":""#), "{script}");

        // Una pantalla con otro fondo pasa al de Wallux si se pide.
        let solo = |p| plasma.destinos_para_poner(p).map(|l| l[0].id);
        assert_eq!(solo(None).unwrap(), 500);
        assert!(solo(Some(7)).is_err());
        plasma
            .poner(&fondo(), &plasma.destinos_para_poner(Some(1)).unwrap())
            .unwrap();
        let script = plasma.shell.scripts.borrow().last().unwrap().clone();
        assert!(
            script.contains(r#""501":{"RandomizeWallpaper":false"#)
                && script.contains(&format!(r#""_plugin":"{PLUGIN_WALLUX}""#)),
            "{script}"
        );
    }

    #[test]
    fn sin_ninguno_nuestro_se_pone_en_todas() {
        let shell = ShellFalso {
            respuesta: SALIDA.replace("com.github.catsout.wallpaperEngineKde", "org.kde.color"),
            ..ShellFalso::default()
        };
        let plasma = Plasma::nuevo(shell, PathBuf::from("/no/existe"), PathBuf::from("/home/u"));
        assert!(plasma.destinos(None).is_err());
        assert_eq!(plasma.destinos_para_poner(None).unwrap().len(), 2);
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
        // La que tenía otro fondo solo vuelve a él.
        assert!(scripts[0].contains(r#""501":{"_plugin":"org.kde.image"}"#));
    }

    #[test]
    fn ajustes_de_pantalla_se_leen_se_cambian_y_se_restauran() {
        let salida = r#"[{"id":500,"pantalla":0,"plugin":"com.github.catsout.wallpaperEngineKde","fuente":"f+scene","workshop":"1","aleatorio":"false","modo":1,"fps":30,"silencio":"false","volumen":40,"extender":"false","tam":[1080,1920],"pos":[1920,0]}]"#;
        let mut e = interpretar_escritorios(salida).unwrap().remove(0);
        assert_eq!(e.tamano, Some((1080, 1920)));
        assert_eq!(e.posicion, Some((1920, 0)));
        let a = e.ajustes.unwrap();
        assert_eq!(
            (a.encaje, a.fps, a.silencio, a.volumen, a.extender),
            (Encaje::Recortar, 30, false, 40, false)
        );
        assert_eq!(interpretar_escritorios(SALIDA).unwrap()[0].ajustes, None);

        let shell = ShellFalso::default();
        let plasma = Plasma::nuevo(shell, PathBuf::from("/no"), PathBuf::from("/home/u"));
        let cambio = CambioPantalla {
            fps: Some(60),
            ..CambioPantalla::default()
        };
        plasma.ajustar(&cambio, std::slice::from_ref(&e)).unwrap();
        let fuera = CambioPantalla {
            fps: Some(200),
            ..CambioPantalla::default()
        };
        assert!(plasma.ajustar(&fuera, std::slice::from_ref(&e)).is_err());
        e.ajustes = Some(AjustesPantalla::default());
        plasma.restaurar(std::slice::from_ref(&e)).unwrap();
        let scripts = plasma.shell.scripts.borrow();
        assert_eq!(
            scripts.len(),
            2,
            "el cambio inválido no llega a plasmashell"
        );
        assert!(
            scripts[0].contains(
                r#""DisplayMode":1,"Fps":60,"MuteAudio":false,"Pausado":false,"SpanScreens":false,"Volume":40"#
            ),
            "solo cambia lo pedido: {}",
            scripts[0]
        );
        assert!(scripts[1].contains(r#""Fps":15"#) && scripts[1].contains("WallpaperSource"));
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
        let dir = std::env::temp_dir().join(format!("wallux-kde-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let archivo = dir.join("global.json");
        std::fs::write(&archivo, r#"{"enabled": true}"#).unwrap();
        assert!(modo_global_activo(&archivo));
        std::fs::write(&archivo, r#"{"enabled": false}"#).unwrap();
        assert!(!modo_global_activo(&archivo));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn motor_cambia_el_plugin_y_copia_fondo_y_ajustes() {
        let sistema = std::env::temp_dir().join(format!("wallux-plugins-{}", std::process::id()));
        std::fs::create_dir_all(sistema.join(PLUGIN)).unwrap();
        std::fs::write(sistema.join(PLUGIN).join("metadata.json"), "{}").unwrap();
        let plasma = Plasma::nuevo(
            ShellFalso::default(),
            PathBuf::from("/no-existe"),
            PathBuf::from("/home/u"),
        )
        .con_plugins_sistema(sistema.clone());
        let mut e = interpretar_escritorios(SALIDA).unwrap().remove(0);
        e.ajustes = Some(AjustesPantalla::default());
        assert_eq!(
            plasma
                .cambiar_motor(Motor::Plugin, std::slice::from_ref(&e))
                .unwrap(),
            0
        );
        assert_eq!(
            plasma
                .cambiar_motor(Motor::Wallux, std::slice::from_ref(&e))
                .unwrap(),
            1
        );
        let scripts = plasma.shell.scripts.borrow();
        assert_eq!(scripts.len(), 1);
        assert!(
            scripts[0].contains(r#""_plugin":"com.github.aluiscard.wallux""#),
            "{}",
            scripts[0]
        );
        assert!(scripts[0].contains("file:/home/u/x/1/scene.json+scene"));
        assert!(scripts[0].contains(r#""DisplayMode":0"#));
        drop(scripts);

        plasma.restaurar(std::slice::from_ref(&e)).unwrap();
        let ultimo = plasma.shell.scripts.borrow().last().unwrap().clone();
        assert!(
            ultimo.contains(&format!(r#""_plugin":"{PLUGIN}""#)),
            "{ultimo}"
        );
        // Desinstalado el plugin de Wallpaper Engine, el mismo fondo vuelve con el de Wallux.
        std::fs::remove_dir_all(&sistema).unwrap();
        plasma.restaurar(std::slice::from_ref(&e)).unwrap();
        let ultimo = plasma.shell.scripts.borrow().last().unwrap().clone();
        assert!(
            ultimo.contains(&format!(r#""_plugin":"{PLUGIN_WALLUX}""#))
                && ultimo.contains("scene.json+scene"),
            "{ultimo}"
        );
        assert_eq!(motor_de(PLUGIN_WALLUX), Some(Motor::Wallux));
        assert_eq!(Motor::desde_clave("WALLUX"), Some(Motor::Wallux));
        assert!(es_nuestro(PLUGIN) && es_nuestro(PLUGIN_WALLUX) && !es_nuestro("org.kde.image"));
    }

    #[test]
    fn archivo_de_la_fuente() {
        assert_eq!(
            archivo_de("file:///home/u/431960/2/mi%20escena.json+scene"),
            Some((
                PathBuf::from("/home/u/431960/2/mi escena.json"),
                "scene".to_owned()
            ))
        );
        assert_eq!(archivo_de("sin-tipo"), None);
    }
}
