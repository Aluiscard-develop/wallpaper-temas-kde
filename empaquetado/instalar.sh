#!/bin/sh
# Instala wallux para el usuario actual (sin sudo): binarios en ~/.local/bin, lanzadores, icono,
# servicio de systemd (sin activarlo) y el atajo del selector (Ctrl+Alt+Mayús+W si no hay otro).
set -eu
RAIZ="$(cd "$(dirname "$0")/.." && pwd)"
BIN="$HOME/.local/bin"
APPS="${XDG_DATA_HOME:-$HOME/.local/share}/applications"
ICONOS="${XDG_DATA_HOME:-$HOME/.local/share}/icons/hicolor/scalable/apps"
UNIDADES="${XDG_CONFIG_HOME:-$HOME/.config}/systemd/user"

# La app se llamaba wegestor: se quita lo instalado con ese nombre (sus datos los migra wallux).
if command -v busctl >/dev/null 2>&1; then
  busctl --user call org.kde.kglobalaccel /kglobalaccel org.kde.KGlobalAccel unregister ss \
    wegestor-selector.desktop _launch >/dev/null 2>&1 || true
fi
if [ -f "$UNIDADES/wegestor.service" ]; then
  systemctl --user disable --now wegestor.service >/dev/null 2>&1 || true
  rm -f "$UNIDADES/wegestor.service"
fi
# KDE asocia la ventana (app id «wallux-ventana») con el lanzador del mismo nombre: el antiguo
# wallux.desktop no le daba icono.
rm -f "$BIN/wegestor" "$BIN/wegestor-ventana" "$APPS/wegestor.desktop" "$APPS/wallux.desktop" \
  "$APPS/wegestor-selector.desktop" "$ICONOS/wegestor.svg"

cargo install --locked --quiet --root "$HOME/.local" --path "$RAIZ/crates/wallux"
cargo install --locked --quiet --root "$HOME/.local" --path "$RAIZ/crates/wallux-ventana"

mkdir -p "$APPS" "$ICONOS" "$UNIDADES"
cp "$RAIZ/media/icono.svg" "$ICONOS/wallux.svg"
for d in wallux-ventana wallux-selector; do
  sed -e "s|@BIN@|$BIN|g" -e "s|@ICONO@|wallux|g" "$RAIZ/empaquetado/$d.desktop" > "$APPS/$d.desktop"
done
cp "$RAIZ/systemd/wallux.service" "$UNIDADES/"
systemctl --user daemon-reload

# Atajo global: KDE lanza el .desktop. Se pone Ctrl+Alt+Mayús+W solo si no tiene ninguno, así
# reinstalar no pisa el que se haya elegido con «wallux atajo» o en la ventana.
"$BIN/wallux" atajo --instalar || echo "No se pudo registrar el atajo (¿sesión de KDE sin D-Bus?)."

echo "Instalado. Abre «Wallux» o pulsa el atajo del selector (cámbialo con: wallux atajo <teclas>)."
echo "Para que las playlists avancen solas: systemctl --user enable --now wallux"
