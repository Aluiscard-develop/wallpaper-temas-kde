# wallpaper-temas-kde

**Gestor ligero de Wallpaper Engine para KDE Plasma 6 (Linux), en Rust.**
*Lightweight Wallpaper Engine manager for KDE Plasma 6 on Linux, written in Rust.*

> Estado: **MVP terminado** (hitos R0–R8 y selector con atajo). Detalle y medidas en
> [`doc/estado-implementacion.md`](doc/estado-implementacion.md). El programa se llama `wegestor`
> (nombre provisional).

Wallpaper Engine (Steam + Proton) no puede poner fondos en el escritorio de Linux; eso lo hace
[wallpaper-engine-kde-plugin](https://github.com/RainyPixel/wallpaper-engine-kde-plugin). `wegestor`
es la app para gestionarlos:

- **Ventana** para ver los fondos instalados con miniatura, buscarlos por nombre, tipo y etiqueta,
  y ponerlos en una pantalla o en todas.
- **Selector a pantalla completa** con **Ctrl+Alt+Mayús+W**: ← → para elegir, ↑ ↓ para cambiar de
  lista, Enter lo pone en la pantalla donde estás, Mayús+Enter en todas, Esc cierra.
- **Playlists** de Wallpaper Engine reproducidas **con su orden e intervalo** (el plugin solo las usa
  como filtro al azar), y **playlists propias** creadas desde la ventana.
- **Desinstalar fondos** desde la ventana (menú de la tarjeta o botón, con confirmación) o con
  `wegestor desinstalar <id>`: los del Workshop se ocultan y se abre su página de Steam para
  desuscribirte; tus proyectos propios van a la papelera; los que trae Wallpaper Engine se
  ocultan (`wegestor mostrar <id>` los devuelve).
- **Reversible**: «Restaurar escritorio» (o `wegestor restaurar`) devuelve el fondo y los ajustes
  del plugin que había antes de usarlo.

Ligero: rotador de ~4 MB y 0 % de CPU en reposo; la ventana (~50 MB) y el selector (~65 MB) se
cierran del todo. Sin red, sin telemetría, y nunca escribe en los archivos de Wallpaper Engine.

## Requisitos

- KDE Plasma 6 (probado en Wayland, CachyOS) con `wallpaper-engine-kde-plugin` como tipo de fondo,
  **sin** su «modo global».
- Wallpaper Engine de Steam (app 431960). Si Steam no está en `~/.local/share/Steam`, indícalo en
  `~/.config/wegestor/config.toml` (`steam = "~/ruta"`) o en `WEGESTOR_STEAM`.
- Rust estable (para compilar).

## Instalación

```bash
git clone https://github.com/Aluiscard-develop/wallpaper-temas-kde
cd wallpaper-temas-kde
empaquetado/instalar.sh                          # binarios en ~/.local/bin, lanzadores y atajo
systemctl --user enable --now wegestor           # opcional: para que las playlists avancen solas
```

## Uso desde la terminal

```bash
wegestor fondos --buscar neon --tipo video --etiqueta Anime
wegestor playlists -d
wegestor poner 2799397646 --pantalla 1
wegestor reproducir Fondoslinux [--we|--propia] [--pantalla N]
wegestor siguiente | anterior | detener | estado
wegestor propia crear Noches && wegestor propia anadir Noches 2799397646 1616446193
wegestor desinstalar 2799397646                  # Workshop: oculta y abre Steam; propio: --si
wegestor mostrar 2799397646                      # si al final no te desuscribiste
wegestor restaurar
```

## Desarrollo

```bash
cargo fmt --all --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace
```

| Documento | Contenido |
|---|---|
| [`doc/00-vision-y-principios.md`](doc/00-vision-y-principios.md) | Qué es, para quién, qué queda fuera |
| [`doc/01-arquitectura.md`](doc/01-arquitectura.md) | Datos de WE, control del plugin, diseño |
| [`doc/02-formato-de-datos.md`](doc/02-formato-de-datos.md) | Playlists propias, config, protocolo |
| [`doc/05-roadmap-mvp.md`](doc/05-roadmap-mvp.md) | Hitos |
| [`doc/06-preguntas-abiertas.md`](doc/06-preguntas-abiertas.md) | Dudas por cerrar |
| [`doc/estado-implementacion.md`](doc/estado-implementacion.md) | Qué está hecho, cómo se verificó y medidas |
| [`doc/adr/`](doc/adr/) | Decisiones de arquitectura |

## Licencia

[MIT](LICENSE).

Wallpaper Engine es una marca de sus autores. Este proyecto no está afiliado con ellos, no incluye ni
redistribuye fondos y solo lee los archivos que ya tienes instalados.
