"""Demonio: WebSocket local (widgets y CLI) + temporizador de la playlist.

Protocolo (JSON): el cliente manda `{"id": n, "accion": "...", ...}` y recibe
`{"tipo": "respuesta", "id": n, "ok": bool, "datos"|"error": ...}`. Además, a todos se les difunde
cada cambio (`{"tipo": "fondo", ...}` o `{"tipo": "inactivo"}`). Solo escucha en 127.0.0.1 y
rechaza conexiones con cabecera Origin (navegadores), contra el secuestro desde páginas web.
"""

from __future__ import annotations

import asyncio
import json
import logging
import os
import random
import time
from collections.abc import Awaitable, Callable
from dataclasses import dataclass

from websockets.asyncio.server import ServerConnection, broadcast, serve
from websockets.exceptions import ConnectionClosed

from wallpaper_temas.aplicadores import ColoresPlasma, EsquemaKonsole
from wallpaper_temas.errores import ErrorDeSistema, ErrorDeUsuario
from wallpaper_temas.motor_kde import MotorKde
from wallpaper_temas.rutas import Rutas
from wallpaper_temas.servicio import Aplicador, Evento, Servicio
from wallpaper_temas.tema import WIDGETS, Pieza
from wallpaper_temas.vtuber import VtuberAplicador
from wallpaper_temas.we import Rgb

PUERTO_POR_DEFECTO = 47821
log = logging.getLogger("wallpaper_temas")


def puerto() -> int:
    return int(os.environ.get("WT_PUERTO", PUERTO_POR_DEFECTO))


def _texto(datos: dict[str, object], clave: str) -> str:
    valor = datos.get(clave)
    if not isinstance(valor, str) or not valor:
        raise ErrorDeUsuario(f"falta «{clave}»")
    return valor


def _numero(datos: dict[str, object], clave: str, defecto: float | None = None) -> float:
    valor = datos.get(clave, defecto)
    if isinstance(valor, bool) or not isinstance(valor, int | float):
        raise ErrorDeUsuario(f"«{clave}» debe ser un número")
    return float(valor)


def pieza_desde(datos: dict[str, object]) -> tuple[str, Pieza]:
    widget = _texto(datos, "widget")
    if widget not in WIDGETS:
        raise ErrorDeUsuario(f"widget desconocido: {widget}")
    color = datos.get("color")
    estilo = datos.get("estilo")
    pieza = Pieza(
        x=min(max(_numero(datos, "x"), 0.0), 1.0),
        y=min(max(_numero(datos, "y"), 0.0), 1.0),
        estilo=estilo if isinstance(estilo, str) and estilo else None,
        color=Rgb.desde_hex(color) if isinstance(color, str) and color else None,
        escala=min(max(_numero(datos, "escala", 1.0), 0.25), 4.0),
    )
    return widget, pieza


def despachar(servicio: Servicio, datos: dict[str, object]) -> Evento:
    accion = datos.get("accion")
    fondo = datos.get("fondo")
    fondo_id = fondo if isinstance(fondo, str) and fondo else None
    acciones: dict[str, Callable[[], Evento]] = {
        "estado": servicio.evento_actual,
        "temas": servicio.temas,
        "activar": lambda: servicio.activar(_texto(datos, "tema")),
        "desactivar": servicio.desactivar,
        "siguiente": servicio.siguiente,
        "anterior": servicio.anterior,
        "ir_a": lambda: servicio.ir_a(_texto(datos, "fondo")),
        "guardar_pieza": lambda: servicio.guardar_pieza(*pieza_desde(datos), fondo_id=fondo_id),
        "borrar_piezas": lambda: servicio.borrar_piezas(fondo_id),
        "fondos": servicio.fondos,
        "ui": lambda: servicio.mostrar_ui(_texto(datos, "abrir")),
    }
    if not isinstance(accion, str) or accion not in acciones:
        raise ErrorDeUsuario(f"acción desconocida: {accion!r}")
    return acciones[accion]()


@dataclass
class Demonio:
    servicio: Servicio
    cerrojo: asyncio.Lock

    async def llamar(self, funcion: Callable[[], Evento | None]) -> Evento | None:
        async with self.cerrojo:
            return await asyncio.to_thread(funcion)

    async def atender(self, conexion: ServerConnection) -> None:
        estado = await self.llamar(self.servicio.evento_actual)
        await conexion.send(json.dumps(estado, ensure_ascii=False))
        try:
            async for mensaje in conexion:
                respuesta = await self._responder(mensaje)
                await conexion.send(json.dumps(respuesta, ensure_ascii=False))
        except ConnectionClosed:
            return

    async def _responder(self, mensaje: str | bytes) -> dict[str, object]:
        try:
            datos = json.loads(mensaje)
            if not isinstance(datos, dict):
                raise ErrorDeUsuario("el mensaje debe ser un objeto JSON")
        except json.JSONDecodeError:
            return {"tipo": "respuesta", "id": None, "ok": False, "error": "JSON no válido"}
        base: dict[str, object] = {"tipo": "respuesta", "id": datos.get("id")}
        try:
            resultado = await self.llamar(lambda: despachar(self.servicio, datos))
            return {**base, "ok": True, "datos": resultado}
        except (ErrorDeUsuario, ErrorDeSistema, ValueError) as error:
            return {**base, "ok": False, "error": str(error)}

    async def bucle(self, cada: float, funcion: Callable[[], Evento | None]) -> None:
        while True:
            await asyncio.sleep(cada)
            try:
                await self.llamar(funcion)
            except (ErrorDeUsuario, ErrorDeSistema) as error:
                log.warning("%s", error)


def crear_servicio(rutas: Rutas, notificar: Callable[[Evento], None]) -> Servicio:
    aplicadores: list[Aplicador] = [
        ColoresPlasma(rutas.esquemas_color),
        EsquemaKonsole(rutas.konsole),
        VtuberAplicador(rutas.cache),
    ]
    return Servicio(
        rutas,
        MotorKde(),
        aplicadores,
        reloj=time.monotonic,
        rng=random.Random(),
        notificar=notificar,
    )


async def ejecutar_demonio(rutas: Rutas, numero_puerto: int) -> None:
    bucle = asyncio.get_running_loop()
    conexiones: set[ServerConnection] = set()

    def notificar(evento: Evento) -> None:
        texto = json.dumps(evento, ensure_ascii=False)
        bucle.call_soon_threadsafe(broadcast, conexiones, texto)

    demonio = Demonio(crear_servicio(rutas, notificar), asyncio.Lock())

    async def manejador(conexion: ServerConnection) -> None:
        conexiones.add(conexion)
        try:
            await demonio.atender(conexion)
        finally:
            conexiones.discard(conexion)

    try:
        await demonio.llamar(demonio.servicio.reanudar)
    except (ErrorDeUsuario, ErrorDeSistema) as error:
        log.warning("no se pudo reanudar el tema: %s", error)

    async with serve(manejador, "127.0.0.1", numero_puerto, origins=[None]):
        log.info("escuchando en ws://127.0.0.1:%s", numero_puerto)
        tareas: list[Awaitable[None]] = [
            demonio.bucle(5, demonio.servicio.tick),
            demonio.bucle(4, demonio.servicio.comprobar_externo),
        ]
        await asyncio.gather(*tareas)
