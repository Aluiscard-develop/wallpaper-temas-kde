// Widget de escritorio de wallpaper-temas-kde: reloj y música que se recolocan y recolorean con
// cada fondo, barra de control al pasar el ratón y selector de temas.
// Dale al widget el tamaño de la zona donde quieres poder mover las piezas.
import QtQuick
import QtQuick.Layouts
import org.kde.plasma.plasmoid
import org.kde.plasma.core as PlasmaCore
import org.kde.kirigami as Kirigami

PlasmoidItem {
    id: raiz

    property bool editando: false
    property bool selectorAbierto: false
    property bool barraFijada: false
    readonly property var estado: servicio.estado
    readonly property bool activo: estado.tipo === "fondo"
    readonly property var paleta: activo && estado.paleta ? estado.paleta : null
    readonly property color colorAcento: paleta ? paleta.acento : Kirigami.Theme.highlightColor
    readonly property color colorTextoAcento: paleta ? paleta.texto_acento : Kirigami.Theme.highlightedTextColor
    readonly property var piezas: activo ? estado.piezas : ({})
    readonly property var widgets: activo ? estado.widgets : ({ "reloj": { "activo": true }, "musica": { "activo": true } })
    // Muestras para el modo edición: automático, acento, dominantes claros y distintos, blanco.
    readonly property var coloresPosibles: {
        const lista = [""];
        const elegidos = [];
        function distinto(c) {
            return elegidos.every(o => Math.abs(o.hslHue - c.hslHue) + Math.abs(o.hslLightness - c.hslLightness) > 0.12);
        }
        function anadir(hex) {
            const c = Qt.color(hex);
            if (c.hslLightness < 0.3 || !distinto(c) || lista.length >= 7)
                return;
            elegidos.push(c);
            lista.push(hex);
        }
        if (paleta) {
            anadir(paleta.acento);
            for (const c of paleta.dominantes)
                anadir(c);
        }
        lista.push("#ffffff");
        return lista;
    }

    function activoWidget(nombre) {
        return widgets[nombre] === undefined || widgets[nombre].activo !== false;
    }

    function valor(nombre, clave, porDefecto) {
        const p = piezas[nombre];
        return p && p[clave] !== null && p[clave] !== undefined ? p[clave] : porDefecto;
    }

    function guardar(nombre, fx, fy, estilo, escala, color) {
        servicio.pedir("guardar_pieza", {
            "widget": nombre,
            "x": fx,
            "y": fy,
            "estilo": estilo,
            "escala": escala,
            "color": color
        });
    }

    Plasmoid.backgroundHints: PlasmaCore.Types.NoBackground
    preferredRepresentation: fullRepresentation
    toolTipMainText: activo ? estado.tema : i18n("Temas de Wallpaper Engine")
    toolTipSubText: activo ? estado.fondo.titulo : ""

    Plasmoid.contextualActions: [
        PlasmaCore.Action {
            text: i18n("Fondo siguiente")
            icon.name: "media-skip-forward"
            enabled: raiz.activo
            onTriggered: servicio.pedir("siguiente")
        },
        PlasmaCore.Action {
            text: raiz.editando ? i18n("Terminar de colocar") : i18n("Colocar widgets en este fondo")
            icon.name: "edit-move"
            enabled: raiz.activo
            onTriggered: raiz.editando = !raiz.editando
        },
        PlasmaCore.Action {
            text: i18n("Volver a la posición automática en este fondo")
            icon.name: "edit-reset"
            enabled: raiz.activo && Object.keys(raiz.piezas).length > 0
            onTriggered: servicio.pedir("borrar_piezas")
        },
        PlasmaCore.Action {
            text: i18n("Elegir tema…")
            icon.name: "view-grid"
            onTriggered: raiz.selectorAbierto = true
        }
    ]

    // El atajo de teclado global (Configurar widget → Atajos) alterna el modo edición.
    Connections {
        target: Plasmoid

        function onActivated() {
            if (raiz.activo)
                raiz.editando = !raiz.editando;
        }
    }

    Conexion {
        id: servicio

        onPedidoUi: abrir => {
            if (abrir === "selector")
                raiz.selectorAbierto = !raiz.selectorAbierto;
            else if (abrir === "editar" && raiz.activo)
                raiz.editando = !raiz.editando;
            else if (abrir === "barra")
                raiz.barraFijada = !raiz.barraFijada;
            else if (abrir === "nada") {
                raiz.selectorAbierto = false;
                raiz.editando = false;
                raiz.barraFijada = false;
            }
        }

        puerto: Plasmoid.configuration.puerto
    }

    fullRepresentation: Item {
        id: area

        Layout.minimumWidth: Kirigami.Units.gridUnit * 24
        Layout.minimumHeight: Kirigami.Units.gridUnit * 16
        Layout.preferredWidth: Kirigami.Units.gridUnit * 48
        Layout.preferredHeight: Kirigami.Units.gridUnit * 28

        HoverHandler {
            id: encima
        }

        Pieza {
            id: piezaReloj

            visible: raiz.activoWidget("reloj") && !raiz.selectorAbierto
            etiqueta: i18n("Reloj")
            fx: raiz.valor("reloj", "x", 0.04)
            fy: raiz.valor("reloj", "y", 0.06)
            escala: raiz.valor("reloj", "escala", 1)
            estilo: raiz.valor("reloj", "estilo", raiz.widgets.reloj && raiz.widgets.reloj.estilo ? raiz.widgets.reloj.estilo : "clasico")
            estilos: ["clasico", "poster", "tech", "minimo"]
            colores: raiz.coloresPosibles
            colorElegido: raiz.valor("reloj", "color", "")
            personalizada: raiz.piezas.reloj !== undefined
            editando: raiz.editando
            colorAcento: raiz.colorAcento
            onCambiada: (fx, fy, estilo, escala, color) => raiz.guardar("reloj", fx, fy, estilo, escala, color)

            Reloj {
                estilo: piezaReloj.estilo
                escala: piezaReloj.escala
                colorTexto: piezaReloj.colorElegido !== "" ? piezaReloj.colorElegido : "white"
                colorAcento: piezaReloj.colorElegido !== "" ? piezaReloj.colorElegido : raiz.colorAcento
                colorSecundario: raiz.paleta && raiz.paleta.dominantes.length > 1 ? Qt.lighter(raiz.paleta.dominantes[1], 1.6) : raiz.colorAcento
            }
        }

        Pieza {
            id: piezaMusica

            visible: raiz.activoWidget("musica") && (musica.hayMusica || raiz.editando) && !raiz.selectorAbierto
            etiqueta: i18n("Música")
            fx: raiz.valor("musica", "x", 0.04)
            fy: raiz.valor("musica", "y", 0.94)
            escala: raiz.valor("musica", "escala", 1)
            colores: raiz.coloresPosibles
            colorElegido: raiz.valor("musica", "color", "")
            personalizada: raiz.piezas.musica !== undefined
            editando: raiz.editando
            colorAcento: raiz.colorAcento
            onCambiada: (fx, fy, estilo, escala, color) => raiz.guardar("musica", fx, fy, estilo, escala, color)

            Musica {
                id: musica

                escala: piezaMusica.escala
                editando: raiz.editando
                colorAcento: piezaMusica.colorElegido !== "" ? piezaMusica.colorElegido : raiz.colorAcento
                colorFondo: raiz.paleta ? Qt.rgba(Qt.color(raiz.paleta.fondo).r, Qt.color(raiz.paleta.fondo).g, Qt.color(raiz.paleta.fondo).b, 0.72) : Qt.rgba(0, 0, 0, 0.4)
                colorTexto: raiz.paleta ? raiz.paleta.texto : "white"
            }
        }

        BarraControl {
            id: barra

            anchors.top: parent.top
            anchors.right: parent.right
            conexion: servicio
            editando: raiz.editando
            colorAcento: raiz.colorAcento
            opacity: encima.hovered || raiz.barraFijada || raiz.editando || !servicio.conectada || barra.activeFocus ? 1 : 0
            visible: opacity > 0 && !raiz.selectorAbierto
            onEditar: raiz.editando = !raiz.editando
            onAbrirTemas: raiz.selectorAbierto = true

            Behavior on opacity {
                NumberAnimation {
                    duration: Kirigami.Units.longDuration
                }
            }
        }

        SelectorTemas {
            anchors.centerIn: parent
            width: Math.min(parent.width - 20, 1040)
            height: Math.min(parent.height - 20, 640)
            visible: raiz.selectorAbierto
            conexion: servicio
            colorAcento: raiz.colorAcento
            colorTextoAcento: raiz.colorTextoAcento
            onCerrar: raiz.selectorAbierto = false
        }
    }
}
