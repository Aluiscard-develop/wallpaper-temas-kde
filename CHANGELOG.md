# Cambios / Changelog

Formato de [Keep a Changelog](https://keepachangelog.com/es-ES/1.1.0/); versiones con
[SemVer](https://semver.org/lang/es/). Cada versión va en español y en inglés.

## [0.3.0] — sin publicar / unreleased

Primera versión publicada de Wallux en Rust. / First published release of Wallux in Rust.

### Español

- **Ventana** para ver, buscar y filtrar los fondos instalados de Wallpaper Engine y ponerlos en una
  pantalla o en todas.
- **Selector a pantalla completa** con atajo (Ctrl+Alt+Mayús+W): carrusel o rejilla, búsqueda,
  filtros por tipo, orden, favoritos y detalles de cada fondo.
- **Playlists** de Wallpaper Engine con su orden e intervalo, y playlists propias. El tiempo de cada
  fondo se puede cambiar en las dos.
- **Pantallas**: encaje, FPS, sonido y volumen por monitor, o un fondo extendido por todos.
- **Temas de color** de Plasma sacados del fondo.
- **Agregar** imágenes, vídeos o carpetas web como fondos, y **desinstalar** fondos.
- **Motor propio** (`wallux-render`, Vulkan): pinta escenas de Wallpaper Engine con efectos,
  partículas, texto, audio, parallax y SceneScript (en parte), y cambia de fondo con transiciones.
- **Inglés**: la ventana y el selector salen en inglés si el sistema no está en español. README en
  inglés.
- **Seguridad**: los lectores de archivos del Workshop no se fían de los tamaños que traen los
  archivos, los guiones tienen tope de pila, ffmpeg y mpv solo abren archivos locales y los
  servicios de systemd corren con permisos mínimos y tope de memoria. `cargo-deny` revisa las
  dependencias y `SECURITY.md` explica cómo avisar de fallos.
- Reversible: `wallux restaurar` devuelve el escritorio a como estaba.

### English

- **A window** to browse, search and filter installed Wallpaper Engine wallpapers and set them on
  one screen or all of them.
- **A full-screen picker** on a shortcut (Ctrl+Alt+Shift+W): carousel or grid, search, filters by
  type, sort order, favorites and per-wallpaper details.
- **Wallpaper Engine playlists** with their order and interval, plus your own playlists. How long
  each wallpaper lasts can be changed in both.
- **Screens**: scaling, FPS, sound and volume per monitor, or one wallpaper spanned across all.
- **Plasma color schemes** taken from the wallpaper.
- **Add** images, videos or web folders as wallpapers, and **uninstall** wallpapers.
- **Own engine** (`wallux-render`, Vulkan): draws Wallpaper Engine scenes with effects, particles,
  text, audio, parallax and SceneScript (partly), and switches wallpapers with transitions.
- **English**: the window and the picker are in English when the system isn't in Spanish. English
  README.
- **Security**: the Workshop file readers don't trust the sizes stored in the files, scripts have a
  stack limit, ffmpeg and mpv only open local files, and the systemd services run with minimal
  permissions and a memory cap. `cargo-deny` checks the dependencies and `SECURITY.md` explains how
  to report issues.
- Reversible: `wallux restaurar` puts the desktop back as it was.

[0.3.0]: https://github.com/Aluiscard-develop/wallpaper-temas-kde/releases/tag/v0.3.0
