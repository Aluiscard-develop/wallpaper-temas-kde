<p align="center"><img src="media/icono.svg" width="128" alt="Icono de Wallux"></p>

# Wallux

**Tus fondos de Wallpaper Engine, en tu escritorio Linux.** Ligero, hecho en Rust, para KDE Plasma 6.
*Your Wallpaper Engine wallpapers on your Linux desktop. Lightweight, written in Rust, for KDE Plasma 6.*

> Estado: **MVP terminado** (hitos R0–R13). Detalle y medidas en
> [`doc/estado-implementacion.md`](doc/estado-implementacion.md). Antes se llamaba `wegestor`: al
> instalar Wallux se migran tus datos y se quita la versión anterior.

Wallpaper Engine (Steam + Proton) no puede poner fondos en el escritorio de Linux; eso lo hace
[wallpaper-engine-kde-plugin](https://github.com/RainyPixel/wallpaper-engine-kde-plugin). `wallux`
es la app para gestionarlos:

- **Ventana** para ver los fondos instalados con miniatura, buscarlos por nombre, tipo y etiqueta,
  y ponerlos en una pantalla o en todas.
- **Selector a pantalla completa** con **Ctrl+Alt+Mayús+W** (o el atajo que elijas en
  «Pantallas» o con `wallux atajo Meta+F9`): ← → para elegir, ↑ ↓ para cambiar de
  lista, Enter lo pone en la pantalla donde estás, Mayús+Enter en todas, Esc cierra. M cambia
  entre carrusel y rejilla, `/` busca (título o etiqueta; `-palabra` excluye), Tab filtra por
  tipo, Alt+← → cambia el orden, R salta a uno al azar, F marca favorito, Mayús+F muestra solo
  favoritos, Espacio da la vuelta a la tarjeta para ver sus datos y T pone los colores del fondo
  elegido en todo Plasma (Mayús+T, en claro).
- **Temas de color** sacados del fondo: `wallux tema <id> [--claro]`; `wallux tema --quitar` o
  `wallux restaurar` devuelven tu esquema de antes.
- **Playlists** de Wallpaper Engine reproducidas **con su orden e intervalo** (el plugin solo las usa
  como filtro al azar), y **playlists propias** creadas desde la ventana. Cuánto dura cada fondo
  se cambia en cualquiera de las dos (`wallux intervalo Fondoslinux 10`); en las de Wallpaper
  Engine se guarda en Wallux, sin tocar su `config.json`, y vale al momento si está sonando.
- **Pantallas como en Wallpaper Engine:** cada monitor con su resolución y orientación, y cómo
  encaja el fondo (ajustar, rellenar o estirar, con vista previa), FPS, sonido y volumen; o un fondo
  extendido por todas. `wallux pantallas`, `wallux ajustar --pantalla 1 --encaje recortar --fps 30`.
- **Desinstalar fondos** desde la ventana (menú de la tarjeta o botón, con confirmación) o con
  `wallux desinstalar <id>`: los del Workshop se ocultan y se abre su página de Steam para
  desuscribirte; tus proyectos propios van a la papelera; los que trae Wallpaper Engine se
  ocultan (`wallux mostrar <id>` los devuelve).
- **Reversible**: «Restaurar escritorio» (o `wallux restaurar`) devuelve el fondo y los ajustes
  del plugin que había antes de usarlo.

Ligero: rotador de ~4 MB y 0 % de CPU en reposo; la ventana (~50 MB) y el selector (~65 MB) se
cierran del todo. Sin red, sin telemetría, y nunca escribe en los archivos de Wallpaper Engine.

## Requisitos

- KDE Plasma 6 (probado en Wayland, CachyOS) con `wallpaper-engine-kde-plugin` como tipo de fondo,
  **sin** su «modo global».
- Wallpaper Engine de Steam (app 431960). Si Steam no está en `~/.local/share/Steam`, indícalo en
  `~/.config/wallux/config.toml` (`steam = "~/ruta"`) o en `WALLUX_STEAM`.
- Rust estable (para compilar).

## Instalación

```bash
git clone https://github.com/Aluiscard-develop/Wallux
cd Wallux
empaquetado/instalar.sh                          # binarios en ~/.local/bin, lanzadores y atajo
systemctl --user enable --now wallux           # opcional: para que las playlists avancen solas
```

## Uso desde la terminal

```bash
wallux fondos --buscar neon --tipo video --etiqueta Anime
wallux playlists -d
wallux poner 2799397646 --pantalla 1
wallux reproducir Fondoslinux [--we|--propia] [--pantalla N]
wallux siguiente | anterior | detener | estado
wallux intervalo Fondoslinux 10 [--orden secuencial]   # --original vuelve al de Wallpaper Engine
wallux atajo Meta+F9                             # atajo del selector; --quitar, --original
wallux propia crear Noches && wallux propia anadir Noches 2799397646 1616446193
wallux desinstalar 2799397646                  # Workshop: oculta y abre Steam; propio: --si
wallux mostrar 2799397646                      # si al final no te desuscribiste
wallux restaurar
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
