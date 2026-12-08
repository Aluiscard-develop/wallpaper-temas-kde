# ADR 0001 — Controlar el fondo con el scripting de Plasma, no con un motor propio

- **Estado:** aceptada (comprobada en el Hito 0)
- **Fecha:** 2026-12-07

## Contexto

Hay que mostrar en KDE los fondos de una playlist de Wallpaper Engine. Opciones:

1. Usar `wallpaper-engine-kde-plugin`, que ya está instalado y pinta escenas, vídeos y webs, y
   decirle qué fondo poner.
2. Lanzar `linux-wallpaperengine` como motor propio.
3. Escribir un motor nuevo.

Para decirle al plugin qué fondo poner hay dos vías: el scripting de Plasma (`evaluateScript` por
D-Bus, API pública) o el `~/.config/wekde/global.json` del plugin más su señal D-Bus (interna).

## Decisión

Opción 1, por el scripting de Plasma. `global.json` queda como alternativa si el scripting falla.

## Consecuencias

- Cero trabajo de renderizado; se hereda la compatibilidad del plugin (y sus fallos con algunas
  escenas).
- Dependemos del formato de `WallpaperSource` (`file:<ruta>+<tipo>`), que es del plugin. Se aísla en
  `motor/kde.py` y se cubre con pruebas.
- Otros escritorios necesitarán otra implementación de `MotorDeFondo`.
