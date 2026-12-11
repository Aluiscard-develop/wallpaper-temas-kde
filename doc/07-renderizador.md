# Renderizador propio (motor Wallux)

Plan por hitos para pintar los fondos de Wallpaper Engine sin el plugin de KDE. Decisión y
licencias en [ADR 0003](adr/0003-renderizador-propio.md); desde el
[ADR 0004](adr/0004-sin-depender-del-plugin.md) Wallux no necesita el plugin.

## Cómo encaja

```
wallux / ventana / rotador ──(scripting de Plasma)──► plasmashell
                                                     ├─ fondo «Wallpaper Engine» (motor plugin)
                                                     └─ fondo «Wallux» (motor wallux)
                                                          ├─ vídeo: QtMultimedia
                                                          ├─ web: QtWebEngine
                                                          └─ escena: PipeWireSourceItem ◄── PipeWire
                                                                                              │
wallux-render servir ── lee appletsrc (stat 1 s) → escena → Vulkan (wgpu) → cuadro RGBA ──────┘
```

| Crate | Qué | Depende de |
|---|---|---|
| `escena` | `scene.pkg`, `.tex` (RGBA, R8, RG88, DXT1/3/5, LZ4, imagen incrustada), `scene.json` → capas | `serde_json`, `image`, `lz4_flex`, `texpresso` |
| `wallux-render` | GPU (wgpu/Vulkan), colocación y encaje, salida por PipeWire, servicio | `escena`, `nucleo`, `kde`, `wgpu`, `pipewire` |

Uso:

```
wallux motor wallux [--pantalla N]     # cambia el motor (arranca wallux-render.service)
wallux motor plugin                    # vuelve al plugin de Wallpaper Engine
wallux-render info <id>                # capas y lo que aún no se pinta
wallux-render captura <id> f.png [--ancho 1920 --alto 1080 --encaje recortar]
```

## Hitos

Cada hito sale con el gate en verde y comprobado en la PC (RTX 2060 Super, Plasma 6 Wayland).
«Igual que WE» se mide con capturas lado a lado del mismo fondo (WE en Windows o el plugin) y la
lista de `omitido` vacía.

| Hito | Qué | Estado |
|---|---|---|
| V1 | Leer escenas y pintar las capas de imagen estáticas con Vulkan; `captura` a PNG | hecho (pruebas con escena sintética en lavapipe); falta probar con fondos reales |
| V2 | Plugin puente, `wallux motor`, `wallux-render servir` por PipeWire, vídeo y web en el puente | hecho (PipeWire probado de punta a punta con GStreamer); falta probar en Plasma |
| V3 | Tiempo real: bucle a los FPS de la pantalla, cuadros solo si hay animación, pausa sin consumidor, sprites animados (`TEXS`) | hecho (GIF animado probado por PipeWire); falta probar en Plasma |
| V4 | **Efectos**: shaders de WE (`assets/shaders`, GLSL con su preprocesador y «combos») compilados a SPIR-V en la PC; pases, texturas de render (`_rt_*`), uniformes de tiempo, ratón y propiedades | en parte: pases, intermedias, combos, `g_Time`/`g_Daytime` y constantes de la escena; pases `command` de copia; `_rt_FullFrameBuffer`, composición, mezclas y vídeos dentro de la escena; falta el comando `swap` (efecto `fluidsimulation`) |
| V5 | Rendimiento: dmabuf (cero copias), texturas BC subidas comprimidas, mipmaps, pausa con ventana a pantalla completa (KWin) | en parte: mipmaps de las capas; no se pinta ni se envía nada si la escena no cambió (efectos sin tiempo, relojes entre minuto y minuto); pausa con una ventana a pantalla completa (el fondo deja de recibir y el renderizador para); texturas DXT subidas como BC1/2/3 con sus mipmaps; cuadros por dmabuf (anillo de 3 imágenes lineales exportadas con Vulkan, con vuelta a memoria compartida si el fondo no acepta dmabuf; `WALLUX_DMABUF=0` lo apaga). con los modificadores propios de la GPU (NVIDIA no acepta el lineal); vídeos de escena decodificados en la GPU (cuvid, NV12); efectos recortados a lo que se ve y cadenas quietas sin repetir. Medido contra skwd-wall el 2026-12-10 (`estado-implementacion.md`): en GPU gana o empata en 6 de 7 fondos, en CPU suele gastar algo más |
| V6 | Partículas: emisores, inicializadores, operadores y sprites/cuerdas | en parte: emisores caja/esfera, inicializadores comunes, 7 operadores, sprites con mezcla alfa/aditiva; estelas, hijos, puntos de control, remolinos y turbulencias; falta `boids` |
| V7 | Marionetas (huesos y animaciones), modelos 3D, luces, paralaje con el ratón, cámara en perspectiva y bloom | en parte: parallax con el ratón (script de KWin `wallux-raton` → D-Bus `com.github.aluiscard.WalluxRender.Cursor`), `g_PointerPosition` en efectos e `input.cursor…` en guiones; marionetas (`.mdl` con huesos y capas de animación, deformadas en la CPU); temblor de cámara (`camerashake`); modelos 3D con cámara en perspectiva, luces y reflejos: los 9 fondos 3D que trae WE se ven |
| V8 | Texto, propiedades de usuario en la ventana, audio de escena y visualizadores (captura de PipeWire + FFT) | en parte: capas de texto (fuente del fondo o del sistema) y resplandor (`bloom`); audio del equipo (monitor de la salida por `PipeWire`, 64 bandas por canal) para `g_AudioSpectrum…` y `engine.registerAudioBuffers`; sonido propio de la escena con mpv o ffplay, si la pantalla no está en silencio |
| V9 | SceneScript (JavaScript de WE) | en parte: guiones con QuickJS en `text`, `origin`, `scale`, `angles`, `alpha`, `color` y `visible`; `engine`, `Vec2`/`Vec3`, propiedades de guion, temporizadores, `WEMath`/`WEVector`/`WEColor`; animaciones por fotogramas clave, `localStorage`, propiedades de usuario y sonidos; faltan eventos de medios (MPRIS) y de clic |

### Orden y por qué

V3 y V4 primero: casi todo el movimiento de una escena sale de los efectos (agua, viento, brillo,
desplazamiento). V5 antes que partículas porque es lo que decide si gana a skwd-wall. SceneScript
al final: lo usan pocos fondos y necesita un motor de JavaScript.

## Rendimiento frente a skwd-wall

Objetivo: **menos CPU, GPU y memoria que skwd-wall con el mismo fondo**, a la misma resolución y FPS.

Cómo se mide (script `medir` de V5, mientras tanto a mano):

1. Mismos 5 fondos (2 escenas simples, 2 con efectos/partículas, 1 vídeo), 1920×1080 y 1080×1920,
   30 FPS, sin ventanas encima, 60 s tras 10 s de calentamiento.
2. Por proceso (`wallux-render` + parte de plasmashell, frente a los procesos de skwd-wall):
   - CPU: ticks de `/proc/<pid>/stat` en la ventana de 60 s.
   - RAM: `VmRSS` de `/proc/<pid>/status`.
   - GPU y VRAM: `nvidia-smi --query-compute-apps=pid,used_memory --format=csv` y
     `nvidia-smi pmon -c 60`.
   - Cuadros: el contador de cuadros enviados de `wallux-render` y su tiempo por cuadro.
3. Se anota la tabla en `estado-implementacion.md` con versión y fecha de los dos.

Ventajas de diseño que hay que confirmar con números: no se pinta nada si no hay cambio ni
consumidor, un único dispositivo Vulkan para todas las pantallas, el rotador fuera del renderizador,
y (V5) dmabuf sin copias y texturas comprimidas en VRAM.

## Limitaciones conocidas hoy

- Escala fraccionaria: se pinta al tamaño lógico de la pantalla (lo que da Plasma).
- Cuadros: por dmabuf solo hay una copia GPU→GPU por cuadro. Los modificadores son los de la GPU; si el fondo de Plasma no lo acepta (p. ej. renderizador por software), `PipeWire`
  negocia memoria compartida y vuelve la copia GPU→CPU. `wallux-render informe` dice si la GPU
  exporta dmabuf y admite BC; el diario de `wallux-render servir` dice qué camino eligió cada
  pantalla. En el contenedor de pruebas (lavapipe) no se puede exportar: el protocolo se probó con
  memfd y `pipewiresrc` pidiendo `memory:DMABuf`.
- Modelos 3D (`escena::modelo`, `mundo.rs`): cámara en perspectiva con sus recorridos, hasta 4 luces,
  profundidad y reflejo en el suelo. Faltan los fundidos entre recorridos (`camerafade`), los `sprite`
  sueltos, las sombras y los modelos con huesos; las partículas no se tapan con los modelos.
- `angles` se lee en radianes y `normal`/`translucent` mezclan por alfa: comprobar con fondos reales.
- Efectos: un shader que naga no acepta (p. ej. conversiones implícitas de int a float) deja la capa
  sin ese efecto y lo anota en el registro; `wallux-render informe` cuenta cuántos fallan.
- Efectos con máscara (`trozos.rs`): al cargar se prueba en la GPU que fuera de la máscara no cambian
  nada; si es así, cada cuadro solo se pinta ese trozo.
- Partículas: se simulan en la CPU (pocas miles por escena; suficiente para lo común de WE).
- SceneScript: cada guion tiene 100 ms por cuadro y 64 MB entre todos; si se pasa o lanza un error
  se apaga ese guion y la escena sigue. Los ángulos que ve el guion van en grados.
- Texto: si un guion lo cambia se vuelve a rasterizar (y, si la capa tiene efectos, a montarlos).
- Audio: solo se captura mientras una escena visible lo usa. Sin sesión de WirePlumber (como en
  CI) la captura no se conecta sola; el análisis y su paso a shaders y guiones sí tienen pruebas.
- Ratón: Plasma no le da el cursor al fondo, así que lo manda un script de KWin (lo instala
  `instalar.sh` y lo activa en `kwinrc`). El desplazamiento del parallax es una aproximación
  (con cantidad y profundidad 1, un 5 % del tamaño de la escena hacia el lado contrario).
- Marionetas: el formato `.mdl` no está documentado; el lector propio (`escena::marioneta`) sigue
  lo que hace el lector con licencia MIT de KawaseDev/kabe. Probado con archivos sintéticos: falta
  confirmarlo con escenas reales (`wallux-render informe` avisa si una no se puede leer). Los
  efectos de una marioneta se aplican a su textura, no a la malla ya deformada.
