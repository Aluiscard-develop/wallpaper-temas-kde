#!/bin/sh
# Instala wegestor para el usuario actual (sin sudo): binarios en ~/.local/bin, lanzadores, icono,
# servicio de systemd (sin activarlo) y el atajo Ctrl+Alt+Mayús+W para el selector.
set -eu
RAIZ="$(cd "$(dirname "$0")/.." && pwd)"
BIN="$HOME/.local/bin"
APPS="${XDG_DATA_HOME:-$HOME/.local/share}/applications"
ICONOS="${XDG_DATA_HOME:-$HOME/.local/share}/icons/hicolor/scalable/apps"
UNIDADES="${XDG_CONFIG_HOME:-$HOME/.config}/systemd/user"

cargo install --locked --quiet --root "$HOME/.local" --path "$RAIZ/crates/wegestor"
cargo install --locked --quiet --root "$HOME/.local" --path "$RAIZ/crates/wegestor-ventana"

mkdir -p "$APPS" "$ICONOS" "$UNIDADES"
cp "$RAIZ/media/icono.svg" "$ICONOS/wegestor.svg"
for d in wegestor wegestor-selector; do
  sed -e "s|@BIN@|$BIN|g" -e "s|@ICONO@|wegestor|g" "$RAIZ/empaquetado/$d.desktop" > "$APPS/$d.desktop"
done
cp "$RAIZ/systemd/wegestor.service" "$UNIDADES/"
systemctl --user daemon-reload

# Atajo global: KDE lanza el .desktop. Ctrl (0x04000000) + Alt (0x08000000) + Mayús (0x02000000) + W.
if command -v busctl >/dev/null 2>&1; then
  ID='4 wegestor-selector.desktop _launch Selector\ de\ fondos Abrir\ el\ selector\ de\ fondos'
  eval busctl --user call org.kde.kglobalaccel /kglobalaccel org.kde.KGlobalAccel doRegister as "$ID" >/dev/null
  eval busctl --user call org.kde.kglobalaccel /kglobalaccel org.kde.KGlobalAccel setShortcut asaiu "$ID" 1 234881111 2 >/dev/null
fi

echo "Instalado. Abre «Gestor de Wallpaper Engine» o pulsa Ctrl+Alt+Mayús+W."
echo "Para que las playlists avancen solas: systemctl --user enable --now wegestor"
