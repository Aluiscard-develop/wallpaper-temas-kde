from __future__ import annotations

from pathlib import Path

from hypothesis import given, settings
from hypothesis import strategies as st

from wallpaper_temas.color import a_oklch, contraste, desde_oklch
from wallpaper_temas.paleta import (
    AZUL_POR_DEFECTO,
    Muestra,
    calcular_paleta,
    construir_paleta,
    elegir_acento,
)
from wallpaper_temas.tema import interpretar_tema
from wallpaper_temas.we import Fondo, Rgb

canal = st.integers(0, 255)
colores = st.builds(Rgb, canal, canal, canal)


@given(colores)
def test_oklch_ida_y_vuelta(color: Rgb) -> None:
    vuelta = desde_oklch(a_oklch(color))
    assert max(abs(vuelta.r - color.r), abs(vuelta.g - color.g), abs(vuelta.b - color.b)) <= 1


def test_contraste_extremos() -> None:
    assert round(contraste(Rgb(0, 0, 0), Rgb(255, 255, 255)), 1) == 21.0
    assert contraste(Rgb(10, 20, 30), Rgb(10, 20, 30)) == 1.0


@settings(max_examples=150)
@given(colores, st.sampled_from(["oscuro", "claro"]))
def test_paleta_siempre_legible(acento: Rgb, variante: str) -> None:
    p = construir_paleta(variante, acento, "prueba")  # type: ignore[arg-type]  # Literal desde hypothesis
    assert contraste(p.texto, p.fondo) >= 7.0
    assert contraste(p.texto, p.superficie) >= 4.5
    assert contraste(p.texto_inactivo, p.fondo) >= 4.5
    assert contraste(p.acento, p.fondo) >= 3.0
    assert contraste(p.texto_acento, p.acento) >= 4.5
    if variante == "oscuro":
        assert a_oklch(p.fondo).l < 0.4
    else:
        assert a_oklch(p.fondo).l > 0.85


def test_elegir_acento_prefiere_vivo_y_abundante() -> None:
    muestra = Muestra(
        (
            (0.70, Rgb(20, 20, 22)),  # casi negro: descartado
            (0.20, Rgb(200, 60, 40)),  # rojo vivo
            (0.10, Rgb(150, 140, 135)),  # gris: poco croma
        ),
        0.1,
    )
    assert elegir_acento(muestra, None) == (Rgb(200, 60, 40), "imagen")


def test_elegir_acento_sin_imagen_usa_schemecolor_o_defecto() -> None:
    gris = Muestra(((1.0, Rgb(128, 128, 128)),), 0.2)
    assert elegir_acento(gris, Rgb(90, 48, 40)) == (Rgb(90, 48, 40), "schemecolor")
    assert elegir_acento(None, Rgb(0, 0, 0)) == (AZUL_POR_DEFECTO, "defecto")


def _fondo(color: Rgb | None = None) -> Fondo:
    return Fondo("7", "t", "scene", Path("/x/7"), "scene.json", None, color)


def test_prioridades_de_calcular_paleta() -> None:
    muestra = Muestra(((1.0, Rgb(30, 160, 60)),), 0.8)
    auto = interpretar_tema({"nombre": "a", "playlist": "p"})
    assert calcular_paleta(_fondo(), auto, muestra).origen == "imagen"

    fijo = interpretar_tema(
        {"nombre": "a", "playlist": "p", "colores": {"modo": "fijo", "acento": "#aa00ff"}}
    )
    assert calcular_paleta(_fondo(), fijo, muestra).origen == "tema"

    manual = interpretar_tema(
        {
            "nombre": "a",
            "playlist": "p",
            "colores": {"modo": "fijo", "acento": "#aa00ff", "variante": "segun_fondo"},
            "por_fondo": {"7": {"acento": "#ff9a3c"}},
        }
    )
    p = calcular_paleta(_fondo(), manual, muestra)
    assert p.origen == "manual"
    assert p.variante == "claro"  # luminancia media 0.8


def test_variante_por_fondo_gana() -> None:
    tema = interpretar_tema(
        {"nombre": "a", "playlist": "p", "por_fondo": {"7": {"variante": "claro"}}}
    )
    assert calcular_paleta(_fondo(), tema, None).variante == "claro"
