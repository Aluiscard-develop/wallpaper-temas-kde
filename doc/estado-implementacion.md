# Estado de implementación

| Hito | Estado | Verificado con |
|---|---|---|
| 0 — Cimientos y pruebas de concepto | hecho | Pruebas de concepto abajo; gate en verde |
| 1 — Leer Wallpaper Engine | hecho | `temas playlists -d` con la instalación real: «Fondoslinux», 55 fondos + 12 ya desinstalados |
| 2 — Reproducir la playlist en KDE | hecho | Escritorio real: `activar`, `siguiente`, `anterior`, `ir`, cambio en ~0,4 s; `desactivar` devolvió fondos, rotación aleatoria del plugin, BreezeDark y acento originales. El demonio retoma el tema tras reiniciarse |
| 3 — Paleta y colores de Plasma | hecho | `kdeglobals` cambia a `WallpaperTemasA/B` con el acento del fondo; pruebas de propiedades de contraste (150 paletas al azar) |
| 4 — Plasmoid de widgets | hecho | Capturas en ventana (`plasmawindowed`) y en el escritorio real sobre un fondo animado |
| 5 — Layouts por fondo | hecho | Pieza guardada en un fondo → otro fondo vuelve a la posición automática → al volver se recupera (capturas) |
| 6 — Selector de temas | hecho | Capturas del selector con 5 temas; `temas elegir` lo abre |
| 7 — Integración VTuber | hecho | `backgrounds/wallpaper-temas.jpg` a 1920×1080 desde un fondo de vídeo, más `wallpaper-temas.json` |

Gate: `uv run ruff format --check . && uv run ruff check . && uv run mypy && uv run pytest -q` → 90
pruebas en verde. QML: `qmllint` sin avisos con las opciones del CI.

## Pendiente de probar a mano

No se pudo simular el ratón en la sesión (no hay ydotool ni similar), así que falta comprobar con
clics reales: arrastrar una pieza, los botones de la barra de edición, las tarjetas del selector y la
pestaña «Fondos de la playlist». El guardado que disparan sí está probado (pruebas del demonio y
`guardar_pieza` enviado por WebSocket, con captura del resultado).

## Resultados de las pruebas de concepto (Hito 0, 2026-12-07)

1. **Cambiar el fondo con el scripting de Plasma: funciona.** `evaluateScript` con
   `currentConfigGroup = ["Wallpaper", "com.github.catsout.wallpaperEngineKde", "General"]` y
   `writeConfig("WallpaperSource", …)` hace que el plugin cargue el fondo nuevo al momento (el
   registro muestra `load backend: backend/QtMultimedia.qml` justo después). `desktops()` da un
   escritorio por pantalla con `screen` y `readConfig`.
2. **Ruta D-Bus del modo global: no hace falta.** Con la vía 1 funcionando se descarta escribir
   `global.json` (ADR 0001).
3. **Colores: funciona con un matiz.**
   - `plasma-apply-colorscheme <nombre>` aplica un `.colors` propio de `~/.local/share/color-schemes/`.
   - `--accent-color` cambia los colores al momento pero **no** guarda `AccentColor` en
     `kdeglobals`, y el siguiente esquema lo pisa. Lo correcto: `kwriteconfig6 --file kdeglobals
     --group General --key AccentColor r,g,b` y después aplicar el esquema.

## Hallazgos durante la implementación

- El plugin **sí lee las playlists de Wallpaper Engine** (`WallpaperListModel.qml`, `loadPlaylists`),
  pero solo como filtro de su rotación aleatoria.
- `readConfig("WallpaperSource")` devuelve `file:$HOME/…` sin expandir; al restaurar hay que expandir
  `$HOME`, porque `writeConfig` no conserva la marca `[$e]`.
- YAML lee los ids del Workshop sin comillas como enteros: se normalizan a texto.
- plasmashell guarda en caché el QML de un plasmoid: tras `kpackagetool6 -u` hay que reiniciar
  plasmashell (o probar con `plasmawindowed`, que es un proceso nuevo).
- En QML, `conexion: conexion` dentro de un componente con una propiedad del mismo nombre se refiere a
  sí misma: el id del objeto de conexión se llama `servicio`.
