# CLAUDE.md — wallpaper-temas-kde

Gestor ligero de Wallpaper Engine para KDE Plasma 6 (Linux) en Rust: ver, filtrar y poner fondos,
rotar playlists de Wallpaper Engine o propias. Programa **Wallux** (`wallux`, `wallux-ventana`; antes `wegestor`).
Español en código, commits y docs.

## Normas comunes

@../Normas/estandares/10-estandares-generales.md
@../Normas/estandares/11-git-y-commits.md
@../Normas/estandares/12-calidad-y-verificacion.md
@../Normas/estandares/16-canario.md

No hay guía de Rust en `Normas/practicas/` (P-07); mientras tanto rigen las reglas de abajo.

## Fuente de verdad

- `doc/00-vision-y-principios.md`, `doc/01-arquitectura.md`, `doc/02-formato-de-datos.md`,
  `doc/05-roadmap-mvp.md`, `doc/estado-implementacion.md`, `doc/adr/`.

## Reglas de este proyecto

- Nunca escribir en archivos de Wallpaper Engine (`config.json`, `project.json`): solo lectura.
- `nucleo` es puro: sin procesos, D-Bus ni red (solo lee/escribe sus propios archivos). El escritorio
  se toca solo desde `kde`, detrás del trait `Shell`; las pruebas usan dobles y nunca llaman a
  plasmashell.
- Todo cambio al escritorio debe poder deshacerse: el respaldo del plugin se guarda antes del primer
  cambio y `wallux restaurar` lo devuelve.
- Consumo: el rotador no carga nada de la interfaz y no lanza hilos ni runtimes que no necesite.
  Cualquier cambio que suba su RSS (hoy ~4 MB) se mide y se anota en `estado-implementacion.md`.
- Clippy en `pedantic` con `-D warnings`; un `#[allow]` lleva comentario con el porqué.

## Entorno

- Rust estable (edición 2024). Gate:
  `cargo fmt --all --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace`
- Un crate: `cargo test -p nucleo`
- Probar en el escritorio: `cargo build --release` y `target/release/wallux …`; dejar siempre el
  escritorio como estaba con `wallux restaurar`.
