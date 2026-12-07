# Formato de un tema

Un tema es un archivo YAML en `~/.config/wallpaper-temas/temas/<nombre>.yaml`. `temas nuevo --playlist
"<playlist>"` crea uno con lo mínimo. Todas las claves salvo `nombre` y `playlist` son opcionales.

```yaml
nombre: Noche urbana
playlist: Fondoslinux          # nombre exacto de la playlist en Wallpaper Engine

reproduccion:                  # si se omite, se usan los ajustes de la playlist de WE
  intervalo_min: 60            # 1–1440
  orden: aleatorio             # aleatorio | secuencial

colores:
  modo: auto                   # auto (sale del fondo) | fijo (usa «acento»)
  acento: "#ff2bd6"            # obligatorio con modo fijo
  variante: oscuro             # oscuro | claro | segun_fondo
  aplicar:
    esquema_plasma: true       # genera y aplica WallpaperTemasA/B
    acento: true               # AccentColor de KDE
    konsole: true              # ~/.local/share/konsole/WallpaperTemas.colorscheme

widgets:
  reloj: {activo: true, estilo: poster}   # clasico | poster | tech | minimo
  musica: {activo: true}

# Ajustes por fondo (id del Workshop). Ganan a todo lo automático.
# Las piezas se rellenan solas desde el modo «Colocar widgets».
por_fondo:
  "2799397646":
    acento: "#ff9a3c"
    variante: claro
    reloj: {x: 0.72, y: 0.12, estilo: tech, color: "#ffffff", escala: 1.2}
    musica: {x: 0.05, y: 0.9}

vtuber:                        # opcional: Open-LLM-VTuber
  carpeta: ~/Documentos/Proyecto/Open-LLM-VTuber
  fondo: auto                  # auto | no
```

## Reglas

- `playlist` debe existir en el `config.json` de Wallpaper Engine. Si desaparece, `activar` falla con un
  mensaje que lista las playlists disponibles, y el selector marca el tema como «no existe o vacía».
- `x` e `y` son la fracción del espacio libre dentro del widget (0 = arriba/izquierda, 1 =
  abajo/derecha), así que sirven en cualquier resolución.
- Un fondo de la playlist que ya no está instalado se omite (`temas playlists -d` lo marca como «falta»).
- Prioridad del acento: `por_fondo.<id>.acento` → `colores.acento` con `modo: fijo` → color vivo de la
  vista previa → `schemecolor` del proyecto → azul por defecto.
- Con `vtuber`, el escenario de Open-LLM-VTuber recibe `backgrounds/wallpaper-temas.jpg` (un fotograma
  del vídeo si hay `ffmpeg`, si no la vista previa) y `wallpaper-temas.json` con la paleta. Elige
  «wallpaper-temas.jpg» una vez como fondo en el frontend del VTuber.
