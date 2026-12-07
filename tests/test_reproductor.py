from __future__ import annotations

import random

import pytest
from hypothesis import given
from hypothesis import strategies as st

from wallpaper_temas.reproductor import Reproductor

IDS = ["a", "b", "c", "d"]


def test_secuencial_da_la_vuelta_y_retrocede() -> None:
    r = Reproductor(IDS, "secuencial", random.Random(0))
    assert [r.siguiente() for _ in range(5)] == ["a", "b", "c", "d", "a"]
    assert r.anterior() == "d"
    assert r.anterior() == "c"


def test_secuencial_sin_historial_retrocede_por_posicion() -> None:
    r = Reproductor(IDS, "secuencial", random.Random(0), actual="b")
    assert r.anterior() == "a"
    assert r.anterior() == "d"


@given(st.integers(0, 10_000), st.integers(1, 12))
def test_aleatorio_no_repite_hasta_agotar_la_bolsa(semilla: int, n: int) -> None:
    ids = [str(i) for i in range(n)]
    r = Reproductor(ids, "aleatorio", random.Random(semilla))
    vistos = [r.siguiente() for _ in range(n)]
    assert sorted(vistos) == sorted(ids)
    siguiente = r.siguiente()
    if n > 1:
        assert siguiente != vistos[-1]


def test_aleatorio_no_empieza_por_el_actual() -> None:
    for semilla in range(50):
        r = Reproductor(IDS, "aleatorio", random.Random(semilla), actual="c")
        assert r.siguiente() != "c"


def test_un_solo_fondo() -> None:
    r = Reproductor(["x"], "aleatorio", random.Random(1))
    assert r.siguiente() == "x"
    assert r.siguiente() == "x"


def test_anterior_vuelve_por_el_historial_en_aleatorio() -> None:
    r = Reproductor(IDS, "aleatorio", random.Random(3))
    primero, segundo = r.siguiente(), r.siguiente()
    assert r.anterior() == primero
    assert r.actual == primero
    assert segundo != primero


def test_marcar_externo_y_ir_a() -> None:
    r = Reproductor(IDS, "secuencial", random.Random(0))
    r.marcar_externo("c")
    assert r.siguiente() == "d"
    assert r.ir_a("a") == "a"
    assert r.anterior() == "d"
    with pytest.raises(ValueError):
        r.ir_a("zz")


def test_playlist_vacia() -> None:
    with pytest.raises(ValueError):
        Reproductor([], "aleatorio", random.Random(0))
