# wallpaper-temas-kde — Visión y principios

## Problema

En Windows, Wallpaper Engine reproduce playlists de fondos, y mods como
[windhawk-wallpaper-adaptive-widgets](https://github.com/sarthakaksh/windhawk-wallpaper-adaptive-widgets)
hacen que el reloj, el visualizador de audio y las letras cambien de posición, estilo y color con cada
fondo. En Linux con KDE Plasma 6 los fondos de Wallpaper Engine se ven gracias a
`wallpaper-engine-kde-plugin`, pero:

- las playlists que creas en Wallpaper Engine solo sirven como filtro de la rotación al azar del
  plugin: se pierden el orden y el intervalo;
- el escritorio (colores, widgets) no reacciona al fondo.

## Usuario

Una persona con Linux + KDE Plasma 6 que compró Wallpaper Engine en Steam, tiene su biblioteca de
fondos del Workshop y quiere un escritorio que «combine» con lo que está en pantalla sin ajustarlo a
mano cada vez. El primer usuario es el autor (CachyOS, Wayland, RTX 2060 Super).

## Propuesta

Un **tema** = una playlist de Wallpaper Engine + reglas de color + widgets + (opcional) el escenario
de Open-LLM-VTuber con el fondo actual. Eliges el tema; el sistema hace el resto en cada cambio de fondo.

## Principios

1. **La fuente de verdad son los archivos de Wallpaper Engine.** Las playlists se crean en Wallpaper
   Engine; aquí solo se leen. Nunca se escribe en `config.json` de Wallpaper Engine.
2. **No sustituir lo que ya funciona.** El fondo lo pinta el plugin de KDE; los colores los aplica
   Plasma con sus propias herramientas (`plasma-apply-colorscheme`, `kdeglobals`). Nada de parches al
   plugin ni a Plasma.
3. **Reversible.** Al desactivar un tema, el escritorio vuelve al estado anterior (esquema de color,
   acento, ajustes del plugin). Se guarda una copia antes de tocar nada.
4. **Local y ligero.** Sin red, sin telemetría. El demonio no debe gastar CPU/GPU que se note: el fondo
   animado ya usa la GPU (la 2060 Super también carga el stack VTuber local).
5. **Funciona sin los extras.** Widgets y VTuber son opcionales; con solo la playlist y los colores ya
   es útil.

## Fuera de alcance (MVP)

- Otros escritorios (GNOME, Hyprland) y `linux-wallpaperengine` como motor. La capa que controla el
  fondo se diseña cambiable, pero solo se implementa KDE.
- Editar o crear playlists desde aquí (se hace en Wallpaper Engine).
- Descargar fondos del Workshop.
- Extraer colores de los fotogramas en vivo de un fondo animado (se usa la vista previa y el
  `schemecolor` del proyecto).
- Windows.
- Visualizador de audio y letras al nivel del mod de Windhawk (V2).
