// Vídeo en bucle con QtMultimedia (decodifica por hardware si el sistema puede).
import QtQuick
import QtMultimedia

Item {
    id: raiz
    property string archivo
    property var configuracion
    // En pausa o tapado por una ventana a pantalla completa.
    property bool quieto: false
    onQuietoChanged: quieto ? reproductor.pause() : reproductor.play()
    // Extendido por todas las pantallas no hay bandas: cada una pinta su trozo del mismo vídeo.
    readonly property bool extendido: configuracion ? configuracion.SpanScreens === true : false
    readonly property int modo: {
        const m = configuracion ? configuracion.DisplayMode : 1;
        return extendido && m === 0 ? 1 : m;
    }

    // El vídeo nuevo ya pinta (para la transición de main.qml).
    signal listo()

    MediaPlayer {
        id: reproductor
        source: raiz.archivo
        loops: MediaPlayer.Infinite
        videoOutput: salida
        audioOutput: AudioOutput {
            muted: raiz.configuracion ? raiz.configuracion.MuteAudio : true
            volume: raiz.configuracion ? raiz.configuracion.Volume / 100 : 1
        }
        onSourceChanged: if (!raiz.quieto) play()
        Component.onCompleted: if (!raiz.quieto) play()
        onMediaStatusChanged: {
            if (mediaStatus === MediaPlayer.BufferedMedia) {
                raiz.casar(60);
                avisar.restart();
            }
            else if (mediaStatus === MediaPlayer.InvalidMedia)
                raiz.listo();
        }
    }

    // Extendido, cada pantalla tiene su reproductor: se guían por el reloj para ir a la par.
    function casar(margen) {
        if (!extendido || !reproductor.seekable || reproductor.duration <= 0)
            return;
        const toca = Date.now() % reproductor.duration;
        if (Math.abs(toca - reproductor.position) > margen)
            reproductor.position = toca;
    }

    Timer {
        interval: 20000
        repeat: true
        running: raiz.extendido
        onTriggered: raiz.casar(250)
    }

    // El primer cuadro decodificado tarda algo más que el aviso de «listo para reproducir».
    Timer {
        id: avisar
        interval: 120
        onTriggered: raiz.listo()
    }

    VideoOutput {
        id: salida
        anchors.fill: parent
        fillMode: raiz.modo === 1 ? VideoOutput.PreserveAspectCrop
                : raiz.modo === 2 ? VideoOutput.Stretch : VideoOutput.PreserveAspectFit
    }
}
