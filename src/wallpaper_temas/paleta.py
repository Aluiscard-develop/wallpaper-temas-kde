"""Paleta de un fondo (puro): elige el acento y genera los tonos de la interfaz.

Prioridad del acento (doc/01-arquitectura.md §4): ajuste manual del fondo → acento fijo del tema →
color más vivo y abundante de la vista previa → `schemecolor` del proyecto → azul por defecto.
"""

from __future__ import annotations

import math
from collections.abc import Sequence
from dataclasses import dataclass
from typing import Literal

from wallpaper_temas.color import Oklch, a_oklch, contraste, desde_oklch, luminancia
from wallpaper_temas.tema import Tema
from wallpaper_temas.we import Fondo, Rgb

VarianteFinal = Literal["oscuro", "claro"]
CROMA_MINIMO = 0.045
AZUL_POR_DEFECTO = Rgb(61, 174, 233)
NEGRO = Rgb(0, 0, 0)
BLANCO = Rgb(255, 255, 255)


@dataclass(frozen=True)
class Muestra:
    """Colores dominantes de una imagen: (proporción 0–1, color), y su luminancia media."""

    colores: tuple[tuple[float, Rgb], ...]
    luminancia_media: float


@dataclass(frozen=True)
class Paleta:
    variante: VarianteFinal
    acento: Rgb
    texto_acento: Rgb
    fondo: Rgb
    fondo_alt: Rgb
    superficie: Rgb
    boton: Rgb
    texto: Rgb
    texto_inactivo: Rgb
    dominantes: tuple[Rgb, ...]
    origen: str

    def a_dict(self) -> dict[str, object]:
        return {
            "variante": self.variante,
            "acento": self.acento.hex,
            "texto_acento": self.texto_acento.hex,
            "fondo": self.fondo.hex,
            "fondo_alt": self.fondo_alt.hex,
            "superficie": self.superficie.hex,
            "boton": self.boton.hex,
            "texto": self.texto.hex,
            "texto_inactivo": self.texto_inactivo.hex,
            "dominantes": [c.hex for c in self.dominantes],
            "origen": self.origen,
        }


def elegir_acento(muestra: Muestra | None, esquema: Rgb | None) -> tuple[Rgb, str]:
    if muestra is not None:
        mejor: tuple[float, Rgb] | None = None
        for proporcion, color in muestra.colores:
            o = a_oklch(color)
            # Ni casi negro ni casi blanco: el acento debe leerse sobre ambos fondos.
            if o.c < CROMA_MINIMO or not 0.25 <= o.l <= 0.92:
                continue
            puntuacion = o.c * math.sqrt(proporcion)
            if mejor is None or puntuacion > mejor[0]:
                mejor = (puntuacion, color)
        if mejor is not None:
            return mejor[1], "imagen"
    if esquema is not None and a_oklch(esquema).c >= CROMA_MINIMO:
        return esquema, "schemecolor"
    return AZUL_POR_DEFECTO, "defecto"


def _ajustar_contraste(color: Rgb, sobre: Rgb, minimo: float, variante: VarianteFinal) -> Rgb:
    o = a_oklch(color)
    paso = 0.03 if variante == "oscuro" else -0.03
    lum = o.l
    actual = color
    for _ in range(30):
        if contraste(actual, sobre) >= minimo:
            return actual
        lum = min(max(lum + paso, 0.0), 1.0)
        actual = desde_oklch(Oklch(lum, o.c, o.h))
    return actual


def construir_paleta(
    variante: VarianteFinal,
    acento_base: Rgb,
    origen: str,
    dominantes: Sequence[Rgb] = (),
) -> Paleta:
    base = a_oklch(acento_base)
    tinte = min(base.c, 0.035) if base.c >= 0.02 else 0.0
    h = base.h

    def tono(lum: float, croma: float) -> Rgb:
        return desde_oklch(Oklch(lum, croma, h))

    if variante == "oscuro":
        fondo, fondo_alt = tono(0.215, tinte * 0.6), tono(0.25, tinte * 0.6)
        superficie, boton = tono(0.185, tinte * 0.5), tono(0.285, tinte * 0.7)
        texto, texto_inactivo = tono(0.97, min(tinte, 0.01)), tono(0.76, tinte * 0.4)
        acento = desde_oklch(Oklch(min(max(base.l, 0.66), 0.82), min(max(base.c, 0.09), 0.17), h))
    else:
        fondo, fondo_alt = tono(0.965, tinte * 0.35), tono(0.935, tinte * 0.45)
        superficie, boton = tono(0.99, tinte * 0.2), tono(0.92, tinte * 0.5)
        texto, texto_inactivo = tono(0.22, min(tinte, 0.02)), tono(0.48, tinte * 0.5)
        acento = desde_oklch(Oklch(min(max(base.l, 0.45), 0.6), min(max(base.c, 0.09), 0.17), h))

    texto = _ajustar_contraste(texto, fondo, 7.0, variante)
    texto_inactivo = _ajustar_contraste(texto_inactivo, fondo, 4.5, variante)
    acento = _ajustar_contraste(acento, fondo, 3.0, variante)
    texto_acento = NEGRO if contraste(NEGRO, acento) >= contraste(BLANCO, acento) else BLANCO
    return Paleta(
        variante=variante,
        acento=acento,
        texto_acento=texto_acento,
        fondo=fondo,
        fondo_alt=fondo_alt,
        superficie=superficie,
        boton=boton,
        texto=texto,
        texto_inactivo=texto_inactivo,
        dominantes=tuple(dominantes),
        origen=origen,
    )


def calcular_paleta(fondo: Fondo, tema: Tema, muestra: Muestra | None) -> Paleta:
    ajuste = tema.por_fondo.get(fondo.id)
    if ajuste is not None and ajuste.acento is not None:
        acento, origen = ajuste.acento, "manual"
    elif tema.colores.modo == "fijo" and tema.colores.acento is not None:
        acento, origen = tema.colores.acento, "tema"
    else:
        acento, origen = elegir_acento(muestra, fondo.color_esquema)

    variante: VarianteFinal
    if ajuste is not None and ajuste.variante in ("oscuro", "claro"):
        variante = "oscuro" if ajuste.variante == "oscuro" else "claro"
    elif tema.colores.variante == "segun_fondo":
        lum = muestra.luminancia_media if muestra else luminancia(fondo.color_esquema or NEGRO)
        variante = "claro" if lum > 0.45 else "oscuro"
    else:
        variante = "claro" if tema.colores.variante == "claro" else "oscuro"

    dominantes = [c for _, c in muestra.colores[:5]] if muestra else []
    return construir_paleta(variante, acento, origen, dominantes)
