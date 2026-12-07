from __future__ import annotations

from pathlib import Path

import pytest
from hypothesis import given
from hypothesis import strategies as st

from wallpaper_temas.errores import ErrorDeUsuario
from wallpaper_temas.rutas import Rutas
from wallpaper_temas.we import (
    Rgb,
    buscar_playlist,
    color_de_wallpaper_engine,
    fondos_de,
    interpretar_config,
    interpretar_proyecto,
    leer_playlists,
    ruta_de_wallpaper_engine,
)


@pytest.mark.parametrize(
    ("entrada", "esperado"),
    [
        ("Z:/home/u/a/scene.pkg", "/home/u/a/scene.pkg"),
        ("z:\\home\\u\\a b\\v.mp4", "/home/u/a b/v.mp4"),
        ("file:///home/u/x/index.html", "/home/u/x/index.html"),
        ("/home/u/y/scene.pkg", "/home/u/y/scene.pkg"),
    ],
)
def test_ruta_de_wallpaper_engine(entrada: str, esperado: str) -> None:
    assert ruta_de_wallpaper_engine(entrada) == Path(esperado)


def test_ruta_de_otra_unidad_falla() -> None:
    with pytest.raises(ValueError, match="unidad C"):
        ruta_de_wallpaper_engine("C:/Program Files/x/scene.pkg")


def test_color_de_wallpaper_engine() -> None:
    assert color_de_wallpaper_engine("1 0.5 0") == Rgb(255, 128, 0)
    assert color_de_wallpaper_engine("0.09019607843137255 0.0901 0.09") == Rgb(23, 23, 23)
    assert color_de_wallpaper_engine("1 0") is None
    assert color_de_wallpaper_engine("a b c") is None
    assert color_de_wallpaper_engine("2 0 0") is None


@given(st.integers(0, 255), st.integers(0, 255), st.integers(0, 255))
def test_rgb_hex_ida_y_vuelta(r: int, g: int, b: int) -> None:
    assert Rgb.desde_hex(Rgb(r, g, b).hex) == Rgb(r, g, b)


def test_rgb_hex_invalido() -> None:
    with pytest.raises(ValueError):
        Rgb.desde_hex("#12345")
    with pytest.raises(ValueError):
        Rgb.desde_hex("#zzzzzz")


def test_interpretar_proyecto_normaliza_tipo_y_rechaza_incompletos(tmp_path: Path) -> None:
    fondo = interpretar_proyecto(tmp_path / "42", {"type": "Video", "file": "v.mp4"})
    assert fondo is not None
    assert fondo.tipo == "video"
    assert fondo.titulo == "42"
    assert fondo.vista_previa is None
    assert interpretar_proyecto(tmp_path, {"type": "application", "file": "x.exe"}) is None
    assert interpretar_proyecto(tmp_path, {"type": "scene"}) is None
    assert interpretar_proyecto(tmp_path, []) is None


def test_interpretar_config_une_usuarios_sin_duplicar() -> None:
    lista = {"name": "A", "items": ["Z:/w/1/scene.pkg", "Z:/w/1/otro.pkg", "C:/x/y.pkg", 5]}
    datos = {
        "u1": {"general": {"playlists": [lista]}},
        "u2": {"general": {"playlists": [{"name": "A", "items": []}, {"name": "B"}]}},
        "?installdirectory": "Z:/x",
    }
    playlists = interpretar_config(datos)
    assert [p.nombre for p in playlists] == ["A", "B"]
    assert playlists[0].carpetas == (Path("/w/1"),)
    assert playlists[0].ajustes.intervalo_min == 30


def test_interpretar_config_invalida() -> None:
    with pytest.raises(ErrorDeUsuario):
        interpretar_config([])


def test_leer_playlists_y_fondos(rutas: Rutas) -> None:
    playlist = buscar_playlist(leer_playlists(rutas.config_we), "Noche")
    assert playlist.ajustes.intervalo_min == 15
    assert playlist.ajustes.orden == "secuencial"
    fondos, faltan = fondos_de(playlist)
    assert [f.id for f in fondos] == ["111", "222", "333"]
    assert fondos[0].color_esquema == Rgb(255, 0, 0)
    assert fondos[1].ruta_archivo.name == "mi video.mp4"
    assert [c.name for c in faltan] == ["999"]


def test_buscar_playlist_que_no_existe(rutas: Rutas) -> None:
    with pytest.raises(ErrorDeUsuario, match="Noche"):
        buscar_playlist(leer_playlists(rutas.config_we), "Día")


def test_sin_wallpaper_engine(tmp_path: Path) -> None:
    with pytest.raises(ErrorDeUsuario, match="WT_STEAM"):
        leer_playlists(tmp_path / "config.json")
