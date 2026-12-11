// Vídeo en bucle con QtMultimedia (decodifica por hardware si el sistema puede).
import QtQuick
import QtMultimedia

Item {
    id: raiz
    property string archivo
    property var configuracion
    readonly property int modo: configuracion ? configuracion.DisplayMode : 1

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
        onSourceChanged: play()
        Component.onCompleted: play()
        onMediaStatusChanged: {
            if (mediaStatus === MediaPlayer.BufferedMedia)
                avisar.restart();
            else if (mediaStatus === MediaPlayer.InvalidMedia)
                raiz.listo();
        }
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
