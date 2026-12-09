#!/bin/sh
# Arregla los fondos web en blanco de wallpaper-engine-kde-plugin con Qt WebEngine 6.14.
#
# Causa: el plugin carga el index.html del fondo como file:// y Qt WebEngine ya no deja a una
# página local cargar sus propios scripts y estilos (todas las cargas fallan sin aviso), así que
# la página se queda en blanco. Activar settings.localContentCanAccessFileUrls lo resuelve.
#
# Uso (necesita sudo porque el plugin está en /usr):
#   sudo parches/plugin-web.sh            aplica el parche (guarda una copia .orig)
#   sudo parches/plugin-web.sh deshacer   devuelve el archivo original
# Una actualización del plugin vuelve a poner su archivo: hay que aplicarlo de nuevo si sigue
# fallando. Después: plasmashell --replace & disown (o cerrar sesión) para que se note.
set -eu
QML=/usr/share/plasma/wallpapers/com.github.catsout.wallpaperEngineKde/contents/ui/backend/QtWebView.qml
LINEA='            settings.localContentCanAccessFileUrls = true;'

case "${1:-aplicar}" in
  aplicar)
    if grep -q 'localContentCanAccessFileUrls' "$QML"; then
      echo "Ya está aplicado."; exit 0
    fi
    grep -q 'settings.localContentCanAccessRemoteUrls = true;' "$QML" || {
      echo "El plugin cambió y no encuentro dónde aplicar el parche: no se toca nada." >&2; exit 1; }
    cp -p "$QML" "$QML.orig"
    sed -i "s/^\( *\)settings.localContentCanAccessRemoteUrls = true;/&\n$LINEA/" "$QML"
    echo "Parche aplicado (copia en $QML.orig)."
    ;;
  deshacer)
    [ -f "$QML.orig" ] || { echo "No hay copia .orig: nada que deshacer." >&2; exit 1; }
    mv "$QML.orig" "$QML"
    echo "Archivo original devuelto."
    ;;
  *) echo "uso: $0 [aplicar|deshacer]" >&2; exit 2 ;;
esac
