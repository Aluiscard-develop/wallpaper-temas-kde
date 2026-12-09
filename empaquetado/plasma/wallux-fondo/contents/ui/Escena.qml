// Escena de Wallpaper Engine pintada por wallux-render (Vulkan) y recibida por PipeWire.
// wallux-render escribe en NodeId el nodo de esta pantalla; si aún no hay, queda en negro.
// Con una ventana a pantalla completa encima se deja de recibir y wallux-render deja de pintar.
import QtQuick
import org.kde.pipewire as PipeWire

Item {
    property string archivo
    property var configuracion

    readonly property bool tapado: vigia.status === Loader.Ready && vigia.item.tapado

    Loader {
        id: vigia
        source: "Tapado.qml"
        onStatusChanged: if (status === Loader.Error)
            console.warn("wallux: sin pausa a pantalla completa (falta org.kde.taskmanager)")
    }

    PipeWire.PipeWireSourceItem {
        anchors.fill: parent
        // Al quitar el nodo se corta el flujo; la última imagen queda tapada por la ventana.
        nodeId: configuracion && !parent.tapado ? configuracion.NodeId : 0
        visible: nodeId > 0
    }
}
