from __future__ import annotations

import json
from pathlib import Path

import pytest

from tests.dobles import EjecutorFalso
from wallpaper_temas.errores import ErrorDeSistema, ErrorDeUsuario
from wallpaper_temas.motor_kde import (
    PLUGIN,
    Escritorio,
    MotorKde,
    fuente_para,
    id_de_fuente,
    interpretar_escritorios,
    script_escribir,
)
from wallpaper_temas.we import Fondo

SALIDA = json.dumps(
    [
        {"id": 500, "pantalla": 0, "plugin": PLUGIN, "fuente": "file:$HOME/a/1/scene.json+scene",
         "workshop": "1", "aleatorio": "true"},
        {"id": 501, "pantalla": 1, "plugin": "org.kde.image", "fuente": "", "workshop": "",
         "aleatorio": False},
    ]
)  # fmt: skip


def _fondo(tipo: str = "video", archivo: str = "above the neon city.mp4") -> Fondo:
    return Fondo("3336571356", "t", tipo, Path("/h/431960/3336571356"), archivo, None, None)  # type: ignore[arg-type]  # tipo viene parametrizado


def test_fuente_igual_que_el_plugin() -> None:
    # Valor real que el plugin aceptó en la prueba de concepto del Hito 0.
    assert fuente_para(_fondo()) == (
        "file:///h/431960/3336571356/above%20the%20neon%20city.mp4+video"
    )
    assert fuente_para(_fondo("scene", "scene.json")).endswith("/scene.json+scene")
    especial = fuente_para(_fondo(archivo="Persona 3 Y&K (4K).mp4"))
    assert especial.endswith("/Persona%203%20Y%26K%20(4K).mp4+video")


def test_id_de_fuente() -> None:
    assert id_de_fuente("file:$HOME/x/431960/2799397646/scene.json+scene") == "2799397646"
    assert id_de_fuente("cualquiera", "77") == "77"
    assert id_de_fuente("") is None


def test_interpretar_escritorios() -> None:
    escritorios = interpretar_escritorios("aviso previo\n" + SALIDA)
    assert escritorios[0] == Escritorio(
        500, 0, PLUGIN, "file:$HOME/a/1/scene.json+scene", "1", True
    )
    assert escritorios[1].aleatorio is False
    with pytest.raises(ErrorDeSistema):
        interpretar_escritorios("TypeError: algo")


def test_script_escribir_incrusta_json_escapado() -> None:
    script = script_escribir({500: {"WallpaperSource": 'a"b\\c'}})
    assert json.dumps({"500": {"WallpaperSource": 'a"b\\c'}}) in script
    assert PLUGIN in script


def test_poner_fondo_solo_en_escritorios_del_plugin(tmp_path: Path) -> None:
    ejecutor = EjecutorFalso({"qdbus6 org.kde.plasmashell /PlasmaShell": SALIDA})
    motor = MotorKde(ejecutor, global_json=tmp_path / "global.json")
    motor.poner_fondo(_fondo())
    script = ejecutor.llamadas[-1][-1]
    cambios = json.loads(script.split("var C=", 1)[1].split(";var n", 1)[0])
    assert list(cambios) == ["500"]
    assert cambios["500"]["WallpaperWorkShopId"] == "3336571356"
    assert cambios["500"]["RandomizeWallpaper"] is False


def test_sin_plugin_es_error_de_usuario(tmp_path: Path) -> None:
    solo_imagen = json.dumps([json.loads(SALIDA)[1]])
    motor = MotorKde(EjecutorFalso({"qdbus6": solo_imagen}), global_json=tmp_path / "g.json")
    with pytest.raises(ErrorDeUsuario, match="Wallpaper Engine for Kde"):
        motor.poner_fondo(_fondo())


def test_modo_global_activo_es_error_de_usuario(tmp_path: Path) -> None:
    (tmp_path / "g.json").write_text('{"enabled": true}', encoding="utf-8")
    motor = MotorKde(EjecutorFalso({"qdbus6": SALIDA}), global_json=tmp_path / "g.json")
    with pytest.raises(ErrorDeUsuario, match="modo global"):
        motor.poner_fondo(_fondo())


def test_restaurar_expande_home(tmp_path: Path) -> None:
    ejecutor = EjecutorFalso()
    MotorKde(ejecutor, global_json=tmp_path / "g").restaurar(interpretar_escritorios(SALIDA))
    script = ejecutor.llamadas[-1][-1]
    assert str(Path.home()) in script
    assert "$HOME" not in script
    assert '"RandomizeWallpaper": true' in script
    assert '"501"' not in script
