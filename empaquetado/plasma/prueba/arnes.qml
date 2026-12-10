// Ventana de prueba de Transicion.qml fuera de Plasma (la usa probar-transiciones.py).
import QtQuick
import "../wallux-fondo/contents/ui" as W

Window {
    id: v
    width: 960
    height: 540
    visible: true
    color: "black"
    property string efecto: "fundido"
    property url desde
    property url hacia

    Item {
        id: cargador
        anchors.fill: parent
        Image {
            id: imagen
            anchors.fill: parent
            source: v.desde
            fillMode: Image.PreserveAspectCrop
        }
    }

    W.Transicion {
        id: transicion
        anchors.fill: parent
        fuente: cargador
        efecto: v.efecto
        duracion: 2400
    }

    function reiniciar() {
        imagen.source = v.desde;
    }

    function iniciar() {
        transicion.congelar();
        cambio.start();
    }

    Timer {
        id: cambio
        interval: 100
        onTriggered: {
            imagen.source = v.hacia;
            transicion.empezar();
        }
    }
}
