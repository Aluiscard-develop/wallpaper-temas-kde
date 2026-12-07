"""Ejecución de órdenes externas, detrás de un Protocol para poder usar dobles en las pruebas."""

from __future__ import annotations

import shutil
import subprocess
from collections.abc import Sequence
from typing import Protocol

from wallpaper_temas.errores import ErrorDeSistema


class Ejecutor(Protocol):
    def __call__(self, args: Sequence[str], timeout: float = 15) -> str: ...


def ejecutar(args: Sequence[str], timeout: float = 15) -> str:
    if shutil.which(args[0]) is None:
        raise ErrorDeSistema(f"no encuentro la orden «{args[0]}». ¿Estás en KDE Plasma 6?")
    try:
        resultado = subprocess.run(
            list(args), capture_output=True, text=True, timeout=timeout, check=False
        )
    except subprocess.TimeoutExpired as error:
        raise ErrorDeSistema(f"«{args[0]}» no respondió en {timeout} s") from error
    if resultado.returncode != 0:
        detalle = (resultado.stderr or resultado.stdout).strip()
        raise ErrorDeSistema(f"«{args[0]}» falló ({resultado.returncode}): {detalle}")
    return resultado.stdout
