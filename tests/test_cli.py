from __future__ import annotations

import pytest

from wallpaper_temas import __version__
from wallpaper_temas.cli import main
from wallpaper_temas.rutas import Rutas


def test_version(capsys: pytest.CaptureFixture[str]) -> None:
    with pytest.raises(SystemExit) as salida:
        main(["--version"])
    assert salida.value.code == 0
    assert __version__ in capsys.readouterr().out


def test_sin_orden_muestra_ayuda(capsys: pytest.CaptureFixture[str]) -> None:
    assert main([]) == 0
    assert "Wallpaper Engine" in capsys.readouterr().out


def test_playlists(rutas: Rutas, capsys: pytest.CaptureFixture[str]) -> None:
    assert main(["playlists", "-d"], rutas) == 0
    salida = capsys.readouterr().out
    assert "Noche  (3 fondos, cada 15 min, secuencial)  ⚠ 1 no disponibles" in salida
    assert "#ff0000  Fondo 111" in salida


def test_nuevo_y_temas(rutas: Rutas, capsys: pytest.CaptureFixture[str]) -> None:
    assert main(["nuevo", "--playlist", "Noche"], rutas) == 0
    assert (rutas.temas / "noche.yaml").is_file()
    assert main(["nuevo", "--playlist", "Noche"], rutas) == 2
    assert main(["temas"], rutas) == 0
    assert "Noche  (noche.yaml)" in capsys.readouterr().out


def test_playlist_inexistente_es_error_de_usuario(
    rutas: Rutas, capsys: pytest.CaptureFixture[str]
) -> None:
    assert main(["nuevo", "--playlist", "X"], rutas) == 2
    assert "no existe la playlist" in capsys.readouterr().err
