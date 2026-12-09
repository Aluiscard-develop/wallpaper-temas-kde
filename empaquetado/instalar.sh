#!/bin/sh
# Instala wallux para el usuario actual (sin sudo): binarios en ~/.local/bin, lanzadores, icono,
# servicio de systemd (sin activarlo) y el atajo Ctrl+Alt+Mayús+W para el selector.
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
# Renderizador propio (Vulkan + PipeWire). Necesita las cabeceras de PipeWire y clang para compilar;
# si falta algo, el resto de Wallux sigue funcionando con el plugin de Wallpaper Engine.
if cargo install --locked --quiet --root "$HOME/.local" --path "$RAIZ/crates/wallux-render"; then
  RENDER=si
else
  RENDER=no
  echo "Aviso: no se pudo compilar wallux-render (¿faltan pipewire, clang o vulkan-icd-loader?)." >&2
fi

mkdir -p "$APPS" "$ICONOS" "$UNIDADES"
cp "$RAIZ/media/icono.svg" "$ICONOS/wallux.svg"
for d in wallux-ventana wallux-selector; do
  sed -e "s|@BIN@|$BIN|g" -e "s|@ICONO@|wallux|g" "$RAIZ/empaquetado/$d.desktop" > "$APPS/$d.desktop"
done
cp "$RAIZ/systemd/wallux.service" "$UNIDADES/"
if [ "$RENDER" = si ]; then
  cp "$RAIZ/systemd/wallux-render.service" "$UNIDADES/"
fi
systemctl --user daemon-reload

# Fondo «Wallux» para Plasma: el puente del renderizador propio (también reproduce vídeo y web).
FONDO="$RAIZ/empaquetado/plasma/wallux-fondo"
if command -v kpackagetool6 >/dev/null 2>&1; then
  kpackagetool6 --type Plasma/Wallpaper --upgrade "$FONDO" >/dev/null 2>&1 ||
    kpackagetool6 --type Plasma/Wallpaper --install "$FONDO" >/dev/null
else
  DESTINO="${XDG_DATA_HOME:-$HOME/.local/share}/plasma/wallpapers/com.github.aluiscard.wallux"
  rm -rf "$DESTINO" && mkdir -p "$DESTINO" && cp -r "$FONDO/." "$DESTINO/"
fi

# Atajo global: KDE lanza el .desktop. Ctrl (0x04000000) + Alt (0x08000000) + Mayús (0x02000000) + W.
if command -v busctl >/dev/null 2>&1; then
  ID='4 wallux-selector.desktop _launch Selector\ de\ fondos Abrir\ el\ selector\ de\ fondos'
  eval busctl --user call org.kde.kglobalaccel /kglobalaccel org.kde.KGlobalAccel doRegister as "$ID" >/dev/null
  eval busctl --user call org.kde.kglobalaccel /kglobalaccel org.kde.KGlobalAccel setShortcut asaiu "$ID" 1 234881111 2 >/dev/null
fi

echo "Instalado. Abre «Wallux» o pulsa Ctrl+Alt+Mayús+W."
echo "Para que las playlists avancen solas: systemctl --user enable --now wallux"
echo "Para usar el renderizador propio en vez del plugin: wallux motor wallux (y «wallux motor plugin» para volver)"
