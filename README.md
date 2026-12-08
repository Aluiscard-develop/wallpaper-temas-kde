# wallpaper-temas-kde

**Gestor ligero de Wallpaper Engine para KDE Plasma 6 (Linux), en Rust.**
*Lightweight Wallpaper Engine manager for KDE Plasma 6 on Linux, written in Rust.*

> Estado: **en replanteamiento**. El código que hay hoy es la versión Python «temas» (rotaba
> playlists y recoloreaba Plasma); se sustituye por un gestor en Rust según
> [ADR 0002](doc/adr/0002-reescribir-en-rust-como-gestor.md). Avance en
> [`doc/estado-implementacion.md`](doc/estado-implementacion.md).

## Qué hará

Wallpaper Engine (Steam + Proton) no puede poner fondos en el escritorio de Linux; eso lo hace
[wallpaper-engine-kde-plugin](https://github.com/RainyPixel/wallpaper-engine-kde-plugin). Este
programa es la app para gestionarlos:

- ver tus fondos del Workshop con vista previa y ponerlos en una o todas las pantallas;
- buscar y filtrar por nombre, tipo y etiquetas;
- reproducir playlists de Wallpaper Engine **con su orden e intervalo** (el plugin solo las usa como
  filtro al azar);
- crear tus propias playlists.

Ligero: un rotador residente de pocos MB y una ventana que, al cerrarla, no deja nada en memoria.
Sin red, sin telemetría, y nunca escribe en los archivos de Wallpaper Engine.

## Documentos

| Documento | Contenido |
|---|---|
| [`doc/00-vision-y-principios.md`](doc/00-vision-y-principios.md) | Qué es, para quién, qué queda fuera |
| [`doc/01-arquitectura.md`](doc/01-arquitectura.md) | Datos de WE, control del plugin, diseño |
| [`doc/02-formato-de-datos.md`](doc/02-formato-de-datos.md) | Playlists propias, config, protocolo |
| [`doc/05-roadmap-mvp.md`](doc/05-roadmap-mvp.md) | Hitos R0–R8 |
| [`doc/06-preguntas-abiertas.md`](doc/06-preguntas-abiertas.md) | Dudas por cerrar |
| [`doc/adr/`](doc/adr/) | Decisiones de arquitectura |

## Licencia

[MIT](LICENSE).

Wallpaper Engine es una marca de sus autores. Este proyecto no está afiliado con ellos, no incluye ni
redistribuye fondos y solo lee los archivos que ya tienes instalados.
