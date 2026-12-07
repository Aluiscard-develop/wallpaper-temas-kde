# Arquitectura e investigación técnica

Investigación hecha el 2026-12-07 sobre una instalación real (CachyOS, Plasma 6 Wayland,
`wallpaper-engine-kde-plugin-git 0.8.0.r760`, Wallpaper Engine por Steam + Proton). Lo marcado
**[verificar]** se comprueba en el Hito 0 antes de construir encima.

## 1. Referencia: el proyecto de Windhawk

[sarthakaksh/windhawk-wallpaper-adaptive-widgets](https://github.com/sarthakaksh/windhawk-wallpaper-adaptive-widgets)
(MIT) son tres mods de Windhawk + una config de YASB:

| Pieza | Qué hace | Equivalente aquí |
|---|---|---|
| Clock-s | Reloj de escritorio con 7 estilos; posición, estilo y colores **guardados por fondo**; editor con atajo | Widget reloj del plasmoid + layouts por fondo |
| Audio visualizer + lyrics | Barras, letras (LRCLIB), carátula, recorte PNG | V2 (MPRIS + cava) |
| Fast Wallpaper Switcher | Carrusel para elegir fondo con transiciones | Selector de tema / fondo |
| YASB | Barra de estado tematizada | Esquema de color de Plasma (panel incluido) |

Lo importante: allí **los colores no se extraen del fondo**, se fijan a mano por fondo en un editor, y
se detecta el cambio de fondo leyendo el sistema. Aquí se hacen las dos cosas: paleta automática y
ajuste manual por fondo que la sobrescribe.

## 2. Dónde están los datos de Wallpaper Engine

### Playlists

`~/.local/share/Steam/steamapps/common/wallpaper_engine/config.json`:

```json
{ "steamuser": { "general": { "playlists": [ {
  "name": "Fondoslinux",
  "items": [
    "Z:/home/<usuario>/.local/share/Steam/steamapps/workshop/content/431960/2799397646/scene.pkg",
    "Z:/home/<usuario>/.local/share/Steam/steamapps/workshop/content/431960/1616446193/ask_v2.mp4"
  ],
  "settings": { "delay": 60, "mode": "timer", "order": "random",
                "transition": "0", "transitiontime": 1500,
                "updateonpause": false, "videosequence": false }
} ] } } }
```

- La clave de primer nivel es el usuario de WE (`steamuser`); puede haber varias.
- Las rutas son de Windows bajo Proton: `Z:/` = `/`. El id del Workshop es la carpeta padre.
- `delay` está en minutos con `mode: timer` **[verificar los otros modos: `daytime`, al iniciar…]**.
- Fondos propios o del editor viven en `wallpaper_engine/projects/myprojects/` y
  `projects/defaultprojects/`.
- Wallpaper Engine guarda copias `config.json.bak-*`: se lee el archivo, nunca se escribe.

### Cada fondo

`workshop/content/431960/<id>/project.json`: `title`, `type` (`scene` | `video` | `web`), `file`,
`preview` (jpg o gif) y `general.properties`. Muchos traen `schemecolor` («0.09 0.09 0.09», RGB en
0–1): es el color que el autor eligió para el fondo y sirve de semilla de la paleta.

## 3. Cómo controlar el fondo en KDE

El plugin (`com.github.catsout.wallpaperEngineKde`, fork de RainyPixel para Plasma 6) guarda por
escritorio en `~/.config/plasma-org.kde.plasma.desktop-appletsrc`:

```
[Containments][500][Wallpaper][com.github.catsout.wallpaperEngineKde][General]
WallpaperSource=file:$HOME/.local/share/Steam/.../431960/2799397646/scene.json+scene
WallpaperWorkShopId=2799397646
RandomizeWallpaper=true
SwitchTimer=59
```

`WallpaperSource` = `file:<ruta al archivo principal>+<tipo>`.

Además tiene un **modo global** (todas las pantallas con el mismo fondo):

- Archivo `~/.config/wekde/global.json` (`enabled`, `WallpaperSource`, `WallpaperWorkShopId`,
  `RandomizeWallpaper`, `SwitchTimer`…).
- Cuando cambia, el plugin avisa por D-Bus: interfaz `com.github.catsout.wallpaperEngineKde.Sync`,
  señal `GlobalConfigChanged`, y cada pantalla recarga **[verificar ruta del objeto D-Bus]**.

Dos formas de cambiar el fondo:

| Vía | Cómo | Pros / contras |
|---|---|---|
| **A. Scripting de Plasma** (elegida) | `qdbus6 org.kde.plasmashell /PlasmaShell evaluateScript '<js>'` con `d.currentConfigGroup = ["Wallpaper", plugin, "General"]; d.writeConfig("WallpaperSource", …)` | API pública y documentada de Plasma; `writeConfig` en el grupo `Wallpaper` se aplica al instante. Funciona con o sin modo global |
| B. `global.json` + señal D-Bus | Escribir el JSON y emitir `GlobalConfigChanged` | Interna del plugin, puede cambiar sin aviso. Queda como alternativa |

Mientras un tema está activo se pone `RandomizeWallpaper=false` (si no, el plugin y el demonio se
pelean) y se restaura al salir.

**Detectar cambios manuales:** vigilar (inotify) `appletsrc` y `wekde/global.json`; si
`WallpaperSource` cambia y no lo hizo el demonio, se trata como «fondo elegido a mano» y se
recalcula la paleta igual.

## 4. Paleta

Orden de fuentes para cada fondo:

1. Ajuste manual guardado en el tema para ese fondo (gana siempre).
2. `schemecolor` del `project.json`, como semilla.
3. Imagen `preview` (primer fotograma si es gif) → color dominante.

Algoritmo: **Material You** (cuantización + puntuación, librería `materialyoucolor` de Python, la que
usa kde-material-you-colors) para tener esquemas claro/oscuro coherentes; contraste comprobado con
WCAG (texto ≥ 4.5:1). Resultado en caché por id + fecha de modificación.

Fondos animados: la vista previa representa bien el fondo en la mayoría de casos. Capturar
fotogramas en vivo (KWin ScreenShot2) queda fuera del MVP.

## 5. Aplicar colores a Plasma

| Destino | Cómo |
|---|---|
| Esquema de color | Generar `~/.local/share/color-schemes/WallpaperTemas.colors` y ejecutar `plasma-apply-colorscheme WallpaperTemas` (para forzar la recarga se alternan dos nombres, A/B) |
| Color de acento | `plasma-apply-colorscheme --accent-color "#rrggbb"` (opción comprobada en esta instalación) |
| Konsole | Perfil `.colorscheme` generado |
| Widgets propios | Mensaje por WebSocket al plasmoid |
| Otros (pywal, GTK) | V2, mediante plantillas |

Alternativa considerada: delegar en **kde-material-you-colors**. Lee el fondo por el scripting de
Plasma y, para plugins que no conoce, por captura de pantalla. Se puede ofrecer como «aplicador
externo» opcional, pero no como dependencia: no entiende `schemecolor`, ni playlists, ni widgets.

## 6. Widgets adaptativos: plasmoid «Temas»

Plasmoid QML (Plasma 6), sin fondo (`Plasmoid.backgroundHints: NoBackground`), que se conecta al
demonio por `ws://127.0.0.1:<puerto>`. El demonio le manda `{fondo, paleta, layout}` y el widget:

- se pinta con la paleta del fondo (no solo con el esquema global);
- cambia de estilo y posición según el layout guardado para ese fondo;
- tiene un modo edición (atajo) para mover y ajustar, y guarda el resultado **en el tema, por fondo**,
  como Clock-s.

Widgets previstos: reloj/fecha (MVP), música MPRIS (MVP), VTuber (opcional), visualizador de audio y
letras (V2).

Nota: el scripting de Plasma no permite fijar la geometría de un widget (`setGeometry` no hace
nada). Por eso la posición se resuelve **dentro** del plasmoid: un solo plasmoid a pantalla completa
y transparente coloca sus piezas donde dice el layout **[verificar que la transparencia no tapa los
clics del escritorio]**.

## 7. Integración con Open-LLM-VTuber

Se toma de Open-LLM-VTuber la forma del servicio: backend Python con FastAPI, config en YAML,
WebSocket hacia la interfaz y carpetas de recursos (`characters/`, `backgrounds/`). Integración
opcional por tema:

- `vtuber.personaje`: el personaje (YAML de `characters/`) que se activa con el tema.
- `vtuber.fondo: auto`: copia la vista previa del fondo actual a `backgrounds/` para que el escenario
  web del VTuber combine con el escritorio.
- La paleta se pasa al frontend del VTuber (CSS custom properties) y, opcionalmente, como «ambiente»
  al prompt del personaje.

Cuidado con la VRAM: el fondo de WE y el stack VTuber local comparten la RTX 2060 Super. Si el VTuber
está activo, el tema puede pedir pausar o elegir fondos `video` en lugar de `scene`.

## 8. Componentes

```
src/wallpaper_temas/
  we/            lector de config.json y project.json (solo lectura)
  motor/         interfaz «MotorDeFondo» + implementación KDE (scripting de Plasma)
  paleta/        extracción, caché, contraste
  aplicadores/   kde_colores, acento, konsole, websocket_widgets, vtuber
  temas/         carga y validación de temas YAML
  daemon.py      bucle: temporizador de playlist + vigilancia de cambios
  cli.py         `temas listar | activar <tema> | siguiente | anterior | desactivar | estado`
plasmoid/        com.github.aluiscard.temas (QML)
systemd/         wallpaper-temas.service (servicio de usuario)
```

## Fuentes

- https://github.com/sarthakaksh/windhawk-wallpaper-adaptive-widgets
- https://github.com/RainyPixel/wallpaper-engine-kde-plugin
- https://github.com/Open-LLM-VTuber/Open-LLM-VTuber
- https://pypi.org/project/kde-material-you-colors/
- https://develop.kde.org/docs/plasma/widget/properties/
- https://invent.kde.org/plasma/plasma-workspace (shell/scripting: `applet.cpp`, `widget.cpp`)
