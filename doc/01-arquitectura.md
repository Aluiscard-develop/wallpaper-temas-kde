# Arquitectura e investigación técnica

Investigación hecha el 2026-12-07 sobre una instalación real (CachyOS, Plasma 6 Wayland,
`wallpaper-engine-kde-plugin-git 0.8.0.r760`, Wallpaper Engine por Steam + Proton). Lo de §1 y §2
está comprobado con la versión Python; lo que había que verificar en Rust se midió en R0–R4
(ver `estado-implementacion.md`).

## 1. Dónde están los datos de Wallpaper Engine

### Playlists

`~/.local/share/Steam/steamapps/common/wallpaper_engine/config.json`:

```json
{ "steamuser": { "general": { "playlists": [ {
  "name": "Fondoslinux",
  "items": [
    "Z:/home/<usuario>/.local/share/Steam/steamapps/workshop/content/431960/2799397646/scene.pkg",
    "Z:/home/<usuario>/.local/share/Steam/steamapps/workshop/content/431960/1616446193/ask_v2.mp4"
  ],
  "settings": { "delay": 60, "mode": "timer", "order": "random" }
} ] } } }
```

- La clave de primer nivel es el usuario de WE; puede haber varias (se unen sin duplicar).
- Rutas de Windows bajo Proton: `Z:/` = `/`. El id del Workshop es la carpeta padre.
- `delay` en minutos con `mode: timer`. Otros modos se tratan como `timer` (P-03).
- Puede haber fondos de la playlist ya desinstalados: se omiten y se avisan.

### Cada fondo

`workshop/content/431960/<id>/project.json` (89 de 89 traen todas estas claves): `title`, `type`
(`scene` | `video` | `web`, en cualquier mayúscula), `file`, `preview` (jpg, png o **gif**), `tags`
(«Anime», «Pixel art», «Game»…). Puede empezar con BOM UTF-8. Las vistas previas miden 160–1024 px,
casi todas 192–256.

## 2. Cómo controlar el fondo en KDE

El plugin (`com.github.catsout.wallpaperEngineKde`) guarda por escritorio (una por pantalla):

```
[Containments][500][Wallpaper][com.github.catsout.wallpaperEngineKde][General]
WallpaperSource=file:$HOME/.local/share/Steam/.../431960/2799397646/scene.json+scene
WallpaperWorkShopId=2799397646
RandomizeWallpaper=true
```

Se cambia con el scripting de Plasma (ADR 0001), por D-Bus:
`org.kde.plasmashell` `/PlasmaShell` `org.kde.PlasmaShell.evaluateScript(string) → string`, con
`desktops()`, `d.currentConfigGroup = ["Wallpaper", plugin, "General"]`, `readConfig`/`writeConfig`.

- `WallpaperSource` = `file://` + ruta con cada segmento codificado como `encodeURIComponent` +
  `/<archivo>+<tipo>`; además `WallpaperWorkShopId`.
- Mientras rota una playlist, `RandomizeWallpaper=false` (si no, el plugin y el rotador se pelean);
  se restaura al detener.
- `readConfig` puede devolver `$HOME` literal: se expande al restaurar.
- Con el **modo global** del plugin (`~/.config/wekde/global.json`, `enabled: true`) las escrituras
  por escritorio no mandan: `wallux` avisa y no toca nada.
- El script lleva los datos como JSON embebido, nunca texto del usuario interpolado.

## 3. Diseño

```
              ┌──────────────── wallux-ventana (Slint) ───────────────┐
              │ rejilla de fondos · búsqueda/filtros · playlists        │  se abre y se cierra
              └───────────────┬──────────────────────────────────────────┘
                              │ JSON por línea, socket Unix
 wallux (CLI) ─────────────►│ $XDG_RUNTIME_DIR/wallux.sock
                              ▼
                     wallux rotador (residente, sin GUI)
                              │ zbus: evaluateScript
                              ▼
                 plasmashell → fondo «Wallux» ◄─ wallux-render
```

### Crates (workspace de Cargo)

| Crate | Qué | Depende de |
|---|---|---|
| `nucleo` | Leer `config.json`/`project.json`, biblioteca, filtros, orden de reproducción, playlists propias, protocolo del socket. **Puro**: sin procesos, sin D-Bus | `serde`, `serde_json`, `toml` |
| `kde` | `Plasma`: escritorios, poner fondo, copia y restauración; detrás de un trait para probar con dobles | `nucleo`, `zbus` |
| `wallux` | Binario: CLI y rotador (`wallux rotador`) | `nucleo`, `kde` |
| `wallux-ventana` | Binario Slint: la ventana | `nucleo`, `slint`, `image` |

Dos binarios para que el rotador no cargue nada de la interfaz.

### Rotador

- Un hilo, sin runtime async propio: espera al siguiente cambio o a un mensaje del socket
  (lo que llegue antes).
- Estado (`playlist`, posición, historial, copia del plugin) en
  `~/.local/state/wallux/estado.json`: tras reiniciar, retoma la playlist.
- Cada pocos segundos lee `WallpaperWorkShopId`: si cambió a mano, lo anota y sigue desde ahí.
- Servicio de usuario de systemd (`wallux.service`) atado a `graphical-session.target`.
- zbus 6 no tiene API bloqueante: `zbus::block_on` con una conexión por llamada. Medido: el rotador
  ocupa 4,3 MB con 2 hilos.

### Ventana

- Slint con renderizador por software: 50 MB frente a 256 MB + VRAM con femtovg (medido).
- Miniaturas: primer fotograma de la vista previa reducido a 192 px y guardado en
  `~/.cache/wallux/miniaturas/<id>-<mtime>.png`; se decodifican con el crate `image` y
  se pasan a Slint como píxeles. Se generan en un hilo aparte.
- `ListView` de Slint solo crea las filas visibles; la rejilla se monta como filas de N tarjetas.
- Habla con el rotador por el socket; si no está, poner un fondo suelto funciona igual (llama a
  `kde` directamente).

### Ajustes por pantalla

Claves del plugin por escritorio: `DisplayMode` (0 ajustar, 1 rellenar recortando, 2 estirar),
`Fps` (5–60), `MuteAudio`, `Volume` (0–100) y `SpanScreens` (extender: el plugin dibuja el fondo
con la geometría de todo el escritorio). `script_leer` las lee junto con el tamaño de la pantalla
(`screenGeometry`); `Peticion::Ajustar { pantalla, cambio }` aplica un `CambioPantalla` parcial
sobre lo que ya hay. Los ajustes entran en el respaldo: si el respaldo es de antes de R14, se
completan con los valores actuales justo antes del primer cambio. «Extender» se aplica siempre a
todas las pantallas.

### Desinstalar

`wallux::desinstalar` mira de qué carpeta viene el fondo (`nucleo::desinstalar::procedencia`):
- **Workshop**: se añade a `ocultos.toml` y se abre `steam://url/CommunityFilePage/<id>` con
  `xdg-open`. Borrar la carpeta no sirve: Steam la vuelve a descargar mientras sigas suscrito.
- **Proyecto propio** (`projects/myprojects`): `gio trash` (o `kioclient move … trash:/`), solo con
  confirmación (`--si` en la CLI, segundo clic en la ventana).
- **Incluido** (`projects/defaultprojects`): solo se añade a `ocultos.toml`; sus archivos no se
  tocan. Como su carpeta nunca desaparece, sigue oculto hasta `wallux mostrar <id>`.

No se desinstala un fondo que esté puesto en alguna pantalla. Abrir Steam y la papelera van tras
el trait `Sistema`, así las pruebas no tocan nada real.

### Selector (atajo de teclado)

`wallux-ventana --selector` abre a pantalla completa un carrusel de tarjetas inclinadas: el fondo
elegido en grande y los vecinos a los lados. El renderizador por software de Slint no admite
transformaciones, así que el paralelogramo se recorta en la propia imagen (alfa) al generar la
miniatura, en `miniaturas/inclinadas/`; solo se cargan las ~19 tarjetas cercanas al centro. Para saber la **pantalla activa** se cruzan tres fuentes por posición:
`org.kde.KWin.activeOutputName` (D-Bus) da la salida con el foco, `kscreen-doctor -j` su posición,
y `screenGeometry(i)` en el scripting de Plasma la de cada pantalla. Si falla, actúa en todas.
El atajo es un servicio de kglobalaccel (`[services][wallux-selector.desktop] _launch`), que
lanza el `.desktop` al pulsarlo.

### Motor de cada pantalla (ADR 0003 y 0004)

El fondo de cada escritorio lo pinta el fondo «Wallux» (`com.github.aluiscard.wallux`) o, si ya lo
tenía, el plugin de Wallpaper Engine, que usa las mismas claves. Poner un fondo en una pantalla con
otro tipo de fondo la pasa al de Wallux; sin pedir pantalla solo se tocan las que ya son nuestras
(si no hay ninguna, todas). Los scripts leen y escriben en el grupo
del plugin de cada escritorio; la clave especial `_plugin` de `script_escribir` cambia de plugin
antes de escribir (motor y restaurar). Las escenas del motor Wallux las pinta `wallux-render` y
llegan por PipeWire (`NodeId`). Detalle en [`07-renderizador.md`](07-renderizador.md).

### Playlists propias

`~/.config/wallux/playlists.toml`, formato en [`02-formato-de-datos.md`](02-formato-de-datos.md).
En la ventana se muestran junto a las de Wallpaper Engine, marcadas como de solo lectura estas.

## Fuentes

- https://github.com/RainyPixel/wallpaper-engine-kde-plugin
- https://develop.kde.org/docs/plasma/scripting/
- https://docs.slint.dev/latest/docs/rust/slint/ (`Image::load_from_path`: PNG, JPEG y SVG por defecto)
- https://github.com/z-galaxy/zbus
