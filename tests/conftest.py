from __future__ import annotations

import json
from pathlib import Path

import pytest

from wallpaper_temas.rutas import Rutas


def escribir_fondo(
    carpeta: Path, tipo: str = "scene", archivo: str = "scene.json", color: str | None = None
) -> Path:
    carpeta.mkdir(parents=True, exist_ok=True)
    proyecto: dict[str, object] = {
        "title": f"Fondo {carpeta.name}",
        "type": tipo,
        "file": archivo,
        "preview": "preview.jpg",
    }
    if color:
        proyecto["general"] = {"properties": {"schemecolor": {"type": "color", "value": color}}}
    (carpeta / "project.json").write_text(json.dumps(proyecto), encoding="utf-8")
    return carpeta


@pytest.fixture
def rutas(tmp_path: Path) -> Rutas:
    """Instalación falsa: Steam con WE, 3 fondos y una playlist que además tiene uno ausente."""
    r = Rutas(
        steam=tmp_path / "Steam",
        config=tmp_path / "config",
        estado=tmp_path / "estado",
        cache=tmp_path / "cache",
        datos=tmp_path / "share" / "wallpaper-temas",
    )
    escribir_fondo(r.workshop / "111", color="1 0 0")
    escribir_fondo(r.workshop / "222", tipo="Video", archivo="mi video.mp4")
    escribir_fondo(r.workshop / "333", tipo="web", archivo="index.html", color="0 0 1")
    items = [f"Z:{r.workshop / i / 'scene.pkg'}" for i in ("111", "222", "333", "999")]
    config = {
        "?installdirectory": "Z:/x",
        "steamuser": {
            "general": {
                "playlists": [
                    {
                        "name": "Noche",
                        "items": items,
                        "settings": {"delay": 15, "mode": "timer", "order": "sequential"},
                    }
                ]
            }
        },
    }
    r.wallpaper_engine.mkdir(parents=True)
    r.config_we.write_text(json.dumps(config), encoding="utf-8")
    return r
