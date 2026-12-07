// Reloj con cuatro estilos. El color principal llega del tema (acento o el elegido en edición).
import QtQuick
import QtQuick.Layouts
import org.kde.kirigami as Kirigami

Item {
    id: reloj

    property string estilo: "clasico"
    property real escala: 1
    property color colorTexto: "white"
    property color colorAcento: Kirigami.Theme.highlightColor
    property color colorSecundario: colorAcento
    property bool sombra: true
    property date ahora: new Date()

    implicitWidth: contenido.implicitWidth
    implicitHeight: contenido.implicitHeight

    Timer {
        interval: 1000
        running: true
        repeat: true
        triggeredOnStart: true
        onTriggered: reloj.ahora = new Date()
    }

    function capitalizar(texto) {
        return texto.charAt(0).toUpperCase() + texto.slice(1);
    }

    component Texto: Text {
        color: reloj.colorTexto
        style: reloj.sombra ? Text.Raised : Text.Normal
        styleColor: Qt.rgba(0, 0, 0, 0.45)
        renderType: Text.QtRendering
    }

    Loader {
        id: contenido

        sourceComponent: {
            switch (reloj.estilo) {
            case "poster":
                return poster;
            case "tech":
                return tech;
            case "minimo":
                return minimo;
            default:
                return clasico;
            }
        }
    }

    Component {
        id: clasico

        ColumnLayout {
            spacing: 0

            Texto {
                text: Qt.formatTime(reloj.ahora, "HH:mm")
                font.pixelSize: 84 * reloj.escala
                font.weight: Font.Light
            }

            Texto {
                text: reloj.capitalizar(Qt.locale().toString(reloj.ahora, "dddd, d 'de' MMMM"))
                font.pixelSize: 22 * reloj.escala
                opacity: 0.9
            }
        }
    }

    Component {
        id: poster

        ColumnLayout {
            spacing: -24 * reloj.escala

            Texto {
                text: Qt.formatTime(reloj.ahora, "HH")
                color: reloj.colorAcento
                font.pixelSize: 150 * reloj.escala
                font.weight: Font.Black
            }

            Texto {
                text: Qt.formatTime(reloj.ahora, "mm")
                font.pixelSize: 150 * reloj.escala
                font.weight: Font.Black
            }

            Texto {
                Layout.topMargin: 28 * reloj.escala
                text: Qt.locale().toString(reloj.ahora, "dddd").toUpperCase()
                color: reloj.colorAcento
                font.pixelSize: 20 * reloj.escala
                font.letterSpacing: 8 * reloj.escala
                font.weight: Font.Bold
            }
        }
    }

    Component {
        id: tech

        ColumnLayout {
            spacing: 6 * reloj.escala

            RowLayout {
                spacing: 10 * reloj.escala

                Rectangle {
                    Layout.fillHeight: true
                    implicitWidth: 6 * reloj.escala
                    radius: width / 2
                    color: reloj.colorAcento
                }

                Texto {
                    text: Qt.formatTime(reloj.ahora, "HH:mm:ss")
                    font.family: "monospace"
                    font.pixelSize: 60 * reloj.escala
                    font.weight: Font.DemiBold
                }
            }

            Texto {
                text: "// " + Qt.formatDate(reloj.ahora, "yyyy-MM-dd") + "  " + Qt.locale().toString(reloj.ahora, "ddd").toUpperCase()
                font.family: "monospace"
                font.pixelSize: 18 * reloj.escala
                color: reloj.colorSecundario
            }
        }
    }

    Component {
        id: minimo

        Texto {
            text: Qt.formatTime(reloj.ahora, "HH:mm")
            font.pixelSize: 36 * reloj.escala
            font.weight: Font.Medium
        }
    }
}
