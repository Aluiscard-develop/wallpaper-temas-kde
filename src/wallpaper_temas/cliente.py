"""Cliente síncrono del demonio para la CLI."""

from __future__ import annotations

import json
from itertools import count

from websockets.exceptions import ConnectionClosed, InvalidHandshake
from websockets.sync.client import connect

from wallpaper_temas.errores import ErrorDeUsuario

_ids = count(1)


def pedir(
    puerto: int, accion: str, datos: dict[str, object] | None = None, timeout: float = 60
) -> dict[str, object]:
    ident = next(_ids)
    try:
        with connect(f"ws://127.0.0.1:{puerto}", open_timeout=3) as ws:
            ws.send(json.dumps({"id": ident, "accion": accion, **(datos or {})}))
            while True:
                mensaje = json.loads(ws.recv(timeout=timeout))
                if mensaje.get("tipo") == "respuesta" and mensaje.get("id") == ident:
                    break
    # TimeoutError hereda de OSError: va primero.
    except TimeoutError as error:
        raise ErrorDeUsuario(f"el demonio no respondió a «{accion}» en {timeout} s") from error
    except (OSError, InvalidHandshake, ConnectionClosed) as error:
        raise ErrorDeUsuario(
            "el demonio no está en marcha. Arráncalo con: systemctl --user start wallpaper-temas "
            "(o «temas demonio» en una terminal)"
        ) from error
    if not mensaje.get("ok"):
        raise ErrorDeUsuario(str(mensaje.get("error")))
    respuesta = mensaje.get("datos")
    return respuesta if isinstance(respuesta, dict) else {}
