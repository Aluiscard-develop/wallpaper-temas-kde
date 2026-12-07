// Botón de icono con zona de clic cómoda, foco por teclado y nombre accesible.
import QtQuick
import QtQuick.Controls as QQC2
import org.kde.kirigami as Kirigami

QQC2.AbstractButton {
    id: boton

    property string icono
    property string texto
    property real lado: Kirigami.Units.iconSizes.smallMedium
    property color colorIcono: Kirigami.Theme.textColor
    property color colorFondoActivo: Qt.rgba(1, 1, 1, 0.16)
    signal pulsado

    implicitWidth: Math.max(lado + 12, 32)
    implicitHeight: implicitWidth
    focusPolicy: Qt.StrongFocus
    hoverEnabled: true
    Accessible.name: texto
    QQC2.ToolTip.text: texto
    QQC2.ToolTip.visible: hovered && texto !== ""
    QQC2.ToolTip.delay: Kirigami.Units.toolTipDelay
    onClicked: pulsado()

    background: Rectangle {
        radius: width / 2
        color: boton.down ? Qt.darker(boton.colorFondoActivo, 1.4) : boton.colorFondoActivo
        opacity: boton.hovered || boton.visualFocus || boton.down ? 1 : 0
        border.width: boton.visualFocus ? 2 : 0
        border.color: boton.colorIcono

        Behavior on opacity {
            NumberAnimation {
                duration: Kirigami.Units.shortDuration
            }
        }
    }

    contentItem: Kirigami.Icon {
        source: boton.icono
        implicitWidth: boton.lado
        implicitHeight: boton.lado
        color: boton.colorIcono
        isMask: true
    }
}
