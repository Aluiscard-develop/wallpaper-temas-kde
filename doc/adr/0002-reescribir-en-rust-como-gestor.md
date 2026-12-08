# ADR 0002 — Reescribir en Rust como gestor de fondos, sin temas ni widgets

- **Estado:** aceptada
- **Fecha:** 2026-12-07

## Contexto

La versión Python (hitos 0–7) convertía una playlist en un «tema»: rotaba fondos, recoloreaba
Plasma y Konsole, y añadía un plasmoid con reloj y música. Tras probarla, Fernando pidió quitarla y
dejar el escritorio como estaba, y quedarse con una app alternativa a Wallpaper Engine en Linux para
gestionar fondos, **sin reloj ni temas**, escrita en Rust para que consuma poco.

## Decisión

- Mismo repo, reescrito (elegido por Fernando). El código Python y el plasmoid se borran; quedan en el
  historial (último commit con ellos: `9275200`).
- Rust, interfaz con **Slint**, D-Bus con **zbus**. Dos binarios: rotador residente sin GUI y ventana
  que se cierra del todo.
- Alcance de la primera versión: ver y elegir fondos, reproducir playlists, buscar y filtrar,
  playlists propias.
- Se mantiene ADR 0001 (el plugin pinta; se controla con el scripting de Plasma).

## Alternativas

- **gtk4-rs / relm4:** maduro, pero arrastra GTK (más memoria) y no tiene el aspecto de KDE.
- **cxx-qt + Kirigami:** aspecto nativo de KDE, pero compila contra Qt/C++ y complica el build.
- **iced:** puro Rust, pero sin lista virtualizada lista para usar y con más consumo de GPU.
- **Solo CLI + bandeja:** lo más ligero, pero no permite navegar fondos con vista previa.

## Consecuencias

- Se pierde lo que no pidió: paleta, esquemas de color, widgets, VTuber.
- El gate cambia a `cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test`.
- No hay guía de Rust en `Normas/practicas/`: hay que escribirla (o acordar reglas en `CLAUDE.md`).
