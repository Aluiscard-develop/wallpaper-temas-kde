# Roadmap — gestor en Rust

## Criterio de corte

MVP = desde una ventana ligera se ven los fondos instalados, se buscan y filtran, se pone uno en el
escritorio, y se reproduce una playlist (de Wallpaper Engine o propia) con su orden e intervalo.
Todo reversible y dentro de los objetivos de consumo de la visión.

Cada hito sale verde con el gate y con su verificación en el escritorio real.

## Hitos

### R0 — Cimientos
- Workspace de Cargo (`nucleo`, `kde`, `wegestor`, `wegestor-ventana`), CI con el gate de Rust,
  hooks. Se borran el código Python y el plasmoid.
- Pruebas de concepto: memoria y hilos de `zbus::blocking`; renderizador de Slint con 100
  miniaturas (software vs femtovg); `ListView` virtualizada.
- **Sale verde con:** gate en CI + números de las pruebas de concepto en `estado-implementacion.md`.

### R1 — Leer la biblioteca
- `nucleo`: playlists de `config.json`, fondos de `project.json` (título, tipo, etiquetas, vista
  previa), fondos que faltan. Pruebas con una instalación falsa y con proptest para las rutas.
- CLI: `wegestor fondos`, `wegestor playlists`.

### R2 — Poner un fondo
- `kde`: escritorios, poner fondo (todas o una pantalla), copia y restauración, aviso de modo
  global. CLI: `wegestor poner <id> [--pantalla N]`, `wegestor restaurar`.

### R3 — Rotador
- `wegestor rotador` + socket + estado persistente + servicio de systemd. CLI: `reproducir`,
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

### R11 — Ocultar los fondos incluidos (pedido tras R10)
- Los de `defaultprojects` se ocultan en vez de rechazarse; `wegestor mostrar` los devuelve.

### R10 — Desinstalar fondos (pedido tras R9)
- Workshop: ocultar y abrir Steam para desuscribirse. Propios: a la papelera con confirmación.

### R9 — Selector con atajo (pedido durante R8)
- `wegestor-ventana --selector`: carrusel a pantalla completa en la pantalla activa, manejado con el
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
