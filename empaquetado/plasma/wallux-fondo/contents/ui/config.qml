import QtQuick
import QtQuick.Controls as QQC2
import org.kde.kirigami as Kirigami

Kirigami.FormLayout {
    id: raiz
    twinFormLayouts: parentLayout
    property alias formLayout: raiz

    QQC2.Label {
        Kirigami.FormData.label: "Wallux:"
        text: "Elige el fondo desde la ventana de Wallux o con «wallux poner»."
        wrapMode: Text.WordWrap
    }
}
