# wallpaper-temas-kde

**Temas de escritorio para KDE Plasma 6 construidos a partir de las playlists de Wallpaper Engine.**
*Desktop themes for KDE Plasma 6 built from Wallpaper Engine playlists (Linux).*

> Estado: **MVP funcionando** (hitos 0–7). Ver [`doc/estado-implementacion.md`](doc/estado-implementacion.md).

## Qué hace

Eliges una playlist que ya creaste en Wallpaper Engine (por ejemplo «Fondoslinux») y la conviertes en un
**tema**. Mientras el tema está activo:

1. Los fondos de esa playlist rotan en KDE con su orden y su intervalo, como en Windows.
2. Con cada fondo se calcula una paleta y se aplica a Plasma (esquema de color y acento) y a Konsole.
3. El widget «Temas de Wallpaper Engine» (reloj y música) cambia de colores con el fondo, y puedes
   colocarlo con otra posición, estilo, tamaño y color **para cada fondo**.
4. Opcional: el escenario de [Open-LLM-VTuber](https://github.com/Open-LLM-VTuber/Open-LLM-VTuber) usa
   como fondo el wallpaper actual.

Al desactivar el tema, el escritorio vuelve exactamente a como estaba.

Se inspira en [windhawk-wallpaper-adaptive-widgets](https://github.com/sarthakaksh/windhawk-wallpaper-adaptive-widgets)
(Windows + Windhawk) y funciona sobre el plugin
[wallpaper-engine-kde-plugin](https://github.com/RainyPixel/wallpaper-engine-kde-plugin), que es quien
pinta el fondo.

## Por qué hace falta

- El plugin de KDE usa las playlists de Wallpaper Engine solo como **filtro** de su rotación al azar:
  no respeta el orden ni el intervalo de la playlist, y no cambia nada más del escritorio.
- Hay herramientas que sacan colores del fondo (kde-material-you-colors, pywal, matugen), pero ninguna
  entiende fondos de Wallpaper Engine ni cambia los widgets por fondo.

## Requisitos

- KDE Plasma 6 (probado en Wayland, CachyOS).
- Wallpaper Engine de Steam (app 431960) instalado con Proton, y al menos una playlist creada en él.
- `wallpaper-engine-kde-plugin` como tipo de fondo del escritorio, **sin** su «modo global».
- Python 3.12+ y [uv](https://github.com/astral-sh/uv). Opcional: `ffmpeg` (fondo nítido para el VTuber).

## Instalación

```bash
git clone https://github.com/Aluiscard-develop/wallpaper-temas-kde
cd wallpaper-temas-kde
uv tool install .                                   # instala la orden «temas»
kpackagetool6 -t Plasma/Applet -i plasmoid/com.github.aluiscard.temas
cp systemd/wallpaper-temas.service ~/.config/systemd/user/
systemctl --user daemon-reload && systemctl --user enable --now wallpaper-temas
```

Después, en el escritorio: *Añadir widgets → «Temas de Wallpaper Engine»*, y dale el tamaño de la
zona donde quieras poder mover el reloj y la música.

## Uso

```bash
temas playlists -d                      # tus playlists y sus fondos
temas nuevo --playlist "Fondoslinux"    # crea ~/.config/wallpaper-temas/temas/fondoslinux.yaml
temas activar Fondoslinux               # empieza a rotar y a recolorear
temas siguiente | anterior | estado
temas ir 2799397646                     # un fondo concreto (id del Workshop)
temas elegir                            # abre el selector de temas en el widget
temas colocar                           # modo para mover los widgets en el fondo actual
temas desactivar                        # todo vuelve a como estaba
```

`temas elegir` y `temas colocar` se pueden asignar a atajos en *Configuración del sistema → Atajos →
Añadir orden*. En el widget, al pasar el ratón aparece una barra con anterior/siguiente, «Colocar
widgets» y el selector de temas, que también deja saltar a cualquier fondo de la playlist.

Un tema es un YAML corto; el formato está en [`doc/02-formato-de-tema.md`](doc/02-formato-de-tema.md).

## Arquitectura (resumen)

```
Wallpaper Engine (Steam/Proton)            KDE Plasma 6
 config.json → playlists                   wallpaper-engine-kde-plugin ◄── WallpaperSource
 workshop/431960/<id>/project.json              (scripting de Plasma)            ▲
            │                                                                    │
            ▼                                                                    │
   temas/*.yaml ──►  temas demonio (Python) ─────────────────────────────────────┘
                       │  paleta de la vista previa ──► plasma-apply-colorscheme + acento, Konsole
                       │  ws://127.0.0.1:47821 ◄──────► plasmoid (reloj, música, editor, selector)
                       │                       ◄──────► CLI «temas»
                       └► Open-LLM-VTuber/backgrounds/wallpaper-temas.jpg (opcional)
```

Detalle en [`doc/01-arquitectura.md`](doc/01-arquitectura.md).

## Desarrollo

```bash
uv sync
uv run ruff format --check . && uv run ruff check . && uv run mypy && uv run pytest -q
```

| Documento | Contenido |
|---|---|
| [`doc/00-vision-y-principios.md`](doc/00-vision-y-principios.md) | Qué es, para quién, qué queda fuera |
| [`doc/01-arquitectura.md`](doc/01-arquitectura.md) | Investigación técnica y diseño |
| [`doc/02-formato-de-tema.md`](doc/02-formato-de-tema.md) | Cómo se escribe un tema (YAML) |
| [`doc/05-roadmap-mvp.md`](doc/05-roadmap-mvp.md) | Hitos y orden |
| [`doc/06-preguntas-abiertas.md`](doc/06-preguntas-abiertas.md) | Dudas por cerrar |
| [`doc/estado-implementacion.md`](doc/estado-implementacion.md) | Qué está hecho y cómo se verificó |
| [`doc/adr/`](doc/adr/) | Decisiones de arquitectura |

## Licencia

[MIT](LICENSE).

Wallpaper Engine es una marca de sus autores. Este proyecto no está afiliado con ellos, no incluye ni
redistribuye fondos y solo lee los archivos que ya tienes instalados.
