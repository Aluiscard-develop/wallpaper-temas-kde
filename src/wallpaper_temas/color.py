"""Conversión sRGB ↔ OKLCH y contraste WCAG. Puro.

OKLCH se usa para generar tonos porque su luminosidad es perceptual: mismo L = mismo «peso»
visual sin importar el matiz (fórmulas de Björn Ottosson, https://bottosson.github.io/posts/oklab/).
"""

from __future__ import annotations

import math
from dataclasses import dataclass

from wallpaper_temas.we import Rgb


def _a_lineal(c: float) -> float:
    return c / 12.92 if c <= 0.04045 else ((c + 0.055) / 1.055) ** 2.4


def _a_srgb(c: float) -> float:
    return 12.92 * c if c <= 0.0031308 else 1.055 * c ** (1 / 2.4) - 0.055


@dataclass(frozen=True)
class Oklch:
    l: float  # noqa: E741 - nombre estándar de la coordenada
    c: float
    h: float  # grados


def a_oklch(color: Rgb) -> Oklch:
    r, g, b = (_a_lineal(v / 255) for v in (color.r, color.g, color.b))
    l_ = math.cbrt(0.4122214708 * r + 0.5363325363 * g + 0.0514459929 * b)
    m_ = math.cbrt(0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b)
    s_ = math.cbrt(0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b)
    lum = 0.2104542553 * l_ + 0.7936177850 * m_ - 0.0040720468 * s_
    a = 1.9779984951 * l_ - 2.4285922050 * m_ + 0.4505937099 * s_
    bb = 0.0259040371 * l_ + 0.7827717662 * m_ - 0.8086757660 * s_
    return Oklch(lum, math.hypot(a, bb), math.degrees(math.atan2(bb, a)) % 360)


def _oklch_a_lineal(color: Oklch) -> tuple[float, float, float]:
    a = color.c * math.cos(math.radians(color.h))
    b = color.c * math.sin(math.radians(color.h))
    l_ = (color.l + 0.3963377774 * a + 0.2158037573 * b) ** 3
    m_ = (color.l - 0.1055613458 * a - 0.0638541728 * b) ** 3
    s_ = (color.l - 0.0894841775 * a - 1.2914855480 * b) ** 3
    return (
        4.0767416621 * l_ - 3.3077115913 * m_ + 0.2309699292 * s_,
        -1.2684380046 * l_ + 2.6097574011 * m_ - 0.3413193965 * s_,
        -0.0041960863 * l_ - 0.7034186147 * m_ + 1.7076147010 * s_,
    )


def desde_oklch(color: Oklch) -> Rgb:
    """Convierte a sRGB; si cae fuera de gama, baja el croma (conserva luminosidad y matiz)."""
    lum = min(max(color.l, 0.0), 1.0)
    bajo, alto = 0.0, max(color.c, 0.0)
    lineal = _oklch_a_lineal(Oklch(lum, alto, color.h))
    if not all(-1e-6 <= v <= 1 + 1e-6 for v in lineal):
        for _ in range(24):
            medio = (bajo + alto) / 2
            if all(-1e-6 <= v <= 1 + 1e-6 for v in _oklch_a_lineal(Oklch(lum, medio, color.h))):
                bajo = medio
            else:
                alto = medio
        lineal = _oklch_a_lineal(Oklch(lum, bajo, color.h))
    r, g, b = (round(min(max(_a_srgb(min(max(v, 0.0), 1.0)), 0.0), 1.0) * 255) for v in lineal)
    return Rgb(r, g, b)


def luminancia(color: Rgb) -> float:
    r, g, b = (_a_lineal(v / 255) for v in (color.r, color.g, color.b))
    return 0.2126 * r + 0.7152 * g + 0.0722 * b


def contraste(a: Rgb, b: Rgb) -> float:
    la, lb = sorted((luminancia(a), luminancia(b)), reverse=True)
    return (la + 0.05) / (lb + 0.05)
