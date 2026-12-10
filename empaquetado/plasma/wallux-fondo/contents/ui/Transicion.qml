// Transición entre el fondo de antes y el de ahora (shaders/transicion.frag). Uso desde main.qml:
// congelar() saca una foto de lo que se ve, se cambia el fondo debajo, y cuando el nuevo ya pinta
// empezar() lo destapa con el efecto. Fuera de una transición no hay capas ni shader: cuesta cero.
import QtQuick

Item {
    id: raiz

    // Lo que se ve debajo (el Loader del fondo).
    property Item fuente
    // Uno de `nombres`, «azar» o «ninguna».
    property string efecto: "azar"
    property int duracion: 1100

    readonly property var nombres: ["fundido", "prisma", "polvo", "boceto", "grieta", "barrido",
                                    "carta", "estrellas", "onda"]
    // 0 quieta, 1 congelada (se ve la foto), 2 animando.
    property int fase: 0
    readonly property bool activa: fase !== 0
    readonly property bool apagada: efecto === "ninguna" || duracion <= 0
    property int anterior: -1

    signal terminada()

    function elegir() {
        const i = nombres.indexOf(efecto);
        if (i >= 0)
            return i;
        // Al azar, sin repetir la última.
        let n = Math.floor(Math.random() * nombres.length);
        if (n === anterior)
            n = (n + 1 + Math.floor(Math.random() * (nombres.length - 1))) % nombres.length;
        return n;
    }

    function congelar() {
        if (apagada || !fuente || width <= 0 || height <= 0)
            return false;
        // Ya esperando otro fondo: la foto de antes sigue valiendo.
        if (fase === 1)
            return true;
        animacion.stop();
        foto.sourceItem = fuente;
        foto.scheduleUpdate();
        efectoShader.progreso = 0;
        fase = 1;
        return true;
    }

    function empezar() {
        if (fase !== 1)
            return;
        anterior = elegir();
        efectoShader.efecto = anterior;
        efectoShader.semilla = Math.random() * 1000;
        fase = 2;
        animacion.restart();
    }

    function terminar() {
        animacion.stop();
        fase = 0;
        foto.sourceItem = null;
        terminada();
    }

    ShaderEffectSource {
        id: foto
        visible: false
        live: false
        hideSource: false
    }

    ShaderEffectSource {
        id: vivo
        visible: false
        live: true
        // Mientras dura, el fondo nuevo se pinta solo a través del shader.
        sourceItem: raiz.activa ? raiz.fuente : null
        hideSource: raiz.activa
    }

    ShaderEffect {
        id: efectoShader
        anchors.fill: parent
        visible: raiz.activa
        property var desde: foto
        property var hacia: vivo
        property real progreso: 0
        property real aspecto: raiz.width / Math.max(1, raiz.height)
        property real semilla: 0
        property real efecto: 0
        property size paso: Qt.size(1 / Math.max(1, raiz.width), 1 / Math.max(1, raiz.height))
        fragmentShader: Qt.resolvedUrl("../shaders/transicion.frag.qsb")
        onStatusChanged: if (status === ShaderEffect.Error) {
            console.warn("wallux: transición sin shader:", log);
            raiz.terminar();
        }
    }

    NumberAnimation {
        id: animacion
        target: efectoShader
        property: "progreso"
        from: 0
        to: 1
        duration: raiz.duracion
        easing.type: Easing.InOutSine
        onFinished: raiz.terminar()
    }
}
