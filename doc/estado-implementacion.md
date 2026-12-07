# Estado de implementación

| Hito | Estado | Notas |
|---|---|---|
| 0 — Cimientos y pruebas de concepto | hecho | Ver resultados abajo |
| 1 — Leer Wallpaper Engine | hecho | `temas playlists [-d]`, `temas nuevo`, `temas temas`. Real: «Fondoslinux» 55 fondos + 12 desinstalados |
| 2 — Reproducir la playlist en KDE | hecho | Demonio + `activar/siguiente/anterior/ir/estado/desactivar`. Probado en el escritorio real: cambio en ~0,4 s y `desactivar` restaura fondos, aleatorio, esquema y acento |
| 3 — Paleta y colores de Plasma | hecho | Acento + esquema `WallpaperTemasA/B` + Konsole. Contraste comprobado con pruebas de propiedades |
| 4 — Plasmoid de widgets | pendiente | |
| 5 — Layouts por fondo | pendiente | |
| 6 — Selector de temas | pendiente | |
| 7 — Integración VTuber | pendiente | |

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

## Corrección de la investigación inicial

El plugin **sí lee las playlists de Wallpaper Engine** (`WallpaperListModel.qml`, `loadPlaylists`),
pero solo como filtro de su rotación aleatoria: no respeta orden ni intervalo, y no toca colores ni
widgets. El valor del proyecto se mantiene; se corrige el README.
