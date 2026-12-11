// Plugin puente de Wallux (ADR 0003). No pinta escenas: las recibe ya pintadas de wallux-render
// por PipeWire. Vídeo y web los reproduce él mismo. Cada tipo va en su archivo y se carga aparte,
// así si falta un módulo de Qt (p. ej. QtWebEngine) solo falla ese tipo.
//
// Al cambiar de fondo: se congela lo que se ve (Transicion.qml), se carga el nuevo debajo y, cuando
// ya pinta (o pasados unos segundos), se destapa con la transición elegida en la configuración.
//
// Pausa («Pausado», wallux pausar): se saca una foto de lo que se ve, se deja encima y el fondo de
// debajo se para (ni pinta ni suena). Con una ventana a pantalla completa en esta pantalla también
// se para, sin foto: no se ve. Mientras está en pausa no se cambia de fondo; al seguir, sí.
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
        if (pedida === mostrada || pausado)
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

    readonly property bool pausado: raiz.configuration.Pausado === true
    // Ya hay foto encima: el fondo puede pararse.
    property bool detenido: false
    readonly property bool tapado: vigia.status === Loader.Ready && vigia.item.tapado
    readonly property bool quieto: detenido || tapado

    onPausadoChanged: {
        if (pausado) {
            quieta.sourceItem = caja;
            quieta.scheduleUpdate();
            quieta.visible = true;
            seguir.stop();
            parar.restart();
        } else {
            parar.stop();
            detenido = false;
            seguir.restart();
            cambiar();
        }
    }

    // Un cuadro para que la foto salga antes de pararlo.
    Timer {
        id: parar
        interval: 100
        onTriggered: raiz.detenido = true
    }

    // Al seguir, la foto se quita cuando el fondo ya vuelve a pintar.
    Timer {
        id: seguir
        interval: 400
        onTriggered: {
            quieta.visible = false;
            quieta.sourceItem = null;
        }
    }

    Loader {
        id: vigia
        source: "Tapado.qml"
        onStatusChanged: if (status === Loader.Error)
            console.warn("wallux: sin pausa a pantalla completa (falta org.kde.taskmanager)")
    }

    // Extendido por todas las pantallas («SpanScreens»): vídeo y web ocupan el rectángulo que las
    // abarca a todas y aquí se ve solo el trozo de esta. Las escenas las reparte wallux-render.
    readonly property bool extendido: raiz.configuration.SpanScreens === true
        && (tipo === "video" || tipo === "web") && Qt.application.screens.length > 1
    readonly property rect conjunto: {
        if (!extendido)
            return Qt.rect(0, 0, width, height);
        let x0 = Infinity, y0 = Infinity, x1 = -Infinity, y1 = -Infinity;
        for (const p of Qt.application.screens) {
            x0 = Math.min(x0, p.virtualX);
            y0 = Math.min(y0, p.virtualY);
            x1 = Math.max(x1, p.virtualX + p.width);
            y1 = Math.max(y1, p.virtualY + p.height);
        }
        return Qt.rect(x0 - Screen.virtualX, y0 - Screen.virtualY, x1 - x0, y1 - y0);
    }

    Item {
        id: caja
        anchors.fill: parent
        clip: raiz.extendido

        Loader {
            id: cargador
            x: raiz.conjunto.x
            y: raiz.conjunto.y
            width: raiz.conjunto.width
            height: raiz.conjunto.height
            source: raiz.tipo === "scene" ? "Escena.qml"
                  : raiz.tipo === "video" ? "Video.qml"
                  : raiz.tipo === "web" ? "Web.qml" : ""
            onLoaded: {
                item.archivo = Qt.binding(() => raiz.archivo);
                item.configuracion = Qt.binding(() => raiz.configuration);
                item.quieto = Qt.binding(() => raiz.quieto);
            }
            onStatusChanged: if (status === Loader.Error)
                console.warn("wallux: no se pudo cargar", source, "(¿falta un módulo de Qt?)")
        }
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

    ShaderEffectSource {
        id: quieta
        anchors.fill: parent
        live: false
        visible: false
    }

    Transicion {
        id: transicion
        anchors.fill: parent
        fuente: caja
        efecto: raiz.configuration.Transicion || "azar"
        duracion: raiz.configuration.DuracionTransicion === undefined
            ? 1100 : raiz.configuration.DuracionTransicion
    }
}
