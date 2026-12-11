# Formato de datos

## Playlists propias

`~/.config/wallux/playlists.toml`. Las crea y edita la ventana; también se pueden escribir a mano.

```toml
[[playlist]]
nombre = "Noches"
intervalo_min = 30          # 1–1440
orden = "aleatorio"         # aleatorio | secuencial
pantalla = 1                # opcional: solo en esa pantalla (sin ella, en todas)
# extender = true           # opcional: cada fondo abarca todas las pantallas (sin «pantalla»)
fondos = ["2799397646", "1616446193", "3336571356"]   # ids del Workshop
```

Las playlists de Wallpaper Engine no se tocan: si cambias su intervalo u orden en Wallux, se
guarda aquí y tapa lo que diga su `config.json` (`wallux intervalo <playlist> --original` lo quita).

```toml
[[we]]
nombre = "Fondoslinux"      # playlist de Wallpaper Engine
intervalo_min = 10          # 1–1440
orden = "secuencial"
```

Reglas:

- `nombre` único entre las propias. Si coincide con una de Wallpaper Engine, en la CLI se elige con
  `--propia`/`--we`.
- Un id que ya no está instalado se conserva (por si vuelve) y se salta al reproducir.
- Se escribe de forma atómica (archivo temporal + renombrar).

## Configuración

`~/.config/wallux/config.toml`, todo opcional:

```toml
steam = "~/.local/share/Steam"   # o WALLUX_STEAM
pantallas = "todas"              # todas | 0 | 1 …  (dónde pone el fondo por defecto)
```

## Fondos ocultos

`~/.config/wallux/ocultos.toml`: fondos del Workshop que desinstalaste y que Steam aún no ha
borrado, y fondos incluidos con Wallpaper Engine que ocultaste. No salen en la biblioteca, el selector ni las playlists. Cuando la carpeta desaparece, el
id se borra solo de la lista. `wallux mostrar <id>` lo devuelve.

```toml
ocultos = ["2799397646"]
```

## Selector

`~/.config/wallux/selector.toml`: lo que el selector recuerda entre usos. Lo escribe el selector;
se puede borrar sin perder nada más.

```toml
modo = "rejilla"        # "carrusel", "rejilla", "profundidad", "abanico", "rueda", "panal" o "pila"
orden = "recientes"     # "lista", "nombre", "instalados" o "recientes"
entrada = "azar"        # al abrir: "azar", "subir", "cascada", "barajar", "espiral", "repartir" o "acercar"
al_poner = "ninguna"    # al poner: "ninguna" (solo la transición del escritorio), "azar", "expandir", "destello", "cortina", "circulo" o "persiana"
favoritos = ["2799397646"]
recientes = ["2799397646"]  # puestos desde el selector, el último primero (máximo 100)
```

## Tema de color

`~/.local/state/wallux/tema.toml`: el esquema de color de Plasma que había antes del primer tema
de Wallux. Existe solo mientras hay un tema de Wallux puesto; `wallux tema --quitar` o
`wallux restaurar` aplican ese esquema y lo borran. Los esquemas de Wallux son
`~/.local/share/color-schemes/WalluxA.colors` y `WalluxB.colors` (se alternan).

```toml
esquema = "BreezeDark"
```

## Fondos agregados

`~/.local/share/wallux/fondos/<id>/` (o `$XDG_DATA_HOME/wallux/fondos`). Los crea `wallux agregar`
o el botón «Agregar fondo…»: copia del original más un `project.json` escrito por Wallux (mismo
formato que el de Wallpaper Engine, con `"wallux": {"origen": …}`). El id es `wallux-<título>`
(`-2`, `-3`… si se repite), así nunca choca con un id del Workshop.

- Imagen (png, jpg, webp, gif, bmp): `index.html` con la imagen incrustada (`data:`) y
  `preview.<ext>`; tipo `web`.
- Vídeo (mp4, webm, mkv, mov, avi, m4v): `video.<ext>`; tipo `video`.
- Carpeta con `index.html`: se copia entera; tipo `web`.
- Carpeta con `project.json`: se copia entera y se conserva su tipo.

Desinstalar uno lo manda a la papelera, como un proyecto propio.

## Estado del rotador

`~/.local/state/wallux/estado.json`. Interno: playlists en curso (una para
todas las pantallas o una por pantalla), posición, historial y la copia de
la configuración del plugin para restaurar. No se edita a mano.

## Protocolo del socket

`$XDG_RUNTIME_DIR/wallux.sock`, un objeto JSON por línea.

- Petición: `{"id": 1, "accion": "reproducir", "playlist": "Noches", "origen": "propia"}`
- Respuesta: `{"id": 1, "ok": true, "datos": {...}}` o `{"id": 1, "ok": false, "error": "..."}`
- Acciones: `estado`, `poner` (fondo, pantalla), `reproducir`, `siguiente`, `anterior`, `detener`,
  `recargar` (tras editar playlists).
