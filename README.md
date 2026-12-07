# wallpaper-temas-kde

**Temas de escritorio para KDE Plasma 6 construidos a partir de las playlists de Wallpaper Engine.**
*Desktop themes for KDE Plasma 6 built from Wallpaper Engine playlists (Linux).*

> Estado: **en desarrollo**. Ver [`doc/estado-implementacion.md`](doc/estado-implementacion.md).

## La idea

Eliges una playlist que ya creaste en Wallpaper Engine (por ejemplo «Fondoslinux») y la conviertes en un
**tema**. Mientras el tema está activo:

1. Los fondos de esa playlist rotan en KDE con su orden y su intervalo, igual que en Windows.
2. Con cada fondo nuevo se extrae una paleta y se aplica a Plasma: esquema de color, color de acento y
   Konsole.
3. Unos widgets propios (reloj, música, tu VTuber) cambian de colores, posición y estilo según el fondo
   que está en pantalla.

Se inspira en [windhawk-wallpaper-adaptive-widgets](https://github.com/sarthakaksh/windhawk-wallpaper-adaptive-widgets)
(Windows + Windhawk), pero funciona en Linux, sobre el plugin
[wallpaper-engine-kde-plugin](https://github.com/RainyPixel/wallpaper-engine-kde-plugin). La forma del
servicio (demonio Python, config en YAML, WebSocket local hacia la interfaz) sigue la de
[Open-LLM-VTuber](https://github.com/Open-LLM-VTuber/Open-LLM-VTuber), que además se integra como
widget opcional.

## Por qué hace falta

- El plugin de KDE usa las playlists de Wallpaper Engine solo como **filtro** de su rotación al azar:
  no respeta el orden ni el intervalo de la playlist, y no cambia nada más del escritorio.
- Wallpaper Engine en Linux (Steam + Proton) guarda las playlists, pero no tiene escritorio en el que
  aplicarlas.
- Hay herramientas que sacan colores del fondo (kde-material-you-colors, pywal, matugen), pero ninguna
  entiende fondos de Wallpaper Engine ni cambia los widgets por fondo.

## Arquitectura (resumen)

```
Wallpaper Engine (Steam/Proton)          KDE Plasma 6 (Wayland)
 config.json → playlists                  ┌──────────────────────────────┐
 workshop/431960/<id>/project.json ──┐    │ wallpaper-engine-kde-plugin   │◄── WallpaperSource
                                     ▼    │ (pinta el fondo)              │
                              ┌────────────┴─┐                             │
   temas/*.yaml ───────────►  │   temasd     │── plasma-apply-colorscheme ─┤ colores de Plasma
                              │ (demonio Py) │── kdeglobals AccentColor ───┤
                              │              │── WebSocket ws://127.0.0.1 ─► plasmoid «Temas»
                              └──────────────┘                             │ (widgets adaptativos)
                                     │ opcional                            └──────────────────────────────┘
                                     ▼
                              Open-LLM-VTuber (fondo + personaje por tema)
```

Detalle en [`doc/01-arquitectura.md`](doc/01-arquitectura.md).

## Documentos

| Documento | Contenido |
|---|---|
| [`doc/00-vision-y-principios.md`](doc/00-vision-y-principios.md) | Qué es, para quién, qué queda fuera |
| [`doc/01-arquitectura.md`](doc/01-arquitectura.md) | Investigación técnica y diseño |
| [`doc/02-formato-de-tema.md`](doc/02-formato-de-tema.md) | Cómo se escribe un tema (YAML) |
| [`doc/05-roadmap-mvp.md`](doc/05-roadmap-mvp.md) | Hitos y orden |
| [`doc/06-preguntas-abiertas.md`](doc/06-preguntas-abiertas.md) | Dudas por cerrar |
| [`doc/adr/`](doc/adr/) | Decisiones de arquitectura |

## Requisitos previstos

- KDE Plasma 6 (probado en Wayland, CachyOS).
- Wallpaper Engine de Steam (app 431960) instalado con Proton, y al menos una playlist creada.
- `wallpaper-engine-kde-plugin` (Plasma 6).
- Python 3.12+ y [uv](https://github.com/astral-sh/uv).

## Licencia

[MIT](LICENSE).

Wallpaper Engine es una marca de sus autores. Este proyecto no está
afiliado con ellos, no incluye ni redistribuye fondos y solo lee los archivos que ya tienes instalados.
