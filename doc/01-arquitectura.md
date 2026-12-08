# Arquitectura e investigación técnica

Investigación hecha el 2026-12-07 sobre una instalación real (CachyOS, Plasma 6 Wayland,
`wallpaper-engine-kde-plugin-git 0.8.0.r760`, Wallpaper Engine por Steam + Proton). Lo de §1 y §2
está comprobado con la versión Python; lo marcado **[verificar]** se comprueba en Rust antes de
construir encima.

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
  por escritorio no mandan: `wegestor` avisa y no toca nada.
- El script lleva los datos como JSON embebido, nunca texto del usuario interpolado.

## 3. Diseño

```
              ┌──────────────── wegestor-ventana (Slint) ───────────────┐
              │ rejilla de fondos · búsqueda/filtros · playlists        │  se abre y se cierra
              └───────────────┬──────────────────────────────────────────┘
                              │ JSON por línea, socket Unix
 wegestor (CLI) ─────────────►│ $XDG_RUNTIME_DIR/wegestor.sock
                              ▼
                     wegestor rotador (residente, sin GUI)
                              │ zbus: evaluateScript
                              ▼
                 plasmashell → wallpaper-engine-kde-plugin
```

### Crates (workspace de Cargo)

| Crate | Qué | Depende de |
|---|---|---|
| `nucleo` | Leer `config.json`/`project.json`, biblioteca, filtros, orden de reproducción, playlists propias, protocolo del socket. **Puro**: sin procesos, sin D-Bus | `serde`, `serde_json`, `toml` |
| `kde` | `Plasma`: escritorios, poner fondo, copia y restauración; detrás de un trait para probar con dobles | `nucleo`, `zbus` |
| `wegestor` | Binario: CLI y rotador (`wegestor rotador`) | `nucleo`, `kde` |
| `wegestor-ventana` | Binario Slint: la ventana | `nucleo`, `slint`, `image` |

Dos binarios para que el rotador no cargue nada de la interfaz.

### Rotador

- Un hilo, sin runtime async propio: espera al siguiente cambio o a un mensaje del socket
  (lo que llegue antes).
- Estado (`playlist`, posición, historial, copia del plugin) en
  `~/.local/state/wegestor/estado.json`: tras reiniciar, retoma la playlist.
- Cada pocos segundos lee `WallpaperWorkShopId`: si cambió a mano, lo anota y sigue desde ahí.
- Servicio de usuario de systemd (`wegestor.service`) atado a `graphical-session.target`.
- zbus usa su propio ejecutor interno; **[verificar]** cuánta memoria y cuántos hilos añade la API
  bloqueante (`zbus::blocking`). Si se pasa del objetivo, alternativa: `qdbus6` como subproceso.

### Ventana

- Slint con renderizador por software o femtovg **[verificar]** cuál gasta menos con ~100
  miniaturas.
- Miniaturas: primer fotograma de la vista previa reducido a 256 px y guardado en
  `~/.cache/wegestor/miniaturas/<id>-<mtime>.png`; Slint solo lee PNG (sin activar
  `image-default-formats`). Se generan bajo demanda, en un hilo aparte.
- Lista virtualizada **[verificar]** que `ListView` de Slint solo crea las filas visibles; la
  rejilla se monta como filas de N tarjetas.
- Habla con el rotador por el socket; si no está, poner un fondo suelto funciona igual (llama a
  `kde` directamente).

### Playlists propias

`~/.config/wegestor/playlists.toml`, formato en [`02-formato-de-datos.md`](02-formato-de-datos.md).
En la ventana se muestran junto a las de Wallpaper Engine, marcadas como de solo lectura estas.

## Fuentes

- https://github.com/RainyPixel/wallpaper-engine-kde-plugin
- https://develop.kde.org/docs/plasma/scripting/
- https://docs.slint.dev/latest/docs/rust/slint/ (`Image::load_from_path`: PNG, JPEG y SVG por defecto)
- https://github.com/z-galaxy/zbus
