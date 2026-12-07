"""Excepciones del proyecto.

`ErrorDeUsuario` es un problema que la persona puede arreglar (config, tema mal escrito,
playlist que no existe) y se muestra sin traza. El resto son fallos internos.
"""

from __future__ import annotations


class ErrorTemas(Exception):
    """Base de todos los errores del proyecto."""


class ErrorDeUsuario(ErrorTemas):
    """Algo que la persona puede corregir; el mensaje dice qué."""


class ErrorDeSistema(ErrorTemas):
    """Un comando externo (qdbus6, plasma-apply-colorscheme…) falló o no existe."""
