// Manda la posición del cursor a wallux-render (parallax y efectos que siguen al ratón), como
// mucho unas 60 veces por segundo. Si wallux-render no está en marcha, la llamada no hace nada.
var ultimo = 0;
workspace.cursorPosChanged.connect(function () {
    var ahora = Date.now();
    if (ahora - ultimo < 16) {
        return;
    }
    ultimo = ahora;
    var p = workspace.cursorPos;
    callDBus("com.github.aluiscard.WalluxRender", "/", "com.github.aluiscard.WalluxRender",
        "Cursor", p.x + " " + p.y);
});
