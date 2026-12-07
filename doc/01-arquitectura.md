# Arquitectura e investigación técnica

Investigación hecha el 2026-12-07 sobre una instalación real (CachyOS, Plasma 6 Wayland,
`wallpaper-engine-kde-plugin-git 0.8.0.r760`, Wallpaper Engine por Steam + Proton). Los puntos que
había que verificar se comprobaron en el Hito 0 (ver `estado-implementacion.md`).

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
- `delay` está en minutos con `mode: timer`. Otros modos (por hora del día…) se tratan como `timer` (P-03).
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
  señal `GlobalConfigChanged`, y cada pantalla recarga. No se usa: con el modo global activo el
  demonio avisa de que hay que desactivarlo.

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

Orden de fuentes para el acento de cada fondo:

1. `por_fondo.<id>.acento` del tema (ajuste manual).
2. `colores.acento` si el tema tiene `modo: fijo`.
3. Vista previa (primer fotograma si es gif): se reduce a 16 colores (median cut de Pillow) y gana el
   que más puntúa en croma × √proporción, descartando casi negros, casi blancos y grises.
4. `schemecolor` del `project.json` (los 89 fondos instalados lo traen, pero muchos son negro o gris).
5. Azul por defecto.

Los tonos (fondo, superficie, botón, texto…) se generan en **OKLCH** con el matiz del acento y un
croma bajo, y se corrigen hasta cumplir contraste WCAG: texto ≥ 7:1, texto inactivo ≥ 4.5:1,
acento ≥ 3:1, texto sobre acento ≥ 4.5:1 (comprobado con pruebas de propiedades). Se descartó
`materialyoucolor` para no añadir una dependencia: con OKLCH basta y queda todo probado.
La muestra de cada vista previa se guarda en caché por id + fecha de modificación.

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

## 6. Widgets adaptativos: plasmoid «Temas de Wallpaper Engine»

Plasmoid QML (Plasma 6, `com.github.aluiscard.temas`), sin fondo, conectado al demonio por
`ws://127.0.0.1:47821` (QtWebSockets; no manda cabecera Origin, así que pasa el filtro del demonio).

- Recibe `{"tipo": "fondo", tema, fondo, paleta, widgets, piezas, …}` en cada cambio y se repinta.
- **Reloj** (clásico, póster, tech, mínimo) y **música** (módulo privado `org.kde.plasma.private.mpris`,
  el mismo del widget multimedia de Plasma; puede cambiar entre versiones de Plasma).
- **Barra** al pasar el ratón: tema y fondo actuales, anterior/siguiente, «Colocar widgets» y selector.
- **Colocar widgets**: cada pieza se arrastra y tiene una barra con estilo, tamaño y colores (automático,
  acento, dominantes claros del fondo, blanco). Cada cambio manda `guardar_pieza` y se guarda en
  `por_fondo.<id>` del tema; el demonio lo difunde a todos los widgets.
- **Selector**: tarjetas de temas (miniaturas, variante, intervalo, acento fijo, VTuber) y rejilla de
  fondos de la playlist para saltar a uno.
- `temas elegir` / `temas colocar` mandan `{"tipo": "ui"}` a los widgets: sirven para atajos de
  teclado.

El scripting de Plasma no permite fijar la geometría de un widget (`setGeometry` no hace nada), así
que la posición se resuelve dentro del plasmoid: las piezas se colocan en fracciones del área del
widget. Abierto: si un widget grande tapa los clics a los iconos del escritorio (P-05).

## 7. Integración con Open-LLM-VTuber

Con `vtuber.carpeta`, en cada cambio de fondo se escribe `backgrounds/wallpaper-temas.jpg` (fotograma
del vídeo a resolución completa con `ffmpeg`; si no, la vista previa, que suele medir 160–256 px) y
`wallpaper-temas.json` con la paleta. El frontend lista `backgrounds/` y se elige ese archivo una vez.

Descartado: cambiar de personaje por tema. El mensaje `switch-config` de Open-LLM-VTuber solo cambia la
configuración de la conexión que lo envía, no la de la pestaña del VTuber abierta.

Cuidado con la VRAM: el fondo de WE y el stack VTuber local comparten la RTX 2060 Super (P-06).

## 8. Componentes

```
src/wallpaper_temas/
  we.py           lectura de config.json y project.json (solo lectura)          puro
  tema.py         temas YAML: validación, guardado, piezas por fondo            puro + E/S de archivo
  reproductor.py  orden de la playlist (bolsa aleatoria, historial)             puro
  color.py        sRGB ↔ OKLCH, contraste WCAG                                  puro
  paleta.py       acento y tonos de la interfaz                                 puro
  esquema_kde.py  .colors de KDE y .colorscheme de Konsole                      puro
  imagen.py       muestreo de la vista previa con Pillow + caché
  motor_kde.py    control del plugin por qdbus6 evaluateScript
  aplicadores.py  colores de Plasma (kwriteconfig6, plasma-apply-colorscheme) y Konsole
  vtuber.py       fondo y paleta para Open-LLM-VTuber
  estado.py       tema activo y copia para deshacer (~/.local/state/wallpaper-temas)
  servicio.py     orquestación (síncrona, con dobles en las pruebas)
  daemon.py       WebSocket + temporizadores (asyncio)
  cliente.py, cli.py
plasmoid/         com.github.aluiscard.temas (QML)
systemd/          wallpaper-temas.service (servicio de usuario)
```

Regla de dependencia: los módulos marcados «puro» no lanzan procesos ni usan red. Todo lo que toca el
sistema entra en `servicio.py` por `MotorDeFondo` y `Aplicador` (Protocol).

## Fuentes

- https://github.com/sarthakaksh/windhawk-wallpaper-adaptive-widgets
- https://github.com/RainyPixel/wallpaper-engine-kde-plugin
- https://github.com/Open-LLM-VTuber/Open-LLM-VTuber
- https://pypi.org/project/kde-material-you-colors/
- https://develop.kde.org/docs/plasma/widget/properties/
- https://invent.kde.org/plasma/plasma-workspace (shell/scripting: `applet.cpp`, `widget.cpp`)
