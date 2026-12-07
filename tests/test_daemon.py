from __future__ import annotations

import asyncio
import json
import random
import socket

import pytest
from websockets.asyncio.client import connect
from websockets.asyncio.server import ServerConnection, serve
from websockets.exceptions import InvalidStatus

from tests.dobles import AplicadorFalso, MotorFalso, Reloj
from tests.test_servicio import paleta_fija
from wallpaper_temas.daemon import Demonio, despachar, pieza_desde
from wallpaper_temas.errores import ErrorDeUsuario
from wallpaper_temas.rutas import Rutas
from wallpaper_temas.servicio import Servicio
from wallpaper_temas.tema import guardar_tema, tema_nuevo


def _servicio(rutas: Rutas) -> Servicio:
    guardar_tema(tema_nuevo("Noche", "Noche"), rutas.temas / "noche.yaml")
    return Servicio(
        rutas,
        MotorFalso(),
        [AplicadorFalso()],
        reloj=Reloj(),
        rng=random.Random(0),
        paletas=paleta_fija,
    )


def test_pieza_desde_limita_valores() -> None:
    widget, pieza = pieza_desde({"widget": "reloj", "x": 1.7, "y": -1, "escala": 9, "color": ""})
    assert widget == "reloj"
    assert (pieza.x, pieza.y, pieza.escala, pieza.color) == (1.0, 0.0, 4.0, None)
    with pytest.raises(ErrorDeUsuario):
        pieza_desde({"widget": "radio", "x": 0, "y": 0})
    with pytest.raises(ErrorDeUsuario):
        pieza_desde({"widget": "reloj", "x": "a", "y": 0})


def test_despachar(rutas: Rutas) -> None:
    servicio = _servicio(rutas)
    assert despachar(servicio, {"accion": "activar", "tema": "Noche"})["tipo"] == "fondo"
    evento = despachar(
        servicio, {"accion": "guardar_pieza", "widget": "musica", "x": 0.1, "y": 0.9}
    )
    assert "musica" in evento["piezas"]  # type: ignore[operator]  # dict de piezas
    with pytest.raises(ErrorDeUsuario, match="acción desconocida"):
        despachar(servicio, {"accion": "borrar_todo"})
    with pytest.raises(ErrorDeUsuario, match="falta «tema»"):
        despachar(servicio, {"accion": "activar"})


def _puerto_libre() -> int:
    with socket.socket() as s:
        s.bind(("127.0.0.1", 0))
        return int(s.getsockname()[1])


async def test_protocolo_por_websocket(rutas: Rutas) -> None:
    demonio = Demonio(_servicio(rutas), asyncio.Lock())
    puerto = _puerto_libre()

    async def manejador(conexion: ServerConnection) -> None:
        await demonio.atender(conexion)

    async with (
        serve(manejador, "127.0.0.1", puerto, origins=[None]),
        connect(f"ws://127.0.0.1:{puerto}") as ws,
    ):
        assert json.loads(await ws.recv()) == {"tipo": "inactivo"}
        await ws.send(json.dumps({"id": 7, "accion": "activar", "tema": "Noche"}))
        respuesta = json.loads(await ws.recv())
        assert respuesta["id"] == 7 and respuesta["ok"] is True
        assert respuesta["datos"]["fondo"]["id"] == "111"
        await ws.send(json.dumps({"id": 8, "accion": "ir_a", "fondo": "nada"}))
        error = json.loads(await ws.recv())
        assert error["ok"] is False and "no está en la playlist" in error["error"]
        await ws.send("{no es json")
        assert json.loads(await ws.recv())["error"] == "JSON no válido"


async def test_rechaza_navegadores(rutas: Rutas) -> None:
    demonio = Demonio(_servicio(rutas), asyncio.Lock())
    puerto = _puerto_libre()

    async def manejador(conexion: ServerConnection) -> None:
        await demonio.atender(conexion)

    async with serve(manejador, "127.0.0.1", puerto, origins=[None]):
        with pytest.raises(InvalidStatus):
            async with connect(f"ws://127.0.0.1:{puerto}", origin="https://malo.example"):  # type: ignore[arg-type]  # Origin como texto
                pass
