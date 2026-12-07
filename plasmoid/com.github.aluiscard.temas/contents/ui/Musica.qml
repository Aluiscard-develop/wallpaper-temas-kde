// Lo que suena ahora (MPRIS, el mismo módulo que usa el widget de multimedia de Plasma).
import QtQuick
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import org.kde.plasma.private.mpris as Mpris

Item {
    id: musica

    property real escala: 1
    property color colorTexto: "white"
    property color colorAcento: Kirigami.Theme.highlightColor
    property color colorFondo: Qt.rgba(0, 0, 0, 0.35)
    property bool editando: false

    readonly property var reproductor: mpris.currentPlayer
    readonly property bool hayMusica: reproductor !== null && reproductor.track !== ""
    readonly property bool sonando: hayMusica && reproductor.playbackStatus === Mpris.PlaybackStatus.Playing

    implicitWidth: tarjeta.implicitWidth
    implicitHeight: tarjeta.implicitHeight

    Mpris.Mpris2Model {
        id: mpris
    }

    Rectangle {
        id: tarjeta

        implicitWidth: fila.implicitWidth + 24 * musica.escala
        implicitHeight: fila.implicitHeight + 20 * musica.escala
        radius: 16 * musica.escala
        color: musica.colorFondo
        border.width: 1
        border.color: Qt.rgba(musica.colorAcento.r, musica.colorAcento.g, musica.colorAcento.b, 0.55)

        RowLayout {
            id: fila

            anchors.centerIn: parent
            spacing: 12 * musica.escala

            Rectangle {
                implicitWidth: 64 * musica.escala
                implicitHeight: implicitWidth
                radius: 10 * musica.escala
                color: musica.colorAcento
                clip: true

                Image {
                    anchors.fill: parent
                    source: musica.hayMusica ? musica.reproductor.artUrl : ""
                    fillMode: Image.PreserveAspectCrop
                    asynchronous: true
                    visible: status === Image.Ready
                }

                Kirigami.Icon {
                    anchors.centerIn: parent
                    width: parent.width * 0.5
                    height: width
                    source: "media-default-album"
                    color: "white"
                    visible: !musica.hayMusica || !musica.reproductor.artUrl
                }
            }

            ColumnLayout {
                spacing: 2 * musica.escala
                Layout.maximumWidth: 260 * musica.escala

                Text {
                    Layout.fillWidth: true
                    text: musica.hayMusica ? musica.reproductor.track : i18n("Sin música")
                    color: musica.colorTexto
                    font.pixelSize: 17 * musica.escala
                    font.weight: Font.DemiBold
                    elide: Text.ElideRight
                }

                Text {
                    Layout.fillWidth: true
                    text: musica.hayMusica ? musica.reproductor.artist : i18n("Aparece cuando algo suena")
                    color: musica.colorTexto
                    opacity: 0.75
                    font.pixelSize: 14 * musica.escala
                    elide: Text.ElideRight
                }

                RowLayout {
                    spacing: 4 * musica.escala
                    enabled: musica.hayMusica && !musica.editando

                    Boton {
                        icono: "media-skip-backward"
                        texto: i18n("Anterior")
                        lado: 26 * musica.escala
                        colorIcono: musica.colorTexto
                        onPulsado: musica.reproductor.Previous()
                    }

                    Boton {
                        icono: musica.sonando ? "media-playback-pause" : "media-playback-start"
                        texto: musica.sonando ? i18n("Pausa") : i18n("Reproducir")
                        lado: 26 * musica.escala
                        colorIcono: musica.colorAcento
                        onPulsado: musica.reproductor.PlayPause()
                    }

                    Boton {
                        icono: "media-skip-forward"
                        texto: i18n("Siguiente")
                        lado: 26 * musica.escala
                        colorIcono: musica.colorTexto
                        onPulsado: musica.reproductor.Next()
                    }
                }
            }
        }
    }
}
