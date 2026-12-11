// Plugin puente de Wallux (ADR 0003). No pinta escenas: las recibe ya pintadas de wallux-render
// por PipeWire. Vídeo y web los reproduce él mismo. Cada tipo va en su archivo y se carga aparte,
// así si falta un módulo de Qt (p. ej. QtWebEngine) solo falla ese tipo.
//
// Al cambiar de fondo: se congela lo que se ve (Transicion.qml), se carga el nuevo debajo y, cuando
// ya pinta (o pasados unos segundos), se destapa con la transición elegida en la configuración.
import QtQuick
import org.kde.plasma.plasmoid

WallpaperItem {
    id: raiz

    readonly property string pedida: raiz.configuration.WallpaperSource || ""
    // La que está cargada; va detrás de `pedida` mientras se congela la imagen de antes.
    property string mostrada: ""
    readonly property int corte: mostrada.lastIndexOf("+")
    readonly property string tipo: corte > 0 ? mostrada.slice(corte + 1).toLowerCase() : ""
    readonly property string archivo: corte > 0 ? mostrada.slice(0, corte) : ""
    property bool arrancado: false

    function cambiar() {
        if (pedida === mostrada)
            return;
        // Al arrancar Plasma, o con la transición apagada, el fondo aparece sin más.
        if (!arrancado || !transicion.congelar()) {
            mostrada = pedida;
            return;
        }
        // Un cuadro para que la foto salga con lo de antes; luego se cambia debajo.
        cambio.restart();
    }

    onPedidaChanged: cambiar()
    Component.onCompleted: {
        mostrada = pedida;
        arrancado = true;
    }

    Timer {
        id: cambio
        interval: 50
        onTriggered: {
            espera.restart();
            raiz.mostrada = raiz.pedida;
            // Fondo vacío o de un tipo que no se conoce: no hay nada que esperar.
            if (!cargador.item) {
                espera.stop();
                transicion.empezar();
            }
        }
    }

    // Si el fondo nuevo no avisa de que ya pinta, se destapa igual (mejor tarde que congelado).
    Timer {
        id: espera
        interval: 4000
        onTriggered: transicion.empezar()
    }

    Rectangle {
        anchors.fill: parent
        color: "black"
    }

    Loader {
        id: cargador
        anchors.fill: parent
        source: raiz.tipo === "scene" ? "Escena.qml"
              : raiz.tipo === "video" ? "Video.qml"
              : raiz.tipo === "web" ? "Web.qml" : ""
        onLoaded: {
            item.archivo = Qt.binding(() => raiz.archivo);
            item.configuracion = Qt.binding(() => raiz.configuration);
        }
        onStatusChanged: if (status === Loader.Error)
            console.warn("wallux: no se pudo cargar", source, "(¿falta un módulo de Qt?)")
    }

    Connections {
        target: cargador.item
        ignoreUnknownSignals: true
        function onListo() {
            if (espera.running) {
                espera.stop();
                transicion.empezar();
            }
        }
    }

    Transicion {
        id: transicion
        anchors.fill: parent
        fuente: cargador
        efecto: raiz.configuration.Transicion || "azar"
        duracion: raiz.configuration.DuracionTransicion === undefined
            ? 1100 : raiz.configuration.DuracionTransicion
    }
}
