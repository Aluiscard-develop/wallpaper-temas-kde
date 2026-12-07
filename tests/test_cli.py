from __future__ import annotations

import pytest

from wallpaper_temas import __version__
from wallpaper_temas.cli import main


def test_version(capsys: pytest.CaptureFixture[str]) -> None:
    with pytest.raises(SystemExit) as salida:
        main(["--version"])
    assert salida.value.code == 0
    assert __version__ in capsys.readouterr().out


def test_sin_orden_muestra_ayuda(capsys: pytest.CaptureFixture[str]) -> None:
    assert main([]) == 0
    assert "Wallpaper Engine" in capsys.readouterr().out
