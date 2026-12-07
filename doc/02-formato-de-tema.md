# Formato de un tema

Un tema es un archivo YAML en `~/.config/wallpaper-temas/temas/<nombre>.yaml`. Se puede crear con
`temas nuevo --playlist "Fondoslinux"`, que rellena lo mínimo. Borrador (se cierra en el Hito 1):

```yaml
nombre: Noche urbana
playlist: Fondoslinux          # nombre exacto de la playlist en Wallpaper Engine

reproduccion:                  # si se omite, se usan los ajustes de la playlist de WE
  intervalo_min: 60
  orden: aleatorio             # aleatorio | secuencial
  pausar_con_pantalla_completa: true

colores:
  modo: auto                   # auto | fijo
  variante: oscuro             # oscuro | claro | segun_fondo
  aplicar:
    esquema_plasma: true
    acento: true
    konsole: true

widgets:
  reloj:
    activo: true
    estilo: poster             # clasico | poster | tech | ...
  musica:
    activo: true

# Ajustes por fondo (id del Workshop). Ganan a todo lo automático.
# Se rellenan solos desde el modo edición del widget.
por_fondo:
  "2799397646":
    acento: "#ff9a3c"
    reloj: { x: 0.72, y: 0.12, estilo: tech, color: "#ffffff" }
  "1616446193":
    variante: claro

vtuber:                        # opcional, requiere Open-LLM-VTuber
  personaje: mi_personaje
  fondo: auto                  # auto = vista previa del fondo actual
```

## Reglas

- `playlist` debe existir en `config.json` de Wallpaper Engine; si desaparece, el tema queda inactivo
  con un aviso, no falla en silencio.
- Las posiciones (`x`, `y`) van en fracción de la pantalla (0–1) para que sirvan en cualquier
  resolución.
- Un fondo de la playlist que ya no está instalado se salta y se anota en el registro.
