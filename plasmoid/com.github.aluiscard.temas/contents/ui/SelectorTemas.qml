// Panel para elegir tema (tarjetas con miniaturas de la playlist) o saltar a un fondo concreto.
import QtQuick
import QtQuick.Layouts
import QtQuick.Controls as QQC2
import org.kde.kirigami as Kirigami

Rectangle {
    id: panel

    property var conexion
    property color colorAcento: Kirigami.Theme.highlightColor
    property color colorTextoAcento: "white"
    property string pestana: "temas"
    property var temas: []
    property var fondos: []
    readonly property bool activo: conexion.estado.tipo === "fondo"

    signal cerrar

    function recargar() {
        conexion.pedir("temas", {}, datos => panel.temas = datos.temas);
        if (activo)
            conexion.pedir("fondos", {}, datos => panel.fondos = datos.fondos);
        else
            pestana = "temas";
    }

    color: Qt.rgba(0.06, 0.06, 0.08, 0.97)
    radius: 22
    border.width: 1
    border.color: Qt.rgba(colorAcento.r, colorAcento.g, colorAcento.b, 0.5)
    focus: visible
    onVisibleChanged: if (visible) {
        recargar();
        forceActiveFocus();
    }
    Keys.onEscapePressed: cerrar()

    // Que los clics no atraviesen el panel hacia el escritorio.
    MouseArea {
        anchors.fill: parent
        acceptedButtons: Qt.AllButtons
    }

    ColumnLayout {
        anchors.fill: parent
        anchors.margins: 20
        spacing: 14

        RowLayout {
            Layout.fillWidth: true
            spacing: 8

            Kirigami.Heading {
                text: i18n("Temas de Wallpaper Engine")
                color: "white"
                level: 2
                elide: Text.ElideRight
                Layout.fillWidth: true
                Layout.minimumWidth: 0
            }

            Boton {
                icono: "window-close"
                texto: i18n("Cerrar (Esc)")
                colorIcono: "white"
                onPulsado: panel.cerrar()
            }
        }

        RowLayout {
            spacing: 6

            QQC2.ButtonGroup {
                id: grupo
            }

            Repeater {
                model: [
                    { "clave": "temas", "texto": i18n("Temas"), "icono": "view-grid" },
                    { "clave": "fondos", "texto": i18n("Fondos de la playlist"), "icono": "preferences-desktop-wallpaper" }
                ]

                delegate: QQC2.Button {
                    required property var modelData

                    text: modelData.texto
                    icon.name: modelData.icono
                    checkable: true
                    checked: panel.pestana === modelData.clave
                    enabled: modelData.clave === "temas" || panel.activo
                    QQC2.ButtonGroup.group: grupo
                    onClicked: panel.pestana = modelData.clave
                }
            }
        }

        QQC2.Label {
            visible: panel.conexion.error !== ""
            text: panel.conexion.error
            color: "#ff8a8a"
            wrapMode: Text.Wrap
            Layout.fillWidth: true
        }

        QQC2.Label {
            visible: panel.pestana === "temas" && panel.temas.length === 0
            text: i18n("Aún no hay temas. Crea uno desde una terminal:\ntemas nuevo --playlist \"<nombre de tu playlist>\"")
            color: Qt.rgba(1, 1, 1, 0.8)
            wrapMode: Text.Wrap
            Layout.fillWidth: true
        }

        GridView {
            id: rejillaTemas

            visible: panel.pestana === "temas"
            Layout.fillWidth: true
            Layout.fillHeight: true
            clip: true
            cellWidth: (width - 14) / Math.max(1, Math.floor((width - 14) / 240))
            cellHeight: 238
            model: panel.temas
            keyNavigationEnabled: true
            QQC2.ScrollBar.vertical: QQC2.ScrollBar {}

            delegate: QQC2.AbstractButton {
                id: tarjeta

                required property var modelData

                width: rejillaTemas.cellWidth - 14
                height: rejillaTemas.cellHeight - 14
                padding: 10
                hoverEnabled: true
                focusPolicy: Qt.StrongFocus
                enabled: !panel.conexion.ocupada && modelData.fondos > 0
                Accessible.name: i18n("Activar tema %1", modelData.nombre)
                onClicked: panel.conexion.pedir("activar", { "tema": modelData.archivo }, () => panel.cerrar())

                background: Rectangle {
                    radius: 16
                    color: tarjeta.hovered ? Qt.rgba(1, 1, 1, 0.1) : Qt.rgba(1, 1, 1, 0.05)
                    border.width: tarjeta.modelData.activo || tarjeta.visualFocus ? 2 : 1
                    border.color: tarjeta.modelData.activo || tarjeta.visualFocus ? panel.colorAcento : Qt.rgba(1, 1, 1, 0.12)
                }

                contentItem: ColumnLayout {
                    spacing: 8

                    GridLayout {
                        columns: 2
                        rowSpacing: 3
                        columnSpacing: 3
                        Layout.fillWidth: true
                        Layout.preferredHeight: 128

                        Repeater {
                            model: 4

                            delegate: Rectangle {
                                required property int index

                                Layout.fillWidth: true
                                Layout.fillHeight: true
                                radius: 8
                                color: Qt.rgba(1, 1, 1, 0.06)
                                clip: true

                                Image {
                                    anchors.fill: parent
                                    source: index < tarjeta.modelData.previas.length ? "file://" + tarjeta.modelData.previas[index] : ""
                                    fillMode: Image.PreserveAspectCrop
                                    asynchronous: true
                                    sourceSize.width: 220
                                }
                            }
                        }
                    }

                    RowLayout {
                        Layout.fillWidth: true

                        ColumnLayout {
                            spacing: 0
                            Layout.fillWidth: true

                            QQC2.Label {
                                text: tarjeta.modelData.nombre
                                color: "white"
                                font.weight: Font.DemiBold
                                elide: Text.ElideRight
                                Layout.fillWidth: true
                            }

                            QQC2.Label {
                                text: tarjeta.modelData.fondos > 0 ? i18np("%2 · 1 fondo", "%2 · %1 fondos", tarjeta.modelData.fondos, tarjeta.modelData.playlist) : i18n("La playlist «%1» no existe o está vacía", tarjeta.modelData.playlist)
                                color: Qt.rgba(1, 1, 1, 0.65)
                                font.pointSize: Kirigami.Theme.smallFont.pointSize
                                elide: Text.ElideRight
                                Layout.fillWidth: true
                            }

                            RowLayout {
                                spacing: 6
                                Layout.topMargin: 4

                                Rectangle {
                                    visible: tarjeta.modelData.acento_fijo !== null
                                    implicitWidth: 12
                                    implicitHeight: 12
                                    radius: 6
                                    color: tarjeta.modelData.acento_fijo || "transparent"
                                }

                                QQC2.Label {
                                    text: {
                                        const m = tarjeta.modelData;
                                        const partes = [];
                                        partes.push(m.variante === "claro" ? i18n("Claro") : m.variante === "segun_fondo" ? i18n("Claro u oscuro según el fondo") : i18n("Oscuro"));
                                        if (m.acento_fijo)
                                            partes.push(i18n("acento fijo"));
                                        if (m.intervalo_min)
                                            partes.push(i18n("cada %1 min", m.intervalo_min));
                                        if (m.reloj)
                                            partes.push(i18n("reloj %1", m.reloj));
                                        if (m.vtuber)
                                            partes.push("VTuber");
                                        return partes.join(" · ");
                                    }
                                    color: Qt.rgba(1, 1, 1, 0.55)
                                    font.pointSize: Kirigami.Theme.smallFont.pointSize
                                    elide: Text.ElideRight
                                    Layout.maximumWidth: rejillaTemas.cellWidth - 60
                                }
                            }
                        }

                        Rectangle {
                            visible: tarjeta.modelData.activo
                            radius: height / 2
                            color: panel.colorAcento
                            implicitWidth: etiquetaActivo.implicitWidth + 14
                            implicitHeight: etiquetaActivo.implicitHeight + 6

                            QQC2.Label {
                                id: etiquetaActivo

                                anchors.centerIn: parent
                                text: i18n("Activo")
                                color: panel.colorTextoAcento
                                font.pointSize: Kirigami.Theme.smallFont.pointSize
                                font.weight: Font.Bold
                            }
                        }
                    }
                }
            }
        }

        GridView {
            id: rejillaFondos

            visible: panel.pestana === "fondos"
            Layout.fillWidth: true
            Layout.fillHeight: true
            clip: true
            cellWidth: (width - 14) / Math.max(1, Math.floor((width - 14) / 180))
            cellHeight: 132
            model: panel.fondos
            QQC2.ScrollBar.vertical: QQC2.ScrollBar {}

            delegate: QQC2.AbstractButton {
                id: miniatura

                required property var modelData

                width: rejillaFondos.cellWidth - 10
                height: rejillaFondos.cellHeight - 10
                hoverEnabled: true
                focusPolicy: Qt.StrongFocus
                enabled: !panel.conexion.ocupada
                Accessible.name: i18n("Poner %1", modelData.titulo)
                QQC2.ToolTip.text: modelData.titulo
                QQC2.ToolTip.visible: hovered
                onClicked: panel.conexion.pedir("ir_a", { "fondo": modelData.id }, () => panel.recargar())

                background: Rectangle {
                    radius: 12
                    color: Qt.rgba(1, 1, 1, 0.06)
                    border.width: miniatura.modelData.actual || miniatura.visualFocus || miniatura.hovered ? 2 : 0
                    border.color: miniatura.modelData.actual ? panel.colorAcento : Qt.rgba(1, 1, 1, 0.5)
                    clip: true

                    Image {
                        anchors.fill: parent
                        anchors.margins: 2
                        source: miniatura.modelData.vista_previa ? "file://" + miniatura.modelData.vista_previa : ""
                        fillMode: Image.PreserveAspectCrop
                        asynchronous: true
                        sourceSize.width: 200
                    }

                    Rectangle {
                        anchors.left: parent.left
                        anchors.right: parent.right
                        anchors.bottom: parent.bottom
                        anchors.margins: 2
                        height: 26
                        color: Qt.rgba(0, 0, 0, 0.6)

                        QQC2.Label {
                            anchors.fill: parent
                            anchors.leftMargin: 8
                            anchors.rightMargin: 8
                            verticalAlignment: Text.AlignVCenter
                            text: miniatura.modelData.titulo
                            color: "white"
                            elide: Text.ElideRight
                            font.pointSize: Kirigami.Theme.smallFont.pointSize
                        }
                    }
                }
            }
        }

        RowLayout {
            Layout.fillWidth: true

            QQC2.Label {
                text: i18n("Esc para cerrar · «Colocar widgets» en la barra para moverlos en cada fondo")
                color: Qt.rgba(1, 1, 1, 0.5)
                font.pointSize: Kirigami.Theme.smallFont.pointSize
                elide: Text.ElideRight
                Layout.fillWidth: true
            }

            QQC2.Button {
                visible: panel.activo
                text: i18n("Desactivar tema")
                icon.name: "edit-undo"
                enabled: !panel.conexion.ocupada
                onClicked: panel.conexion.pedir("desactivar", {}, () => panel.cerrar())
            }
        }
    }
}
