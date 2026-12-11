#!/bin/sh
# Instala wallux para el usuario actual (sin sudo): binarios en ~/.local/bin, lanzadores, icono,
# servicio de systemd (sin activarlo) y el atajo del selector (Ctrl+Alt+Mayús+W si no hay otro).
set -eu
RAIZ="$(cd "$(dirname "$0")/.." && pwd)"
BIN="$HOME/.local/bin"
APPS="${XDG_DATA_HOME:-$HOME/.local/share}/applications"
ICONOS="${XDG_DATA_HOME:-$HOME/.local/share}/icons/hicolor/scalable/apps"
UNIDADES="${XDG_CONFIG_HOME:-$HOME/.config}/systemd/user"
PLUGIN=com.github.catsout.wallpaperEngineKde

# Desde el archivo de una Release (trae bin/ con los programas ya compilados) no hace falta Rust.
PRECOMPILADO=no
[ -x "$RAIZ/bin/wallux" ] && [ -x "$RAIZ/bin/wallux-ventana" ] && PRECOMPILADO=si

# Requisitos: sin Rust no se puede compilar; sin el plugin se instala, pero no se verá nada.
if [ "$PRECOMPILADO" = no ] && ! command -v cargo >/dev/null 2>&1; then
  echo "Falta Rust (cargo). Instálalo con el gestor de paquetes (p. ej. «sudo pacman -S rust»)" >&2
  echo "o desde https://rustup.rs y vuelve a ejecutar este script." >&2
  exit 1
fi
plugin_instalado=no
for d in "${XDG_DATA_HOME:-$HOME/.local/share}/plasma/wallpapers" /usr/share/plasma/wallpapers \
  /usr/local/share/plasma/wallpapers; do
  [ -d "$d/$PLUGIN" ] && plugin_instalado=si
done
if [ "$plugin_instalado" = no ]; then
  echo "Aviso: no encuentro wallpaper-engine-kde-plugin ($PLUGIN). Wallux se instala igual;" >&2
  echo "sin el plugin, usa su renderizador propio (wallux motor wallux) o instala el plugin:" >&2
  echo "https://github.com/RainyPixel/wallpaper-engine-kde-plugin" >&2
fi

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

if [ "$PRECOMPILADO" = si ]; then
  echo "Copiando los programas ya compilados…"
  mkdir -p "$BIN"
  # Se copia a un temporal y se renombra: así no falla si el rotador está usando el binario viejo.
  for p in wallux wallux-ventana wallux-render; do
    [ -x "$RAIZ/bin/$p" ] || continue
    cp "$RAIZ/bin/$p" "$BIN/.$p.nuevo" && mv -f "$BIN/.$p.nuevo" "$BIN/$p"
  done
  if [ -x "$RAIZ/bin/wallux-render" ]; then RENDER=si; else RENDER=no; fi
else
  echo "Compilando Wallux (la primera vez tarda unos minutos)…"
  cargo install --locked --quiet --root "$HOME/.local" --path "$RAIZ/crates/wallux"
  cargo install --locked --quiet --root "$HOME/.local" --path "$RAIZ/crates/wallux-ventana"
  # Renderizador propio (Vulkan + PipeWire). Necesita las cabeceras de PipeWire y clang para
  # compilar; si falta algo, el resto de Wallux sigue funcionando con el plugin de Wallpaper Engine.
  if cargo install --locked --quiet --root "$HOME/.local" --path "$RAIZ/crates/wallux-render"; then
    RENDER=si
  else
    RENDER=no
    echo "Aviso: no se pudo compilar wallux-render (¿faltan pipewire, clang o vulkan-icd-loader?)." >&2
  fi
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
systemctl --user daemon-reload || true
# Si el rotador o el renderizador ya estaban en marcha, que usen el binario nuevo.
for s in wallux wallux-render; do
  if systemctl --user is-active --quiet "$s" 2>/dev/null; then
    systemctl --user restart "$s" || true
  fi
done

# Fondo «Wallux» para Plasma: el puente del renderizador propio (también reproduce vídeo y web).
FONDO="$RAIZ/empaquetado/plasma/wallux-fondo"
if command -v kpackagetool6 >/dev/null 2>&1; then
  kpackagetool6 --type Plasma/Wallpaper --upgrade "$FONDO" >/dev/null 2>&1 ||
    kpackagetool6 --type Plasma/Wallpaper --install "$FONDO" >/dev/null
else
  DESTINO="${XDG_DATA_HOME:-$HOME/.local/share}/plasma/wallpapers/com.github.aluiscard.wallux"
  rm -rf "$DESTINO" && mkdir -p "$DESTINO" && cp -r "$FONDO/." "$DESTINO/"
fi

# Script de KWin que pasa el ratón al renderizador (Plasma no se lo da al fondo): parallax.
if [ "$RENDER" = si ] && command -v kpackagetool6 >/dev/null 2>&1; then
  RATON="$RAIZ/empaquetado/kwin/wallux-raton"
  kpackagetool6 --type KWin/Script --upgrade "$RATON" >/dev/null 2>&1 ||
    kpackagetool6 --type KWin/Script --install "$RATON" >/dev/null 2>&1 || true
  if command -v kwriteconfig6 >/dev/null 2>&1; then
    kwriteconfig6 --file kwinrc --group Plugins --key wallux-ratonEnabled true
    dbus-send --session --type=method_call --dest=org.kde.KWin /KWin org.kde.KWin.reconfigure \
      >/dev/null 2>&1 || true
  fi
fi

# Atajo global: KDE lanza el .desktop. Se pone Ctrl+Alt+Mayús+W solo si no tiene ninguno, así
# reinstalar no pisa el que se haya elegido con «wallux atajo» o en la ventana.
"$BIN/wallux" atajo --instalar || echo "No se pudo registrar el atajo (¿sesión de KDE sin D-Bus?)."

echo "Instalado. Abre «Wallux» o pulsa el atajo del selector (cámbialo con: wallux atajo <teclas>)."
echo "Para que las playlists avancen solas: systemctl --user enable --now wallux"
case ":$PATH:" in
  *":$BIN:"*) ;;
  *) echo "Nota: $BIN no está en tu PATH; añádelo para usar «wallux» desde la terminal." ;;
esac
echo "Para quitarlo: $RAIZ/empaquetado/desinstalar.sh"
if [ "$RENDER" = si ]; then
  echo "Para usar el renderizador propio en vez del plugin: wallux motor wallux (y «wallux motor plugin» para volver)"
fi
echo "Transiciones al cambiar de fondo (motor Wallux): «Configurar escritorio y fondo…» → Transición."
echo "Si ya tenías el fondo «Wallux» puesto, Plasma guarda su QML viejo: reinicia plasmashell con"
echo "  systemctl --user restart plasma-plasmashell"
