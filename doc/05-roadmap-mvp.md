# Roadmap — gestor en Rust

## Criterio de corte

MVP = desde una ventana ligera se ven los fondos instalados, se buscan y filtran, se pone uno en el
escritorio, y se reproduce una playlist (de Wallpaper Engine o propia) con su orden e intervalo.
Todo reversible y dentro de los objetivos de consumo de la visión.

Cada hito sale verde con el gate y con su verificación en el escritorio real.

## Hitos

### R0 — Cimientos
- Workspace de Cargo (`nucleo`, `kde`, `wallux`, `wallux-ventana`), CI con el gate de Rust,
  hooks. Se borran el código Python y el plasmoid.
- Pruebas de concepto: memoria y hilos de `zbus::blocking`; renderizador de Slint con 100
  miniaturas (software vs femtovg); `ListView` virtualizada.
- **Sale verde con:** gate en CI + números de las pruebas de concepto en `estado-implementacion.md`.

### R1 — Leer la biblioteca
- `nucleo`: playlists de `config.json`, fondos de `project.json` (título, tipo, etiquetas, vista
  previa), fondos que faltan. Pruebas con una instalación falsa y con proptest para las rutas.
- CLI: `wallux fondos`, `wallux playlists`.

### R2 — Poner un fondo
- `kde`: escritorios, poner fondo (todas o una pantalla), copia y restauración, aviso de modo
  global. CLI: `wallux poner <id> [--pantalla N]`, `wallux restaurar`.

### R3 — Rotador
- `wallux rotador` + socket + estado persistente + servicio de systemd. CLI: `reproducir`,
  `siguiente`, `anterior`, `detener`, `estado`. Orden aleatorio sin repetir hasta agotar la lista.
- **Verificación:** RSS del rotador < 5 MB en reposo.

### R4 — Ventana: biblioteca
- Rejilla con miniaturas (caché PNG), título y tipo; clic → poner fondo; menú para elegir pantalla.

### R5 — Buscar y filtrar
- Texto (título), tipo y etiquetas; contador de resultados; filtros combinables.

### R6 — Ventana: reproducir
- Lista de playlists (WE y propias), reproducir/detener, siguiente/anterior, estado del rotador.

### R7 — Playlists propias
- Crear, renombrar, borrar; añadir y quitar fondos desde la rejilla; intervalo y orden.

### V1–V9 — Renderizador propio con Vulkan (pedido 2026-12-09)
- Wallux pinta los fondos sin depender del plugin de WE (ADR 0004), que queda como opción. Hitos en [`07-renderizador.md`](07-renderizador.md).

### R17 — Temas de color sacados del fondo y animaciones del selector
- Paleta (acento = tono dominante entre los colores vivos; fondos con ese tono apagado) y esquema
  de color de KDE oscuro o claro, en `nucleo::tema`; `kde::colores` lo instala en
  `~/.local/share/color-schemes` y lo aplica con `plasma-apply-colorscheme`.
- Reversible: el esquema de antes se guarda en `tema.toml` antes del primer cambio;
  `wallux tema --quitar` y `wallux restaurar` lo devuelven.
- Selector: T pone los colores del fondo elegido (Mayús+T, claros); CLI: `wallux tema <id>`.
- Animaciones del selector: entrada de las tarjetas, volteo y desplazamiento de la rejilla. Las
  transiciones entre fondos en el escritorio las dibuja el plugin: quedan para el renderizador
  propio.

### R16 — Selector: buscar, filtrar, favoritos y rejilla (ideas de skwd-wall)
- Ideas tomadas de skwd-wall (MIT), reimplementadas en Slint sin copiar código.
- `/` busca por título, id o etiqueta (`-palabra` excluye; también en la ventana); Tab recorre el
  tipo; Alt+← → el orden (lista, nombre, recién instalados, usados hace poco); R salta a uno al
  azar; F marca favorito y Mayús+F muestra solo favoritos; Espacio voltea la tarjeta con sus datos.
- M cambia entre carrusel y rejilla; en la rejilla ↑ ↓ mueven de fila y Ctrl+↑ ↓ cambian de lista.
- Modo, orden, favoritos y recientes se guardan en `selector.toml`.

### R15 — Intervalo de cualquier playlist y atajo del selector a elegir
- Intervalo y orden también para las playlists de Wallpaper Engine, guardados en Wallux (`[[we]]`
  de `playlists.toml`); el cambio se aplica a la playlist que esté sonando.
- El atajo del selector se cambia desde la ventana («Pantallas») o con `wallux atajo`; KDE
  (kglobalaccel) lo guarda y el instalador ya no lo pisa.

### R14 — Ajustes por pantalla (como en Wallpaper Engine)
- Encaje, FPS, sonido y extender por monitor, con resolución y orientación a la vista; reversible.

### R13 — Nombre Wallux e icono propio
- Renombrar de `wegestor` a Wallux migrando los datos; icono original con una «L» de Linux.

### R12 — Fondos sin `type` en su project.json
- Deducir el tipo por la extensión del archivo (Audiophile, Techno).

### R11 — Ocultar los fondos incluidos (pedido tras R10)
- Los de `defaultprojects` se ocultan en vez de rechazarse; `wallux mostrar` los devuelve.

### R10 — Desinstalar fondos (pedido tras R9)
- Workshop: ocultar y abrir Steam para desuscribirse. Propios: a la papelera con confirmación.

### R9 — Selector con atajo (pedido durante R8)
- `wallux-ventana --selector`: carrusel a pantalla completa en la pantalla activa, manejado con el
  teclado. Atajo global Ctrl+Alt+Mayús+W.

### R8 — Empaquetado y medida
- `cargo install`, `.desktop` con icono, unidad de systemd, README de uso.
- Medir y anotar: RSS/CPU del rotador en reposo, RSS de la ventana con la biblioteca completa.

## Grafo de dependencias

```
R0 → R1 → R2 → R3 → R6 → R7
          └──→ R4 → R5 ┘
R8 al final; R9 después de R4
```
