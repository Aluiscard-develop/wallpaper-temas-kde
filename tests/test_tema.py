from __future__ import annotations

from pathlib import Path

import pytest
import yaml

from wallpaper_temas.errores import ErrorDeUsuario
from wallpaper_temas.tema import (
    Pieza,
    buscar_tema,
    cargar_tema,
    guardar_tema,
    interpretar_tema,
    listar_temas,
    nombre_de_archivo,
    tema_a_dict,
)
from wallpaper_temas.we import Rgb

COMPLETO = """
nombre: Noche urbana
playlist: Fondoslinux
reproduccion: {intervalo_min: 60, orden: aleatorio}
colores:
  modo: auto
  variante: oscuro
  aplicar: {esquema_plasma: true, acento: true, konsole: false}
widgets:
  reloj: {activo: true, estilo: poster}
  musica: {activo: true}
por_fondo:
  2799397646:
    acento: "#ff9a3c"
    reloj: {x: 0.72, y: 0.12, estilo: tech, color: "#ffffff"}
  "1616446193":
    variante: claro
vtuber:
  carpeta: ~/vt
  personaje: mi_personaje
  fondo: auto
"""


def test_interpretar_completo() -> None:
    tema = interpretar_tema(yaml.safe_load(COMPLETO))
    assert tema.nombre == "Noche urbana"
    assert tema.reproduccion.intervalo_min == 60
    assert tema.colores.aplicar.konsole is False
    assert tema.widgets["reloj"].estilo == "poster"
    ajuste = tema.por_fondo["2799397646"]
    assert ajuste.acento == Rgb(255, 154, 60)
    assert ajuste.piezas["reloj"] == Pieza(0.72, 0.12, "tech", Rgb(255, 255, 255))
    assert tema.por_fondo["1616446193"].variante == "claro"
    assert tema.vtuber is not None
    assert tema.vtuber.carpeta == Path("~/vt").expanduser()
    assert tema.vtuber.servidor.endswith("/client-ws")


def test_minimo_tiene_valores_por_defecto() -> None:
    tema = interpretar_tema({"nombre": "A", "playlist": "B"})
    assert tema.colores.modo == "auto"
    assert tema.reproduccion.orden is None
    assert tema.vtuber is None


@pytest.mark.parametrize(
    ("datos", "mensaje"),
    [
        ({"playlist": "B"}, "falta nombre"),
        ({"nombre": "A", "playlist": "B", "colores": {"modo": "raro"}}, "colores.modo"),
        ({"nombre": "A", "playlist": "B", "colores": {"modo": "fijo"}}, "acento"),
        ({"nombre": "A", "playlist": "B", "colores": {"acento": "rojo"}}, "colores.acento"),
        ({"nombre": "A", "playlist": "B", "widgets": {"radio": {}}}, "widget desconocido"),
        ({"nombre": "A", "playlist": "B", "por_fondo": {"1": {"reloj": {"x": 2, "y": 0}}}}, "x"),
        ({"nombre": "A", "playlist": "B", "por_fondo": {"1": {"reloj": {"x": 0.5}}}}, "x e y"),
        ({"nombre": "A", "playlist": "B", "reproduccion": {"intervalo_min": 0}}, "intervalo"),
        ({"nombre": "A", "playlist": "B", "colores": {"aplicar": {"acento": "sí"}}}, "true"),
        ("texto", "mapa"),
    ],
)
def test_errores_dicen_la_clave(datos: object, mensaje: str) -> None:
    with pytest.raises(ErrorDeUsuario, match=mensaje):
        interpretar_tema(datos)


def test_guardar_y_cargar_conserva_todo(tmp_path: Path) -> None:
    tema = interpretar_tema(yaml.safe_load(COMPLETO))
    tema = tema.con_pieza("1616446193", "musica", Pieza(0.1, 0.9, escala=1.5))
    ruta = tmp_path / "t" / "noche.yaml"
    guardar_tema(tema, ruta)
    assert cargar_tema(ruta) == tema
    assert tema_a_dict(cargar_tema(ruta)) == tema_a_dict(tema)


def test_con_pieza_no_pierde_otras_piezas() -> None:
    tema = interpretar_tema(yaml.safe_load(COMPLETO))
    nuevo = tema.con_pieza("2799397646", "musica", Pieza(0.5, 0.5))
    piezas = nuevo.por_fondo["2799397646"].piezas
    assert set(piezas) == {"reloj", "musica"}
    assert nuevo.por_fondo["2799397646"].acento == Rgb(255, 154, 60)
    assert "musica" not in tema.por_fondo["2799397646"].piezas


def test_listar_y_buscar(tmp_path: Path) -> None:
    (tmp_path / "roto.yaml").write_text("nombre: [", encoding="utf-8")
    guardar_tema(interpretar_tema({"nombre": "Día", "playlist": "P"}), tmp_path / "dia.yaml")
    assert list(listar_temas(tmp_path)) == ["Día"]
    assert buscar_tema(tmp_path, "dia")[0].nombre == "Día"
    with pytest.raises(ErrorDeUsuario):
        buscar_tema(tmp_path, "Noche")


def test_nombre_de_archivo() -> None:
    assert nombre_de_archivo("Noche Urbana!") == "noche-urbana.yaml"
    assert nombre_de_archivo("  ") == "tema.yaml"
