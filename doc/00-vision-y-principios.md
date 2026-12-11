# Wallux — Visión y principios

> El programa se llama **Wallux** (`wallux`; antes `wegestor`, P-01). Sustituye a la versión Python «temas»
> (hitos 0–7, ver [ADR 0002](adr/0002-reescribir-en-rust-como-gestor.md)).

## Problema

(Punto de partida; desde el [ADR 0004](adr/0004-sin-depender-del-plugin.md) Wallux no necesita el
plugin.) En Linux con KDE Plasma 6 los fondos de Wallpaper Engine se veían gracias a
`wallpaper-engine-kde-plugin`, pero Wallpaper Engine en sí (la app de Windows bajo Proton) no puede
poner fondos en el escritorio, y el plugin se queda corto como gestor:

- las playlists de Wallpaper Engine solo le sirven como filtro de su rotación al azar: se pierden el
  orden y el intervalo;
- su selector es una lista dentro de la configuración del fondo: sin búsqueda por etiqueta ni
  playlists propias.

## Usuario

Una persona con Linux + KDE Plasma 6 que compró Wallpaper Engine en Steam y tiene su biblioteca de
fondos del Workshop. El primer usuario es el autor (CachyOS, Wayland, dos pantallas, RTX 2060 Super
compartida con un VTuber local: cada MB y cada ciclo cuentan).

## Propuesta

Una app nativa en Rust, ligera, con una **ventana** que se abre cuando hace falta y un **rotador**
mínimo en segundo plano:

1. **Ver y elegir fondos**: rejilla con vista previa, título, tipo y etiquetas; un clic lo pone en
   todas las pantallas o en una.
2. **Reproducir playlists** de Wallpaper Engine o propias, respetando orden e intervalo.
3. **Buscar y filtrar** por nombre, tipo (escena, vídeo, web) y etiquetas del Workshop.
4. **Crear y editar playlists propias**, guardadas aparte.

## Principios

1. **Los archivos de Wallpaper Engine son de solo lectura.** Nunca se escribe en `config.json` ni en
   `project.json`. Las playlists propias viven en la config de `wallux`. Única excepción,
   pedida por el usuario: **desinstalar** un fondo. Los del Workshop los borra Steam al
   desuscribirse (wallux solo abre su página y los oculta); un proyecto propio va a la
   **papelera** tras confirmarlo. Los que trae Wallpaper Engine solo se ocultan; sus
   archivos no se tocan.
2. **El fondo lo pinta Wallux** con su renderizador propio; no hace falta ningún otro plugin
   ([ADR 0004](adr/0004-sin-depender-del-plugin.md)). Lo que cambia en Plasma va por su API de
   scripting.
3. **Reversible.** Antes de tocar el escritorio se guarda su configuración; `wallux restaurar` la
   devuelve tal cual (fondo, rotación al azar). `detener` solo para la playlist.
4. **Consumo mínimo.** Sin red, sin telemetría. Objetivos medibles, cumplidos en R8 (ver
   `estado-implementacion.md`): rotador < 5 MB de RSS y ~0 % de CPU en reposo; ventana < 100 MB con
   la biblioteca completa; nada residente de la ventana al cerrarla.
5. **Sin colores ni widgets.** El recoloreado de Plasma, el reloj y el VTuber de la versión Python
   quedan fuera.

## Fuera de alcance

- Otros escritorios distintos de KDE Plasma 6.
- Descargar del Workshop o suscribirse (se hace en Steam).
- Editar fondos o sus propiedades (`general.properties`).
- Recoloreado del escritorio, widgets, integración con Open-LLM-VTuber.
