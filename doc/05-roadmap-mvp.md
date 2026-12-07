# wallpaper-temas-kde — Roadmap del MVP

## Criterio de corte

MVP = elegir una playlist de Wallpaper Engine como tema, que rote en KDE con sus ajustes, que Plasma
cambie de colores con cada fondo y que un widget de reloj/música se adapte por fondo. Todo reversible.

## Hitos

### Hito 0 — Cimientos y pruebas de concepto
- **Objetivo:** esqueleto Python (uv, ruff, pytest, mypy), CI en GitHub y tres pruebas de concepto
  manuales que despejan los **[verificar]** de la arquitectura:
  1. cambiar `WallpaperSource` con `evaluateScript` y ver que el plugin cambia al instante;
  2. ruta D-Bus de `GlobalConfigChanged` (con `dbus-monitor`);
  3. `plasma-apply-colorscheme` con un `.colors` generado + acento.
- **Sale verde con:** `uv run ruff check && uv run pytest` en CI.

### Hito 1 — Leer Wallpaper Engine
- **Objetivo:** `temas playlists` lista playlists y fondos con título, tipo, vista previa y
  `schemecolor`; detecta fondos que faltan. Carga y valida temas YAML.
- **Depende de:** Hito 0.
- **Sale verde con:** pruebas con un `config.json` de muestra (sin rutas reales).

### Hito 2 — Reproducir la playlist en KDE
- **Objetivo:** `temas activar <tema>` toma el control del plugin (desactiva su aleatorio, guarda copia)
  y rota fondos con el intervalo y orden de la playlist; `siguiente`, `anterior`, `desactivar`.
  Servicio de usuario systemd.
- **Depende de:** Hito 1.
- **Sale verde con:** gate + verificación a mano: la playlist «Fondoslinux» rota y `desactivar` deja el
  plugin como estaba.

### Hito 3 — Paleta y colores de Plasma
- **Objetivo:** paleta por fondo (manual > `schemecolor` > vista previa), caché, contraste; aplicar
  esquema de Plasma, acento y Konsole en cada cambio, también si el fondo se cambia a mano.
- **Depende de:** Hito 2.
- **Sale verde con:** pruebas de la paleta con imágenes de muestra + verificación visual.

### Hito 4 — Plasmoid de widgets adaptativos
- **Objetivo:** plasmoid QML con reloj y música (MPRIS) que recibe paleta y layout por WebSocket.
- **Depende de:** Hito 3.
- **Sale verde con:** el widget cambia de color al cambiar el fondo.

### Hito 5 — Layouts por fondo y modo edición
- **Objetivo:** atajo para entrar en edición, mover/cambiar estilo y guardar en `por_fondo` del tema.
- **Depende de:** Hito 4.

### Hito 6 — Selector de temas
- **Objetivo:** elegir tema desde el plasmoid (lista de playlists con miniaturas) además de la CLI.
- **Depende de:** Hito 4 (puede ir en paralelo con el 5).

### Hito 7 — Integración Open-LLM-VTuber (opcional)
- **Objetivo:** el escenario del VTuber usa el fondo actual y recibe la paleta. (El cambio de
  personaje se descartó: ver arquitectura §7.)
- **Depende de:** Hito 3.

## Grafo de dependencias

```
0 → 1 → 2 → 3 → 4 → 5
                 │   └→ 6
                 └→ 7
```

## Fuera del MVP (V2+)

- Visualizador de audio (cava) y letras (LRCLIB), como el mod de Windhawk.
- Plantillas para pywal / GTK / navegador.
- Paleta de fotogramas en vivo (captura con KWin).
- Otros motores: `linux-wallpaperengine` + Hyprland/GNOME, a través de la interfaz `MotorDeFondo`.
- Paquete en AUR.
