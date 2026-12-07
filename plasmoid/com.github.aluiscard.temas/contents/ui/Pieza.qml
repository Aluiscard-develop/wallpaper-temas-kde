// Envoltorio de un widget: posición en fracción del área libre y, en modo edición, arrastre +
// barra de herramientas (estilo, tamaño, color). Los cambios se guardan por fondo en el tema.
import QtQuick
import QtQuick.Layouts
import QtQuick.Controls as QQC2
import org.kde.kirigami as Kirigami

Item {
    id: pieza

    property string etiqueta
    property real fx: 0
    property real fy: 0
    property real escala: 1
    property string estilo: ""
    property var estilos: []
    property var colores: []
    property string colorElegido: ""
    property bool editando: false
    property bool personalizada: false
    property color colorAcento: Kirigami.Theme.highlightColor
    default property alias contenido: caja.data

    signal cambiada(real fx, real fy, string estilo, real escala, string color)

    width: caja.childrenRect.width
    height: caja.childrenRect.height
    x: fx * Math.max(parent.width - width, 0)
    y: fy * Math.max(parent.height - height, 0)

    function _guardar(nuevoEstilo, nuevaEscala, nuevoColor) {
        const libreX = Math.max(parent.width - width, 1);
        const libreY = Math.max(parent.height - height, 1);
        cambiada(Math.min(Math.max(x / libreX, 0), 1), Math.min(Math.max(y / libreY, 0), 1), nuevoEstilo, nuevaEscala, nuevoColor);
    }

    function _reenlazar() {
        x = Qt.binding(() => fx * Math.max(parent.width - width, 0));
        y = Qt.binding(() => fy * Math.max(parent.height - height, 0));
    }

    Item {
        id: caja
    }

    Rectangle {
        anchors.fill: parent
        anchors.margins: -10
        visible: pieza.editando
        radius: 14
        color: Qt.rgba(pieza.colorAcento.r, pieza.colorAcento.g, pieza.colorAcento.b, arrastre.active ? 0.18 : 0.08)
        border.width: 2
        border.color: pieza.colorAcento
        z: -1
    }

    HoverHandler {
        enabled: pieza.editando
        cursorShape: arrastre.active ? Qt.ClosedHandCursor : Qt.OpenHandCursor
    }

    DragHandler {
        id: arrastre

        enabled: pieza.editando
        target: pieza
        xAxis.minimum: 0
        xAxis.maximum: Math.max(pieza.parent.width - pieza.width, 0)
        yAxis.minimum: 0
        yAxis.maximum: Math.max(pieza.parent.height - pieza.height, 0)
        onActiveChanged: {
            if (!active) {
                pieza._guardar(pieza.estilo, pieza.escala, pieza.colorElegido);
                pieza._reenlazar();
            }
        }
    }

    // Barra de edición: debajo de la pieza, o encima si no cabe.
    Rectangle {
        id: barra

        visible: pieza.editando
        x: Math.min(0, pieza.parent.width - pieza.x - width)
        y: pieza.y + pieza.height + height + 24 > pieza.parent.height ? -height - 18 : pieza.height + 18
        implicitWidth: filaBarra.implicitWidth + 16
        implicitHeight: filaBarra.implicitHeight + 12
        radius: height / 2
        color: Qt.rgba(0.08, 0.08, 0.1, 0.88)
        border.color: Qt.rgba(1, 1, 1, 0.12)

        RowLayout {
            id: filaBarra

            anchors.centerIn: parent
            spacing: 4

            QQC2.Label {
                text: pieza.etiqueta + (pieza.personalizada ? "" : " · " + i18n("automático"))
                color: "white"
                font.weight: Font.DemiBold
                Layout.leftMargin: 6
                Layout.rightMargin: 4
            }

            Boton {
                visible: pieza.estilos.length > 1
                icono: "draw-text"
                texto: i18n("Cambiar estilo (%1)", pieza.estilo)
                colorIcono: "white"
                onPulsado: {
                    const i = pieza.estilos.indexOf(pieza.estilo);
                    pieza._guardar(pieza.estilos[(i + 1) % pieza.estilos.length], pieza.escala, pieza.colorElegido);
                }
            }

            Boton {
                icono: "zoom-out"
                texto: i18n("Más pequeño")
                colorIcono: "white"
                enabled: pieza.escala > 0.5
                onPulsado: pieza._guardar(pieza.estilo, Math.max(0.5, Math.round((pieza.escala - 0.1) * 10) / 10), pieza.colorElegido)
            }

            Boton {
                icono: "zoom-in"
                texto: i18n("Más grande")
                colorIcono: "white"
                enabled: pieza.escala < 3
                onPulsado: pieza._guardar(pieza.estilo, Math.min(3, Math.round((pieza.escala + 0.1) * 10) / 10), pieza.colorElegido)
            }

            Rectangle {
                implicitWidth: 1
                implicitHeight: 22
                color: Qt.rgba(1, 1, 1, 0.2)
                visible: pieza.colores.length > 0
            }

            Repeater {
                model: pieza.colores

                delegate: QQC2.AbstractButton {
                    id: muestra

                    required property string modelData

                    implicitWidth: 26
                    implicitHeight: 26
                    focusPolicy: Qt.StrongFocus
                    Accessible.name: modelData === "" ? i18n("Color automático") : i18n("Color %1", modelData)
                    QQC2.ToolTip.text: Accessible.name
                    QQC2.ToolTip.visible: hovered
                    hoverEnabled: true
                    onClicked: pieza._guardar(pieza.estilo, pieza.escala, modelData)

                    background: Rectangle {
                        radius: width / 2
                        color: modelData === "" ? "transparent" : modelData
                        border.width: pieza.colorElegido === modelData || muestra.visualFocus ? 3 : 1
                        border.color: pieza.colorElegido === modelData ? "white" : Qt.rgba(1, 1, 1, 0.5)

                        Kirigami.Icon {
                            anchors.centerIn: parent
                            width: 14
                            height: 14
                            visible: modelData === ""
                            source: "color-picker"
                            color: "white"
                            isMask: true
                        }
                    }
                }
            }
        }
    }
}
