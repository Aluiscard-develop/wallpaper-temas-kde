// Qué música suena, según MPRIS (lo mismo que enseña el reproductor de Plasma), para los fondos web
// que lo muestran. Va en su archivo y se carga aparte: si falta el módulo de Plasma, solo falta esto.
import QtQuick
import org.kde.plasma.private.mpris as Mpris

Item {
    id: raiz
    // tipo, datos: lo que se le pasa a la página (wallpaper.js).
    signal aviso(string tipo, var datos)

    Mpris.Mpris2Model { id: modelo }
    readonly property var reproductor: modelo.currentPlayer
    readonly property string titulo: reproductor ? reproductor.track : ""
    readonly property string artista: reproductor ? reproductor.artist : ""
    readonly property string album: reproductor ? reproductor.album : ""
    readonly property string caratula: reproductor ? String(reproductor.artUrl) : ""
    readonly property int estado: !reproductor ? 0
        : reproductor.playbackStatus === Mpris.PlaybackStatus.Playing ? 1
        : reproductor.playbackStatus === Mpris.PlaybackStatus.Paused ? 2 : 0

    function propiedades() {
        aviso("properties", { title: titulo, artist: artista, subTitle: "", albumTitle: album,
                              albumArtist: artista, genres: "", contentType: "music" });
    }
    function tiempo() {
        if (!reproductor)
            return;
        reproductor.updatePosition();
        aviso("timeline", { position: reproductor.position / 1e6, duration: reproductor.length / 1e6 });
    }
    // Todo de nuevo (la página acaba de cargar).
    function todo() {
        aviso("status", { enabled: true });
        propiedades();
        aviso("playback", { state: estado });
        aviso("caratula", caratula);
        tiempo();
    }

    onTituloChanged: propiedades()
    onArtistaChanged: propiedades()
    onAlbumChanged: propiedades()
    onEstadoChanged: aviso("playback", { state: estado })
    onCaratulaChanged: aviso("caratula", caratula)

    Timer {
        interval: 1000
        repeat: true
        running: raiz.estado === 1
        onTriggered: raiz.tiempo()
    }
}
