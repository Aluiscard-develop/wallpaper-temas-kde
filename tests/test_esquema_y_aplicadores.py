from __future__ import annotations

import configparser
from pathlib import Path

import pytest

from tests.dobles import EjecutorFalso
from wallpaper_temas.aplicadores import ColoresPlasma, EsquemaKonsole, esquema_actual
from wallpaper_temas.esquema_kde import generar_colors, generar_konsole
from wallpaper_temas.paleta import construir_paleta
from wallpaper_temas.tema import interpretar_tema
from wallpaper_temas.we import Fondo, Rgb

BASE = """[ColorEffects:Disabled]
Color=56,56,56

[Colors:Selection]
BackgroundNormal=61,174,233
ForegroundNormal=252,252,252

[Colors:Window]
BackgroundNormal=32,35,38
ForegroundNegative=218,68,83

[General]
ColorScheme=BreezeDark
Name=Breeze Dark
shadeSortColumn=true

[WM]
activeBackground=39,44,49
"""

PALETA = construir_paleta("oscuro", Rgb(200, 60, 40), "prueba")
FONDO = Fondo("7", "t", "scene", Path("/x/7"), "scene.json", None, None)
TEMA = interpretar_tema({"nombre": "a", "playlist": "p"})


def _leer(texto: str) -> configparser.RawConfigParser:
    ini = configparser.RawConfigParser(strict=False)
    ini.optionxform = str  # type: ignore[assignment,method-assign]  # conservar mayúsculas
    ini.read_string(texto)
    return ini


def test_generar_colors_sustituye_y_conserva() -> None:
    ini = _leer(generar_colors(BASE, PALETA, "WallpaperTemasA"))
    assert ini["Colors:Window"]["BackgroundNormal"] == PALETA.fondo.kde
    assert ini["Colors:Window"]["ForegroundNegative"] == "218,68,83"  # semántico intacto
    assert ini["Colors:Window"]["DecorationFocus"] == PALETA.acento.kde  # añadida
    assert ini["Colors:Selection"]["BackgroundNormal"] == PALETA.acento.kde
    assert ini["Colors:Selection"]["ForegroundNormal"] == PALETA.texto_acento.kde
    assert ini["General"]["Name"] == "WallpaperTemasA"
    assert ini["General"]["ColorScheme"] == "WallpaperTemasA"
    assert ini["General"]["shadeSortColumn"] == "true"
    assert ini["ColorEffects:Disabled"]["Color"] == "56,56,56"
    assert ini["Colors:View"]["BackgroundNormal"] == PALETA.superficie.kde  # grupo nuevo
    assert ini["WM"]["activeBackground"] == PALETA.fondo_alt.kde


def test_generar_colors_con_breeze_real() -> None:
    real = Path("/usr/share/color-schemes/BreezeDark.colors")
    if not real.is_file():
        pytest.skip("sin Breeze instalado")
    ini = _leer(generar_colors(real.read_text(encoding="utf-8"), PALETA, "X"))
    assert ini["Colors:Header][Inactive"]["BackgroundNormal"] == PALETA.fondo_alt.kde


def test_generar_konsole() -> None:
    ini = _leer(generar_konsole(PALETA, "Wallpaper Temas"))
    assert ini["Background"]["Color"] == PALETA.superficie.kde
    assert all(f"Color{i}Intense" in ini for i in range(8))


def test_esquema_actual_en_varios_idiomas() -> None:
    assert (
        esquema_actual(" * BreezeLight\n * BreezeDark (esquema de color actual)\n") == "BreezeDark"
    )
    assert esquema_actual(" * Nord (current color scheme)") == "Nord"
    assert esquema_actual(" * A\n * B") is None


@pytest.fixture
def bases(tmp_path: Path) -> Path:
    carpeta = tmp_path / "bases"
    carpeta.mkdir()
    (carpeta / "BreezeDark.colors").write_text(BASE, encoding="utf-8")
    (carpeta / "BreezeLight.colors").write_text(BASE, encoding="utf-8")
    return carpeta


def test_colores_plasma_orden_acento_y_alternancia(tmp_path: Path, bases: Path) -> None:
    ejecutor = EjecutorFalso()
    aplicador = ColoresPlasma(tmp_path / "esquemas", ejecutor, bases)
    aplicador.aplicar(FONDO, PALETA, TEMA)
    aplicador.aplicar(FONDO, PALETA, TEMA)
    ordenes = [" ".join(c[:2]) for c in ejecutor.llamadas]
    assert ordenes == [
        "kwriteconfig6 --file",
        "plasma-apply-colorscheme WallpaperTemasA",
        "kwriteconfig6 --file",
        "plasma-apply-colorscheme WallpaperTemasB",
    ]
    assert ejecutor.llamadas[0][-1] == PALETA.acento.kde
    assert (tmp_path / "esquemas" / "WallpaperTemasB.colors").is_file()


def test_colores_plasma_respeta_lo_desactivado(tmp_path: Path, bases: Path) -> None:
    ejecutor = EjecutorFalso()
    tema = interpretar_tema(
        {"nombre": "a", "playlist": "p", "colores": {"aplicar": {"esquema_plasma": False}}}
    )
    ColoresPlasma(tmp_path, ejecutor, bases).aplicar(FONDO, PALETA, tema)
    assert ejecutor.llamadas[-1] == [
        "plasma-apply-colorscheme",
        "--accent-color",
        PALETA.acento.hex,
    ]
    nada = interpretar_tema(
        {
            "nombre": "a",
            "playlist": "p",
            "colores": {"aplicar": {"esquema_plasma": False, "acento": False}},
        }
    )
    ejecutor.llamadas.clear()
    ColoresPlasma(tmp_path, ejecutor, bases).aplicar(FONDO, PALETA, nada)
    assert ejecutor.llamadas == []


def test_colores_plasma_respaldo_y_restauracion(tmp_path: Path, bases: Path) -> None:
    ejecutor = EjecutorFalso(
        {
            "plasma-apply-colorscheme --list-schemes": " * BreezeDark (esquema de color actual)\n",
            "kreadconfig6": "61,212,37\n",
        }
    )
    aplicador = ColoresPlasma(tmp_path, ejecutor, bases)
    respaldo = aplicador.respaldar()
    assert respaldo == {"acento": "61,212,37", "esquema": "BreezeDark"}
    aplicador.aplicar(FONDO, PALETA, TEMA)
    aplicador.restaurar(respaldo)
    assert ejecutor.llamadas[-1] == ["plasma-apply-colorscheme", "BreezeDark"]
    assert ejecutor.llamadas[-2][-1] == "61,212,37"
    assert not (tmp_path / "WallpaperTemasA.colors").exists()


def test_restaurar_sin_acento_previo_lo_borra(tmp_path: Path, bases: Path) -> None:
    ejecutor = EjecutorFalso()
    ColoresPlasma(tmp_path, ejecutor, bases).restaurar({"acento": ""})
    assert ejecutor.llamadas[0][-1] == "--delete"


def test_konsole(tmp_path: Path) -> None:
    EsquemaKonsole(tmp_path).aplicar(FONDO, PALETA, TEMA)
    assert (tmp_path / "WallpaperTemas.colorscheme").is_file()
    sin = interpretar_tema(
        {"nombre": "a", "playlist": "p", "colores": {"aplicar": {"konsole": False}}}
    )
    EsquemaKonsole(tmp_path / "otro").aplicar(FONDO, PALETA, sin)
    assert not (tmp_path / "otro").exists()
