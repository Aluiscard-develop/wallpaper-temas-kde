# ADR 0003 — Renderizador propio con Vulkan, junto al plugin

- **Estado:** aceptada; el [ADR 0004](0004-sin-depender-del-plugin.md) quita la dependencia del plugin
- **Fecha:** 2026-12-09

## Contexto

Hasta ahora Wallux elige y rota fondos, pero quien los pinta es el plugin de Wallpaper Engine para
KDE (ADR 0001). Luis pidió un renderizador propio con Vulkan que reproduzca los fondos «100 % igual
que Wallpaper Engine», con todas sus animaciones, que rinda mejor que skwd-wall y **sin quitar la
opción del plugin**.

En Plasma 6 el fondo lo dibuja plasmashell: una superficie `layer-shell` en la capa de fondo queda
por encima del escritorio y tapa iconos y widgets. skwd-wall necesita su propio plugin de Plasma por
lo mismo, y AnisPaper resuelve igual: un plugin pequeño que solo muestra cuadros que pinta otro
proceso.

## Decisión

1. **Motor por pantalla**: `plugin` (el de Wallpaper Engine) o `wallux`. El motor es el plugin de
   fondo del escritorio; `wallux motor wallux|plugin [--pantalla N]` lo cambia conservando fondo y
   ajustes, entra en el respaldo y `wallux restaurar` lo devuelve.
2. **Plugin puente «Wallux»** (`empaquetado/plasma/wallux-fondo`, QML, sin C++): usa las mismas
   claves de configuración que el plugin de WE (`WallpaperSource`, `DisplayMode`, `Fps`…), así todo
   `kde`, el rotador y la ventana funcionan igual con los dos motores.
   - Escenas: las recibe ya pintadas de `wallux-render` por **PipeWire** con `PipeWireSourceItem`
     de KPipeWire (viene con Plasma). Nodo por pantalla en la clave `NodeId`.
   - Vídeo: QtMultimedia (decodificación por hardware del sistema).
   - Web: QtWebEngine con acceso a archivos locales (arregla los fondos web en blanco).
3. **`wallux-render`** (binario aparte; el rotador sigue en ~4 MB sin cargar nada de esto):
   - crate `escena` (puro, solo lee): `scene.pkg`, texturas `.tex`, `scene.json`, modelos y
     materiales; busca en el paquete, en la carpeta del fondo y en `assets/` de WE.
   - Vulkan por **wgpu** (solo el backend Vulkan): un dispositivo compartido por todas las pantallas.
   - `wallux-render servir` (servicio de usuario) mira la configuración de Plasma y pinta solo las
     pantallas con el motor Wallux y una escena; flujo «driver»: no hay cuadros si nada cambia.
4. **Fidelidad por etapas** (ver `07-renderizador.md`). Lo que aún no se pinta se cuenta y se
   avisa (`wallux-render info`), nunca se inventa.

## Licencias

- linux-wallpaperengine es GPL-3.0 y el plugin de KDE GPL-2.0: **no se copia código** de ninguno
  (Wallux es MIT). El formato se reimplementa desde su descripción pública y pruebas propias.
- skwd-wall es MIT: se puede consultar y citar; tampoco se ha copiado código.
- Los shaders y recursos de `assets/` de Wallpaper Engine son de Wallpaper Engine: se leen en la PC
  de quien lo tiene instalado, en tiempo de ejecución, y nunca se meten en el repo.

## Alternativas

- **Superficie `layer-shell` de fondo**: tapa el escritorio de Plasma (iconos y widgets).
- **Plugin QML con renderizador en C++ dentro de plasmashell** (como el plugin de WE): un fallo del
  renderizador tumba el escritorio y obliga a C++/Qt en el build.
- **Cuadros por archivo o socket propio**: más copias y sin camino a dmabuf.

## Consecuencias

- Compilar `wallux-render` necesita las cabeceras de PipeWire y `clang` (bindgen). Si falla, el
  instalador sigue sin él y todo funciona con el plugin.
- Hoy los cuadros viajan por memoria compartida (copia GPU→CPU→plasmashell). Para ganar a skwd-wall
  en consumo hay que pasar a **dmabuf** (cero copias) en V5.
- La configuración de Plasma pasa a ser también el canal hacia `wallux-render`: no hay protocolo
  nuevo que mantener.
