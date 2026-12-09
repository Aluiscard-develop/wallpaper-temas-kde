// Fondo web. Deja que la página cargue sus propios archivos locales (scripts, estilos), que es lo
// que el plugin de Wallpaper Engine no permite y deja los fondos web en blanco.
import QtQuick
import QtWebEngine

Item {
    id: raiz
    property string archivo
    property var configuracion

    WebEngineView {
        anchors.fill: parent
        url: raiz.archivo
        backgroundColor: "black"
        audioMuted: raiz.configuracion ? raiz.configuracion.MuteAudio : true
        settings.localContentCanAccessFileUrls: true
        settings.localContentCanAccessRemoteUrls: true
        settings.playbackRequiresUserGesture: false
        settings.showScrollBars: false
    }
}
