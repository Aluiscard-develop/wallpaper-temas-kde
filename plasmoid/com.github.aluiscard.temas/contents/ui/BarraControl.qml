// Barra flotante: qué tema y fondo hay, anterior/siguiente, editar y elegir tema.
import QtQuick
import QtQuick.Layouts
import QtQuick.Controls as QQC2
import org.kde.kirigami as Kirigami

Rectangle {
    id: barra

    property var conexion
    property bool editando: false
    property color colorAcento: Kirigami.Theme.highlightColor
    readonly property var estado: conexion ? conexion.estado : null
    readonly property bool activo: estado !== null && estado.tipo === "fondo"

    signal editar
    signal abrirTemas

    implicitWidth: fila.implicitWidth + 20
    implicitHeight: fila.implicitHeight + 12
    radius: height / 2
    color: Qt.rgba(0.07, 0.07, 0.09, 0.82)
    border.width: 1
    border.color: Qt.rgba(colorAcento.r, colorAcento.g, colorAcento.b, 0.6)

    RowLayout {
        id: fila

        anchors.centerIn: parent
        spacing: 6

        Rectangle {
            implicitWidth: 10
            implicitHeight: 10
            radius: 5
            Layout.leftMargin: 6
            color: !barra.conexion.conectada ? "#e5484d" : barra.activo ? barra.colorAcento : "#8b8d98"
            Accessible.name: barra.conexion.conectada ? i18n("Conectado") : i18n("Sin conexión")
        }

        ColumnLayout {
            spacing: 0
            Layout.preferredWidth: Math.min(320, Math.max(titulo.implicitWidth, detalle.implicitWidth))
            Layout.rightMargin: 4

            QQC2.Label {
                id: titulo

                Layout.fillWidth: true
                color: "white"
                font.weight: Font.DemiBold
                elide: Text.ElideRight
                text: !barra.conexion.conectada ? i18n("Servicio detenido") : barra.activo ? barra.estado.tema : i18n("Ningún tema activo")
            }

            QQC2.Label {
                id: detalle

                Layout.fillWidth: true
                color: Qt.rgba(1, 1, 1, 0.7)
                font.pointSize: Kirigami.Theme.smallFont.pointSize
                elide: Text.ElideRight
                text: {
                    if (barra.conexion.error !== "")
                        return barra.conexion.error;
                    if (!barra.conexion.conectada)
                        return "systemctl --user start wallpaper-temas";
                    if (!barra.activo)
                        return i18n("Pulsa ▦ para elegir uno");
                    return i18n("%1/%2 · %3", barra.estado.posicion, barra.estado.total, barra.estado.fondo.titulo);
                }
            }
        }

        Boton {
            icono: "media-skip-backward"
            texto: i18n("Fondo anterior")
            colorIcono: "white"
            visible: barra.activo
            enabled: !barra.conexion.ocupada
            onPulsado: barra.conexion.pedir("anterior")
        }

        Boton {
            icono: "media-skip-forward"
            texto: i18n("Fondo siguiente")
            colorIcono: "white"
            visible: barra.activo
            enabled: !barra.conexion.ocupada
            onPulsado: barra.conexion.pedir("siguiente")
        }

        Boton {
            icono: barra.editando ? "dialog-ok-apply" : "edit-move"
            texto: barra.editando ? i18n("Terminar de colocar") : i18n("Colocar widgets en este fondo")
            colorIcono: barra.editando ? barra.colorAcento : "white"
            visible: barra.activo
            onPulsado: barra.editar()
        }

        Boton {
            icono: "view-grid"
            texto: i18n("Elegir tema")
            colorIcono: "white"
            enabled: barra.conexion.conectada
            onPulsado: barra.abrirTemas()
        }
    }
}
