<p align="center"><img src="media/icono.svg" width="128" alt="Icono de Wallux"></p>

# Wallux

**Tus fondos de Wallpaper Engine, en tu escritorio Linux.** Ligero, hecho en Rust, para KDE Plasma 6.
*Your Wallpaper Engine wallpapers on your Linux desktop. Lightweight, written in Rust, for KDE Plasma 6.*

[Read this in English](README.en.md)

> Estado: **MVP terminado** (hitos R0–R13). Detalle y medidas en
> [`doc/estado-implementacion.md`](doc/estado-implementacion.md). Antes se llamaba `wegestor`: al
> instalar Wallux se migran tus datos y se quita la versión anterior.

Wallpaper Engine (Steam + Proton) no puede poner fondos en el escritorio de Linux. Wallux sí: los
pinta con su propio renderizador (Vulkan) y los gestiona, sin instalar ningún otro plugin.

- **Ventana** para ver los fondos instalados con miniatura, buscarlos por nombre, tipo y etiqueta,
  y ponerlos en una pantalla o en todas.
- **Selector a pantalla completa** con **Ctrl+Alt+Mayús+W** (o el atajo que elijas en
  «Pantallas» o con `wallux atajo Meta+F9`): ← → para elegir, ↑ ↓ para cambiar de
  lista, Enter lo pone en la pantalla donde estás, Mayús+Enter en todas, Esc cierra. M cambia
  de modo (carrusel, rejilla, profundidad, abanico, rueda, panal y pila), A la animación con que
  llegan las tarjetas (al azar si no eliges) y Mayús+A una
  animación propia al poner el fondo (por defecto ninguna: se ve solo la transición del escritorio). La
  tarjeta elegida muestra unos segundos de su vídeo (o su GIF animado) al quedarte en ella. `/` busca (título o etiqueta; `-palabra` excluye), Tab filtra por
  tipo, Alt+← → cambia el orden, R salta a uno al azar, F marca favorito, Mayús+F muestra solo
  favoritos, Espacio da la vuelta a la tarjeta para ver sus datos y T pone los colores del fondo
  elegido en todo Plasma (Mayús+T, en claro).
- **Temas de color** sacados del fondo: `wallux tema <id> [--claro]`; `wallux tema --quitar` o
  `wallux restaurar` devuelven tu esquema de antes.
- **Playlists** de Wallpaper Engine reproducidas **con su orden e intervalo**, y **playlists propias** creadas desde la ventana. Cuánto dura cada fondo
  se cambia en cualquiera de las dos (`wallux intervalo Fondoslinux 10`); en las de Wallpaper
  Engine se guarda en Wallux, sin tocar su `config.json`, y vale al momento si está sonando. Cada
  pantalla puede llevar la suya a la vez, o una extendida por todas:
  `wallux propia ajustar Noches --pantalla 1` (o `todas`, `extendida`).
- **Pantallas como en Wallpaper Engine:** cada monitor con su resolución y orientación, y cómo
  encaja el fondo (ajustar, rellenar o estirar, con vista previa), FPS, sonido y volumen; o un fondo
  extendido por todas. `wallux pantallas`, `wallux ajustar --pantalla 1 --encaje recortar --fps 30`.
- **Desinstalar fondos** desde la ventana (menú de la tarjeta o botón, con confirmación) o con
  `wallux desinstalar <id>`: los del Workshop se ocultan y se abre su página de Steam para
  desuscribirte; tus proyectos propios van a la papelera; los que trae Wallpaper Engine se
  ocultan (`wallux mostrar <id>` los devuelve).
- **Reversible**: «Restaurar escritorio» (o `wallux restaurar`) devuelve el fondo y los ajustes
  que había antes de usarlo, fuera cual fuera.

Ligero: rotador de ~4 MB y 0 % de CPU en reposo; la ventana (~50 MB) y el selector (~65 MB) se
cierran del todo. Sin red, sin telemetría, y nunca escribe en los archivos de Wallpaper Engine.

La ventana y el selector siguen el idioma del sistema: en español si está en español y en inglés
si no. La CLI y sus mensajes, por ahora, solo en español.

## Requisitos

- KDE Plasma 6 (probado en Wayland, CachyOS) y una gráfica con Vulkan. Si usabas
  `wallpaper-engine-kde-plugin`, puedes conservarlo (`wallux motor plugin`) o quitarlo.
- Wallpaper Engine de Steam (app 431960). Wallux lo encuentra solo en `~/.local/share/Steam`,
  `~/.steam`, Steam Flatpak o Snap, y en cualquier biblioteca de otro disco. Si aun así no lo ve,
  indica la carpeta en `~/.config/wallux/config.toml` (`steam = "~/ruta"`) o en `WALLUX_STEAM`.
- Rust estable (para compilar; el instalador avisa si falta).

## Instalación

```bash
git clone https://github.com/Aluiscard-develop/Wallux
cd Wallux
empaquetado/instalar.sh                          # binarios en ~/.local/bin, lanzadores y atajo
systemctl --user enable --now wallux           # opcional: para que las playlists avancen solas
```

Para actualizar: `git pull` y vuelve a ejecutar `empaquetado/instalar.sh` (respeta tu atajo y
reinicia el rotador si estaba en marcha).

### Desinstalar

```bash
empaquetado/desinstalar.sh          # restaura el escritorio y quita Wallux; conserva tus playlists
empaquetado/desinstalar.sh --todo   # además borra playlists propias, ocultos y ajustes
```

No toca Wallpaper Engine.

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
wallux agregar ~/Imágenes/playa.jpg --etiqueta Playa   # imagen, vídeo o carpeta web a Wallux
wallux workshop                                # abre el Workshop en Steam para suscribirte
wallux restaurar
```

## Fondos incluidos

Fondos web originales en `fondos/`, cada uno un único `index.html` sin subrecursos (no depende de
`file://`). Se agregan con `wallux agregar fondos/<carpeta>` o «Agregar fondo…»; en Wallpaper Engine
se abren con «Abrir desde archivo» y sus opciones salen en las propiedades. En un navegador se
prueban con parámetros, por ejemplo `index.html?paleta=rojo`.

- `wallux-ascii`: caracteres animados (flujo de humo, planeta con anillo, lluvia de símbolos u
  ondas), reloj opcional y ondas con el ratón.
- `wallux-ojo-ascii`: un ojo de caracteres que parpadea, mira al cursor y tiene iris en espiral.
- `wallux-imagen-ascii`: cualquier imagen como ASCII a color, con barrido, fallos y reloj grande.
  `python3 incrustar.py foto.jpg` mete la imagen dentro del `index.html`.
- `wallux-grieta`: cortes de luz que abren grietas con una galaxia dentro (solos o arrastrando
  el ratón).
- `wallux-maquina`: doce viñetas de máquinas en tinta y un color de acento, con fallos.

## Problemas frecuentes

| Síntoma | Qué hacer |
|---|---|
| «no hay sesión de D-Bus» o «plasmashell no está en marcha» | Wallux habla con Plasma: ejecútalo dentro de tu sesión de KDE Plasma 6, no por SSH ni desde otra sesión. |
| `wallux fondos` dice «0 de 0 fondos» | No encontró Wallpaper Engine: indica la carpeta de Steam con `WALLUX_STEAM` o `steam = "…"` en `~/.config/wallux/config.toml`. |
| El fondo no cambia en el escritorio | Comprueba que el renderizador está en marcha: `systemctl --user status wallux-render`. Con el plugin de Wallpaper Engine, su «modo global» debe estar apagado. |
| Un fondo web se ve en blanco | Con Wallux hace falta `qt6-webengine`. Si usas el plugin de Wallpaper Engine, es un fallo suyo con Qt 6.14: aplica `sudo parches/plugin-web.sh` (`sudo parches/plugin-web.sh deshacer` lo revierte) y reinicia Plasma. |
| La playlist no avanza sola | El rotador no está en marcha: `systemctl --user enable --now wallux`; `wallux estado` lo confirma. |
| El atajo no abre el selector | Otra acción lo usa: elige otro con `wallux atajo Meta+F9` o en «Pantallas». |
| Quiero dejarlo todo como antes | `wallux restaurar` (o «Restaurar escritorio» en la ventana). |

Los mensajes de error de la CLI terminan con código 2 si es algo que puedes corregir (un nombre o
una opción) y 3 si falló el sistema (D-Bus, permisos, disco).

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
