// Escena de Wallpaper Engine pintada por wallux-render (Vulkan) y recibida por PipeWire.
// wallux-render escribe en NodeId el nodo de esta pantalla; si aún no hay, queda en negro.
import QtQuick
import org.kde.pipewire as PipeWire

Item {
    property string archivo
    property var configuracion

    PipeWire.PipeWireSourceItem {
        anchors.fill: parent
        nodeId: configuracion ? configuracion.NodeId : 0
        visible: nodeId > 0
    }
}
