# Transiciones entre fondos

Al cambiar de fondo con el motor Wallux (`wallux motor wallux`), el fondo de Plasma «Wallux» no
salta de golpe: congela lo que se veía, carga el fondo nuevo debajo y, cuando ya pinta, lo destapa
con un efecto. Funciona igual para escenas, vídeos y webs, y vale para todo lo que cambie el fondo
(ventana, selector, rotador de playlists, `wallux poner`). Con el plugin de Wallpaper Engine
(`wallux motor plugin`) no hay transiciones: ese fondo no es nuestro.

Idea tomada de skwd-wall (sus «transiciones elegantes»); los efectos son propios, escritos desde
cero en GLSL para Qt Quick, no se copia código ni arte.

## Efectos

| Clave | Qué se ve |
|---|---|
| `fundido` | Fundido cruzado con un leve acercamiento |
| `prisma` | Abanico de esquirlas que sale del borde derecho; cada una gira y deja ver el nuevo, con filo de luz |
| `polvo` | El fondo viejo se deshace en granos que se lleva el viento |
| `boceto` | Una franja diagonal dibuja el nuevo a lápiz sobre papel y detrás se colorea |
| `grieta` | Un rayo parte la pantalla y la grieta se abre hacia los lados |
| `barrido` | Las filas se estiran como pintura corrida |
| `carta` | El nuevo nace como una carta en el centro y crece hasta llenar la pantalla |
| `estrellas` | Estrellas que crecen y giran desde el centro |
| `onda` | Un anillo de agua sale del centro |
| `azar` | Uno distinto cada vez, sin repetir el anterior (por defecto) |
| `ninguna` | Cambio directo |

Se eligen en Plasma: clic derecho en el escritorio → «Configurar escritorio y fondo…» → fondo
«Wallux» → «Transición» y «Duración» (por defecto 1100 ms). Quedan en las claves `Transicion` y
`DuracionTransicion` del fondo (`contents/config/main.xml`).

## Cómo funciona

- `ui/Transicion.qml`: `congelar()` saca una foto (`ShaderEffectSource` sin `live`) de lo que se
  ve; `empezar()` anima `progreso` de 0 a 1 en un `ShaderEffect` que mezcla la foto con el fondo
  nuevo en vivo. Fuera de una transición no hay capas ni shader: el coste en reposo es cero.
- `shaders/transicion.frag` (fuente) → `contents/shaders/transicion.frag.qsb` (compilado con
  `qsb --qt6`, va en el repositorio para que instalar no pida qt6-shadertools). Un solo shader con
  todos los efectos; el efecto es un uniforme.
- `ui/main.qml` espera a que el fondo nuevo avise con la señal `listo()` antes de destapar:
  - Escena: wallux-render pone `NodeId` a 0 al quitar la escena vieja y anota el nodo nuevo cuando
    ya tiene su primer cuadro. Ese paso por 0 también arregla un fallo: `PipeWire` reusa los
    números de nodo, así que la escena nueva podía salir con el mismo número y el fondo se quedaba
    conectado a un nodo muerto (pantalla negra o congelada).
  - Vídeo: `MediaPlayer` en `BufferedMedia`.
  - Web: fin de la carga de la página.
  - Si no avisa en 4 s, se destapa igual.

## Probar sin Plasma

`empaquetado/plasma/prueba/probar-transiciones.py` pinta cada efecto con dos imágenes y guarda
10 cuadros por efecto (necesita PySide6 con PySide6-Addons y OpenGL; en un servidor, con Xvfb):

```
QSG_RHI_BACKEND=opengl xvfb-run -a python3 empaquetado/plasma/prueba/probar-transiciones.py a.png b.png /tmp/sal
```

Probado así (Mesa llvmpipe, Qt 6.12) los nueve efectos, y el flujo completo de `main.qml` con
dobles de `org.kde.plasma.plasmoid` y `org.kde.pipewire`: vídeo → vídeo, y escena → escena con el
mismo número de nodo. Falta verlo en Plasma real (RTX 2060 Super).
