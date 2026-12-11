// Fondo web. Deja que la página cargue sus propios archivos locales (scripts, estilos), que es lo
// que el plugin de Wallpaper Engine no permite y deja los fondos web en blanco.
//
// Ratón: la capa de iconos del escritorio tapa al fondo, así que la página no recibe nada por sí
// sola. `capa` se pone encima de todo, mira el ratón sin quedárselo (los iconos, los widgets y el
// menú siguen igual) y se lo cuenta a la página, donde raton.js lo convierte en eventos.
//
// Audio y música: wallpaper.js da a la página las funciones de Wallpaper Engine para oír el sonido
// del equipo (lo manda wallux-render) y saber qué suena (Musica.qml, de MPRIS).
import QtQuick
import QtQuick.Window
import QtCore
import QtWebEngine

Item {
    id: raiz
    property string archivo
    property var configuracion
    // En pausa o tapado por una ventana a pantalla completa: la página se congela (sin JavaScript,
    // sin pintar, sin sonido). Chromium no congela una página visible: se oculta antes.
    property bool quieto: false
    onQuietoChanged: {
        pagina.runJavaScript("window.__walluxPausa&&__walluxPausa(" + quieto + ")");
        if (quieto) {
            pagina.visible = false;
            pagina.lifecycleState = WebEngineView.LifecycleState.Frozen;
        } else {
            pagina.lifecycleState = WebEngineView.LifecycleState.Active;
            pagina.visible = true;
        }
    }

    // La página nueva ya cargó (para la transición de main.qml).
    signal listo()

    // Tras cargar, la página suele pintar su primer cuadro con un poco de retraso.
    Timer {
        id: avisar
        interval: 300
        onTriggered: raiz.listo()
    }

    WebEngineView {
        id: pagina
        anchors.fill: parent
        url: raiz.archivo
        backgroundColor: "black"
        audioMuted: raiz.configuracion ? raiz.configuracion.MuteAudio : true
        settings.localContentCanAccessFileUrls: true
        settings.localContentCanAccessRemoteUrls: true
        settings.playbackRequiresUserGesture: false
        settings.showScrollBars: false
        userScripts.collection: [{
            name: "wallux-carpeta",
            sourceCode: "window.__walluxRuntime=" + JSON.stringify(
                String(StandardPaths.writableLocation(StandardPaths.RuntimeLocation))) + ";"
                + "window.__walluxPropiedades=" + JSON.stringify(
                String(StandardPaths.writableLocation(StandardPaths.ConfigLocation))
                + "/wallux/propiedades") + ";",
            injectionPoint: WebEngineScript.DocumentCreation,
            worldId: WebEngineScript.MainWorld
        }, {
            name: "wallux-wallpaper",
            sourceUrl: Qt.resolvedUrl("wallpaper.js"),
            injectionPoint: WebEngineScript.DocumentCreation,
            worldId: WebEngineScript.MainWorld
        }, {
            name: "wallux-raton",
            sourceUrl: Qt.resolvedUrl("raton.js"),
            injectionPoint: WebEngineScript.DocumentCreation,
            worldId: WebEngineScript.MainWorld
        }]
        onLoadingChanged: function (carga) {
            if (carga.status !== WebEngineView.LoadStartedStatus)
                avisar.restart();
            if (carga.status === WebEngineView.LoadSucceededStatus) {
                pagina.runJavaScript("window.__walluxGeneral&&__walluxGeneral({fps:"
                    + (raiz.configuracion ? raiz.configuracion.Fps : 30) + "})");
                raiz.avisarOrigen();
                if (musica.item)
                    musica.item.todo();
            }
        }
        // Un clic en un enlace no puede llevarse el fondo a otra página.
        onNavigationRequested: function (peticion) {
            if (peticion.isMainFrame
                    && peticion.navigationType === WebEngineNavigationRequest.LinkClickedNavigation)
                peticion.reject();
        }
    }

    function medio(tipo, datos) {
        pagina.runJavaScript("window.__walluxMedio&&__walluxMedio(" + JSON.stringify(tipo) + ","
                             + JSON.stringify(datos) + ")");
    }

    Loader {
        id: musica
        source: "Musica.qml"
        onStatusChanged: if (status === Loader.Error)
            console.warn("wallux: los fondos web no sabrán qué música suena (falta el módulo MPRIS de Plasma)")
    }

    Connections {
        target: musica.item
        function onAviso(tipo, datos) { raiz.medio(tipo, datos); }
    }

    // Esquina de la página en el escritorio (píxeles lógicos), para seguir al ratón tras las
    // ventanas (wallpaper.js).
    function avisarOrigen() {
        const p = pagina.mapToItem(null, 0, 0);
        pagina.runJavaScript("window.__walluxOrigen&&__walluxOrigen(" + (Screen.virtualX + p.x) + ","
                             + (Screen.virtualY + p.y) + ")");
    }
    onXChanged: avisarOrigen()
    onYChanged: avisarOrigen()

    function contar(tipo, escena, dx, dy) {
        const p = pagina.mapFromItem(null, escena.x, escena.y);
        pagina.runJavaScript("window.__walluxCapa=Date.now();window.__walluxRaton&&__walluxRaton('" + tipo + "'," + p.x + ","
                             + p.y + "," + (dx || 0) + "," + (dy || 0) + ")");
    }

    // ¿Hay un icono o un widget del escritorio en ese punto? Entonces el clic es suyo.
    function ocupado(item, escena) {
        for (const hijo of item.children) {
            if (hijo === capa || !hijo.visible)
                continue;
            if (hijo.hoveredItem && hijo.hoveredItem.blank !== true)
                return true;
            const dentro = hijo.contains(hijo.mapFromItem(null, escena.x, escena.y));
            if (dentro && /^(Basic)?AppletContainer|^ItemContainer|^ConfigOverlay/.test(String(hijo)))
                return true;
            if ((dentro || !hijo.clip) && ocupado(hijo, escena))
                return true;
        }
        return false;
    }

    Item {
        id: capa
        parent: raiz.Window.window ? raiz.Window.window.contentItem : raiz
        anchors.fill: parent
        visible: raiz.visible && !raiz.quieto
        z: 100000

        property point ultimo
        property bool apretado: false

        function mover(escena) {
            ultimo = escena;
            // Un ratón puede dar 1000 avisos por segundo: a la página le basta con 60.
            if (!freno.running)
                freno.start();
        }

        Timer {
            id: freno
            interval: 16
            onTriggered: if (encima.hovered || capa.apretado)
                raiz.contar("mover", capa.ultimo)
        }

        HoverHandler {
            id: encima
            // En la raíz y no en la capa: encima de los iconos les taparía el paso del ratón.
            parent: capa.parent
            onPointChanged: if (hovered) capa.mover(point.scenePosition)
            onHoveredChanged: if (!hovered && !capa.apretado) raiz.contar("salir", capa.ultimo)
        }

        PointHandler {
            acceptedButtons: Qt.LeftButton
            onActiveChanged: {
                const p = point.scenePosition;
                if (active && !raiz.ocupado(capa.parent, p)) {
                    capa.apretado = true;
                    capa.ultimo = p;
                    raiz.contar("apretar", p);
                } else if (!active && capa.apretado) {
                    capa.apretado = false;
                    raiz.contar("soltar", capa.ultimo);
                }
            }
            onPointChanged: if (active && capa.apretado) capa.mover(point.scenePosition)
        }

        WheelHandler {
            acceptedDevices: PointerDevice.Mouse | PointerDevice.TouchPad
            blocking: false
            target: null
            onWheel: function (rueda) {
                // Qt cuenta hacia arriba y en octavos de grado; la web, hacia abajo y en píxeles.
                raiz.contar("rueda", capa.ultimo, -rueda.angleDelta.x * 100 / 120,
                            -rueda.angleDelta.y * 100 / 120);
            }
        }
    }
}
