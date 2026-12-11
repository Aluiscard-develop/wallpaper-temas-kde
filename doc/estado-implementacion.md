# Estado de implementación

## Gestor en Rust (actual)

| Hito | Estado | Verificado con |
|---|---|---|
| R0 — Cimientos | hecho | Workspace, CI y hooks de Cargo; pruebas de concepto abajo |
| R1 — Leer la biblioteca | hecho | `wallux fondos`: 105 fondos (Workshop + proyectos); `playlists`: «Fondoslinux», 55 instalados y 12 que faltan |
| R2 — Poner un fondo | hecho | `wallux poner` en el escritorio real: 0,02 s, 4,3 MB de pico; respaldo en `estado.json` |
| R3 — Rotador | hecho | Escritorio real: reproducir en la pantalla 1, siguiente/anterior, cambio a mano detectado, retoma tras reiniciar |
| R4 — Ventana: biblioteca | hecho | Capturas; miniaturas en caché |
| R5 — Buscar y filtrar | hecho | Prueba de interfaz (texto, tipo, etiqueta) |
| R6 — Ventana: reproducir | hecho | Prueba de interfaz (aviso sin rotador) + rotador real por CLI |
| R7 — Playlists propias | hecho | Prueba de interfaz: crear, añadir, ajustar, renombrar, quitar, borrar |
| R8 — Empaquetado y medida | hecho | `empaquetado/instalar.sh` en la PC; medidas abajo |
| R19 — Selector: más modos, animaciones y vista previa en vivo | hecho, sin probar en la PC | Ideas de skwd-wall (MIT) rehechas en Slint: modos profundidad, abanico, rueda, panal (miniaturas en hexágono) y pila además de carrusel y rejilla; 6 entradas de tarjetas (subir, cascada, barajar, espiral, repartir, acercar) y 5 animaciones al poner (expandir, destello, cortina, círculo, persiana), fijas o al azar, en `selector.toml`. Vista previa animada de la elegida tras 350 ms: vídeo con `ffmpeg` (640×360, 24 fps, en bucle) o la vista previa si es GIF animado; un hilo que se para al cambiar de tarjeta. El renderizador por software de Slint no gira ni escala (`transform-rotation`/`transform-scale` no hacen nada), así que no hay giros y la escala cambia el tamaño. Capturas de los 7 modos, de una entrada en espiral y del vídeo en vivo con Xvfb y un Steam falso; prueba de interfaz recorre los modos y las animaciones. Sin medir la RAM del selector con un vídeo en marcha. El rotador no cambia |
| R18 — Agregar fondos | hecho, sin probar en la PC | `wallux agregar <ruta>` y botón «Agregar fondo…» (kdialog/zenity): imagen, vídeo, carpeta web o proyecto con `project.json` se copian a `~/.local/share/wallux/fondos/wallux-<nombre>/` con un `project.json` de Wallux; nunca se escribe en Wallpaper Engine. La imagen va incrustada (`data:`) en una página web, así no depende del parche de `file://`. «Workshop» / `wallux workshop` abre `steam://url/SteamWorkshopPage/431960` para suscribirse. Se desinstalan como los propios (papelera). Pruebas: núcleo (5) e interfaz; página de imagen comprobada en Chromium. Falta ver en la PC que el plugin dibuja fondos fuera de la carpeta de Steam |
| R17 — Temas de color y animaciones del selector | hecho (falta probar en la PC) | Núcleo: paleta y esquema `.colors` (pruebas de tono, luz y secciones); kde: respaldo una vez, alternar WalluxA/B y quitar con doble; ventana: paleta de una imagen real y tecla T en el recorrido. `plasma-apply-colorscheme` real sin probar. El rotador no cambia: `colores` solo se usa desde la CLI y la ventana |
| R16 — Selector: buscar, filtrar, favoritos y rejilla | hecho (falta probar en la PC) | Núcleo: vista (filtro, orden, favoritos, recientes, azar distinto del actual) y `selector.toml` con pruebas; interfaz: recorrido con teclado de favoritos, solo favoritos, Tab, búsqueda con `/` y Esc, orden, reverso, azar y rejilla. No se ha visto en pantalla: el aspecto de la rejilla está sin revisar |
| R15 — Intervalo y atajo a elegir | hecho (falta probar en la PC) | `wallux intervalo <playlist> [MIN] [--orden …] [--original]` y los controles de tiempo en la vista de cualquier playlist; en las de WE va a `[[we]]` de `playlists.toml` y `config.json` queda intacto (prueba de interfaz). Con el rotador en marcha, `Recargar` recalcula el próximo cambio desde el último (prueba de servicio). Atajo: `wallux atajo [teclas|--quitar|--original]` y campo en «Pantallas»; si KDE lo rechaza por estar ocupado se vuelve al anterior; el instalador usa `wallux atajo --instalar` (solo pone Ctrl+Alt+Mayús+W si no hay ninguno). Pruebas con doble de kglobalaccel; la llamada real por D-Bus no se ha probado en la PC |
| Pulido — Steam, errores e instalador | hecho (falta probar en la PC) | Steam se busca solo en `~/.local/share/Steam`, `~/.steam`, Flatpak y Snap, y en las bibliotecas de otro disco de `libraryfolders.vdf` (pruebas del núcleo). CLI: errores de opciones en español, `wallux ayuda`/`version`, `propia …` confirma lo que hizo, `fondos` avisa si no encuentra la biblioteca. Fallos de D-Bus explicados (sin sesión, servicio caído). `wallux-ventana`: rechaza opciones desconocidas, `--version`, y sin sesión gráfica lo dice en vez del error de winit. Instalador: comprueba cargo y el plugin, reinicia el rotador si estaba activo y avisa si `~/.local/bin` no está en el PATH. Nuevo `empaquetado/desinstalar.sh [--todo]`: restaura el escritorio y quita todo (probado en un HOME de prueba; si no puede restaurar, conserva el respaldo). README con desinstalar y problemas frecuentes. Sin cambios en el rotador |
| Versión 0.3.0 — Release y AUR | preparada, sin publicar | `CHANGELOG.md` (español e inglés). `publicar.yml`: con una etiqueta `vX.Y.Z` compila los tres programas, arma `wallux-X.Y.Z-x86_64-linux.tar.gz`, prueba `instalar.sh` sin Rust en un HOME vacío y deja la Release en **borrador**. `instalar.sh` usa los binarios del archivo si vienen en `bin/`. Lanzadores en inglés con traducción al español. `empaquetado/aur/`: `PKGBUILD`, `wallux.install`, `.SRCINFO` y `LEEME.md`; `paquete-arch.yml` lo compila en un Arch limpio, pasa `namcap` y lo instala. Falta: la etiqueta, la suma del archivo en el `PKGBUILD` y ver si el nombre `wallux` está libre en AUR |
| Inglés — ventana, selector y README | hecho (falta verlo en la PC) | La ventana y el selector salen en inglés si `LANGUAGE`, `LC_ALL`, `LC_MESSAGES` o `LANG` no son español. Los textos de `ui/*.slint` van con `@tr` y `lang/en/LC_MESSAGES/wallux-ventana.po` (Slint los mete en el binario, sin gettext); los que pone Rust pasan por `idioma::tr`/`trf`. Prueba de interfaz en inglés y comprobación de la tabla. `README.en.md`. Quedan en español la CLI y los errores que vienen de `nucleo` y `kde`. |
| Seguridad — fondos dañados y permisos | hecho (falta probar en la PC los servicios) | Los fondos del Workshop no son de fiar: el lector de `.tex` ya no reserva lo que diga el archivo (número de imágenes, tamaño LZ4 acotado a 1 GiB y a ~255× lo comprimido), un vídeo muy estrecho no da textura vacía, el texto se acota a 8192 px, los modelos no desbordan al multiplicar y SceneScript tiene pila de 256 KiB (prueba de recursión sin fin). Pruebas con archivos estropeados (proptest, 512 casos por lector) en `crates/escena/tests/archivos_rotos.rs`. ffmpeg solo abre archivos locales y mpv va sin yt-dlp. Servicios con `NoNewPrivileges`, `RestrictNamespaces`, `MemoryMax` (rotador 256 MB, renderizador 3 GB) y otros cierres. CI: `cargo-deny` (avisos de RustSec y orígenes) en `dependencias.yml`, también los lunes. RSS del rotador sin cambios (no se tocó su código) |
| R14 — Ajustes por pantalla | hecho | Sección «Pantallas» (ventana, `--pantallas`) y `wallux pantallas` / `wallux ajustar`: resolución y orientación de cada monitor, encaje (ajustar/rellenar/estirar con vista previa), FPS 5–60, sonido y volumen, extender por todas. Entra en el respaldo y «restaurar» lo devuelve (también con respaldos antiguos). Pruebas: núcleo, kde, servicio e interfaz; en la PC: `wallux pantallas` lee 1920×1080 y 1080×1920 y la sección se ve (captura) |
| R13 — Nombre Wallux e icono | hecho | Crates, binarios, rutas, servicio, lanzadores y atajo renombrados; migración de `~/.config|.local/state|.cache/wegestor` (prueba + en la PC: ocultos, respaldo y miniaturas pasaron a `wallux`); instalador quita lo de `wegestor`; atajo invocado por D-Bus abre el selector. Icono original (pantalla con atardecer + «L» de luz), revisado a 256 y 48 px |
| R12 — Fondos sin `type` | hecho | Se deduce por la extensión del archivo (prueba); en la PC aparecen Audiophile y Techno (112 fondos). Que el plugin los dibuje no está comprobado: Audiophile es un visualizador y sin audio sale casi negro |
| R11 — Ocultar los incluidos | hecho | Prueba de integración; en la PC: `desinstalar arsenal` lo oculta (111 → 110 fondos, archivos intactos) y `mostrar arsenal` lo devuelve |
| R10 — Desinstalar fondos | hecho | Pruebas (Workshop oculto + Steam, propio a la papelera con confirmación, incluido solo oculto (R11), puesto rechazado, poda); botón de la ventana con doble clic. En la PC: ocultar y mostrar un incluido, `mostrar`, y un Workshop real (ver nota) |
| V1 — Renderizador: leer y pintar escenas estáticas | hecho, sin probar en la PC | Crate `escena` (pkg, tex, scene.json) y `wallux-render captura`; prueba de pintado en lavapipe (mezcla por alfa) |
| V2 — Motor Wallux en Plasma | hecho, sin probar en la PC | Fondo «Wallux» (escena por PipeWire, vídeo, web), `wallux motor`, `wallux-render servir`; PipeWire probado con GStreamer como consumidor; cambio de motor y restaurar con pruebas del servicio. Plan en `07-renderizador.md` |
| V3 — Escenas animadas en tiempo real | hecho, sin probar en la PC | Bucle por pantalla a sus FPS, solo pinta si hay animación y alguien mira; sprites `TEXS` |
| V4 — Efectos de WE (en parte) | hecho; capturas de todas las escenas instaladas revisadas en la PC | Shaders de WE traducidos a GLSL 450 (validado con naga), pases, intermedias y copias; falta `_rt_FullFrameBuffer` de la escena entera |
| V6 — Partículas (en parte) | hecho; capturas de todas las escenas instaladas revisadas en la PC | Emisores, inicializadores y operadores comunes en CPU, dibujo por instancias |
| V8 — Texto, resplandor y audio (en parte) | hecho; capturas de todas las escenas instaladas revisadas en la PC | Capas de texto con `ab_glyph`; `bloom` en 4 pases a media resolución; espectro del audio del equipo (FFT propia) para efectos y guiones |
| V9 — SceneScript (en parte) | hecho; capturas de todas las escenas instaladas revisadas en la PC | QuickJS (`rquickjs`) solo en `wallux-render`; relojes y propiedades animadas por guion; límite de tiempo y memoria |
| V7 — Parallax y ratón (en parte) | hecho; capturas de todas las escenas instaladas revisadas en la PC | Script de KWin manda el cursor por D-Bus; parallax de cámara, `g_PointerPosition` y `input` de SceneScript. Marionetas con huesos y animaciones (sintéticas; falta una real). Temblor de cámara; modelos 3D con cámara en perspectiva, luces y reflejos |
| V5 — Rendimiento | hecho, sin probar en la PC | Mipmaps, no repinta si nada cambia, pausa a pantalla completa, texturas BC comprimidas, cuadros por dmabuf con vuelta a memoria compartida (protocolo probado con `pipewiresrc`; la exportación no, lavapipe no exporta). Falta medir contra skwd-wall |
| V10 — Transiciones entre fondos | hecho, sin probar en la PC | Fondo «Wallux»: 9 efectos propios (fundido, prisma, polvo, boceto, grieta, barrido, carta, estrellas, onda) y «al azar», elegibles con duración en la configuración del fondo; esperan a que el fondo nuevo pinte. wallux-render pone `NodeId` a 0 al quitar una escena (arregla la escena nueva conectada a un nodo reusado). Probado fuera de Plasma con PySide6 + llvmpipe (cuadros de cada efecto, flujo vídeo→vídeo y escena→escena con dobles). Sin coste en reposo; el rotador no cambia. Detalle en `08-transiciones.md` |
| R9 — Selector con atajo | hecho | Ctrl+Alt+Mayús+W registrado en kglobalaccel e invocado por D-Bus: abre en la pantalla activa; prueba con eventos de teclado |

Gate: `cargo fmt --all --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test
--workspace` → 123 pruebas en verde tras mezclar R15–R18, el pulido y el renderizador hasta V9 (núcleo 46,
kde 15, servicio y socket 10, ventana 3, interfaz 1 y las de `escena` y `wallux-render`).

### Medidas (2026-12-08, release, RTX 2060 Super, Wayland)

| Proceso | RSS | CPU en reposo | Notas |
|---|---|---|---|
| `wallux rotador` | 4,3 MB | 0 ticks en 30 s | 2 hilos; mira `appletsrc` con un `stat` cada 5 s |
| `wallux poner` | 4,3 MB de pico | — | 0,02 s |
| `wallux-ventana` (software) | 50 MB | 0 ticks en 10 s | 105 fondos con miniatura |
| `wallux-ventana` (femtovg) | 256 MB + 29 MiB de VRAM | — | por eso se usa el renderizador por software |
| `wallux-ventana --selector` | 66 MB | — | tarjetas inclinadas solo de las ~19 cercanas; vista grande del centro |

### Medidas del renderizador (2026-12-09, release, RTX 2060 Super, Wayland)

Una escena en la pantalla vertical (1080×1920, 15 FPS). Soltar los píxeles que ya están en la GPU
baja la memoria a menos de la mitad:

| Fondo | RSS antes | RSS ahora | Memoria de vídeo |
|---|---|---|---|
| JOJO (3558294482), efectos y partículas | 416 MB | 174 MB | 715 MiB |
| Abyss Gaming (3675966045), 19 capas con guiones | 417 MB | 193 MB | 660 MiB |
| Chill Mario (1934547783), GIF largo | 741 MB | 191 MB | 786 MiB |

Con vídeo o web `wallux-render` queda en 9 MB si no pintó antes ninguna escena (no abre la GPU).
**Falta**: comparar con skwd-wall (no está instalado en la PC) y medir CPU y GPU en vivo: con un
juego a pantalla completa en la otra pantalla el fondo se paraba en las dos, y el arreglo
(`Tapado.qml`) no entra hasta reiniciar plasmashell.

### Comparación con skwd-wall y el plugin de KDE (2026-12-10)

En la PC (RTX 2060 Super, NVIDIA, Wayland), pantalla de 1080×1920 a 30 FPS, la otra con color liso.
skwd-wall 1.0.0-beta.29. CPU en % de un núcleo; GPU y vatios, de toda la tarjeta (sin fondo: 1,8 %
y 37 W). Wallux = kwin + plasmashell + wallux-render + ffmpeg.

| Fondo | Wallux CPU / GPU / W | skwd-wall | Plugin de KDE |
|---|---|---|---|
| 3684018768 | 4,9 / 4,6 % / 37,1 | 3,0 / 4,7 % / 37,3 | 3,9 / 5,2 % / 36,9 |
| 3787341007 (Lain) | 5,8 / 5,4 % / 38,0 | 5,8 / 7,0 % / 38,4 | sin medir |
| 2967942442 | 5,1 / 4,7 % / sin medir | 4,9 / 5,3 % / sin medir | sin medir |
| 2990901174 | 11,5 / 7,7 % / 38,0 | 3,8 / 5,6 % / 37,8 | sin medir |
| 3784370784 (Miyabi) | 23,2 / 27,2 % / 47,6 | 9,7 / 33,6 % / 61,7 | no la muestra (199 % de CPU) |
| 3675966045 (Abyss) | 8,8 / 24,6 % / 42,3 | 8,8 / 35,2 % / 46,6 | no la muestra (199 % de CPU) |
| vídeo 886053580 | 10,1 / 10,3 % | 7,9 / 11,2 % | 10,4 / 10,5 % |

En gráfica Wallux gasta menos o lo mismo en 6 de 7; en CPU skwd-wall suele gastar algo menos. Abyss
está medido el mismo día tras dos arreglos (antes: 39 % y 89 W; el CPU es kwin + el motor): los
efectos con máscara solo pintan su trozo (`trozos.rs`; el personaje, de 4608×3200, repintaba 14
enteros) y los uniformes en lista, como el espectro de audio, ya no se copian en cada píxel
(`shader::sin_copias`; las barras de música pasaban de 6 ms por cuadro). Memoria de `wallux-render`: unos 236 MB, frente a 120–149 MB de skwd-wall.

Cómo se ven: con las 51 escenas instaladas, contra la vista previa del autor. De ahí salieron los
arreglos de los valores de `project.json`, el color de las partículas, los textos partidos o
alineados a un lado y los fotogramas girados.

### Pruebas de concepto de R0

- **zbus 6** ya no tiene API bloqueante: se usa `zbus::block_on` con una conexión por llamada. Sin
  runtime residente; el rotador se queda en 2 hilos.
- **Slint**: `ListView` solo crea las filas visibles (la rejilla son filas de N tarjetas). El
  renderizador por software gasta 5 veces menos memoria que femtovg con el driver de NVIDIA.
- El backend de pruebas de Slint necesita `with_debug_info(true)` (solo en debug) para encontrar
  elementos por etiqueta accesible, y solo se puede iniciar una vez por proceso.

### Nota de la prueba de R10 en la PC (2026-12-08)

Al probar «no se desinstala lo que está puesto» se usó un id que ya no estaba en pantalla (la
rotación al azar del plugin lo había cambiado), así que `desinstalar` ocultó «Doom Marine» y abrió
su página de Steam. Se deshizo con `wallux mostrar 2799397646`; los archivos no se tocaron. Ese
caso queda cubierto por la prueba automática, no en vivo.

### Fondos web en blanco (2026-12-08): resuelto con el parche

Con el plugin `0.8.0.r760` y `qt6-webengine 6.14` un fondo web (Bocchi Terminal) se queda en
blanco sin errores en el diario. Probado fuera de Plasma con un `WebEngineView` mínimo: la página
carga, pero **todas** sus subcargas `file://` (scripts y estilos) fallan, incluso en una página
de dos archivos; con `settings.localContentCanAccessFileUrls: true` cargan y Bocchi se ve. El
plugin solo activa `localContentCanAccessRemoteUrls`. No es del fondo ni de la lectura de
`qwebchannel.js` (comprobado: `FileHelper.readFile` devuelve el script entero).

Aplicado en la PC el 2026-12-08 y verificado: tras `plasmashell --replace`, Bocchi Terminal se ve
en la pantalla 1 (captura). Arreglo: `parches/plugin-web.sh` añade esa línea a `backend/QtWebView.qml` (necesita sudo; guarda
`.orig`; `deshacer` lo revierte; probado sobre una copia). Reporte para el plugin: pendiente de
abrirlo en RainyPixel/wallpaper-engine-kde-plugin (pedir OK, es público).

### Pendiente de probar a mano

No hay forma de simular ratón ni teclado reales en la sesión: los clics en la ventana y las teclas
del selector están probados con el backend de pruebas de Slint (mismo código .slint), y el atajo se
invocó por D-Bus en KWin, no pulsándolo.

## Versión Python «temas» (sustituida)

Hitos 0–7 hechos y probados; código en el historial hasta `9275200`. El 2026-12-07 se desinstaló de
la PC de Fernando y su escritorio volvió al estado original (fondos 2799397646 y 1616446193,
rotación al azar, BreezeDark, acento `61,212,37`). Lo que sigue se conserva por lo aprendido.

## Resultados de las pruebas de concepto (Hito 0, 2026-12-07)

1. **Cambiar el fondo con el scripting de Plasma: funciona.** `evaluateScript` con
   `currentConfigGroup = ["Wallpaper", "com.github.catsout.wallpaperEngineKde", "General"]` y
   `writeConfig("WallpaperSource", …)` hace que el plugin cargue el fondo nuevo al momento (el
   registro muestra `load backend: backend/QtMultimedia.qml` justo después). `desktops()` da un
   escritorio por pantalla con `screen` y `readConfig`.
2. **Ruta D-Bus del modo global: no hace falta.** Con la vía 1 funcionando se descarta escribir
   `global.json` (ADR 0001).
3. **Colores: funciona con un matiz.**
   - `plasma-apply-colorscheme <nombre>` aplica un `.colors` propio de `~/.local/share/color-schemes/`.
   - `--accent-color` cambia los colores al momento pero **no** guarda `AccentColor` en
     `kdeglobals`, y el siguiente esquema lo pisa. Lo correcto: `kwriteconfig6 --file kdeglobals
     --group General --key AccentColor r,g,b` y después aplicar el esquema.

## Hallazgos durante la implementación

- Playlists por pantalla y fondos extendidos (2026-12-11): cada pantalla puede llevar su playlist y
  un fondo puede abarcar todas (escenas repartidas en `wallux-render`, vídeo y web en el QML). Las
  escenas en perspectiva (con cámara 3D) no se reparten: cada pantalla ve la suya entera. RSS del
  rotador con dos playlists en marcha: 4,7 MB.
- Ratón tras las ventanas en fondos web (2026-12-11): con ventanas delante, Plasma no da el ratón
  al fondo. `wallux-render` reparte la posición global del script de KWin en `/raton` (mismo
  servidor local y clave que el audio) y `wallpaper.js` la pasa a la página con la esquina que le da
  `Web.qml` (`__walluxOrigen`). Sobre el escritorio manda `Web.qml` (con clics); `__walluxCapa`
  evita duplicados. Las escenas ya seguían el ratón por el mismo script; los clics en escenas
  (`cursorClick` de SceneScript) aún no llegan.
- Restaurar sin el plugin de Wallpaper Engine: si ya no está instalado, `restaurar` pone el mismo
  fondo con el plugin de Wallux y `wallux motor plugin` avisa en vez de romper el escritorio.
- Playlists en marcha (2026-12-11): al recargar (`Peticion::Recargar`, que mandan `propia anadir`,
  `quitar`, etc.) una playlist que suena toma su lista nueva sin cambiar el fondo ni la hora del
  próximo (`Servicio::actualizar_fondos`). Antes seguía con la lista de cuando empezó.
- Ajustes de cada fondo (2026-12-11): las propiedades de usuario de `project.json` (color,
  deslizador, interruptor, desplegable, texto) se ven y se cambian en la ventana (botón «Ajustes»,
  vista -3, `ajustes.rs`) o con `wallux propiedades`. Lo cambiado va a
  `~/.config/wallux/propiedades/<id>.json` (`nucleo::ajustes_fondo`); el `project.json` no se toca.
  Las condiciones de visibilidad (`a.value && b.value == 1`) se evalúan en `ajustes_fondo::visible`.
  Web: `wallpaper.js` mezcla el archivo con lo de fábrica al cargar y lo mira cada 2 s para mandar
  solo lo que cambia. Escenas: `wallux-render` mira la carpeta cada segundo, el texto del archivo va
  en el `Pedido` y un cambio recarga la escena (`Fuente::con_propiedades`).
  `cargo test -p wallux-ventana --test captura -- --ignored` con `WALLUX_CAPTURA` y `WALLUX_FONDO`
  saca una imagen de la sección sin abrir ventanas.
- Pausa (2026-12-11): `wallux pausar | reanudar | pausa [--pantalla N]` escriben `Pausado` en el
  plugin. `main.qml` deja una foto encima (`ShaderEffectSource`) y para el fondo: escena sin nodo
  (wallux-render no pinta), vídeo en pausa, web congelada (`lifecycleState` Frozen, oculta antes
  porque Chromium no congela una vista visible) y `setPaused` a la página. En pausa no se cambia de
  fondo; al seguir, se aplica el pendiente. La pausa con ventana a pantalla completa (`Tapado.qml`)
  pasó a `main.qml` y ahora vale también para vídeo y web. Probado en el PC: web y escena quietas.
- Fondos web: al cargar reciben `applyUserProperties` con los valores por defecto de su
  `project.json` y `applyGeneralProperties` con los FPS. Aún no se pueden cambiar esos valores.
- wallux-render y PipeWire (2026-12-11): si PipeWire se reinicia, la conexión queda muerta (escenas
  quietas, sin audio) y no se rehace. Ahora sale con error al perderla y la unidad lleva
  `PartOf=pipewire.service`. Probado reiniciando PipeWire: vuelve solo, con escenas y audio.
- Falta frente a Wallpaper Engine: atajo de teclado para la pausa, pausar con ventana maximizada o con otra app en primer plano,
  silenciar cuando otra app suena, reglas por aplicación y pausar con batería.
- Audio en los fondos web (2026-12-11): el navegador de Plasma no ve los monitores de `PipeWire`,
  así que `wallux-render` reparte su espectro (64 bandas por canal) por un servidor local en
  `127.0.0.1` con clave (`$XDG_RUNTIME_DIR/wallux-audio.json`, 0600) y `wallpaper.js` lo entrega a
  `wallpaperRegisterAudioListener`. La captura solo corre mientras una escena o una página escucha.
  La música que suena (título, carátula, estado, tiempo) sale de MPRIS (`Musica.qml`). El rotador
  no cambia; `wallux-render` suma un hilo que espera conexiones y uno por página que escucha.
- Ratón en los fondos web (2026-12-11): el escritorio se queda con el ratón, así que `Web.qml` lo mira
  desde encima sin quitárselo y `raton.js` lo repite dentro de la página (mover, clic izquierdo,
  rueda). No pasa el teclado ni el clic derecho. El `HoverHandler` va en la raíz de la ventana: en un
  elemento hermano por encima, los iconos dejan de notar el ratón.
- Plasma ofrece sus formatos de PipeWire en un orden que cambia en cada arranque: con RGBx entre los
  de memoria a veces ganaba a dmabuf (plasmashell al 13 % de CPU en vez de 2,5 %). Solo se ofrece RGBA.
- El plugin **sí lee las playlists de Wallpaper Engine** (`WallpaperListModel.qml`, `loadPlaylists`),
  pero solo como filtro de su rotación aleatoria.
- `readConfig("WallpaperSource")` devuelve `file:$HOME/…` sin expandir; al restaurar hay que expandir
  `$HOME`, porque `writeConfig` no conserva la marca `[$e]`.
- YAML lee los ids del Workshop sin comillas como enteros: se normalizan a texto.
- plasmashell guarda en caché el QML de un plasmoid: tras `kpackagetool6 -u` hay que reiniciar
  plasmashell (o probar con `plasmawindowed`, que es un proceso nuevo).
- En QML, `conexion: conexion` dentro de un componente con una propiedad del mismo nombre se refiere a
  sí misma: el id del objeto de conexión se llama `servicio`.
