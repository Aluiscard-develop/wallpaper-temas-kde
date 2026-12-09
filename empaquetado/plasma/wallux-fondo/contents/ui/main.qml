// Plugin puente de Wallux (ADR 0003). No pinta escenas: las recibe ya pintadas de wallux-render
// por PipeWire. Vídeo y web los reproduce él mismo. Cada tipo va en su archivo y se carga aparte,
// así si falta un módulo de Qt (p. ej. QtWebEngine) solo falla ese tipo.
import QtQuick
import org.kde.plasma.plasmoid

WallpaperItem {
    id: raiz

    readonly property string fuente: raiz.configuration.WallpaperSource || ""
    readonly property int corte: fuente.lastIndexOf("+")
    readonly property string tipo: corte > 0 ? fuente.slice(corte + 1).toLowerCase() : ""
    readonly property string archivo: corte > 0 ? fuente.slice(0, corte) : ""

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
}
