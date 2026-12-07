// Conexión con el demonio (ws://127.0.0.1:<puerto>). Reintenta sola si el servicio no está.
import QtQuick
import QtWebSockets

Item {
    id: conexion

    property int puerto: 47821
    readonly property bool conectada: socket.status === WebSocket.Open
    property var estado: ({ "tipo": "inactivo" })
    property string error: ""
    property bool ocupada: false

    property int _siguienteId: 0
    property var _pendientes: ({})

    signal pedidoUi(string abrir)

    function pedir(accion, extra, alResponder) {
        if (!conectada) {
            error = i18n("El servicio no está en marcha");
            return;
        }
        _siguienteId += 1;
        const mensaje = Object.assign({ "id": _siguienteId, "accion": accion }, extra || {});
        if (alResponder)
            _pendientes[_siguienteId] = alResponder;
        ocupada = true;
        socket.sendTextMessage(JSON.stringify(mensaje));
    }

    function _recibir(texto) {
        let m;
        try {
            m = JSON.parse(texto);
        } catch (e) {
            return;
        }
        if (m.tipo === "respuesta") {
            ocupada = false;
            const alResponder = _pendientes[m.id];
            delete _pendientes[m.id];
            error = m.ok ? "" : String(m.error);
            if (m.ok && alResponder)
                alResponder(m.datos);
            if (m.ok && m.datos && (m.datos.tipo === "fondo" || m.datos.tipo === "inactivo"))
                estado = m.datos;
        } else if (m.tipo === "fondo" || m.tipo === "inactivo") {
            estado = m;
        } else if (m.tipo === "ui") {
            pedidoUi(m.abrir);
        }
    }

    WebSocket {
        id: socket

        url: "ws://127.0.0.1:" + conexion.puerto
        active: true
        onTextMessageReceived: texto => conexion._recibir(texto)
        onStatusChanged: {
            if (status === WebSocket.Error || status === WebSocket.Closed) {
                conexion.ocupada = false;
                active = false;
                reintento.start();
            }
        }
    }

    Timer {
        id: reintento

        interval: 3000
        onTriggered: socket.active = true
    }
}
