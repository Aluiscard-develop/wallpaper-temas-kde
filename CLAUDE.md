# CLAUDE.md — wallpaper-temas-kde

En transición a Rust (ADR 0002); hasta el Hito R0 el código es la versión Python: demonio + CLI en Python y plasmoid QML para KDE Plasma 6 (Linux): convierte una playlist de
Wallpaper Engine en un tema que rota fondos, recolorea Plasma y adapta widgets por fondo. Español.

## Normas comunes

@../Normas/estandares/10-estandares-generales.md
@../Normas/estandares/11-git-y-commits.md
@../Normas/estandares/12-calidad-y-verificacion.md
@../Normas/practicas/25-python.md
@../Normas/estandares/16-canario.md

## Fuente de verdad

- `doc/00-vision-y-principios.md`, `doc/01-arquitectura.md`, `doc/02-formato-de-datos.md`,
  `doc/05-roadmap-mvp.md`, `doc/estado-implementacion.md`, `doc/adr/`.

## Reglas de este proyecto

- Nunca escribir en archivos de Wallpaper Engine (`config.json`, `project.json`): solo lectura.
- Núcleo puro (`we`, `tema`, `paleta`, `esquema_kde`, `reproductor`) sin subprocesos ni red;
  lo que toca el sistema va en `motor_kde`, `aplicadores` y `daemon`, detrás de `Protocol`.
- Todo cambio al escritorio debe poder deshacerse: se guarda copia en el estado antes de tocar.
- Acento de KDE: escribir `AccentColor` en `kdeglobals` **antes** de `plasma-apply-colorscheme`,
  o el esquema lo pisa (comprobado en Hito 0). Alternar los nombres `WallpaperTemasA/B` para forzar
  la recarga.
- Las pruebas nunca llaman a `qdbus6` ni a `plasma-apply-colorscheme` reales: usan dobles.

## Entorno

- Python 3.12+ con uv. Gate: `uv run ruff format --check . && uv run ruff check . && uv run mypy && uv run pytest -q`
- Un test: `uv run pytest tests/test_we.py -q`
- Plasmoid: `kpackagetool6 -t Plasma/Applet -u plasmoid/com.github.aluiscard.temas` (o `-i` la primera vez).
