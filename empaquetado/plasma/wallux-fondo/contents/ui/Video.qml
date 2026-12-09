// Vídeo en bucle con QtMultimedia (decodifica por hardware si el sistema puede).
import QtQuick
import QtMultimedia

Item {
    id: raiz
    property string archivo
    property var configuracion
    readonly property int modo: configuracion ? configuracion.DisplayMode : 1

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
    }

    VideoOutput {
        id: salida
        anchors.fill: parent
        fillMode: raiz.modo === 1 ? VideoOutput.PreserveAspectCrop
                : raiz.modo === 2 ? VideoOutput.Stretch : VideoOutput.PreserveAspectFit
    }
}
