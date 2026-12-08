# Estado de implementación

## Gestor en Rust (actual)

Plan escrito (`doc/00`, `01`, `02`, `05`, ADR 0002). Ningún hito empezado.

| Hito | Estado |
|---|---|
| R0 — Cimientos | pendiente |
| R1 — Leer la biblioteca | pendiente |
| R2 — Poner un fondo | pendiente |
| R3 — Rotador | pendiente |
| R4 — Ventana: biblioteca | pendiente |
| R5 — Buscar y filtrar | pendiente |
| R6 — Ventana: reproducir | pendiente |
| R7 — Playlists propias | pendiente |
| R8 — Empaquetado y medida | pendiente |

## Versión Python «temas» (sustituida)

Hitos 0–7 hechos y probados; código en el historial hasta `9275200`. El 2026-12-07 se desinstaló de
la PC de Fernando y su escritorio volvió al estado original (fondos 2799397646 y 1616446193,
rotación al azar, BreezeDark, acento `61,212,37`). Lo que sigue se conserva por lo aprendido.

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
