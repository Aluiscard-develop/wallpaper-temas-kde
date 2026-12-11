// Fondo web. Deja que la página cargue sus propios archivos locales (scripts, estilos), que es lo
// que el plugin de Wallpaper Engine no permite y deja los fondos web en blanco.
import QtQuick
import QtWebEngine

Item {
    id: raiz
    property string archivo
    property var configuracion

    // La página nueva ya cargó (para la transición de main.qml).
    signal listo()

    // Tras cargar, la página suele pintar su primer cuadro con un poco de retraso.
    Timer {
        id: avisar
        interval: 300
        onTriggered: raiz.listo()
    }

    WebEngineView {
        anchors.fill: parent
        url: raiz.archivo
        backgroundColor: "black"
        audioMuted: raiz.configuracion ? raiz.configuracion.MuteAudio : true
        settings.localContentCanAccessFileUrls: true
        settings.localContentCanAccessRemoteUrls: true
        settings.playbackRequiresUserGesture: false
        settings.showScrollBars: false
        onLoadingChanged: function (carga) {
            if (carga.status !== WebEngineView.LoadStartedStatus)
                avisar.restart();
        }
    }
}
