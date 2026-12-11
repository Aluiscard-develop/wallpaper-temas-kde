#!/usr/bin/env python3
"""Pinta cada transición de Transicion.qml fuera de Plasma y guarda una tira de cuadros por efecto.

Necesita PySide6 (con PySide6-Addons, que trae qsb) y una pantalla con OpenGL; en un servidor:
    QSG_RHI_BACKEND=opengl xvfb-run -a python3 probar-transiciones.py a.png b.png salida/ [efecto…]
"""
import pathlib
import sys

from PySide6.QtCore import QTimer, QUrl
from PySide6.QtGui import QGuiApplication
from PySide6.QtQml import QQmlApplicationEngine
from PySide6.QtQuick import QQuickWindow

EFECTOS = ["fundido", "prisma", "polvo", "boceto", "grieta", "barrido", "carta", "estrellas", "onda"]
CUADROS = 10


def main():
    if len(sys.argv) < 4:
        sys.exit(__doc__)
    desde, hacia, salida = (pathlib.Path(a).resolve() for a in sys.argv[1:4])
    efectos = sys.argv[4:] or EFECTOS
    salida.mkdir(parents=True, exist_ok=True)
    app = QGuiApplication(sys.argv[:1])
    motor = QQmlApplicationEngine()
    motor.load(QUrl.fromLocalFile(str(pathlib.Path(__file__).resolve().parent / "arnes.qml")))
    if not motor.rootObjects():
        sys.exit("no se pudo cargar arnes.qml")
    ventana = motor.rootObjects()[0]
    ventana.setProperty("desde", QUrl.fromLocalFile(str(desde)))
    ventana.setProperty("hacia", QUrl.fromLocalFile(str(hacia)))
    pendientes = list(efectos)
    estado = {"n": 0, "efecto": None}
    reloj = QTimer(app)
    reloj.setInterval(2400 // (CUADROS - 2))

    def foto():
        QQuickWindow.grabWindow(ventana).save(str(salida / f"{estado['efecto']}_{estado['n']:02d}.png"))
        estado["n"] += 1
        if estado["n"] == CUADROS:
            reloj.stop()
            QTimer.singleShot(300, siguiente)

    def siguiente():
        if not pendientes:
            app.quit()
            return
        estado.update(n=0, efecto=pendientes.pop(0))
        ventana.reiniciar()
        ventana.setProperty("efecto", estado["efecto"])
        QTimer.singleShot(300, empezar)

    def empezar():
        ventana.iniciar()
        reloj.start()

    reloj.timeout.connect(foto)
    QTimer.singleShot(500, siguiente)
    app.exec()


if __name__ == "__main__":
    main()
