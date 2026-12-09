#!/bin/sh
# Quita Wallux del usuario actual. Antes devuelve el escritorio a como estaba (fondo y ajustes del
# plugin) y para el rotador. Tus playlists propias, ocultos y respaldo se conservan salvo que pases
# --todo. Nunca toca los archivos de Wallpaper Engine ni el plugin.
set -eu
BIN="$HOME/.local/bin"
APPS="${XDG_DATA_HOME:-$HOME/.local/share}/applications"
ICONOS="${XDG_DATA_HOME:-$HOME/.local/share}/icons/hicolor/scalable/apps"
UNIDADES="${XDG_CONFIG_HOME:-$HOME/.config}/systemd/user"

todo=no
case "${1:-}" in
  --todo) todo=si ;;
  "") ;;
  -h|--ayuda|--help)
    echo "uso: desinstalar.sh [--todo]   (--todo borra también playlists propias y ajustes)"
    exit 0 ;;
  *) echo "opción desconocida: $1 (usa --todo o nada)" >&2; exit 2 ;;
esac

# 1. El escritorio vuelve a como estaba (si Wallux lo había cambiado).
# Código 2 = no había nada que restaurar; otro fallo (p. ej. sin sesión de Plasma) = se guarda
# el respaldo para poder hacerlo luego.
respaldo_pendiente=no
if [ -x "$BIN/wallux" ]; then
  codigo=0
  "$BIN/wallux" restaurar || codigo=$?
  case $codigo in
    0|2) ;;
    *) respaldo_pendiente=si
       echo "No se pudo restaurar el escritorio ahora; el respaldo se conserva." >&2 ;;
  esac
fi

# 2. Rotador, renderizador, fondo de Plasma, atajo, binarios, lanzadores e icono.
for s in wallux wallux-render; do
  if [ -f "$UNIDADES/$s.service" ]; then
    systemctl --user disable --now "$s.service" >/dev/null 2>&1 || true
    rm -f "$UNIDADES/$s.service"
  fi
done
systemctl --user daemon-reload >/dev/null 2>&1 || true
# Fondo «Wallux» de Plasma (después de restaurar, que devuelve cada pantalla a su plugin).
if command -v kpackagetool6 >/dev/null 2>&1; then
  kpackagetool6 --type Plasma/Wallpaper --remove com.github.aluiscard.wallux >/dev/null 2>&1 || true
fi
rm -rf "${XDG_DATA_HOME:-$HOME/.local/share}/plasma/wallpapers/com.github.aluiscard.wallux"
# Script de KWin del ratón.
if command -v kwriteconfig6 >/dev/null 2>&1; then
  kwriteconfig6 --file kwinrc --group Plugins --key wallux-ratonEnabled --delete || true
fi
if command -v kpackagetool6 >/dev/null 2>&1; then
  kpackagetool6 --type KWin/Script --remove wallux-raton >/dev/null 2>&1 || true
fi
rm -rf "${XDG_DATA_HOME:-$HOME/.local/share}/kwin/scripts/wallux-raton"
dbus-send --session --type=method_call --dest=org.kde.KWin /KWin org.kde.KWin.reconfigure \
  >/dev/null 2>&1 || true
if command -v busctl >/dev/null 2>&1; then
  busctl --user call org.kde.kglobalaccel /kglobalaccel org.kde.KGlobalAccel unregister ss \
    wallux-selector.desktop _launch >/dev/null 2>&1 || true
fi
# cargo uninstall también lo borra de su registro de ~/.local; si no hay cargo, a mano.
if command -v cargo >/dev/null 2>&1; then
  cargo uninstall --quiet --root "$HOME/.local" wallux >/dev/null 2>&1 || true
  cargo uninstall --quiet --root "$HOME/.local" wallux-ventana >/dev/null 2>&1 || true
  cargo uninstall --quiet --root "$HOME/.local" wallux-render >/dev/null 2>&1 || true
fi
rm -f "$BIN/wallux" "$BIN/wallux-ventana" "$BIN/wallux-render" "$APPS/wallux-ventana.desktop" \
  "$APPS/wallux-selector.desktop" "$ICONOS/wallux.svg"

# 3. Datos.
CONFIG="${XDG_CONFIG_HOME:-$HOME/.config}/wallux"
ESTADO="${XDG_STATE_HOME:-$HOME/.local/state}/wallux"
CACHE="${XDG_CACHE_HOME:-$HOME/.cache}/wallux"
DATOS="${XDG_DATA_HOME:-$HOME/.local/share}/wallux"
rm -rf "$CACHE"
# Los fondos agregados con «wallux agregar» son copias tuyas: nunca se borran solos.
if [ -d "$DATOS/fondos" ]; then
  echo "Tus fondos agregados siguen en $DATOS/fondos (bórralos a mano si no los quieres)."
fi
if [ "$todo" = si ]; then
  rm -rf "$CONFIG"
  if [ "$respaldo_pendiente" = no ]; then rm -rf "$ESTADO"; else
    echo "Respaldo del escritorio guardado en $ESTADO (estado.json)." >&2
  fi
  echo "Wallux desinstalado, con sus datos."
else
  echo "Wallux desinstalado. Se conservan tus playlists y ajustes en $CONFIG"
  echo "(bórralos con: $0 --todo)."
fi
